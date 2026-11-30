// SPDX-License-Identifier: LicenseRef-PolyForm-Noncommercial-1.0.0
// Copyright (c) 2026 Francesco Caruso — https://github.com/FraCaruso/nakama
//
// Stato del motore: linee, salute (latenza/perdita), statistiche di traffico e scelta della
// linea per ogni nuova connessione.

use crate::interfaces::{self, Iface};
use crate::sys;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::io;
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread;
use std::time::{Duration, Instant};

/// Campioni di storico per i grafici (1 al secondo).
pub const HISTORY_LEN: usize = 120;
/// Sonde considerate per la perdita.
const PROBE_WINDOW: usize = 20;
/// Fallimenti consecutivi dopo cui una linea è considerata giù.
const DOWN_AFTER: u32 = 3;
/// Quanto resta "appiccicato" un host alla stessa linea in modalità sicura.
const STICKY_TTL: Duration = Duration::from_secs(600);
const STICKY_MAX: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Stesso sito → stessa linea (per 10 minuti): evita problemi con login e banche.
    Sticky = 0,
    /// Ogni connessione sulla linea migliore: massima velocità.
    Spread = 1,
}

impl Mode {
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::Sticky => "sticky",
            Mode::Spread => "spread",
        }
    }
    pub fn parse(s: &str) -> Option<Mode> {
        match s {
            "sticky" => Some(Mode::Sticky),
            "spread" => Some(Mode::Spread),
            _ => None,
        }
    }
}

#[derive(Debug, Default)]
pub struct Health {
    pub latency_ms: Option<f64>,
    probes: VecDeque<bool>,
    consecutive_fail: u32,
}

impl Health {
    pub fn record(&mut self, result: Option<f64>) {
        match result {
            Some(ms) => {
                self.latency_ms = Some(match self.latency_ms {
                    Some(prev) => prev * 0.7 + ms * 0.3,
                    None => ms,
                });
                self.consecutive_fail = 0;
            }
            None => self.consecutive_fail += 1,
        }
        self.probes.push_back(result.is_some());
        while self.probes.len() > PROBE_WINDOW {
            self.probes.pop_front();
        }
    }
    pub fn loss_pct(&self) -> f64 {
        if self.probes.is_empty() {
            return 0.0;
        }
        let fails = self.probes.iter().filter(|ok| !**ok).count();
        fails as f64 * 100.0 / self.probes.len() as f64
    }
    pub fn is_up(&self) -> bool {
        self.consecutive_fail < DOWN_AFTER
    }
}

#[derive(Debug)]
pub struct History {
    pub down: VecDeque<f64>,
    pub up: VecDeque<f64>,
    last_rx: u64,
    last_tx: u64,
    pub rate_down: f64,
    pub rate_up: f64,
    /// Picco recente (decade lentamente): stima della capacità della linea in Mbps.
    pub peak_down: f64,
}

impl Default for History {
    fn default() -> Self {
        History {
            down: VecDeque::from(vec![0.0; HISTORY_LEN]),
            up: VecDeque::from(vec![0.0; HISTORY_LEN]),
            last_rx: 0,
            last_tx: 0,
            rate_down: 0.0,
            rate_up: 0.0,
            peak_down: 0.0,
        }
    }
}

impl History {
    fn sample(&mut self, rx: u64, tx: u64, secs: f64) {
        let secs = secs.max(0.001);
        let down = (rx.saturating_sub(self.last_rx)) as f64 * 8.0 / 1e6 / secs;
        let up = (tx.saturating_sub(self.last_tx)) as f64 * 8.0 / 1e6 / secs;
        self.last_rx = rx;
        self.last_tx = tx;
        self.rate_down = down;
        self.rate_up = up;
        self.peak_down = down.max(self.peak_down * 0.98);
        self.down.push_back(down);
        self.up.push_back(up);
        while self.down.len() > HISTORY_LEN {
            self.down.pop_front();
        }
        while self.up.len() > HISTORY_LEN {
            self.up.pop_front();
        }
    }
}

pub struct Line {
    pub name: String,
    pub iface: RwLock<Iface>,
    pub enabled: AtomicBool,
    pub present: AtomicBool,
    pub rx: AtomicU64,
    pub tx: AtomicU64,
    pub active: AtomicUsize,
    pub health: Mutex<Health>,
    pub history: Mutex<History>,
}

impl Line {
    pub fn new(iface: Iface) -> Line {
        Line {
            name: iface.name.clone(),
            iface: RwLock::new(iface),
            enabled: AtomicBool::new(true),
            present: AtomicBool::new(true),
            rx: AtomicU64::new(0),
            tx: AtomicU64::new(0),
            active: AtomicUsize::new(0),
            health: Mutex::new(Health::default()),
            history: Mutex::new(History::default()),
        }
    }

