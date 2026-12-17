#!/usr/bin/env bash
# The agent of the suite's agent mode: run by `nakkash bench --agent` in a brief's own folder, it
# lays out the tool's starting point there, writes the prompt (prompt.md with the tool's guidance
# and the brief) and hands it on stdin to the model's command, $NAKKASH_BENCH_AGENT, whose output
# ends with a JSON line of its cost (`usage` and `num_turns`, or `tokens` and `steps`).
#
#   author.sh <nakkash|remotion|hyperframes>
#
# Any model or provider plugs in through NAKKASH_BENCH_AGENT; the prompt, the starting point and
# the measuring stay the same. The default is a headless Claude Code run without web tools or MCP.
set -euo pipefail

tool=${1:?author.sh: which tool}
here=$(cd "$(dirname "$0")" && pwd)
compare=$(cd "$here/.." && pwd)
repo=$(cd "$compare/../.." && pwd)
work="${NAKKASH_BENCH_WORK:-$HOME/.cache/nakkash-bench}"
brief=${NAKKASH_BRIEF:?author.sh: run me through nakkash bench}

mkdir -p assets
cp "$compare/assets/product.png" "$repo/crates/nakkash-text/fonts/InterVariable.ttf" assets/
export PATH="$work/node/bin:$PATH"
case $tool in
  nakkash)
    bin="${NAKKASH_BIN:-$repo/target/release/nakkash}"
    mkdir -p .bin && ln -sf "$bin" .bin/nakkash
    export PATH="$PWD/.bin:$PATH" ;;
  remotion)
    ln -sfn "$work/remotion/node_modules" node_modules
    cp "$compare/remotion/package.json" package.json
    ln -sfn assets public
    mkdir -p src ;;
  hyperframes)
    ln -sfn "$work/hyperframes/node_modules" node_modules
    cp "$compare/hyperframes/package.json" package.json
    cp "$work/hyperframes/node_modules/gsap/dist/gsap.min.js" assets/
    export HYPERFRAMES_NO_TELEMETRY=1 HYPERFRAMES_CACHE_DIR="$PWD/.hyperframes-cache"
    browser=$(ls "$work"/hyperframes-browser/chrome/chrome-headless-shell/*/*/chrome-headless-shell 2>/dev/null | tail -1)
    [[ -n $browser ]] && export HYPERFRAMES_BROWSER_PATH="$browser" ;;
  *) echo "author.sh: no tool $tool" >&2; exit 2 ;;
esac
export DO_NOT_TRACK=1

python3 -I - "$here/prompt.md" "$here/$tool.md" "$brief" "$tool" > prompt.txt <<'PY'
import sys
prompt, guidance, brief, tool = sys.argv[1:]
names = {"nakkash": "nakkash", "remotion": "Remotion", "hyperframes": "HyperFrames"}
text = open(prompt).read()
text = text.replace("{{TOOL}}", names[tool]).replace("{{GUIDANCE}}", open(guidance).read().strip())
print(text.replace("{{BRIEF}}", open(brief).read().strip()))
PY

agent=${NAKKASH_BENCH_AGENT:-claude -p --output-format json --strict-mcp-config --disallowedTools WebFetch,WebSearch --permission-mode bypassPermissions}
sh -c "$agent" < prompt.txt
