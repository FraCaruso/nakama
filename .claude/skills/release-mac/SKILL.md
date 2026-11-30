---
name: release-mac
description: Usa quando devi compilare, impacchettare (app + DMG) o rilasciare nakama per macOS, o verificare una release. Spiega comandi, ambienti, versioni e controlli dopo il rilascio.
---

# Build e rilascio di nakama per macOS

nakama è un'app desktop: non ci sono server né database. "Produzione" = la GitHub Release
con il DMG allegato; "anteprima" = il DMG costruito dalla CI per ogni branch/PR.

## Ambienti

| Ambiente | Da dove | Cosa produce | Dove si scarica |
|---|---|---|---|
| Locale | il tuo Mac | `dist/Nakama.app`, `dist/Nakama-<versione>.dmg` | cartella `dist/` |
| Anteprima | ogni push su un branch ≠ `main` e ogni PR (`ci.yml`) | artefatto `nakama-<branch>-<sha-corto>` | pagina della run di Actions (link commentato nella PR) |
| Produzione | merge su `main` (`release.yml`) | tag `vX.Y.Z` + GitHub Release con `Nakama-X.Y.Z.dmg` | https://github.com/FraCaruso/nakama/releases/latest |

## Comandi

```bash
# test del motore (anche su Linux)
cd core && cargo test && cargo clippy --all-targets -- -D warnings && cargo fmt --check

# avvio del solo motore, senza app
cd core && cargo run -- run            # proxy su 127.0.0.1:1080, stato su 127.0.0.1:1081
cd core && cargo run -- status         # elenco linee rilevate

# app completa + DMG (solo su macOS, serve Xcode o i Command Line Tools)
./scripts/build-app.sh 0.0.0-dev       # crea dist/Nakama.app e dist/Nakama-0.0.0-dev.dmg
```

## Versioni

- I numeri di versione li decide `semantic-release` dai Conventional Commits:
  `fix:` → patch, `feat:` → minor, `feat!:` / `BREAKING CHANGE:` → major.
- La versione NON è committata: `release.yml` la passa a `scripts/build-app.sh`, che la scrive
  in `Info.plist` e nel binario del motore (`NAKAMA_VERSION`). Così `main` resta protetto.
- Le note di rilascio (changelog) stanno nella GitHub Release.
- Anteprime: versione `0.0.0-<branch>-<sha-corto>`.

## Firma

- Oggi: firma ad-hoc (`codesign -s -`). L'utente al primo avvio deve consentire l'app in
  Impostazioni di Sistema → Privacy e sicurezza → "Apri comunque".
- Quando ci sarà l'account Apple Developer: aggiungere i secrets `MACOS_CERT_P12`,
  `MACOS_CERT_PASSWORD`, `NOTARY_APPLE_ID`, `NOTARY_TEAM_ID`, `NOTARY_PASSWORD` e attivare
  i passi di firma Developer ID + `xcrun notarytool` in `scripts/build-app.sh`.

## Verifiche dopo il rilascio

1. La Release `vX.Y.Z` esiste e ha allegato `Nakama-X.Y.Z.dmg`.
2. Scaricato il DMG, `Nakama.app` si apre e compare l'icona nella barra dei menu.
3. Menu → "Informazioni" mostra la versione `X.Y.Z` e il marker d'origine.
4. `curl -s 127.0.0.1:1081/status` risponde con le linee rilevate.

## Rollback

Non si cancella una release: si marca come "pre-release" quella difettosa, si rimette in
evidenza la precedente come "Latest" e si apre una PR `fix:` che genera la versione successiva.

## Da NON fare

- Pubblicare release a mano o fare push su `main`.
- Allegare binari non costruiti dalla CI.
- Aggiungere telemetria o chiamate verso server esterni dall'app.
