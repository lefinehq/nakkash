// Checks the live site against the build that was just published, so a deploy that serves an old version, a
// fallback page, no share card or films Safari cannot play fails:
//
// - /release.json names the commit;
// - the home page and a page it links to under /docs/ are byte for byte the built ones, except for the zone's
//   analytics beacon (`withoutBeacon`);
// - a hashed script or stylesheet the home page loads is the built file, cached as immutable;
// - the share card (og:image), the icons and the manifest the home page names are the built files, the card an image;
// - the first film on the home page answers `Range: bytes=0-1` with 206, its first two bytes and its full length;
// - a path that does not exist is a 404.
//
// Usage: node smoke.mjs --origin https://nakkash.lefine.ai --dist ../dist --commit <sha> [--rebuilt] [--tries 12] [--wait 5]
// A fresh deploy takes a few seconds to reach every location, so a failed round is tried again, up to --tries.
// --rebuilt: dist/ is a later build of the commit than the live one. Each build reads the day's star count into its
// pages, so the pages and the hashed asset are then checked as the live home page has them, not against dist/. The
// share card and icons are the same files in every build and are always checked against dist/.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { parseArgs } from "node:util";
import { pathToFileURL } from "node:url";
import { shareAssets } from "./publish.mjs";

const same = (a, b) => Buffer.compare(Buffer.from(a), Buffer.from(b)) === 0;

/**
 * The analytics beacon the zone's edge writes into HTML for some clients (its web analytics), which is not in the
 * uploaded files: one empty script element that loads static.cloudflareinsights.com/beacon.min.js, with only these
 * attributes. As seen on the live site:
 * `<script type="module" src="https://static.cloudflareinsights.com/beacon.min.js/v…" integrity="sha512-…"
 * data-cf-beacon='{…}' crossorigin="anonymous"></script>` and a newline, right before `</body>`.
 */
const BEACON_TAG =
  /<script(?: (?:type="module"|defer|async|src="https:\/\/static\.cloudflareinsights\.com\/beacon\.min\.js(?:\/v[0-9a-f]+)?"|integrity="sha512-[A-Za-z0-9+/]+={0,2}"|data-cf-beacon='\{[^'<>]*\}'|crossorigin="anonymous"))+><\/script>/g;

/**
 * Whether the live page `live` is the built page `built`: byte for byte, or with exactly one beacon (`BEACON_TAG`, a
 * newline before or after it at most) added right before `</body>`, in a page whose build has none. Any other
 * difference, a second beacon or a beacon elsewhere, is not. Returns `{ same, beacon }`.
 */
export function withoutBeacon(live, built) {
  if (same(live, built)) return { same: true, beacon: false };
  const l = Buffer.from(live).toString("latin1");
  const b = Buffer.from(built).toString("latin1");
  if (b.includes("static.cloudflareinsights.com")) return { same: false, beacon: false };
  const found = [...l.matchAll(BEACON_TAG)].filter((m) => m[0].includes(' src="https://static.cloudflareinsights.com/beacon.min.js'));
  if (found.length !== 1 || (l.match(/cloudflareinsights/g) ?? []).length !== 1) return { same: false, beacon: false };
  const start = found[0].index;
  const end = start + found[0][0].length;
  for (const [s, e] of [[start, end], [start, end + 1], [start - 1, end], [start - 1, end + 1]]) {
    if (s < 0 || (s < start && l[s] !== "\n") || (e > end && l[end] !== "\n")) continue;
    if (l.slice(e, e + 7).toLowerCase() !== "</body>") continue;
    if (l.slice(0, s) + l.slice(e) === b) return { same: true, beacon: true };
  }
  return { same: false, beacon: false };
}

async function get(url, headers = {}) {
  const res = await fetch(url, { headers: { "cache-control": "no-cache", ...headers }, redirect: "manual", signal: AbortSignal.timeout(30_000) });
  return { res, body: Buffer.from(await res.arrayBuffer()) };
}

