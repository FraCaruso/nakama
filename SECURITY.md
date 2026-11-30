# Sicurezza

nakama gestisce il traffico di rete del Mac, quindi la sicurezza è una priorità.

## Segnalare una vulnerabilità

Non aprire una issue pubblica. Usa **Security → Report a vulnerability** su
https://github.com/FraCaruso/nakama/security/advisories/new (segnalazione privata).
Indica versione, macOS, passi per riprodurre e impatto. Risposta entro 7 giorni.

## Scelte di progetto

- Il proxy ascolta solo su `127.0.0.1` (per la rete di casa serve l'opzione esplicita `--allow-lan`).
- Il proxy rifiuta destinazioni locali della macchina (loopback, multicast).
- L'API di controllo accetta solo richieste con `Host` locale (contro il DNS rebinding) e le
  modifiche solo con l'intestazione `X-Nakama: 1` (contro le pagine web che chiamano 127.0.0.1).
- Il motore non ha dipendenze esterne; il codice `unsafe` è isolato in `core/src/sys.rs`.
- Nessuna telemetria: la CI fallisce se compare un host remoto non previsto.
