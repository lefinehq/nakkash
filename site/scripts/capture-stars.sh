#!/bin/sh
# Writes proof/github.json: the repository's star count as the GitHub API
# reports it, with the date it was read. The nav shows that number, and the
# numbers ledger (src/content/numbers.ts) cites this file, so the count on
# the page is the count on the day of the last capture. Rerun it to update.
set -eu
cd "$(dirname "$0")/.."
gh api repos/lefinehq/nakkash --jq "{repository: .full_name, stargazers_count: .stargazers_count, read: \"$(date -u +%Y-%m-%d)\"}" \
  | node -e 'let s="";process.stdin.on("data",(d)=>s+=d).on("end",()=>process.stdout.write(JSON.stringify(JSON.parse(s),null,2)+"\n"))' > proof/github.json
cat proof/github.json
