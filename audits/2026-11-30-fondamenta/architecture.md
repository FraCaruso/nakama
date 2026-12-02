# Architettura — nakama @ 673965e (branch fondamenta)

## Prodotto, principali, risorse
App macOS da barra dei menu (consumer) che distribuisce ogni nuova connessione TCP su più linee (Wi-Fi, iPhone USB, Ethernet) tramite un proxy locale, con failover. Nessun server, nessuna telemetria. Utente: la persona al Mac. Operatore: il manutentore tramite CI e GitHub Releases.
Principali a fiducia inferiore: (a) pagine web nel browser dell'utente; (b) altri processi/utenti locali; (c) host LAN (solo con `--allow-lan`); (d) server remoti e bersagli scelti dai client del proxy; (e) dati del sistema operativo (getifaddrs, `networksetup`, variabili d'ambiente); (f) autori di PR/fork e chiunque possa aprire issue/commenti su GitHub.
Risorse protette: traffico di rete dell'utente, servizi su loopback e rete interna, privilegi di amministratore (cambio del proxy di sistema), integrità del processo del motore, token CI (`GITHUB_TOKEN`, `WATCH_TOKEN`), artefatti di rilascio (DMG).
Rischi già accettati dal titolare per la v0.1 (docs/STATO.md): API di controllo e proxy su 127.0.0.1 non autenticano il processo chiamante; `semantic-release` fissato solo alla major. Non vanno riproposti come novità, ma una conseguenza più grave di quella dichiarata è in ambito.

## Confronto
Protocolli: SOCKS5 (RFC 1928), proxy HTTP/1.1 con CONNECT, file PAC. Prodotti citati: Speedify. Un proxy locale senza autenticazione su loopback è il compromesso consueto di questa categoria; filtrare le destinazioni loopback è già più di quanto fanno molti.

## Stack ed esecuzione
- `core/`: Rust 2021, zero dipendenze. `unsafe` solo in `core/src/sys.rs` (getifaddrs, socket, setsockopt, connect, poll). Moduli: `proxy.rs`, `control.rs`, `engine.rs`, `interfaces.rs`, `json.rs`, `lib.rs`, `main.rs`.
- `app/`: SwiftUI (macOS 13+), SwiftPM. Non eseguibile su questo host (niente macOS/Swift): i rami macOS sono verificabili solo da sorgente.
- `scripts/build-app.sh` (binario universale, firma ad-hoc, DMG + SHA-256), workflow `.github/workflows/{preview,audit,release,watch,cla}.yml`, `.releaserc.json`.
- Offline su Linux: `cargo test --offline --locked` (27 test unitari). Sandbox: `sandbox.sh` (netns senza rete esterna, lo attivo + alias `lo:1` 10.99.0.1/24, ambiente vuoto, tutto in sola lettura tranne lo scratch, limiti). I due test e2e di connessione falliscono nella rete finta: non sono evidenza.

