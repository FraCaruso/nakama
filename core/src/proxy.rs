// SPDX-License-Identifier: LicenseRef-PolyForm-Noncommercial-1.0.0
// Copyright (c) 2026 Francesco Caruso — https://github.com/FraCaruso/nakama
//
// Proxy locale su un'unica porta: capisce sia SOCKS5 sia HTTP (CONNECT e richieste in chiaro).
// Per ogni connessione chiede al motore la linea migliore e poi copia i dati nei due sensi,
// contando i byte per linea.

use crate::engine::{ActiveGuard, Engine, Line};
use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_HEAD: usize = 16 * 1024;
const MAX_CONNECTIONS: usize = 2048;
const BUF: usize = 64 * 1024;

static OPEN: AtomicUsize = AtomicUsize::new(0);

struct OpenGuard;
impl Drop for OpenGuard {
    fn drop(&mut self) {
        OPEN.fetch_sub(1, Ordering::Relaxed);
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub host: String,
    pub port: u16,
}

impl Target {
    /// Chiave per la modalità "stesso sito → stessa linea".
    pub fn key(&self) -> String {
        self.host.to_ascii_lowercase()
    }

    /// Risolve il nome e scarta le destinazioni locali della macchina (loopback, ecc.).
    pub fn resolve(&self) -> io::Result<Vec<SocketAddr>> {
        let addrs: Vec<SocketAddr> = match self.host.parse::<IpAddr>() {
            Ok(ip) => vec![SocketAddr::new(ip, self.port)],
            Err(_) => (self.host.as_str(), self.port).to_socket_addrs()?.collect(),
        };
        let allowed: Vec<SocketAddr> = addrs
            .into_iter()
            .filter(|a| allowed_destination(&a.ip()))
            .collect();
        if allowed.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "destinazione non consentita",
            ));
        }
        Ok(allowed)
    }
}

/// Il proxy non deve mai fare da ponte verso servizi locali della macchina.
pub fn allowed_destination(ip: &IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            !(v4.is_loopback() || v4.is_unspecified() || v4.is_multicast() || v4.is_broadcast())
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return allowed_destination(&IpAddr::V4(v4));
            }
            !(v6.is_loopback() || v6.is_unspecified() || v6.is_multicast())
        }
    }
}

/// Accetta connessioni finché il listener è aperto.
pub fn serve(engine: Arc<Engine>, listener: TcpListener) {
    for stream in listener.incoming() {
        let stream = match stream {
            Ok(s) => s,
            Err(_) => continue,
        };
        if OPEN.fetch_add(1, Ordering::Relaxed) >= MAX_CONNECTIONS {
            OPEN.fetch_sub(1, Ordering::Relaxed);
            continue; // chiude subito: troppe connessioni aperte
        }
        let engine = engine.clone();
        let spawned = thread::Builder::new()
            .stack_size(256 * 1024)
            .spawn(move || {
                let _g = OpenGuard;
                let _ = handle(&engine, stream);
            });
        if spawned.is_err() {
            OPEN.fetch_sub(1, Ordering::Relaxed);
        }
    }
}

fn handle(engine: &Engine, client: TcpStream) -> io::Result<()> {
    client.set_read_timeout(Some(HANDSHAKE_TIMEOUT))?;
    client.set_write_timeout(Some(HANDSHAKE_TIMEOUT))?;
    let _ = client.set_nodelay(true);
    let mut first = [0u8; 1];
    if client.peek(&mut first)? == 0 {
        return Ok(());
    }
    if first[0] == 0x05 {
        handle_socks5(engine, client)
    } else {
        handle_http(engine, client)
    }
}

// ---------------------------------------------------------------- SOCKS5 (RFC 1928)

