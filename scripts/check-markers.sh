#!/usr/bin/env bash
# SPDX-License-Identifier: LicenseRef-PolyForm-Noncommercial-1.0.0
# Copyright (c) 2026 Francesco Caruso — https://github.com/FraCaruso/nakama
#
# Verifica che i marker di provenienza non vengano tolti per sbaglio:
#  - marker d'origine in NOTICE, motore, app e script di build
#  - intestazione SPDX + copyright in ogni file sorgente

set -euo pipefail
cd "$(dirname "$0")/.."

MARK="nakama-origin:FraCaruso/nakama:b87f53873e1d"
fail=0

for f in NOTICE core/src/lib.rs app/Sources/Nakama/Models.swift scripts/build-app.sh .github/workflows/watch.yml; do
  if ! grep -qF "$MARK" "$f"; then
    echo "Marker d'origine mancante in $f"
    fail=1
  fi
done

while IFS= read -r f; do
  if ! head -n 5 "$f" | grep -q "SPDX-License-Identifier: LicenseRef-PolyForm-Noncommercial-1.0.0"; then
    echo "Intestazione SPDX mancante in $f"
    fail=1
  fi
  if ! head -n 5 "$f" | grep -q "Copyright (c) 2026 Francesco Caruso"; then
    echo "Copyright mancante in $f"
    fail=1
  fi
done < <(find core/src core/tests app/Sources app/Tests scripts -type f \( -name '*.rs' -o -name '*.swift' -o -name '*.sh' \) | sort)

if [ "$fail" -ne 0 ]; then
  echo "Controllo marker fallito."
  exit 1
fi
echo "Marker e intestazioni a posto."