## Superfici d'ingresso e percorsi
1. **Proxy 127.0.0.1:1080** (`proxy.rs` `serve`→`handle`): SOCKS5 (`socks5_handshake`), HTTP CONNECT e HTTP in chiaro (`read_head` 16 KiB, `parse_request`, `parse_authority`, `rewrite_plain`) → `Target::resolve` → `allowed_destination` → `Engine::connect` (`engine.rs`) → `sys::connect_via` → `relay`. Limiti: 2048 connessioni, timeout 10 s per lettura in handshake, nessun timeout in relay.
2. **API di controllo 127.0.0.1:1081** (`control.rs` `handle`): `GET /status`, `/health`, `/proxy.pac`; `POST /lines/<n>/enable|disable`, `/mode/<m>`. Controlli: `host_allowed` (Host esatto), intestazione `X-Nakama: 1` sui POST, 32 richieste, loopback obbligato in `lib.rs`. JSON scritto a mano (`status_json`, `json::esc`). PAC con `proxy_addr` interpolato.
3. **Dati del SO**: `sys::interface_addresses` (sockaddr, `sa_len`), output di `networksetup -listallhardwareports` (`interfaces.rs`), env `NAKAMA_INCLUDE`, `NAKAMA_VERSION` a compile time.
4. **Sonde**: handshake TCP ogni 2 s verso 1.1.1.1/8.8.8.8/9.9.9.9:443 (+2 IPv6) su ogni linea; alimentano salute e pesi.
5. **App**: avvia `nakama-engine run` (percorso da env `NAKAMA_ENGINE` o bundle); interroga `/status` ogni secondo fidandosi di chi risponde su :1081; `SystemProxy.set` costruisce un comando shell dai nomi dei servizi di rete (`shellQuote` → `appleScriptEscape`) ed esegue `do shell script … with administrator privileges`; PAC di sistema fisso `http://127.0.0.1:1081/proxy.pac`; speed test da speed.cloudflare.com via proxy; revoca del PAC solo in `applicationWillTerminate`.
6. **CI/rilascio**: `cla.yml` (`pull_request_target` + `issue_comment`, permessi di scrittura, azione di terzi fissata per SHA, nessun checkout della PR); `preview.yml` (push su branch ≠ main, job `anteprima` con `pull-requests: write`, nome del branch ripulito, `gh pr list --head`); `audit.yml` (`pull_request`, token in sola lettura, `cargo install`/`pip install` non fissati); `release.yml` (push su main, `npx semantic-release@24`, `prepareCmd build-app.sh ${version}`); `watch.yml` (settimanale, PAT `WATCH_TOKEN`, nomi di repo esterni scritti in una issue trovata per titolo).

## Confini di fiducia e controllo più forte visibile
| Confine | Controllo |
|---|---|
| Web → API di controllo | `control.rs` `host_allowed` + `X-Nakama` (preflight CORS senza gestore OPTIONS) |
| Client del proxy → loopback/rete interna | `proxy.rs` `allowed_destination` |
| Byte non fidati → memoria del processo | Rust safe; `sys.rs` letture entro `sa_len`, controlli di layout a compile time |
| Client → disponibilità del motore | `MAX_CONNECTIONS`, `MAX_CONTROL`, `MAX_HEAD`, timeout |
| Dati del SO → shell da amministratore | `SystemProxy.swift` `shellQuote` + `appleScriptEscape` |
| Processo locale → identità del motore | nessuno (porta fissa) — accettato in parte |
| Fork/PR → token e rilascio | permessi dei workflow, azioni per SHA; protezione dei branch non visibile da sorgente |

## Percorsi di partenza
`core/src/proxy.rs`, `core/src/control.rs`, `core/src/engine.rs`, `core/src/sys.rs`, `core/src/interfaces.rs`, `core/src/json.rs`, `core/src/lib.rs`, `core/src/main.rs`, `app/Sources/Nakama/*.swift`, `scripts/*.sh`, `.github/workflows/*.yml`, `.releaserc.json`.

## Esecuzioni precedenti
Nessun ledger precedente (prima esecuzione). La revisione in modalità guida del 2026-11-30 (docs/STATO.md) non è un ledger: le sue correzioni vanno riverificate come sorgente corrente.

## Compagni selezionati
- MEMORY-SAFETY-AND-BINARY.md — FFI `unsafe` in `sys.rs` su strutture del kernel.
- WEB-PROTOCOL-AND-AUTH.md — parser HTTP proprio, proxy di inoltro, difesa CSRF/Host sull'API.
- PROTOCOLS-RPC-AND-MESSAGING.md — parser binario SOCKS5.
- RESOURCE-EXHAUSTION-AND-AVAILABILITY.md — demone locale condiviso da tutto il traffico del Mac.
- DESKTOP-MOBILE-AND-LOCAL-IPC.md — app desktop, demone locale, percorso con privilegi di amministratore.
- SUPPLY-CHAIN-AND-RELEASE.md — CI con contributi non fidati, rilascio di binari.
Esclusi: AI-AND-LLM (nessun modello), CLIENT-SIDE (nessun codice eseguito nel DOM; il PAC è statico), CLOUD-AND-DEPLOYMENT (nessuna infrastruttura), DATA-ISOLATION-AND-LIFECYCLE (nessun archivio multi-tenant).
