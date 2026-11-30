// SPDX-License-Identifier: LicenseRef-PolyForm-Noncommercial-1.0.0
// Copyright (c) 2026 Francesco Caruso — https://github.com/FraCaruso/nakama
//
// nakama — unisce più connessioni (Wi-Fi, iPhone via USB, Ethernet/router 4G-5G) e distribuisce
// le connessioni dell'utente sulla linea migliore in ogni momento, con passaggio automatico
// alle altre linee quando una cade.

pub mod control;
pub mod engine;
pub mod interfaces;
pub mod json;
pub mod proxy;
pub mod sys;

use std::io;
use std::net::{SocketAddr, TcpListener};
use std::sync::Arc;
use std::thread;

/// Versione: impostata dalla CI di rilascio con `NAKAMA_VERSION`, altrimenti quella di Cargo.
pub const VERSION: &str = match option_env!("NAKAMA_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

/// Marker d'origine: identifica il codice di nakama ovunque venga copiato (vedi NOTICE).
pub const ORIGIN_MARK: &str = "nakama-origin:FraCaruso/nakama:b87f53873e1d";

#[derive(Debug, Clone)]
pub struct Config {
    pub listen: SocketAddr,
    pub control: SocketAddr,
    pub allow_lan: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            listen: "127.0.0.1:1080".parse().expect("indirizzo valido"),
            control: "127.0.0.1:1081".parse().expect("indirizzo valido"),
            allow_lan: false,
        }
    }
}

/// Avvia motore, proxy e API di controllo. Blocca finché il proxy è attivo.
pub fn run(cfg: Config) -> io::Result<()> {
    if !cfg.control.ip().is_loopback() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "l'API di controllo può ascoltare solo su 127.0.0.1 o ::1",
        ));
    }
    if !cfg.listen.ip().is_loopback() && !cfg.allow_lan {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "il proxy ascolta solo in locale; usa --allow-lan per condividerlo nella rete di casa",
        ));
    }
    let engine = Arc::new(engine::Engine::new());
    engine.refresh();
    engine.start_background();

    let proxy_listener = TcpListener::bind(cfg.listen)?;
    let control_listener = TcpListener::bind(cfg.control)?;
    let info = Arc::new(control::ControlInfo {
        proxy_addr: proxy_listener.local_addr()?.to_string(),
        control_port: control_listener.local_addr()?.port(),
    });
    eprintln!(
        "nakama {VERSION}: proxy su {} (SOCKS5 + HTTP), controllo su http://{}",
        info.proxy_addr,
        control_listener.local_addr()?
    );
    let e = engine.clone();
    thread::Builder::new()
        .name("controllo".into())
        .spawn(move || control::serve(e, control_listener, info))?;
    proxy::serve(engine, proxy_listener);
    Ok(())
}
