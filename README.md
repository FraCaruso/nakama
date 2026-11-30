# nakama

**Unisce le tue connessioni per andare più veloce, ovunque.**
Wi-Fi del treno, iPhone collegato via USB, router 4G/5G via Ethernet: nakama le usa tutte
insieme e, se una cade, continua sulle altre senza che te ne accorga.

> Come la ciurma di Rufy: da sola ogni connessione è debole, insieme arrivano ovunque.

Gratis per la community, senza abbonamenti, senza server di terzi, senza telemetria.

---

## Come funziona

nakama crea un proxy sul tuo Mac (solo in locale) e imposta il sistema in modo che il traffico
passi da lì. Per ogni nuova connessione sceglie la linea migliore in quel momento, in base a:

- **velocità** osservata su ogni linea;
- **latenza** e **perdita di pacchetti**, misurate ogni 2 secondi;
- **carico**, cioè quante connessioni sono già aperte su ogni linea.

Un browser apre decine di connessioni per ogni pagina, quindi la navigazione usa tutte le linee
insieme. Se una linea cade, le nuove connessioni passano subito sulle altre.

**Limite onesto.** Senza un server di aggregazione, una singola connessione (un download unico,
una videochiamata) usa una linea alla volta. Il "bonding" che somma la banda anche sulla singola
connessione richiede un server: è nella roadmap come componente self-hosted opzionale.

### Due modalità

| Modalità | Cosa fa | Quando usarla |
|---|---|---|
| **Sicura** (predefinita) | Lo stesso sito resta sulla stessa linea per 10 minuti | Sempre: login, banche e siti che controllano l'IP funzionano |
| **Massima velocità** | Ogni connessione sulla linea migliore | Download con più connessioni, aggiornamenti, streaming |

## Installazione (macOS 13 o successivo)

1. Scarica `Nakama-X.Y.Z.dmg` dall'[ultima release](https://github.com/FraCaruso/nakama/releases/latest).
2. Apri il DMG e trascina **Nakama** in **Applicazioni**.
3. Al primo avvio macOS la blocca perché non è ancora firmata da Apple: vai in
   **Impostazioni di Sistema → Privacy e sicurezza**, scorri in basso e premi **Apri comunque**.
4. Compare l'icona nella barra dei menu. Apri il **pannello** e attiva **Bonding**
   (macOS chiede la password di amministratore per cambiare le impostazioni di rete).

### Se resti senza rete

nakama imposta un file di configurazione automatica (PAC) con ripiego diretto: se il motore non
è in esecuzione, il Mac usa la connessione normale. Se qualcosa non va, disattiva il Bonding dal
menu oppure, da Terminale:

```bash
networksetup -listallnetworkservices
networksetup -setautoproxystate "Wi-Fi" off   # ripeti per ogni servizio elencato
```

### Limiti noti della v0.1

- Il traffico UDP (QUIC/HTTP3) non passa dal proxy: i browser ripiegano da soli su TCP.
- Le app che ignorano il proxy di sistema non vengono accelerate.
- La risoluzione DNS usa la linea predefinita del sistema.
- Ogni attivazione/disattivazione chiede la password di amministratore.

## Sviluppo

| Parte | Cartella | Tecnologia |
|---|---|---|
| Motore (proxy, linee, bilanciamento) | `core/` | Rust, **zero dipendenze esterne** |
| App per Mac | `app/` | SwiftUI + Swift Charts |
| Build e controlli | `scripts/` | bash |

```bash
cd core && cargo test                     # test del motore (anche su Linux)
cd core && cargo run -- status            # linee rilevate e latenza
cd core && cargo run -- run               # proxy su 127.0.0.1:1080, stato su 127.0.0.1:1081
./scripts/build-app.sh 0.0.0-dev          # Nakama.app + DMG in dist/ (solo macOS)
```

API locale del motore (solo `127.0.0.1`): `GET /status`, `GET /proxy.pac`,
`POST /lines/<nome>/enable|disable`, `POST /mode/sticky|spread` (le POST richiedono `X-Nakama: 1`).

## Roadmap

- [x] v0.1 — macOS: linee multiple, failover, pannello con grafici, speed test
- [ ] Bonding vero con server self-hosted opzionale (Docker)
- [ ] Firma e notarizzazione Apple, helper senza password ripetute
- [ ] Windows e Linux, poi iOS e Android riusando il motore Rust

## Licenza

nakama è **gratuito per uso personale e non commerciale** con la
[PolyForm Noncommercial License 1.0.0](LICENSE.md). Il codice è pubblico e puoi studiarlo,
modificarlo e condividerlo per scopi non commerciali, mantenendo le righe di [NOTICE](NOTICE).

**Ogni uso commerciale** (vendita, servizi a pagamento, inclusione in prodotti che generano
ricavi) richiede una licenza scritta: vedi [COMMERCIAL.md](COMMERCIAL.md).

Contributi benvenuti: leggi [CONTRIBUTING.md](CONTRIBUTING.md). Per segnalare un problema di
sicurezza: [SECURITY.md](SECURITY.md).

---

### English

**nakama bonds your connections (Wi-Fi, USB-tethered iPhone, Ethernet/4G-5G router) so you
stay fast and online anywhere.** It runs a local proxy on your Mac, sends each new connection
over the best line right now (throughput, latency, loss, load) and fails over instantly when a
line drops. Free for personal and noncommercial use under the PolyForm Noncommercial License
1.0.0; commercial use requires a written license (see COMMERCIAL.md). No telemetry.