    pub fn iface(&self) -> Iface {
        self.iface.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn is_up(&self) -> bool {
        self.health
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_up()
    }

    /// Peso della linea: capacità stimata, penalizzata da latenza e perdita.
    pub fn weight(&self) -> f64 {
        let (lat, loss) = {
            let h = self.health.lock().unwrap_or_else(|e| e.into_inner());
            (h.latency_ms.unwrap_or(100.0), h.loss_pct())
        };
        let cap = self
            .history
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .peak_down
            .max(1.0);
        let lat_factor = 1.0 / (1.0 + lat / 200.0);
        let loss_factor = (1.0 - loss / 100.0).max(0.05);
        cap * lat_factor * loss_factor
    }

    /// Costo di aggiungere una connessione: più connessioni attive e meno peso = più costoso.
    pub fn cost(&self) -> f64 {
        (self.active.load(Ordering::Relaxed) as f64 + 1.0) / self.weight()
    }

    pub fn usable(&self) -> bool {
        self.present.load(Ordering::Relaxed) && self.enabled.load(Ordering::Relaxed)
    }
}

/// Conta le connessioni attive su una linea finché esiste.
pub struct ActiveGuard(pub Arc<Line>);
impl ActiveGuard {
    pub fn new(line: Arc<Line>) -> ActiveGuard {
        line.active.fetch_add(1, Ordering::Relaxed);
        ActiveGuard(line)
    }
}
impl Drop for ActiveGuard {
    fn drop(&mut self) {
        self.0.active.fetch_sub(1, Ordering::Relaxed);
    }
}

pub struct Engine {
    lines: RwLock<Vec<Arc<Line>>>,
    mode: AtomicU8,
    sticky: Mutex<HashMap<String, (String, Instant)>>,
    rr: AtomicUsize,
    hw_ports: Mutex<BTreeMap<String, String>>,
    pub connect_timeout: Duration,
}

impl Default for Engine {
    fn default() -> Self {
        Engine::new()
    }
}

impl Engine {
    pub fn new() -> Engine {
        Engine {
            lines: RwLock::new(Vec::new()),
            mode: AtomicU8::new(Mode::Sticky as u8),
            sticky: Mutex::new(HashMap::new()),
            rr: AtomicUsize::new(0),
            hw_ports: Mutex::new(BTreeMap::new()),
            connect_timeout: Duration::from_secs(4),
        }
    }