pub const SOCKS_OK: u8 = 0x00;
pub const SOCKS_FAIL: u8 = 0x01;
pub const SOCKS_NOT_ALLOWED: u8 = 0x02;
pub const SOCKS_NET_UNREACHABLE: u8 = 0x03;
pub const SOCKS_HOST_UNREACHABLE: u8 = 0x04;
pub const SOCKS_REFUSED: u8 = 0x05;
pub const SOCKS_CMD_UNSUPPORTED: u8 = 0x07;
pub const SOCKS_ATYP_UNSUPPORTED: u8 = 0x08;

fn invalid(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.to_string())
}

/// Negoziazione SOCKS5 fino alla richiesta CONNECT. Non invia ancora la risposta finale.
pub fn socks5_handshake<S: Read + Write>(s: &mut S) -> io::Result<Target> {
    let mut hdr = [0u8; 2];
    s.read_exact(&mut hdr)?;
    if hdr[0] != 0x05 {
        return Err(invalid("versione SOCKS non supportata"));
    }
    let mut methods = vec![0u8; hdr[1] as usize];
    s.read_exact(&mut methods)?;
    if !methods.contains(&0x00) {
        s.write_all(&[0x05, 0xFF])?;
        return Err(invalid("nessun metodo di autenticazione accettabile"));
    }
    s.write_all(&[0x05, 0x00])?;

    let mut req = [0u8; 4];
    s.read_exact(&mut req)?;
    if req[0] != 0x05 {
        return Err(invalid("richiesta SOCKS non valida"));
    }
    if req[1] != 0x01 {
        socks5_reply(s, SOCKS_CMD_UNSUPPORTED, None)?;
        return Err(invalid("solo CONNECT è supportato"));
    }
    let host = match req[3] {
        0x01 => {
            let mut a = [0u8; 4];
            s.read_exact(&mut a)?;
            Ipv4Addr::from(a).to_string()
        }
        0x03 => {
            let mut len = [0u8; 1];
            s.read_exact(&mut len)?;
            if len[0] == 0 {
                socks5_reply(s, SOCKS_FAIL, None)?;
                return Err(invalid("nome host vuoto"));
            }
            let mut name = vec![0u8; len[0] as usize];
            s.read_exact(&mut name)?;
            match String::from_utf8(name) {
                Ok(n) => n,
                Err(_) => {
                    socks5_reply(s, SOCKS_FAIL, None)?;
                    return Err(invalid("nome host non valido"));
                }
            }
        }
        0x04 => {
            let mut a = [0u8; 16];
            s.read_exact(&mut a)?;
            std::net::Ipv6Addr::from(a).to_string()
        }
        _ => {
            socks5_reply(s, SOCKS_ATYP_UNSUPPORTED, None)?;
            return Err(invalid("tipo di indirizzo non supportato"));
        }
    };
    let mut port = [0u8; 2];
    s.read_exact(&mut port)?;
    Ok(Target {
        host,
        port: u16::from_be_bytes(port),
    })
}

pub fn socks5_reply<S: Write>(s: &mut S, code: u8, bound: Option<SocketAddr>) -> io::Result<()> {
    let mut out = vec![0x05, code, 0x00];
    match bound {
        Some(SocketAddr::V6(a)) => {
            out.push(0x04);
            out.extend_from_slice(&a.ip().octets());
            out.extend_from_slice(&a.port().to_be_bytes());
        }
        Some(SocketAddr::V4(a)) => {
            out.push(0x01);
            out.extend_from_slice(&a.ip().octets());
            out.extend_from_slice(&a.port().to_be_bytes());
        }
        None => out.extend_from_slice(&[0x01, 0, 0, 0, 0, 0, 0]),
    }
    s.write_all(&out)
}

fn socks_code(e: &io::Error) -> u8 {
    match e.kind() {
        io::ErrorKind::PermissionDenied => SOCKS_NOT_ALLOWED,
        io::ErrorKind::ConnectionRefused => SOCKS_REFUSED,
        io::ErrorKind::NetworkUnreachable => SOCKS_NET_UNREACHABLE,
        io::ErrorKind::TimedOut | io::ErrorKind::HostUnreachable | io::ErrorKind::NotFound => {
            SOCKS_HOST_UNREACHABLE
        }
        _ => SOCKS_FAIL,
    }
}

