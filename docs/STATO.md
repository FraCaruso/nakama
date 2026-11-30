# Stato del progetto e prossimi passi

> Passaggio di consegne per riprendere il lavoro in Claude Code. Aggiornare questo file a ogni
> sessione (cosa è stato fatto, cosa manca, decisioni prese). Ultimo aggiornamento: 2026-11-30.

## Da dove nasce

Ispirazione: un post Instagram di un'app "MCC Bond" per Mac che somma Wi-Fi, iPhone via USB e
router eSIM via Ethernet (alternativa gratuita a Speedify). Obiettivo di Francesco: farne una
versione **gratuita per la community**, prima per macOS e poi per tutte le piattaforme.
È il **primo progetto pubblico** di Francesco su GitHub.

## Decisioni prese (2026-11-30)

| Tema | Decisione | Perché |
|---|---|---|
| Nome | `nakama` (repo `FraCaruso/nakama`, pubblica) | La ciurma: da sole le linee sono deboli, insieme vanno ovunque |
| Server | **Nessun server** per ora | Se il progetto cresce, si aggiunge un server self-hosted per il bonding vero |
| Bonding | Distribuzione **per connessione** + failover | Senza server una singola connessione usa una linea alla volta (limite dichiarato nel README) |
| Licenza | **PolyForm Noncommercial 1.0.0** + licenza commerciale (`COMMERCIAL.md`) con almeno il **50% dei ricavi lordi** a Francesco | Gratis per tutti tranne chi ci guadagna |
| Contributi | **CLA** obbligatorio (`CLA.md`, bot `cla.yml`, firme nel branch `cla-firme`) | Serve per poter rilasciare anche con licenza commerciale |
| Tracciamento | Marker `nakama-origin:FraCaruso/nakama:b87f53873e1d` + righe `Required Notice:` in `NOTICE` + intestazioni SPDX + `watch.yml` settimanale | Sapere dove finisce il codice (fork, copie su GitHub, download) |
| Telemetria | **Vietata** (`scripts/check-no-telemetry.sh` in CI) | Fiducia della community; il monitoraggio si fa dall'esterno |
| Apple Developer | **Non ancora** (firma ad-hoc) | Si prende quando serve; procedura già descritta in `.claude/skills/release-mac` |
| Motore | Rust **senza dipendenze esterne**, `unsafe` solo in `core/src/sys.rs` | Sicurezza della catena di fornitura, riuso futuro su altre piattaforme |
| Attivazione | PAC `http://127.0.0.1:1081/proxy.pac` con `PROXY 127.0.0.1:1080; DIRECT` | Se il motore si ferma, la rete torna diretta da sola |
| Modalità | `sticky` (predefinita: stesso sito → stessa linea per 10 min) e `spread` | Login e banche funzionano; `spread` per la massima velocità |

## Fatto (branch `fondamenta`)

- [x] Skill di progetto: `security-audit`, `ui-ux-pro-max` (copie dai repo ufficiali, vedi
      `.claude/skills/SOURCES.md`), `release-mac`; plugin dichiarato in `.claude/settings.json`.
- [x] Licenza, NOTICE, COMMERCIAL, CLA, SECURITY, CONTRIBUTING, README (IT + EN), CLAUDE.md.
- [x] Motore `core/`: rilevamento linee (getifaddrs + `networksetup -listallhardwareports`),
      socket legati alla linea (macOS `IP_BOUND_IF`, Linux `SO_BINDTODEVICE`), sonde di latenza
      ogni 2 s, pesi (capacità × latenza × perdita), proxy SOCKS5 + HTTP sulla stessa porta,
      failover, API locale protetta (Host locale + `X-Nakama: 1`), PAC. 30 test, di cui 3
      end-to-end con socket veri (`NAKAMA_E2E=1`, su Linux).
- [x] App `app/` (SwiftUI, macOS 13+): icona nella barra dei menu, pannello come nel post
      (grafici impilati per linea, card per linea, tabella connessioni, speed test), attivazione
      con password amministratore, informazioni con marker. Test XCTest su modelli e quoting.
- [x] `scripts/build-app.sh`: app universale + DMG + SHA-256, firma ad-hoc.
- [x] CI: `preview.yml` (audit-basic, test-linux, test su macOS, anteprima DMG commentata nella
      PR), `audit.yml` (`audit-completo`), `release.yml` (semantic-release + DMG nella Release),
      `watch.yml`, `cla.yml`. Azioni fissate per SHA.
- [x] Revisione di sicurezza in modalità guida sulle modifiche (vedi sotto).

## Revisione di sicurezza (modalità guida, 2026-11-30)

Corretti nel commit `fix(core): letture sockaddr…`:
1. **Lettura oltre la struttura** in `sys.rs`: su macOS le maschere di rete di getifaddrs possono
   avere `sa_len` ridotto → ora si legge solo entro `sa_len` (con controlli di layout a compile time).
2. **CR/LF isolati o byte nulli** nelle intestazioni HTTP → richiesta rifiutata.
3. **Limiti**: 2048 connessioni proxy, 32 richieste di controllo contemporanee.
4. **Azioni GitHub** fissate per SHA.

Accettati per la v0.1 (da motivare nella PR):
- L'API di controllo su `127.0.0.1` non autentica il processo chiamante: un altro utente locale
  del Mac può leggere lo stato o escludere linee (impatto: disturbo, nessun dato sensibile).
  Possibile miglioramento: socket Unix con permessi 0600 al posto della porta TCP.
- Il proxy su `127.0.0.1:1080` è usabile da altri utenti locali (ottengono solo l'accesso a
  Internet che hanno già).
- `semantic-release` installato con `npx` a versione major fissata, non esatta.

## Da fare — prossima sessione

1. ~~Verificare la CI al primo push~~ — fatto: tutti i job verdi su `macos-latest` (build Swift,
   XCTest, DMG da ~1,1 MB). PR: https://github.com/FraCaruso/nakama/pull/1
2. Provare l'app sul Mac di Francesco con Wi-Fi + iPhone USB + Ethernet: linee rilevate, grafici,
   failover staccando il Wi-Fi, speed test.
3. **Audit completo** con la skill `security-audit` (modalità completa) → report in
   `audits/2026-11-30-fondamenta/` → riepilogo nella PR → togliere la PR dalla bozza.
4. Francesco: protezione di `main` (check obbligatori `test`, `test-linux`, `audit-basic`,
   `audit-completo`), tag `v0.0.0` sul commit iniziale `7b157c3` (così la prima release è
   `v0.1.0` e non `v1.0.0`; dalla sessione cloud il push dei tag è bloccato), secret `WATCH_TOKEN`.
5. Merge → prima release `v0.1.0` con DMG.

## Backlog

- Icona dell'app (AppIcon) e immagine di sfondo del DMG.
- Helper privilegiato (SMAppService) per non chiedere la password a ogni attivazione — richiede firma.
- Firma Developer ID + notarizzazione quando ci sarà l'account Apple.
- DNS sulla linea scelta (oggi usa la linea predefinita del sistema).
- Socket Unix 0600 per l'API di controllo.
- Supporto UDP/QUIC (SOCKS5 UDP ASSOCIATE).
- Server self-hosted opzionale per il bonding vero (Docker su Coolify/OVH).
- Porting: Windows, Linux, poi iOS/Android (Network Extension / VpnService) riusando `core/`.
