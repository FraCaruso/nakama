#!/usr/bin/env bash
# SPDX-License-Identifier: LicenseRef-PolyForm-Noncommercial-1.0.0
# Copyright (c) 2026 Francesco Caruso — https://github.com/FraCaruso/nakama
#
# nakama non manda dati a nessuno. Questo controllo fallisce se nel codice (test esclusi)
# compare un host remoto diverso da quelli previsti: speed test e link al progetto.

set -euo pipefail
cd "$(dirname "$0")/.."

ALLOWED='://(127\.0\.0\.1|localhost|speed\.cloudflare\.com|github\.com|polyformproject\.org)'

code() {
  # Rust: solo il codice prima del modulo di test
  for f in core/src/*.rs; do
    awk '/#\[cfg\(test\)\]/{exit} {print}' "$f"
  done
  cat app/Sources/Nakama/*.swift
}

bad=$(code | grep -oE 'https?://[a-zA-Z0-9.-]+' | grep -vE "$ALLOWED" | sort -u || true)
if [ -n "$bad" ]; then
  echo "Host remoti non previsti nel codice:"
  echo "$bad"
  exit 1
fi
echo "Nessun host remoto non previsto."
