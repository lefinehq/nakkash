#!/usr/bin/env bash
# Installs what the comparison suite renders with, at the versions pinned in versions.json and the
# package locks, into a work folder of its own: $NAKKASH_BENCH_WORK, else ~/.cache/nakkash-bench.
# Not inside the repository: on macOS a headless browser kept under Desktop, Documents or Downloads
# aborts at start (its sandboxed helpers may not read their own ICU data there). Nothing is
# installed system-wide on macOS; on Linux the browser's shared libraries and ffmpeg come from apt
# when missing (Ubuntu 24.04 names, run as root, as on a Colab VM).
#
#   bench/compare/install.sh [--work DIR] [--no-apt]
#
# Steps, each skipped when already done:
#   1. Node.js, the pinned release, checked against its SHA-256;
#   2. `npm ci` from the lock of each project: remotion, hyperframes, tokens;
#   3. the headless browser each tool renders with, through the tool's own command, kept apart
#      from the caches a cold run empties.
# run.py copies the reference sources and assets in before every run; nakkash is the repository's
# own build (`cargo build --release --bin nakkash`).
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
work="${NAKKASH_BENCH_WORK:-$HOME/.cache/nakkash-bench}"
apt=1
while [[ $# -gt 0 ]]; do
  case $1 in
    --work) work=$2; shift 2 ;;
    --no-apt) apt=0; shift ;;
    -h|--help) sed -n '2,17p' "$0" | cut -c3-; exit 0 ;;
    *) echo "install.sh: unknown option $1" >&2; exit 2 ;;
  esac
done
mkdir -p "$work"
work=$(cd "$work" && pwd)

# A value of versions.json by its dotted path: `pin node.version`.
pin() { python3 -I -c 'import json,sys
d=json.load(open(sys.argv[1]))
for k in sys.argv[2].split("."): d=d[k]
print(d)' "$here/versions.json" "$1"; }
node_version=$(pin node.version)

os=$(uname -s); arch=$(uname -m)
case "$os-$arch" in
  Darwin-arm64) plat=darwin-arm64 ;;
  Darwin-x86_64) plat=darwin-x64 ;;
  Linux-x86_64) plat=linux-x64 ;;
  Linux-aarch64) plat=linux-arm64 ;;
  *) echo "install.sh: no pinned Node.js for $os-$arch" >&2; exit 1 ;;
esac

# 0. Linux: what the headless browsers and the encoders need, from apt.
if [[ $os == Linux && $apt == 1 ]]; then
  need=()
  for p in libnss3 libdbus-1-3 libatk1.0-0t64 libgbm1 libasound2t64 libxrandr2 libxkbcommon0 \
           libxfixes3 libxcomposite1 libxdamage1 libatk-bridge2.0-0t64 libpango-1.0-0 libcairo2 \
           libcups2t64 ffmpeg xz-utils; do
    dpkg -s "$p" >/dev/null 2>&1 || need+=("$p")
  done
  if [[ ${#need[@]} -gt 0 ]]; then
    echo "install: apt ${need[*]}"
    export DEBIAN_FRONTEND=noninteractive
    apt-get update -qq >/dev/null
    apt-get install -y -qq "${need[@]}" >/dev/null
  fi
fi

# 1. Node.js.
node_dir="$work/node-v$node_version-$plat"
if [[ ! -x $node_dir/bin/node ]]; then
  sum=$(pin "node.sha256.$plat")
  tarball="$work/node-v$node_version-$plat.tar.xz"
  echo "install: node v$node_version ($plat)"
  curl -fsSL "https://nodejs.org/dist/v$node_version/node-v$node_version-$plat.tar.xz" -o "$tarball"
  got=$( (command -v sha256sum >/dev/null && sha256sum "$tarball" || shasum -a 256 "$tarball") | cut -d' ' -f1)
  [[ $got == "$sum" ]] || { echo "install: node tarball sha256 $got, pinned $sum" >&2; rm -f "$tarball"; exit 1; }
  tar -xJf "$tarball" -C "$work"
  rm -f "$tarball"
fi
ln -sfn "$node_dir" "$work/node"
export PATH="$work/node/bin:$PATH"
export npm_config_update_notifier=false npm_config_fund=false npm_config_audit=false

# 2. Each project's packages, exactly as locked.
for project in remotion hyperframes tokens; do
  dst="$work/$project"
  mkdir -p "$dst"
  if ! cmp -s "$here/$project/package-lock.json" "$dst/.installed-lock.json" || [[ ! -d $dst/node_modules ]]; then
    echo "install: npm ci ($project)"
    cp "$here/$project/package.json" "$here/$project/package-lock.json" "$dst/"
    (cd "$dst" && npm ci --no-audit --no-fund --loglevel=error >/dev/null)
    cp "$here/$project/package-lock.json" "$dst/.installed-lock.json"
  fi
done

# 3. Browsers. Remotion keeps its own under node_modules/.remotion; HyperFrames' goes into a folder
# of the work folder, outside the cache folder a cold run of it empties.
export HYPERFRAMES_NO_TELEMETRY=1 DO_NOT_TRACK=1
(cd "$work/remotion" && ./node_modules/.bin/remotion browser ensure >/dev/null)
(cd "$work/hyperframes" && HYPERFRAMES_CACHE_DIR="$work/hyperframes-browser" \
  ./node_modules/.bin/hyperframes browser ensure >/dev/null 2>&1)

echo "install: done in $work"
