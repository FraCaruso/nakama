# CLAUDE.md — nakama

## Scopo
App per macOS (poi Windows, Linux, iOS, Android) che unisce più connessioni (Wi-Fi, iPhone via
USB, Ethernet/router 4G-5G) tramite un proxy locale: ogni connessione va sulla linea migliore,
con failover automatico. Gratis per uso non commerciale, nessun server, nessuna telemetria.
Titolare: Francesco Caruso (GitHub `FraCaruso`). Scrivi sempre in italiano.

## Riprendere il lavoro
Prima di tutto leggi `docs/STATO.md`: decisioni prese, cosa è fatto, cosa manca, backlog.
A fine sessione aggiornalo (sezioni "Fatto", "Da fare", data).

## Stack
- `core/` — motore in Rust, **zero dipendenze esterne**. `unsafe` solo in `src/sys.rs`.
  Moduli: `interfaces` (linee), `engine` (salute, pesi, scelta, statistiche), `proxy`
  (SOCKS5 + HTTP sulla stessa porta), `control` (API locale + PAC), `json`.
- `app/` — SwiftUI + Swift Charts (macOS 13+), Swift Package. Avvia il binario
  `nakama-engine` incluso nell'app e legge `GET 127.0.0.1:1081/status` ogni secondo.
- `scripts/build-app.sh` — app universale + DMG, firma ad-hoc (niente account Apple per ora).

## Ambienti
| Ambiente | Come | Dove |
|---|---|---|
| Locale | `cargo run -- run` / `./scripts/build-app.sh` | `127.0.0.1:1080` proxy, `:1081` controllo, `dist/` |
| Anteprima | push su qualunque branch ≠ main (`preview.yml`) | artefatto `nakama-<branch>-<sha>` linkato nella PR |
| Produzione | merge su main (`release.yml`) | https://github.com/FraCaruso/nakama/releases/latest |

## Comandi
```bash
cd core && cargo fmt && cargo clippy --all-targets -- -D warnings && cargo test
cd core && NAKAMA_E2E=1 cargo test --test e2e     # prove con socket veri (Linux)
cd app && swift test                              # solo macOS
./scripts/check-markers.sh && ./scripts/check-no-telemetry.sh
./scripts/build-app.sh 0.0.0-dev                  # solo macOS
```

## Flusso
branch → commit Conventional → push (CI: audit-basic, test, test-linux, anteprima) → PR in
bozza → audit completo con la skill `security-audit` (report in `audits/<data>-<branch>/`) →
PR pronta → check `audit-completo` verde → merge → `semantic-release` crea tag, release e DMG.

## Regole
- **Nome del branch: chiederlo SEMPRE a Francesco**, mai sceglierlo da soli. Deve valere come
  sottodominio: minuscole, numeri, trattini; niente `/ _` spazi o accenti; non inizia/finisce con
  `-`; max 30 caratteri. Stesso nome per branch, anteprima e cartella dell'audit.
- Commit: `feat:` `fix:` `chore:` `docs:` `refactor:` `test:` `ci:`; `feat!:` per breaking change.
- Ogni file sorgente inizia con SPDX `LicenseRef-PolyForm-Noncommercial-1.0.0` + copyright.
- Il marker `nakama-origin:FraCaruso/nakama:b87f53873e1d` non va mai tolto (NOTICE, motore, app,
  build, watch). `scripts/check-markers.sh` lo verifica.
- Segreti solo nei secrets di GitHub, mai nel repo (`WATCH_TOKEN`, in futuro certificati Apple).
- Codice consegnato sempre in file completi.

## Skill attive
- `security-audit` — modalità guida sulle modifiche prima di ogni push; audit completo prima
  di togliere una PR dalla bozza.
- `ui-ux-pro-max` — per ogni modifica all'interfaccia SwiftUI.
- `release-mac` — build, DMG, versioni, rilascio e verifiche post-rilascio.

## Da NON fare
- Push diretti o force push su `main`; merge senza audit completo verde.
- Release pubblicate a mano o binari non costruiti dalla CI.
- Segreti nel repo; telemetria o chiamate a server esterni.
- Dipendenze esterne nel motore senza motivazione approvata nella PR.
- Branch con un nome scelto senza chiedere.
