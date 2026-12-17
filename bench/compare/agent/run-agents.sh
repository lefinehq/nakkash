#!/usr/bin/env bash
# The suite's agent mode: one `nakkash bench` per tool over the same briefs, the same prompt and the
# same model, each measured by run.py (render once, check the video against its brief).
#
#   bench/compare/agent/run-agents.sh [--tools nakkash,remotion,hyperframes] [--briefs DIR]
#                                     [--out DIR] [--timeout SECONDS]
#
# NAKKASH_BENCH_AGENT sets the model's command (see author.sh). Results: <out>/<tool>/results.jsonl.
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
compare=$(cd "$here/.." && pwd)
repo=$(cd "$compare/../.." && pwd)
work="${NAKKASH_BENCH_WORK:-$HOME/.cache/nakkash-bench}"
tools=nakkash,remotion,hyperframes
briefs="$compare/briefs"
out="$work/agent-runs/$(date +%Y%m%d-%H%M)"
timeout=1800
while [[ $# -gt 0 ]]; do
  case $1 in
    --tools) tools=$2; shift 2 ;;
    --briefs) briefs=$2; shift 2 ;;
    --out) out=$2; shift 2 ;;
    --timeout) timeout=$2; shift 2 ;;
    -h|--help) sed -n '2,9p' "$0" | cut -c3-; exit 0 ;;
    *) echo "run-agents.sh: unknown option $1" >&2; exit 2 ;;
  esac
done
bin="${NAKKASH_BIN:-$repo/target/release/nakkash}"
export NAKKASH_BIN="$bin"
for tool in ${tools//,/ }; do
  "$bin" bench "$briefs" --out "$out/$tool" --timeout "$timeout" \
    --agent "$here/author.sh $tool" \
    --measure "python3 -I $compare/run.py measure --tool $tool --nakkash $bin ."
done
echo "agent runs: $out"
