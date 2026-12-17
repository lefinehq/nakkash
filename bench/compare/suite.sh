#!/usr/bin/env bash
# The whole suite in one step on a macOS or Ubuntu 24.04 host: install the pinned tools, run every
# brief in every tool cold and warm, write results.json and summary.md. Extra arguments go to
# `run.py run` (e.g. --repeat 5 --jobs 4).
#
#   bench/compare/suite.sh [--out DIR] [run.py run options]
#
# nakkash is $NAKKASH_BIN, else the repository's target/release/nakkash, built when missing.
# On a Colab VM, as a time-boxed job of the controller (it sets NAKKASH_BIN, JOB_STATE, JOB_OUT):
#   ctl.sh submit <sha> cmd --box 2h --name bench-suite -- bash bench/compare/suite.sh
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
# A job's state folder outlives the job, so installs are reused from one run to the next.
export NAKKASH_BENCH_WORK="${NAKKASH_BENCH_WORK:-${JOB_STATE:-$HOME/.cache}/nakkash-bench}"
out="${JOB_OUT:-}"
if [[ ${1:-} == --out ]]; then out=$2; shift 2; fi
bin="${NAKKASH_BIN:-$repo/target/release/nakkash}"
if [[ ! -x $bin ]]; then
  (cd "$repo" && cargo build --release --bin nakkash)
fi
"$here/install.sh" --work "$NAKKASH_BENCH_WORK"
# nakkash's codec libraries are installed as the other tools' browsers are (D184); a build without
# the `codecs` command, or no network, leaves it on its built-in encoder.
"$bin" codecs fetch || echo "suite: nakkash codecs fetch failed; it encodes with its built-in codec" >&2
label="$(uname -s | tr A-Z a-z)-$(date -u +%Y%m%d-%H%M)"
out="${out:-$NAKKASH_BENCH_WORK/runs/$label}"
mkdir -p "$out"
python3 -I "$here/run.py" run --nakkash "$bin" --label "$label" --out "$out/results.json" "$@" || true
if [[ -s $out/results.json ]]; then
  python3 -I "$here/run.py" summary "$out/results.json" > "$out/summary.md"
  echo "suite: $out/results.json and summary.md"
else
  echo "suite: no results" >&2
  exit 1
fi
