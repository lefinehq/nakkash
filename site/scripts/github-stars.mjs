// Writes proof/github.json: the repository's star count as GitHub's public API reports it, with the day it was read.
// `pnpm build` runs it first, so every build (and every deploy) shows the count of its day; the numbers ledger
// (src/content/numbers.ts) reads the count from this file, and check-site finds it there. Offline, or when the API
// refuses (rate limit), the last capture stays and the build goes on. GITHUB_TOKEN, when set, lifts the rate limit.
import { readFileSync, writeFileSync } from "node:fs";

const REPO = "lefinehq/nakkash";
const OUT = new URL("../proof/github.json", import.meta.url);
const last = JSON.parse(readFileSync(OUT, "utf8"));
try {
  const headers = { accept: "application/vnd.github+json", "user-agent": "nakkash-site-build" };
  if (process.env.GITHUB_TOKEN) headers.authorization = `Bearer ${process.env.GITHUB_TOKEN}`;
  const res = await fetch(`https://api.github.com/repos/${REPO}`, { headers, signal: AbortSignal.timeout(8000) });
  if (!res.ok) throw new Error(`HTTP ${res.status}`);
  const n = (await res.json()).stargazers_count;
  if (!Number.isInteger(n) || n < 0) throw new Error(`no star count in the reply`);
  const next = { read: new Date().toISOString().slice(0, 10), repository: REPO, stargazers_count: n };
  writeFileSync(OUT, `${JSON.stringify(next, null, 2)}\n`);
  console.log(`GitHub stars: ${n} (was ${last.stargazers_count}, read ${last.read}).`);
} catch (e) {
  console.warn(`GitHub stars: kept ${last.stargazers_count} from ${last.read} (${e.message}).`);
}
