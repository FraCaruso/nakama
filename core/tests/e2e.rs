// SPDX-License-Identifier: LicenseRef-PolyForm-Noncommercial-1.0.0
// Copyright (c) 2026 Francesco Caruso — https://github.com/FraCaruso/nakama
//
// Prova completa con socket veri: client → proxy nakama → server "eco" raggiungibile su una
// linea reale della macchina. Gira solo con NAKAMA_E2E=1 (in CI su Linux), perché richiede
// un'interfaccia con un indirizzo IPv4 raggiungibile da sé stessa.

use nakama::engine::Engine;
use nakama::proxy;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

fn enabled() -> bool {
    std::env::var("NAKAMA_E2E").as_deref() == Ok("1")
}

/// Avvia motore + proxy su una porta libera; restituisce (motore, indirizzo proxy, IP della linea).
fn setup() -> Option<(Arc<Engine>, SocketAddr, Ipv4Addr)> {
    let engine = Arc::new(Engine::new());
    engine.refresh();
    let ip = engine.lines().iter().find_map(|l| l.iface().ipv4)?;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let e = engine.clone();
    thread::spawn(move || proxy::serve(e, listener));
    Some((engine, addr, ip))
}

/// Server che rimanda indietro tutto ciò che riceve.
fn echo_server() -> u16 {
    let l = TcpListener::bind("0.0.0.0:0").unwrap();
    let port = l.local_addr().unwrap().port();
    thread::spawn(move || {
        for s in l.incoming().flatten() {
            thread::spawn(move || {
                let mut s = s;
                let mut buf = [0u8; 4096];
                while let Ok(n) = s.read(&mut buf) {
                    if n == 0 || s.write_all(&buf[..n]).is_err() {
                        break;
                    }
                }
            });
        }
    });
    port
}

fn roundtrip(s: &mut TcpStream, msg: &[u8]) -> Vec<u8> {
    s.write_all(msg).unwrap();
    let mut got = vec![0u8; msg.len()];
    s.read_exact(&mut got).unwrap();
    got
}

#[test]
fn socks5_end_to_end() {
    if !enabled() {
        return;
    }
    let (engine, proxy_addr, ip) = setup().expect("nessuna linea IPv4");
    let port = echo_server();
    let mut c = TcpStream::connect(proxy_addr).unwrap();
    c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut req = vec![5, 1, 0, 5, 1, 0, 1];
    req.extend_from_slice(&ip.octets());
    req.extend_from_slice(&port.to_be_bytes());
    c.write_all(&req).unwrap();
    let mut reply = [0u8; 12];
    c.read_exact(&mut reply).unwrap();
    assert_eq!(&reply[..2], &[5, 0], "metodo accettato");
    assert_eq!(&reply[2..4], &[5, 0], "connessione riuscita");
    assert_eq!(roundtrip(&mut c, b"ciao nakama"), b"ciao nakama");
    let mut total = 0;
    for _ in 0..50 {
        total = engine
            .lines()
            .iter()
            .map(|l| l.rx.load(Ordering::Relaxed))
            .sum::<u64>();
        if total >= 11 {
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }
    assert!(total >= 11, "byte scaricati contati sulla linea");
}

#[test]
fn http_connect_end_to_end() {
    if !enabled() {
        return;
    }
    let (_engine, proxy_addr, ip) = setup().expect("nessuna linea IPv4");
    let port = echo_server();
    let mut c = TcpStream::connect(proxy_addr).unwrap();
    c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    write!(
        c,
        "CONNECT {ip}:{port} HTTP/1.1\r\nHost: {ip}:{port}\r\n\r\n"
    )
    .unwrap();
    let mut head = [0u8; 39];
    c.read_exact(&mut head).unwrap();
    assert!(head.starts_with(b"HTTP/1.1 200"));
    assert_eq!(roundtrip(&mut c, b"tunnel ok"), b"tunnel ok");
}

#[test]
fn refuses_loopback_targets() {
    if !enabled() {
        return;
    }
    let (_engine, proxy_addr, _) = setup().expect("nessuna linea IPv4");
    let mut c = TcpStream::connect(proxy_addr).unwrap();
    c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    c.write_all(&[5, 1, 0, 5, 1, 0, 1, 127, 0, 0, 1, 0x04, 0x39])
        .unwrap();
    let mut reply = [0u8; 12];
    c.read_exact(&mut reply).unwrap();
    assert_eq!(reply[3], proxy::SOCKS_NOT_ALLOWED);
}
