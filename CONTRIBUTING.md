# Contribuire a nakama

Grazie! Ogni aiuto è benvenuto: segnalazioni, test su reti diverse, codice, traduzioni.

## Prima di iniziare

- Apri una issue per discutere cambiamenti grandi prima di scrivere codice.
- Alla prima pull request il bot ti chiederà di accettare il [CLA](CLA.md): serve perché
  nakama ha anche una licenza commerciale e i contributi devono poter essere inclusi in entrambe.

## Come lavorare

1. Crea un branch con un nome breve, solo minuscole, numeri e trattini (max 30 caratteri),
   es. `linee-android`. Il nome diventa anche l'etichetta dell'anteprima.
2. Commit in formato [Conventional Commits](https://www.conventionalcommits.org/it/):
   `feat:`, `fix:`, `docs:`, `chore:`, `refactor:`, `test:`; `feat!:` per modifiche incompatibili.
3. Apri una PR in bozza verso `main` con: cosa cambia, perché, come provarlo.
4. La CI deve essere verde: `audit-basic`, `test`, `test-linux`, `anteprima`, `audit-completo`.

## Regole del codice

- Motore Rust senza dipendenze esterne salvo motivazione forte (scritta nella PR).
- Tutto il codice `unsafe` sta in `core/src/sys.rs`, con un commento `SAFETY:` per ogni blocco.
- Ogni file sorgente inizia con l'intestazione SPDX e il copyright (vedi i file esistenti).
- Niente telemetria e niente chiamate a server esterni.
- `cargo fmt`, `cargo clippy -- -D warnings` e `cargo test` devono passare.