    pub fn lines(&self) -> Vec<Arc<Line>> {
        self.lines.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn line(&self, name: &str) -> Option<Arc<Line>> {
        self.lines().into_iter().find(|l| l.name == name)
    }

    pub fn mode(&self) -> Mode {
        if self.mode.load(Ordering::Relaxed) == Mode::Spread as u8 {
            Mode::Spread
        } else {
            Mode::Sticky
        }
    }

    pub fn set_mode(&self, m: Mode) {
        self.mode.store(m as u8, Ordering::Relaxed);
    }

    /// Aggiorna l'elenco delle linee in base alle interfacce presenti ora.
    pub fn refresh(&self) {
        let mut ports = self.hw_ports.lock().unwrap_or_else(|e| e.into_inner());
        let mut current = interfaces::list(&ports);
        if current.iter().any(|i| !ports.contains_key(&i.name)) && cfg!(target_os = "macos") {
            *ports = interfaces::hardware_ports();
            current = interfaces::list(&ports);
        }
        drop(ports);
        self.apply(current);
    }

    /// Applica un elenco di interfacce (separato da `refresh` per i test).
    pub fn apply(&self, current: Vec<Iface>) {
        let mut lines = self.lines.write().unwrap_or_else(|e| e.into_inner());
        for l in lines.iter() {
            l.present.store(false, Ordering::Relaxed);
        }
        for iface in current {
            if let Some(l) = lines.iter().find(|l| l.name == iface.name) {
                *l.iface.write().unwrap_or_else(|e| e.into_inner()) = iface;
                l.present.store(true, Ordering::Relaxed);
            } else {
                lines.push(Arc::new(Line::new(iface)));
            }
        }
    }

    /// Linee candidate per una connessione verso `dest`, dalla migliore alla peggiore.
    pub fn candidates(&self, host_key: &str, dest: &IpAddr) -> Vec<Arc<Line>> {
        let usable: Vec<Arc<Line>> = self
            .lines()
            .into_iter()
            .filter(|l| l.usable() && l.iface().supports(dest))
            .collect();

        // Destinazione nella rete locale di una linea (es. stampante, NAS): solo quella linea.
        if let Some(local) = usable.iter().find(|l| l.iface().contains(*dest)) {
            return vec![local.clone()];
        }

        let mut list: Vec<Arc<Line>> = usable.iter().filter(|l| l.is_up()).cloned().collect();
        if list.is_empty() {
            list = usable;
        }
        if list.is_empty() {
            return list;
        }
        // Rotazione per distribuire i pareggi, poi ordinamento stabile per costo.
        let n = list.len();
        let r = self.rr.fetch_add(1, Ordering::Relaxed) % n;
        list.rotate_left(r);
        let mut scored: Vec<(f64, Arc<Line>)> = list.into_iter().map(|l| (l.cost(), l)).collect();
        scored.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        let mut list: Vec<Arc<Line>> = scored.into_iter().map(|(_, l)| l).collect();

        if self.mode() == Mode::Sticky {
            let map = self.sticky.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((name, at)) = map.get(host_key) {
                if at.elapsed() < STICKY_TTL {
                    if let Some(pos) = list.iter().position(|l| &l.name == name) {
                        let l = list.remove(pos);
                        list.insert(0, l);
                    }
                }
            }
        }
        list
    }

    pub fn remember(&self, host_key: &str, line: &str) {
        if self.mode() != Mode::Sticky {
            return;
        }
        let mut map = self.sticky.lock().unwrap_or_else(|e| e.into_inner());
        if map.len() >= STICKY_MAX {
            map.retain(|_, (_, at)| at.elapsed() < STICKY_TTL);
            if map.len() >= STICKY_MAX {
                map.clear();
            }
        }
        map.insert(host_key.to_string(), (line.to_string(), Instant::now()));
    }

    /// Apre la connessione provando le linee in ordine (failover automatico).
    pub fn connect(
        &self,
        host_key: &str,
        addrs: &[SocketAddr],
    ) -> io::Result<(TcpStream, Arc<Line>)> {
        let mut last_err = io::Error::new(io::ErrorKind::NotConnected, "nessuna linea disponibile");
        // Prima IPv4 (più diffuso sulle reti mobili), poi IPv6.
        let mut ordered: Vec<SocketAddr> = addrs.iter().filter(|a| a.is_ipv4()).cloned().collect();
        ordered.extend(addrs.iter().filter(|a| a.is_ipv6()).cloned());
        let mut tried = 0;
        for addr in ordered.iter().take(4) {
            for line in self.candidates(host_key, &addr.ip()).into_iter().take(3) {
                tried += 1;
                let target = line.iface().bind_target();
                match sys::connect_via(&target, *addr, self.connect_timeout) {
                    Ok(s) => {
                        let _ = s.set_nodelay(true);
                        self.remember(host_key, &line.name);
                        return Ok((s, line));
                    }
                    Err(e) if e.kind() == io::ErrorKind::ConnectionRefused => return Err(e),
                    Err(e) => {
                        // Un errore di rete segnala la linea come sospetta.
                        if matches!(
                            e.kind(),
                            io::ErrorKind::TimedOut
                                | io::ErrorKind::NetworkUnreachable
                                | io::ErrorKind::HostUnreachable
                        ) {
                            line.health
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .record(None);
                        }
                        last_err = e;
                    }
                }
                if tried >= 6 {
                    return Err(last_err);
                }
            }
        }
        Err(last_err)
    }

    /// Campiona il traffico di ogni linea (da chiamare una volta al secondo).
    pub fn sample(&self, secs: f64) {
        for l in self.lines() {
            let rx = l.rx.load(Ordering::Relaxed);
            let tx = l.tx.load(Ordering::Relaxed);
            l.history
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .sample(rx, tx, secs);
        }
    }

    /// Misura la latenza di tutte le linee presenti (handshake TCP verso DNS pubblici).
    pub fn probe_all(&self, round: usize) {
        const V4: [&str; 3] = ["1.1.1.1:443", "8.8.8.8:443", "9.9.9.9:443"];
        const V6: [&str; 2] = ["[2606:4700:4700::1111]:443", "[2001:4860:4860::8888]:443"];
        let mut handles = Vec::new();
        for l in self
            .lines()
            .into_iter()
            .filter(|l| l.present.load(Ordering::Relaxed))
        {
            handles.push(thread::spawn(move || {
                let iface = l.iface();
                let target: SocketAddr = if iface.ipv4.is_some() {
                    V4[round % V4.len()].parse().expect("indirizzo valido")
                } else {
                    V6[round % V6.len()].parse().expect("indirizzo valido")
                };
                let start = Instant::now();
                let res =
                    sys::connect_via(&iface.bind_target(), target, Duration::from_millis(1500))
                        .ok()
                        .map(|_| start.elapsed().as_secs_f64() * 1000.0);
                l.health
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .record(res);
            }));
        }
        for h in handles {
            let _ = h.join();
        }
    }

    /// Avvia i thread di servizio: aggiornamento linee, sonde e campionamento.
    pub fn start_background(self: &Arc<Self>) {
        let e = self.clone();
        thread::Builder::new()
            .name("linee".into())
            .spawn(move || loop {
                e.refresh();
                thread::sleep(Duration::from_secs(3));
            })
            .expect("thread linee");
        let e = self.clone();
        thread::Builder::new()
            .name("sonde".into())
            .spawn(move || {
                let mut round = 0usize;
                loop {
                    e.probe_all(round);
                    round = round.wrapping_add(1);
                    thread::sleep(Duration::from_secs(2));
                }
            })
            .expect("thread sonde");
        let e = self.clone();
        thread::Builder::new()
            .name("statistiche".into())
            .spawn(move || {
                let mut last = Instant::now();
                loop {
                    thread::sleep(Duration::from_secs(1));
                    let now = Instant::now();
                    e.sample(now.duration_since(last).as_secs_f64());
                    last = now;
                }
            })
            .expect("thread statistiche");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interfaces::LineKind;
    use std::net::Ipv4Addr;

    fn iface(name: &str, ip: [u8; 4]) -> Iface {
        Iface {
            name: name.into(),
            label: name.into(),
            kind: LineKind::Other,
            index: 0,
            ipv4: Some(Ipv4Addr::from(ip)),
            ipv4_mask: Some(Ipv4Addr::new(255, 255, 255, 0)),
            ipv6: None,
        }
    }

    fn engine3() -> Engine {
        let e = Engine::new();
        e.apply(vec![
            iface("a", [10, 0, 1, 2]),
            iface("b", [10, 0, 2, 2]),
            iface("c", [10, 0, 3, 2]),
        ]);
        e
    }

    #[test]
    fn health_goes_down_after_failures() {
        let mut h = Health::default();
        assert!(h.is_up());
        h.record(Some(20.0));
        h.record(None);
        h.record(None);
        assert!(h.is_up());
        h.record(None);
        assert!(!h.is_up());
        assert!((h.loss_pct() - 75.0).abs() < 0.01);
        h.record(Some(30.0));
        assert!(h.is_up());
    }

    #[test]
    fn spreads_connections_across_lines() {
        let e = engine3();
        e.set_mode(Mode::Spread);
        let dest: IpAddr = "93.184.216.34".parse().unwrap();
        let mut guards = Vec::new();
        let mut used = std::collections::HashSet::new();
        for _ in 0..3 {
            let first = e.candidates("x", &dest)[0].clone();
            used.insert(first.name.clone());
            guards.push(ActiveGuard::new(first));
        }
        assert_eq!(used.len(), 3, "tre connessioni su tre linee diverse");
    }

    #[test]
    fn skips_down_and_disabled_lines() {
        let e = engine3();
        let dest: IpAddr = "1.1.1.1".parse().unwrap();
        e.line("a").unwrap().enabled.store(false, Ordering::Relaxed);
        for _ in 0..3 {
            e.line("b").unwrap().health.lock().unwrap().record(None);
        }
        let c = e.candidates("x", &dest);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].name, "c");
    }

