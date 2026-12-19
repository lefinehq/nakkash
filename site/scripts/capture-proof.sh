#!/bin/sh
# Writes site/proof/agent-loop.txt: the landing's agent-loop transcript,
# captured by running the nakkash binary on examples/advanced/kinetic-type.json
# (the landing's example since 2026-12-19; it was examples/launch.json). The page
# quotes these lines verbatim and `scripts/check-site.mjs` fails when a
# quoted line is not in this file. Run it again when the CLI's output
# changes: NAKKASH=path/to/nakkash sh site/scripts/capture-proof.sh
set -eu
cd "$(dirname "$0")/../.."
BIN="${NAKKASH:-nakkash}"
TMP="$(mktemp -d)"
cp examples/advanced/kinetic-type.json "$TMP/kinetic-type.json"
OUT=site/proof/agent-loop.txt
# The first argument is the command as the page shows it, quotes and all.
run() {
  printf '$ nakkash %s\n' "$1" >> "$OUT.tmp"
  shift
  (cd "$TMP" && "$BIN" "$@") >> "$OUT.tmp" 2>&1 || true
}
{
  echo "# Captured $(date -u +%Y-%m-%d) with: $("$BIN" --version)"
  echo "# Scene: examples/advanced/kinetic-type.json (a copy, edited in a temp folder)"
} > "$OUT.tmp"
run 'check kinetic-type.json' check kinetic-type.json
run "edit kinetic-type.json 'has-a-job at=\"center 1000\"'" edit kinetic-type.json 'has-a-job at="center 1000"'
run "edit kinetic-type.json 'has-a-job at=\"center 921\"'" edit kinetic-type.json 'has-a-job at="center 921"'
run 'at kinetic-type.json 1s has-a-job' at kinetic-type.json 1s has-a-job
run 'render kinetic-type.json --out kinetic-type.mp4' render kinetic-type.json --out kinetic-type.mp4
mv "$OUT.tmp" "$OUT"
rm -rf "$TMP"
cat "$OUT"
