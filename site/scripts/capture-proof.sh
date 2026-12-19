#!/bin/sh
# Writes site/proof/agent-loop.txt: the landing's agent-loop transcript,
# captured by running the nakkash binary on examples/launch.json
# (rewritten 2026-12-20: a title, a kicker, a line of light and a subline). The page
# quotes these lines verbatim and `scripts/check-site.mjs` fails when a
# quoted line is not in this file. Run it again when the CLI's output
# changes: NAKKASH=path/to/nakkash sh site/scripts/capture-proof.sh
set -eu
cd "$(dirname "$0")/../.."
BIN="${NAKKASH:-nakkash}"
TMP="$(mktemp -d)"
cp examples/launch.json "$TMP/launch.json"
OUT=site/proof/agent-loop.txt
# The first argument is the command as the page shows it, quotes and all.
run() {
  printf '$ nakkash %s\n' "$1" >> "$OUT.tmp"
  shift
  (cd "$TMP" && "$BIN" "$@") >> "$OUT.tmp" 2>&1 || true
}
{
  echo "# Captured $(date -u +%Y-%m-%d) with: $("$BIN" --version)"
  echo "# Scene: examples/launch.json (a copy, edited in a temp folder)"
} > "$OUT.tmp"
run 'check launch.json' check launch.json
run "edit launch.json 'sub at=\"center 1100\"'" edit launch.json 'sub at="center 1100"'
run "edit launch.json 'sub at=\"center 983\"'" edit launch.json 'sub at="center 983"'
run 'at launch.json 1s sub' at launch.json 1s sub
run 'render launch.json --out launch.mp4' render launch.json --out launch.mp4
mv "$OUT.tmp" "$OUT"
rm -rf "$TMP"
cat "$OUT"