fn open(engine: &Engine, target: &Target) -> io::Result<(TcpStream, Arc<Line>)> {
    let addrs = target.resolve()?;
    engine.connect(&target.key(), &addrs)
}

fn handle_socks5(engine: &Engine, mut client: TcpStream) -> io::Result<()> {
    let target = socks5_handshake(&mut client)?;
    match open(engine, &target) {
        Ok((upstream, line)) => {
            socks5_reply(&mut client, SOCKS_OK, upstream.local_addr().ok())?;
            relay(client, upstream, line, &[]);
            Ok(())
        }
        Err(e) => {
            let _ = socks5_reply(&mut client, socks_code(&e), None);
            Err(e)
        }
    }
}

// ---------------------------------------------------------------- HTTP proxy

#[derive(Debug, PartialEq, Eq)]
pub struct HttpRequest {
    pub method: String,
    pub target: String,
    pub version: String,
    pub headers: Vec<(String, String)>,
}

/// Legge l'intestazione HTTP fino a una riga vuota. Restituisce (intestazione, byte già letti oltre).
pub fn read_head<S: Read>(s: &mut S) -> io::Result<(Vec<u8>, Vec<u8>)> {
    let mut buf = Vec::with_capacity(2048);
    let mut chunk = [0u8; 2048];
    loop {
        let n = s.read(&mut chunk)?;
        if n == 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "intestazione incompleta",
            ));
        }
        let start = buf.len().saturating_sub(3);
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = find(&buf[start..], b"\r\n\r\n") {
            let end = start + pos + 4;
            let rest = buf.split_off(end);
            return Ok((buf, rest));
        }
        if buf.len() > MAX_HEAD {
            return Err(invalid("intestazione troppo lunga"));
        }
    }
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

pub fn parse_request(head: &[u8]) -> io::Result<HttpRequest> {
    let text = std::str::from_utf8(head).map_err(|_| invalid("intestazione non UTF-8"))?;
    // CR o LF isolati e byte nulli non sono ammessi: evitano intestazioni "nascoste".
    let body = text.strip_suffix("\r\n\r\n").unwrap_or(text);
    if body.split("\r\n").any(|l| l.contains(['\r', '\n', '\0'])) {
        return Err(invalid("caratteri di controllo nell'intestazione"));
    }
    let mut lines = text.split("\r\n");
    let first = lines.next().ok_or_else(|| invalid("richiesta vuota"))?;
    let mut parts = first.split(' ');
    let (method, target, version) = match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some(m), Some(t), Some(v), None)
            if !m.is_empty() && !t.is_empty() && v.starts_with("HTTP/") =>
        {
            (m.to_string(), t.to_string(), v.to_string())
        }
        _ => return Err(invalid("riga di richiesta non valida")),
    };
    let mut headers = Vec::new();
    for l in lines {
        if l.is_empty() {
            continue;
        }
        let (k, v) = l
            .split_once(':')
            .ok_or_else(|| invalid("intestazione non valida"))?;
        if k.is_empty() || k.contains(' ') {
            return Err(invalid("nome intestazione non valido"));
        }
        headers.push((k.to_string(), v.trim().to_string()));
    }
    Ok(HttpRequest {
        method,
        target,
        version,
        headers,
    })
}

