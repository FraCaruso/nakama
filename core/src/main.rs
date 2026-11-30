// SPDX-License-Identifier: LicenseRef-PolyForm-Noncommercial-1.0.0
// Copyright (c) 2026 Francesco Caruso — https://github.com/FraCaruso/nakama

use nakama::{engine::Engine, Config, ORIGIN_MARK, VERSION};
use std::process::ExitCode;

const HELP: &str = "nakama — unisce le tue connessioni per andare più veloce

USO:
  nakama run [--listen IP:PORTA] [--control IP:PORTA] [--allow-lan]
      Avvia il proxy locale (predefinito 127.0.0.1:1080, SOCKS5 + HTTP)
      e l'API di stato (predefinita 127.0.0.1:1081).
  nakama status     Elenca le linee rilevate con latenza
  nakama version    Mostra versione e marker d'origine
  nakama help       Mostra questo aiuto

Licenza: PolyForm Noncommercial 1.0.0 — uso commerciale solo con licenza scritta (COMMERCIAL.md).
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(|s| s.as_str()) {
        Some("run") => run(&args[1..]),
        Some("status") => status(),
        Some("version") | Some("--version") | Some("-V") => {
            println!("nakama {VERSION}\n{ORIGIN_MARK}");
            ExitCode::SUCCESS
        }
        None | Some("help") | Some("--help") | Some("-h") => {
            print!("{HELP}");
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!("comando sconosciuto: {other}\n\n{HELP}");
            ExitCode::from(2)
        }
    }
}

fn run(args: &[String]) -> ExitCode {
    let mut cfg = Config::default();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let parsed = match a.as_str() {
            "--listen" => it
                .next()
                .and_then(|v| v.parse().ok())
                .map(|v| cfg.listen = v),
            "--control" => it
                .next()
                .and_then(|v| v.parse().ok())
                .map(|v| cfg.control = v),
            "--allow-lan" => {
                cfg.allow_lan = true;
                Some(())
            }
            _ => None,
        };
        if parsed.is_none() {
            eprintln!("argomento non valido: {a}\n\n{HELP}");
            return ExitCode::from(2);
        }
    }
    match nakama::run(cfg) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("errore: {e}");
            ExitCode::FAILURE
        }
    }
}

fn status() -> ExitCode {
    let engine = Engine::new();
    engine.refresh();
    let lines = engine.lines();
    if lines.is_empty() {
        println!("Nessuna linea attiva trovata.");
        return ExitCode::FAILURE;
    }
    engine.probe_all(0);
    println!(
        "{:<8} {:<18} {:<9} {:<16} {:>10}",
        "DEVICE", "LINEA", "TIPO", "IPv4", "LATENZA"
    );
    for l in lines {
        let i = l.iface();
        let lat = l
            .health
            .lock()
            .map(|h| h.latency_ms)
            .unwrap_or(None)
            .map(|v| format!("{v:.0} ms"))
            .unwrap_or_else(|| "giù".into());
        println!(
            "{:<8} {:<18} {:<9} {:<16} {:>10}",
            i.name,
            i.label,
            i.kind.as_str(),
            i.ipv4.map(|a| a.to_string()).unwrap_or_else(|| "-".into()),
            lat
        );
    }
    ExitCode::SUCCESS
}
