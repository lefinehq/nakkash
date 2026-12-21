// smoke.mjs against a local server that serves a small built site well, and in each of the ways a deploy goes wrong,
// with and without the analytics beacon the zone's edge writes into HTML.
import assert from "node:assert/strict";
import { createServer } from "node:http";
import { cpSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { after, before, test } from "node:test";
import { check, smoke, withoutBeacon } from "../smoke.mjs";

const COMMIT = "c".repeat(40);
const HEAD =
  '<head><meta property="og:image" content="https://site.test/media/og.jpg?v=1"><link rel="icon" href="/favicon.ico?v=1" sizes="16x16">' +
  '<link rel="icon" type="image/svg+xml" sizes="any" href="/favicon.svg?v=1"><link rel="apple-touch-icon" sizes="180x180" href="/apple-touch-icon.png?v=1">' +
  '<link rel="manifest" href="/site.webmanifest?v=1"></head>';
const FILES = {
  "index.html": `<!doctype html><html>${HEAD}<body><h1>home</h1><a href="/docs/guide/x/">x</a><script src="/build/q-1.js"></script><video poster="/media/f.webp"><source src="/media/f.mp4?v=1"></video></body><!--/qv--><script>q()</script></html>`,
  "docs/guide/x/index.html": "<html><head><title>a doc</title></head><body><h1>a doc</h1>\n</body></html>",
  "404.html": "<h1>not here</h1>",
  "build/q-1.js": "console.log(1)",
  "media/f.mp4": Buffer.from(Array.from({ length: 5000 }, (_, i) => i % 256)),
  "media/og.jpg": Buffer.from([0xff, 0xd8, 0xff, 0xe0, 1, 2, 3, 0xff, 0xd9]),
  "favicon.ico": Buffer.from([0, 0, 1, 0, 9]),
  "favicon.svg": "<svg/>",
  "apple-touch-icon.png": Buffer.from([0x89, 0x50, 0x4e, 0x47, 7]),
  "site.webmanifest": '{"name":"x"}',
  "release.json": JSON.stringify({ commit: COMMIT }),
};
const dist = mkdtempSync(join(tmpdir(), "smoke-dist-"));
for (const [path, body] of Object.entries(FILES)) {
  mkdirSync(dirname(join(dist, path)), { recursive: true });
  writeFileSync(join(dist, path), body);
}

// The beacon as the live site's edge writes it (the version, hash and token here are made up, the shape is not).
const BEACON =
  '<script type="module" src="https://static.cloudflareinsights.com/beacon.min.js/vce701823e78c4301a35b7e07294d8730179208881409" ' +
  'integrity="sha512-UKNk8GbxkABxKcXYuLkO16EleLGUkcvJWtpSNmExE0Too3ZaFAxTscNWEc1OdAv5/BikHawapSCaiD2XCmp+Bw==" ' +
  'data-cf-beacon=\'{"version":"2024.11.0","token":"00000000000000000000000000000000","r":1,"spa":2}\' crossorigin="anonymous"></script>';
const beforeBody = (html, insert) => html.replace("</body>", `${insert}</body>`);
/** What each beacon fault does to an HTML page. */
const EDGE = {
  beacon: (h) => beforeBody(h, `${BEACON}\n`),
  "beacon-leading-newline": (h) => beforeBody(h, `\n${BEACON}`),
  "beacon-in-head": (h) => h.replace("</head>", `${BEACON}</head>`),
  "beacon-and-a-change": (h) => beforeBody(h, `${BEACON}\n`).replace("home", "h0me").replace("a doc", "a d0c"),
  "beacon-twice": (h) => beforeBody(h, `${BEACON}\n${BEACON}\n`),
  "beacon-with-onload": (h) => beforeBody(h, `${BEACON.replace("<script ", '<script onload="x()" ')}\n`),
  "beacon-with-body": (h) => beforeBody(h, `${BEACON.replace("></script>", ">alert(1)</script>")}\n`),
  "other-script": (h) => beforeBody(h, '<script src="https://cdn.example.test/x.js"></script>\n'),
};

let fault = null;
const server = createServer((req, res) => {
  const path = new URL(req.url, "http://x").pathname;
  const file = path.endsWith("/") ? `${path}index.html` : path;
  let body;
  try {
    if (fault === "no-card" && file === "/media/og.jpg") throw new Error("gone");
    body = readFileSync(join(dist, file));
  } catch {
    if (fault === "fallback") return res.writeHead(200, { "content-type": "text/html" }).end(readFileSync(join(dist, "index.html")));
    return res.writeHead(404, { "content-type": "text/html" }).end(readFileSync(join(dist, "404.html")));
  }
  if (fault === "stale" && file === "/index.html") body = Buffer.from("<h1>old home</h1>");
  if (fault === "old-release" && file === "/release.json") body = Buffer.from(JSON.stringify({ commit: "d".repeat(40) }));
  if (fault === "old-icon" && file === "/favicon.svg") body = Buffer.from("<svg>old</svg>");
  if (file.endsWith(".html") && EDGE[fault]) body = Buffer.from(EDGE[fault](body.toString("utf8")));
  const type = file.endsWith(".html")
    ? "text/html; charset=utf-8"
    : file.endsWith(".mp4")
      ? "video/mp4"
      : file.endsWith(".jpg") && fault !== "card-type"
        ? "image/jpeg"
        : "text/plain";
  const headers = { "content-type": type };
  if (file.startsWith("/build/") && fault !== "uncached") headers["cache-control"] = "public, max-age=31536000, immutable";
  const range = /^bytes=(\d+)-(\d+)$/.exec(req.headers.range ?? "");
  if (range && fault !== "no-range") {
    const [s, e] = [Number(range[1]), Number(range[2])];
    return res.writeHead(206, { ...headers, "content-range": `bytes ${s}-${e}/${body.length}` }).end(body.subarray(s, e + 1));
  }
  res.writeHead(200, headers).end(body);
});
let origin;
before(async () => {
  await new Promise((r) => server.listen(0, "127.0.0.1", r));
  origin = `http://127.0.0.1:${server.address().port}`;
});
after(() => server.close());

test("a site that is the build passes", async () => {
  fault = null;
  const notes = [];
  assert.deepEqual(await check({ origin, dist, commit: COMMIT, notes }), []);
  assert.deepEqual(notes, []);
});

for (const [name, want] of [
  ["stale", /^\/: not the built page/],
  ["old-release", /^\/release\.json: .*commit d{40}/],
  ["no-range", /^\/media\/f\.mp4: Range bytes=0-1 gave HTTP 200/],
  ["fallback", /^\/no-such-page-c{7}\/: HTTP 200, want 404/],
  ["uncached", /^\/build\/q-1\.js: cache-control/],
  ["no-card", /^\/media\/og\.jpg: HTTP 404/],
  ["card-type", /^\/media\/og\.jpg: the share card is served as text\/plain/],
  ["old-icon", /^\/favicon\.svg: HTTP 200, 14 bytes, not the built file/],
]) {
  test(`a site that is ${name} fails`, async () => {
    fault = name;
    const problems = await check({ origin, dist, commit: COMMIT });
    assert.equal(problems.length, 1, problems.join("\n"));
    assert.match(problems[0], want);
  });
}

test("the edge's analytics beacon before </body> passes, and is noted", async () => {
  for (const name of ["beacon", "beacon-leading-newline"]) {
    fault = name;
    const notes = [];
    assert.deepEqual(await check({ origin, dist, commit: COMMIT, notes }), [], name);
    assert.deepEqual(notes, [
      "/: the edge's analytics beacon before </body> was left out of the comparison",
      "/docs/guide/x/: the edge's analytics beacon before </body> was left out of the comparison",
    ]);
  }
});

test("anything else the edge might add or change still fails", async () => {
  for (const name of ["beacon-in-head", "beacon-and-a-change", "beacon-twice", "beacon-with-onload", "beacon-with-body", "other-script"]) {
    fault = name;
    const problems = await check({ origin, dist, commit: COMMIT });
    assert.deepEqual(problems, ["/: not the built page (stale or a fallback)", "/docs/guide/x/: not the built page (stale or a fallback)"], name);
  }
});

test("withoutBeacon allows one beacon right before </body> and nothing else", () => {
  const built = Buffer.from("<html><body><p>x</p></body></html>");
  const ok = (s) => withoutBeacon(Buffer.from(s), built);
  assert.deepEqual(ok("<html><body><p>x</p></body></html>"), { same: true, beacon: false });
  assert.deepEqual(ok(`<html><body><p>x</p>${BEACON}\n</body></html>`), { same: true, beacon: true });
  assert.deepEqual(ok(`<html><body><p>x</p>${BEACON}</body></html>`), { same: true, beacon: true });
  assert.equal(ok(`<html><body><p>x</p>${BEACON}\n\n</body></html>`).same, false);
  assert.equal(ok(`<html><body>${BEACON}<p>x</p></body></html>`).same, false);
  assert.equal(ok(`<html><body><p>y</p>${BEACON}\n</body></html>`).same, false);
  assert.equal(ok(`<html><body><p>x</p>${BEACON.replace("static.cloudflareinsights.com", "static.cloudflareinsights.com.evil.test")}\n</body></html>`).same, false);
  assert.equal(ok(`<html><body><p>x</p>${BEACON.replace('crossorigin="anonymous"', 'crossorigin="use-credentials"')}\n</body></html>`).same, false);
  // A build that has the beacon itself must be served as it is.
  const withIt = Buffer.from(`<html><body><p>x</p>${BEACON}\n</body></html>`);
  assert.deepEqual(withoutBeacon(withIt, withIt), { same: true, beacon: false });
  assert.equal(withoutBeacon(Buffer.from(`<html><body><p>x</p>${BEACON}\n${BEACON}\n</body></html>`), withIt).same, false);
});

test("a later build of the live commit passes with rebuilt, which still catches the rest", async () => {
  // As when the star count changed between the two builds: another home page, loading another hashed script.
  const later = mkdtempSync(join(tmpdir(), "smoke-later-"));
  cpSync(dist, later, { recursive: true });
  writeFileSync(join(later, "index.html"), FILES["index.html"].replace("home", "home 2").replace("q-1", "q-2"));
  writeFileSync(join(later, "build/q-2.js"), "console.log(2)");
  fault = null;
  assert.notDeepEqual(await check({ origin, dist: later, commit: COMMIT }), []);
  assert.deepEqual(await check({ origin, dist: later, commit: COMMIT, rebuilt: true }), []);
  for (const [name, want] of [
    ["old-release", /release\.json/],
    ["no-range", /HTTP 200/],
    ["fallback", /want 404/],
    ["uncached", /cache-control/],
    ["no-card", /og\.jpg: HTTP 404/],
    ["old-icon", /favicon\.svg/],
  ]) {
    fault = name;
    const problems = await check({ origin, dist: later, commit: COMMIT, rebuilt: true });
    assert.equal(problems.length, 1, name);
    assert.match(problems[0], want);
  }
  fault = "beacon";
  assert.deepEqual(await check({ origin, dist: later, commit: COMMIT, rebuilt: true }), []);
});

test("a build whose home page names no share card fails the check", async () => {
  const bare = mkdtempSync(join(tmpdir(), "smoke-bare-"));
  cpSync(dist, bare, { recursive: true });
  writeFileSync(join(bare, "index.html"), FILES["index.html"].replace(/<meta property="og:image"[^>]*>/, ""));
  fault = null;
  const problems = await check({ origin, dist: bare, commit: COMMIT });
  assert.ok(problems.some((p) => /names no og:image/.test(p)), problems.join("\n"));
});

test("smoke tries again, and reports what is still wrong after its last try", async () => {
  fault = "no-range";
  const problems = await smoke({ origin, dist, commit: COMMIT, tries: 2, wait: 0 });
  assert.equal(problems.length, 1);
  fault = "beacon";
  const notes = [];
  assert.deepEqual(await smoke({ origin, dist, commit: COMMIT, tries: 1, wait: 0, notes }), []);
  assert.equal(notes.length, 2);
});