/// `host:porta`, `[ipv6]:porta` o solo `host` (con porta predefinita).
pub fn parse_authority(s: &str, default_port: u16) -> Option<Target> {
    if s.is_empty() || s.contains(['/', '@', ' ']) {
        return None;
    }
    if let Some(rest) = s.strip_prefix('[') {
        let (host, after) = rest.split_once(']')?;
        host.parse::<std::net::Ipv6Addr>().ok()?;
        let port = match after.strip_prefix(':') {
            Some(p) => p.parse().ok()?,
            None if after.is_empty() => default_port,
            None => return None,
        };
        return Some(Target {
            host: host.to_string(),
            port,
        });
    }
    match s.split_once(':') {
        Some((h, p)) => {
            if h.is_empty() || p.contains(':') {
                return None;
            }
            Some(Target {
                host: h.to_string(),
                port: p.parse().ok()?,
            })
        }
        None => Some(Target {
            host: s.to_string(),
            port: default_port,
        }),
    }
}

/// Converte una richiesta "assoluta" del proxy (`GET http://<host>/percorso`) in una richiesta
/// normale per il server, eliminando le intestazioni riservate al proxy.
pub fn rewrite_plain(req: &HttpRequest) -> io::Result<(Target, Vec<u8>)> {
    let rest = req
        .target
        .strip_prefix("http://")
        .ok_or_else(|| invalid("serve un URL assoluto http://"))?;
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let target = parse_authority(authority, 80).ok_or_else(|| invalid("host non valido"))?;
    let mut out = format!("{} {} {}\r\n", req.method, path, req.version);
    let mut has_host = false;
    for (k, v) in &req.headers {
        let lk = k.to_ascii_lowercase();
        if matches!(
            lk.as_str(),
            "proxy-connection" | "proxy-authorization" | "connection" | "keep-alive"
        ) {
            continue;
        }
        if lk == "host" {
            has_host = true;
        }
        out.push_str(&format!("{k}: {v}\r\n"));
    }
    if !has_host {
        out.push_str(&format!("Host: {authority}\r\n"));
    }
    out.push_str("Connection: close\r\n\r\n");
    Ok((target, out.into_bytes()))
}

fn http_error(client: &mut TcpStream, status: &str) {
    let body = format!("nakama: {status}\n");
    let _ = write!(
        client,
        "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
}

fn http_status_for(e: &io::Error) -> &'static str {
    match e.kind() {
        io::ErrorKind::PermissionDenied => "403 Forbidden",
        io::ErrorKind::TimedOut => "504 Gateway Timeout",
        _ => "502 Bad Gateway",
    }
}

fn handle_http(engine: &Engine, mut client: TcpStream) -> io::Result<()> {
    let (head, rest) = read_head(&mut client)?;
    let req = match parse_request(&head) {
        Ok(r) => r,
        Err(e) => {
            http_error(&mut client, "400 Bad Request");
            return Err(e);
        }
    };
    if req.method.eq_ignore_ascii_case("CONNECT") {
        let target = match parse_authority(&req.target, 443) {
            Some(t) => t,
            None => {
                http_error(&mut client, "400 Bad Request");
                return Err(invalid("destinazione CONNECT non valida"));
            }
        };
        match open(engine, &target) {
            Ok((upstream, line)) => {
                client.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")?;
                relay(client, upstream, line, &rest);
                Ok(())
            }
            Err(e) => {
                http_error(&mut client, http_status_for(&e));
                Err(e)
            }
        }
    } else {
        let (target, new_head) = match rewrite_plain(&req) {
            Ok(x) => x,
            Err(e) => {
                http_error(&mut client, "400 Bad Request");
                return Err(e);
            }
        };
        match open(engine, &target) {
            Ok((mut upstream, line)) => {
                upstream.write_all(&new_head)?;
                line.tx.fetch_add(new_head.len() as u64, Ordering::Relaxed);
                relay(client, upstream, line, &rest);
                Ok(())
            }
            Err(e) => {
                http_error(&mut client, http_status_for(&e));
                Err(e)
            }
        }
    }
}

// ---------------------------------------------------------------- copia dati

