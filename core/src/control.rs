// SPDX-License-Identifier: LicenseRef-PolyForm-Noncommercial-1.0.0
// Copyright (c) 2026 Francesco Caruso — https://github.com/FraCaruso/nakama
//
// API di controllo locale usata dall'app (solo 127.0.0.1):
//   GET  /status                     stato completo in JSON
//   GET  /health                     "ok"
//   GET  /proxy.pac                  configurazione automatica del proxy per macOS
//   POST /lines/<nome>/enable        riattiva una linea
//   POST /lines/<nome>/disable       esclude una linea
//   POST /mode/sticky | /mode/spread modalità di distribuzione
//
// Difese contro le pagine web che provano a chiamare 127.0.0.1 dal browser:
//  - l'intestazione Host deve essere 127.0.0.1/localhost/[::1] con la porta giusta
//    (blocca il DNS rebinding);
//  - le richieste POST devono avere l'intestazione `X-Nakama: 1` (un form o un fetch "semplice"
//    non può impostarla senza un preflight CORS, a cui non rispondiamo).

use crate::engine::{Engine, Mode, HISTORY_LEN};
use crate::json::{esc, num, opt_num};
use crate::{ORIGIN_MARK, VERSION};
use std::io::{self, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

pub struct ControlInfo {
    pub proxy_addr: String,
    pub control_port: u16,
}

/// Richieste di controllo contemporanee al massimo (l'app ne usa una al secondo).
const MAX_CONTROL: usize = 32;
static CONTROL_OPEN: AtomicUsize = AtomicUsize::new(0);

pub fn serve(engine: Arc<Engine>, listener: TcpListener, info: Arc<ControlInfo>) {
    for stream in listener.incoming().flatten() {
        if CONTROL_OPEN.fetch_add(1, Ordering::Relaxed) >= MAX_CONTROL {
            CONTROL_OPEN.fetch_sub(1, Ordering::Relaxed);
            continue;
        }
        let engine = engine.clone();
        let info = info.clone();
        let spawned = thread::Builder::new()
            .stack_size(256 * 1024)
            .spawn(move || {
                let _ = handle(&engine, &info, stream);
                CONTROL_OPEN.fetch_sub(1, Ordering::Relaxed);
            });
        if spawned.is_err() {
            CONTROL_OPEN.fetch_sub(1, Ordering::Relaxed);
        }
    }
}

pub fn host_allowed(host: &str, port: u16) -> bool {
    let h = host.trim().to_ascii_lowercase();
    [
        format!("127.0.0.1:{port}"),
        format!("localhost:{port}"),
        format!("[::1]:{port}"),
    ]
    .contains(&h)
}

fn respond(s: &mut TcpStream, status: &str, ctype: &str, body: &str) -> io::Result<()> {
    write!(
        s,
        "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

fn handle(engine: &Engine, info: &ControlInfo, mut s: TcpStream) -> io::Result<()> {
    s.set_read_timeout(Some(Duration::from_secs(5)))?;
    s.set_write_timeout(Some(Duration::from_secs(5)))?;
    let (head, _) = crate::proxy::read_head(&mut s)?;
    let req = match crate::proxy::parse_request(&head) {
        Ok(r) => r,
        Err(_) => {
            return respond(
                &mut s,
                "400 Bad Request",
                "text/plain",
                "richiesta non valida\n",
            )
        }
    };
    let header = |name: &str| {
        req.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    };
    if !header("host").is_some_and(|h| host_allowed(h, info.control_port)) {
        return respond(
            &mut s,
            "403 Forbidden",
            "text/plain",
            "host non consentito\n",
        );
    }
    let path = req.target.split('?').next().unwrap_or("");
    match (req.method.as_str(), path) {
        ("GET", "/health") => respond(&mut s, "200 OK", "text/plain", "ok\n"),
        ("GET", "/proxy.pac") => respond(
            &mut s,
            "200 OK",
            "application/x-ns-proxy-autoconfig",
            &pac(&info.proxy_addr),
        ),
        ("GET", "/status") => {
            let body = status_json(engine, info);
            respond(&mut s, "200 OK", "application/json", &body)
        }
        ("POST", p) => {
            if header("x-nakama") != Some("1") {
                return respond(&mut s, "403 Forbidden", "text/plain", "manca X-Nakama\n");
            }
            let parts: Vec<&str> = p.trim_matches('/').split('/').collect();
            match parts.as_slice() {
                ["lines", name, action @ ("enable" | "disable")] => match engine.line(name) {
                    Some(l) => {
                        l.enabled.store(*action == "enable", Ordering::Relaxed);
                        respond(&mut s, "200 OK", "application/json", "{\"ok\":true}")
                    }
                    None => respond(&mut s, "404 Not Found", "text/plain", "linea sconosciuta\n"),
                },
                ["mode", m] => match Mode::parse(m) {
                    Some(mode) => {
                        engine.set_mode(mode);
                        respond(&mut s, "200 OK", "application/json", "{\"ok\":true}")
                    }
                    None => respond(
                        &mut s,
                        "400 Bad Request",
                        "text/plain",
                        "modalità sconosciuta\n",
                    ),
                },
                _ => respond(&mut s, "404 Not Found", "text/plain", "non trovato\n"),
            }
        }
        ("GET", _) => respond(&mut s, "404 Not Found", "text/plain", "non trovato\n"),
        _ => respond(
            &mut s,
            "405 Method Not Allowed",
            "text/plain",
            "metodo non consentito\n",
        ),
    }
}

/// File PAC: tutto passa dal proxy locale, ma con ripiego DIRECT. Se nakama non è in
/// esecuzione, il sistema torna da solo alla connessione diretta (niente rete bloccata).
pub fn pac(proxy_addr: &str) -> String {
    format!(
        concat!(
            "function FindProxyForURL(url, host) {{\n",
            "  if (isPlainHostName(host) || host == \"localhost\" || shExpMatch(host, \"*.local\") ||\n",
            "      shExpMatch(host, \"127.*\") || shExpMatch(host, \"10.*\") || shExpMatch(host, \"192.168.*\") ||\n",
            "      shExpMatch(host, \"169.254.*\") || host == \"::1\") {{\n",
            "    return \"DIRECT\";\n",
            "  }}\n",
            "  return \"PROXY {}; DIRECT\";\n",
            "}}\n"
        ),
        proxy_addr
    )
}

fn series(v: &std::collections::VecDeque<f64>) -> String {
    let items: Vec<String> = v.iter().map(|x| num(*x)).collect();
    format!("[{}]", items.join(","))
}

/// Stato completo in JSON (scritto a mano: nessuna dipendenza esterna).
pub fn status_json(engine: &Engine, info: &ControlInfo) -> String {
    let mut total_down = 0.0;
    let mut total_up = 0.0;
    let mut in_use = 0;
    let mut lines_json = Vec::new();
    for l in engine.lines() {
        let present = l.present.load(Ordering::Relaxed);
        if !present {
            continue;
        }
        let iface = l.iface();
        let (lat, loss, up) = {
            let h = l.health.lock().unwrap_or_else(|e| e.into_inner());
            (h.latency_ms, h.loss_pct(), h.is_up())
        };
        let hist = l.history.lock().unwrap_or_else(|e| e.into_inner());
        let enabled = l.enabled.load(Ordering::Relaxed);
        if enabled && up {
            in_use += 1;
        }
        total_down += hist.rate_down;
        total_up += hist.rate_up;
        lines_json.push(format!(
            concat!(
                "{{\"name\":{},\"label\":{},\"kind\":{},\"ipv4\":{},\"ipv6\":{},",
                "\"enabled\":{},\"up\":{},\"latency_ms\":{},\"loss_pct\":{},",
                "\"down_mbps\":{},\"up_mbps\":{},\"capacity_mbps\":{},\"active\":{},",
                "\"rx_bytes\":{},\"tx_bytes\":{},\"history_down\":{},\"history_up\":{}}}"
            ),
            esc(&iface.name),
            esc(&iface.label),
            esc(iface.kind.as_str()),
            iface
                .ipv4
                .map(|a| esc(&a.to_string()))
                .unwrap_or_else(|| "null".into()),
            iface
                .ipv6
                .map(|a| esc(&a.to_string()))
                .unwrap_or_else(|| "null".into()),
            enabled,
            up,
            opt_num(lat),
            num(loss),
            num(hist.rate_down),
            num(hist.rate_up),
            num(hist.peak_down),
            l.active.load(Ordering::Relaxed),
            l.rx.load(Ordering::Relaxed),
            l.tx.load(Ordering::Relaxed),
            series(&hist.down),
            series(&hist.up),
        ));
    }
    format!(
        concat!(
            "{{\"version\":{},\"origin\":{},\"proxy\":{},\"mode\":{},\"history_len\":{},",
            "\"lines_in_use\":{},\"down_mbps\":{},\"up_mbps\":{},\"lines\":[{}]}}"
        ),
        esc(VERSION),
        esc(ORIGIN_MARK),
        esc(&info.proxy_addr),
        esc(engine.mode().as_str()),
        HISTORY_LEN,
        in_use,
        num(total_down),
        num(total_up),
        lines_json.join(",")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_header_checks() {
        assert!(host_allowed("127.0.0.1:1081", 1081));
        assert!(host_allowed("LOCALHOST:1081", 1081));
        assert!(host_allowed("[::1]:1081", 1081));
        assert!(!host_allowed("127.0.0.1:1082", 1081));
        assert!(!host_allowed("evil.example:1081", 1081));
        assert!(!host_allowed("127.0.0.1", 1081));
    }

    #[test]
    fn pac_has_direct_fallback() {
        let p = pac("127.0.0.1:1080");
        assert!(p.contains("return \"PROXY 127.0.0.1:1080; DIRECT\";"));
        assert!(p.contains("isPlainHostName(host)"));
    }

    #[test]
    fn status_is_json_shaped() {
        let e = Engine::new();
        let info = ControlInfo {
            proxy_addr: "127.0.0.1:1080".into(),
            control_port: 1081,
        };
        let s = status_json(&e, &info);
        assert!(s.starts_with('{') && s.ends_with('}'));
        assert!(s.contains("\"lines\":[]"));
        assert!(s.contains(ORIGIN_MARK));
    }
}