/** The first local path in `html` matching `re` (its first group), without a query string. */
function first(html, re) {
  const m = re.exec(html);
  return m ? m[1].split(/[?#]/)[0] : null;
}

/** One round of checks; returns the problems found, empty when the site is the build. `notes` collects what was let pass. */
export async function check({ origin, dist, commit, rebuilt = false, notes = [] }) {
  const problems = [];
  const fail = (what) => problems.push(what);
  const file = (path) => readFileSync(join(dist, path.endsWith("/") ? `${path}index.html` : path));
  const html = (rebuilt ? (await get(`${origin}/`)).body : file("/")).toString("utf8");

  const release = await get(`${origin}/release.json`);
  let live = null;
  try {
    live = JSON.parse(release.body.toString("utf8")).commit;
  } catch {}
  if (release.res.status !== 200 || live !== commit) fail(`/release.json: HTTP ${release.res.status}, commit ${live}, want ${commit}`);

  const doc = first(html, /href="(\/docs\/[^"]+\/)"/);
  for (const path of ["/", doc]) {
    if (!path) {
      fail("the home page links to no page under /docs/");
      continue;
    }
    const { res, body } = await get(origin + path);
    const type = res.headers.get("content-type") ?? "";
    if (res.status !== 200 || !type.startsWith("text/html")) fail(`${path}: HTTP ${res.status} ${type}`);
    else if (!rebuilt) {
      const v = withoutBeacon(body, file(path));
      if (!v.same) fail(`${path}: not the built page (stale or a fallback)`);
      else if (v.beacon) notes.push(`${path}: the edge's analytics beacon before </body> was left out of the comparison`);
    }
  }

  const asset = first(html, /(?:src|href)="(\/(?:build|assets)\/[^"]+\.(?:js|css))"/);
  if (!asset) fail("the home page loads no hashed script or stylesheet");
  else {
    const { res, body } = await get(origin + asset);
    if (res.status !== 200 || !(rebuilt || same(body, file(asset)))) fail(`${asset}: HTTP ${res.status}, not the built file`);
    else if (!/immutable/.test(res.headers.get("cache-control") ?? "")) fail(`${asset}: cache-control ${res.headers.get("cache-control")}`);
  }

  let assets = [];
  try {
    assets = shareAssets(dist);
  } catch (e) {
    fail(e.message);
  }
  for (const [i, path] of assets.entries()) {
    const { res, body } = await get(origin + encodeURI(path));
    const type = res.headers.get("content-type") ?? "";
    if (res.status !== 200 || !same(body, file(path))) fail(`${path}: HTTP ${res.status}, ${body.length} bytes, not the built file`);
    else if (i === 0 && !type.startsWith("image/")) fail(`${path}: the share card is served as ${type || "no type"}`);
  }

  const film = first(html, /(?:src|data-src)="(\/(?:media|titles)\/[^"]+\.mp4)[^"]*"/);
  if (!film) fail("the home page has no film under /media/ or /titles/");
  else {
    const built = file(film);
    const { res, body } = await get(origin + film, { range: "bytes=0-1" });
    const range = res.headers.get("content-range");
    if (res.status !== 206 || range !== `bytes 0-1/${built.length}` || !same(body, built.subarray(0, 2))) {
      fail(`${film}: Range bytes=0-1 gave HTTP ${res.status}, content-range ${range}, ${body.length} bytes; want 206, bytes 0-1/${built.length}`);
    }
  }

  const missing = `/no-such-page-${commit.slice(0, 7)}/`;
  const nothing = await get(origin + missing);
  if (nothing.res.status !== 404) fail(`${missing}: HTTP ${nothing.res.status}, want 404`);
  return problems;
}

export async function smoke({ origin, dist, commit, rebuilt = false, tries = 12, wait = 5, notes = [] }) {
  for (let round = 1; ; round++) {
    let problems;
    const seen = [];
    try {
      problems = await check({ origin, dist, commit, rebuilt, notes: seen });
    } catch (e) {
      problems = [e.message];
    }
    if (problems.length === 0) {
      notes.push(...seen);
      return [];
    }
    if (round >= tries) return problems;
    console.log(`Round ${round}: ${problems.length} problem(s), first: ${problems[0]}. Trying again in ${wait} s.`);
    await new Promise((r) => setTimeout(r, wait * 1000));
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const { values } = parseArgs({
    options: { origin: { type: "string" }, dist: { type: "string" }, commit: { type: "string" }, rebuilt: { type: "boolean" }, tries: { type: "string" }, wait: { type: "string" } },
  });
  if (!values.origin || !values.dist || !values.commit) {
    console.error("usage: node smoke.mjs --origin <url> --dist <dir> --commit <sha> [--rebuilt] [--tries n] [--wait s]");
    process.exit(2);
  }
  const notes = [];
  const problems = await smoke({ ...values, tries: Number(values.tries ?? 12), wait: Number(values.wait ?? 5), notes });
  for (const n of notes) console.log(`::notice::${n}`);
  for (const p of problems) console.error(`::error::${p}`);
  if (problems.length === 0) {
    console.log(`${values.origin} serves ${values.commit}: pages, a doc, a hashed asset, the share card and icons, film ranges and 404 checked.`);
  }
  process.exitCode = problems.length === 0 ? 0 : 1;
}