    #[test]
    fn local_destination_uses_its_line() {
        let e = engine3();
        let c = e.candidates("nas", &"10.0.2.50".parse().unwrap());
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].name, "b");
    }

    #[test]
    fn sticky_mode_keeps_host_on_same_line() {
        let e = engine3();
        let dest: IpAddr = "8.8.8.8".parse().unwrap();
        e.remember("banca.it", "c");
        for _ in 0..5 {
            assert_eq!(e.candidates("banca.it", &dest)[0].name, "c");
        }
        e.set_mode(Mode::Spread);
        let firsts: std::collections::HashSet<String> = (0..6)
            .map(|_| e.candidates("banca.it", &dest)[0].name.clone())
            .collect();
        assert!(firsts.len() > 1);
    }

    #[test]
    fn faster_line_gets_more_weight() {
        let e = engine3();
        e.line("a").unwrap().history.lock().unwrap().peak_down = 100.0;
        let dest: IpAddr = "1.1.1.1".parse().unwrap();
        e.set_mode(Mode::Spread);
        assert_eq!(e.candidates("x", &dest)[0].name, "a");
    }

    #[test]
    fn missing_interface_is_not_present() {
        let e = engine3();
        e.apply(vec![iface("a", [10, 0, 1, 2])]);
        assert!(!e.line("b").unwrap().present.load(Ordering::Relaxed));
        assert_eq!(e.candidates("x", &"1.1.1.1".parse().unwrap()).len(), 1);
    }

    #[test]
    fn history_computes_mbps() {
        let mut h = History::default();
        h.sample(1_000_000, 500_000, 1.0);
        assert!((h.rate_down - 8.0).abs() < 1e-9);
        assert!((h.rate_up - 4.0).abs() < 1e-9);
        assert_eq!(h.down.len(), HISTORY_LEN);
    }
}