fn pump(mut from: TcpStream, mut to: TcpStream, line: &Line, upload: bool) {
    let mut buf = vec![0u8; BUF];
    loop {
        let n = match from.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        if to.write_all(&buf[..n]).is_err() {
            break;
        }
        let counter = if upload { &line.tx } else { &line.rx };
        counter.fetch_add(n as u64, Ordering::Relaxed);
    }
    let _ = to.shutdown(Shutdown::Write);
}

/// Copia i dati nei due sensi finché una delle parti chiude.
pub fn relay(client: TcpStream, mut upstream: TcpStream, line: Arc<Line>, pending: &[u8]) {
    let _active = ActiveGuard::new(line.clone());
    let _ = client.set_read_timeout(None);
    let _ = client.set_write_timeout(None);
    if !pending.is_empty() {
        if upstream.write_all(pending).is_err() {
            return;
        }
        line.tx.fetch_add(pending.len() as u64, Ordering::Relaxed);
    }
    let (c_read, u_write) = match (client.try_clone(), upstream.try_clone()) {
        (Ok(c), Ok(u)) => (c, u),
        _ => return,
    };
    let up_line = line.clone();
    let uploader = thread::Builder::new()
        .stack_size(128 * 1024)
        .spawn(move || pump(c_read, u_write, &up_line, true));
    let (wake_client, wake_upstream) = (client.try_clone().ok(), upstream.try_clone().ok());
    pump(upstream, client, &line, false);
    // Il server ha finito: sveglia il thread di upload se è ancora in attesa.
    if let Some(c) = wake_client {
        let _ = c.shutdown(Shutdown::Read);
    }
    if let Some(u) = wake_upstream {
        let _ = u.shutdown(Shutdown::Read);
    }
    if let Ok(h) = uploader {
        let _ = h.join();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    /// Flusso finto: legge da `input`, registra ciò che viene scritto.
    struct Duplex {
        input: Cursor<Vec<u8>>,
        output: Vec<u8>,
    }
    impl Read for Duplex {
        fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
            self.input.read(b)
        }
    }
    impl Write for Duplex {
        fn write(&mut self, b: &[u8]) -> io::Result<usize> {
            self.output.extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    fn duplex(bytes: &[u8]) -> Duplex {
        Duplex {
            input: Cursor::new(bytes.to_vec()),
            output: Vec::new(),
        }
    }

    #[test]
    fn socks5_domain_request() {
        let mut d = duplex(&[
            5, 1, 0, 5, 1, 0, 3, 11, b'e', b'x', b'a', b'm', b'p', b'l', b'e', b'.', b'c', b'o',
            b'm', 1, 187,
        ]);
        let t = socks5_handshake(&mut d).unwrap();
        assert_eq!(
            t,
            Target {
                host: "example.com".into(),
                port: 443
            }
        );
        assert_eq!(d.output, vec![5, 0]);
    }

    #[test]
    fn socks5_ipv4_and_ipv6() {
        let mut d = duplex(&[5, 1, 0, 5, 1, 0, 1, 1, 1, 1, 1, 0, 80]);
        assert_eq!(
            socks5_handshake(&mut d).unwrap(),
            Target {
                host: "1.1.1.1".into(),
                port: 80
            }
        );
        let mut req = vec![5, 1, 0, 5, 1, 0, 4];
        req.extend_from_slice(
            &"2606:4700::1"
                .parse::<std::net::Ipv6Addr>()
                .unwrap()
                .octets(),
        );
        req.extend_from_slice(&[0, 53]);
        let mut d = duplex(&req);
        assert_eq!(
            socks5_handshake(&mut d).unwrap(),
            Target {
                host: "2606:4700::1".into(),
                port: 53
            }
        );
    }

    #[test]
    fn socks5_rejects_auth_only_and_udp() {
        let mut d = duplex(&[5, 1, 2]);
        assert!(socks5_handshake(&mut d).is_err());
        assert_eq!(d.output, vec![5, 0xFF]);
        let mut d = duplex(&[5, 1, 0, 5, 3, 0, 1, 0, 0, 0, 0, 0, 0]);
        assert!(socks5_handshake(&mut d).is_err());
        assert_eq!(d.output[2..4], [5, SOCKS_CMD_UNSUPPORTED]);
    }

    #[test]
    fn socks5_truncated_input_fails() {
        let mut d = duplex(&[5, 1, 0, 5, 1, 0, 3, 50, b'a']);
        assert!(socks5_handshake(&mut d).is_err());
    }

    #[test]
    fn http_head_and_connect() {
        let raw = b"CONNECT example.com:443 HTTP/1.1\r\nHost: example.com:443\r\n\r\nHELLO";
        let mut c = Cursor::new(raw.to_vec());
        let (head, rest) = read_head(&mut c).unwrap();
        assert_eq!(rest, b"HELLO");
        let r = parse_request(&head).unwrap();
        assert_eq!(r.method, "CONNECT");
        assert_eq!(
            parse_authority(&r.target, 443).unwrap(),
            Target {
                host: "example.com".into(),
                port: 443
            }
        );
    }

    #[test]
    fn http_head_too_long() {
        let mut raw = b"GET http://a/ HTTP/1.1\r\nX: ".to_vec();
        raw.extend(vec![b'a'; MAX_HEAD + 10]);
        assert!(read_head(&mut Cursor::new(raw)).is_err());
    }

    #[test]
    fn authority_variants() {
        assert_eq!(
            parse_authority("[::1]:8080", 80).unwrap(),
            Target {
                host: "::1".into(),
                port: 8080
            }
        );
        assert_eq!(parse_authority("host", 80).unwrap().port, 80);
        assert!(parse_authority("a:b:c", 80).is_none());
        assert!(parse_authority("host:99999", 80).is_none());
        assert!(parse_authority("user@host:80", 80).is_none());
        assert!(parse_authority("", 80).is_none());
    }

    #[test]
    fn plain_request_is_rewritten() {
        let head = b"GET http://example.com/a?b=1 HTTP/1.1\r\nHost: example.com\r\nProxy-Connection: keep-alive\r\nConnection: keep-alive\r\nAccept: */*\r\n\r\n";
        let req = parse_request(head).unwrap();
        let (t, out) = rewrite_plain(&req).unwrap();
        assert_eq!(
            t,
            Target {
                host: "example.com".into(),
                port: 80
            }
        );
        let s = String::from_utf8(out).unwrap();
        assert!(s.starts_with("GET /a?b=1 HTTP/1.1\r\n"));
        assert!(!s.to_lowercase().contains("proxy-connection"));
        assert!(s.contains("Accept: */*\r\n"));
        assert!(s.ends_with("Connection: close\r\n\r\n"));
    }

    #[test]
    fn rejects_bad_request_lines() {
        assert!(parse_request(b"GARBAGE\r\n\r\n").is_err());
        assert!(parse_request(b"GET / FTP/1.0\r\n\r\n").is_err());
        assert!(parse_request(b"GET / HTTP/1.1\r\nBad Header\r\n\r\n").is_err());
        assert!(parse_request(b"GET http://a/ HTTP/1.1\r\nX: a\nInjected: 1\r\n\r\n").is_err());
        assert!(parse_request(b"GET http://a/\0 HTTP/1.1\r\n\r\n").is_err());
    }

    #[test]
    fn blocks_local_destinations() {
        for ip in [
            "127.0.0.1",
            "0.0.0.0",
            "::1",
            "::ffff:127.0.0.1",
            "224.0.0.1",
        ] {
            assert!(!allowed_destination(&ip.parse().unwrap()), "{ip}");
        }
        for ip in ["1.1.1.1", "192.168.1.10", "2606:4700::1111"] {
            assert!(allowed_destination(&ip.parse().unwrap()), "{ip}");
        }
        let t = Target {
            host: "localhost".into(),
            port: 1081,
        };
        assert_eq!(
            t.resolve().unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
    }
}
