#!/usr/bin/env bash
# Copyright (c) 2026 Nick Dinges
#
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
#
# Cross-language conformance check: runs every example in every language and
# compares the output byte-for-byte with the golden files in conformance/golden/.
#
# Usage:  conformance/run.sh [rust|go|python|php|csharp ...]   (default: all)
#         UPDATE_GOLDEN=1 conformance/run.sh rust                 (regenerate from Rust)
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT=$(pwd)
OUT=$(mktemp -d)
LANGS=${*:-rust go python php csharp}
EXAMPLES="quickstart bike stress"
fail=0

# The only line allowed to differ: each language formats the illegal-step error in its own idiom.
normalize() { sed -E 's/(\(inspected → surface-finished\)): .*/\1: <error>/' "$1"; }

run() {
  local lang=$1 ex=$2
  case $lang in
    rust)   (cd rust && cargo run -q --release --example "$ex") ;;
    go)     (cd go && go run "./examples/$ex") ;;
    python) (cd python && python3 "examples/$ex.py") ;;
    php)    (cd php && php "examples/$ex.php") ;;
    csharp) (cd csharp && dotnet run -c Release --project "${ex^}" 2>/dev/null) ;;
  esac
}

for lang in $LANGS; do
  for ex in $EXAMPLES; do
    run "$lang" "$ex" > "$OUT/$lang-$ex.txt"
    if [[ "${UPDATE_GOLDEN:-}" == 1 ]]; then
      normalize "$OUT/$lang-$ex.txt" > "conformance/golden/$ex.txt"
      echo "updated golden/$ex.txt from $lang"
    elif diff -u "conformance/golden/$ex.txt" <(normalize "$OUT/$lang-$ex.txt") > "$OUT/$lang-$ex.diff"; then
      echo "ok    $lang  $ex"
    else
      echo "FAIL  $lang  $ex"; cat "$OUT/$lang-$ex.diff"; fail=1
    fi
  done
done
rm -rf "$OUT"
exit $fail
