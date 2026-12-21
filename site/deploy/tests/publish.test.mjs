// publish.mjs and rollback.mjs end to end, run as the workflow and a maintainer run them, against one stand-in for the
// host's API and GitHub's: the real wrangler from this folder's install uploads a small built site and deploys it, with
// fake tokens. Run `pnpm install` in site/deploy first.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createServer } from "node:http";
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { after, before, beforeEach, test } from "node:test";

const HERE = join(dirname(fileURLToPath(import.meta.url)), "..");
const ACCOUNT = "0123456789abcdef0123456789abcdef";
const HOST_TOKEN = "fake-host-token-for-tests";
const GITHUB_TOKEN = "fake-github-token-for-tests";
const COMMIT = "e".repeat(40);
const NEWER = "f".repeat(40);
const OLD_VERSION = "11111111-1111-4111-8111-111111111111";
const NEW_VERSION = "22222222-2222-4222-8222-222222222222";

const WORKER = `/client/v4/accounts/${ACCOUNT}/workers/scripts/nakkash-site`;
const SERVICE = `/client/v4/accounts/${ACCOUNT}/workers/services/nakkash-site`;
// The asset upload authorises with the session's own short-lived token, not the deploy token.
const ASSETS_UPLOAD = `/client/v4/accounts/${ACCOUNT}/workers/assets/upload`;
const HEAD = "/github/repos/owner/repo/branches/development";
/** Every path of the host the deploy may reach: the one Worker's own endpoints. */
const ALLOWED = (path) => path.startsWith(`${WORKER}/`) || path === SERVICE || path === ASSETS_UPLOAD;

// What the stand-in holds: the Worker's one deployment, the branch's head, and what happens to it during an upload.
let deployment, head, duringUpload, seen;
const reply = (res, result, status = 200) =>
  res.writeHead(status, { "content-type": "application/json" }).end(JSON.stringify({ success: status < 400, errors: [], messages: [], result }));
const server = createServer(async (req, res) => {
  const chunks = [];
  for await (const c of req) chunks.push(c);
  const body = Buffer.concat(chunks).toString("utf8");
  const p = new URL(req.url, "http://x").pathname;
  const at = `${req.method} ${p}`;
  seen.push({ at, path: p, headers: JSON.stringify(req.headers), auth: req.headers.authorization ?? "" });
  if (at === `GET ${HEAD}`) {
    if (!head) return res.writeHead(503).end();
    return res.writeHead(200, { "content-type": "application/json" }).end(JSON.stringify({ commit: { sha: head } }));
  }
  if (at === `GET ${SERVICE}`) {
    const script = { id: "nakkash-site", tag: "worker-tag", tags: [], last_deployed_from: "wrangler" };
    return reply(res, { id: "nakkash-site", default_environment: { environment: "production", script } });
  }
  if (at === `GET ${WORKER}/deployments`) return reply(res, { deployments: [deployment] });
  if (at === `POST ${WORKER}/deployments`) {
    deployment = { ...deployment, id: "d2", ...JSON.parse(body) };
    return reply(res, deployment);
  }
  if (at === `POST ${WORKER}/assets-upload-session`) {
    return reply(res, { jwt: "upload-session", buckets: [Object.values(JSON.parse(body).manifest).map((f) => f.hash)] });
  }
  if (at === `POST ${ASSETS_UPLOAD}`) return reply(res, { jwt: "assets-done" }, 201);
  if (at === `POST ${WORKER}/versions`) {
    duringUpload();
    return reply(res, { id: NEW_VERSION, number: 2, metadata: { has_preview: false }, startup_time_ms: 1 });
  }
  const version = new RegExp(`^GET ${WORKER}/versions/([0-9a-f-]{36})$`).exec(at);
  if (version) {
    return reply(res, {
      id: version[1],
      number: version[1] === NEW_VERSION ? 2 : 1,
      metadata: { created_on: new Date().toISOString(), author_email: "ci@example.test", source: "wrangler" },
      annotations: {},
      resources: { script: { handlers: ["fetch"] }, script_runtime: { compatibility_date: "2026-04-01", usage_model: "standard" }, bindings: [] },
    });
  }
  if (p === `${WORKER}/script-settings` || p === `${WORKER}/settings`) return reply(res, { logpush: false, tail_consumers: null, observability: null });
  reply(res, null, 404);
});

const HOME =
  '<html><head><meta property="og:image" content="https://site.test/media/og.jpg?v=1"><link rel="icon" href="/favicon.ico?v=1">' +
  '<link rel="apple-touch-icon" href="/apple-touch-icon.png"><link rel="manifest" href="/site.webmanifest"></head><body><h1>home</h1></body></html>';
let root, deploy, dist;
before(async () => {
  await new Promise((r) => server.listen(0, "127.0.0.1", r));
  // This folder's files beside a small built site, as the publish job lays them out.
  root = mkdtempSync(join(realpathSync(tmpdir()), "publish-"));
  deploy = join(root, "site", "deploy");
  dist = join(root, "site", "dist");
  mkdirSync(deploy, { recursive: true });
  mkdirSync(join(dist, "media"), { recursive: true });
  for (const f of ["package.json", "wrangler.jsonc", "range.js", "gate.mjs", "publish.mjs", "rollback.mjs"]) copyFileSync(join(HERE, f), join(deploy, f));
  symlinkSync(join(HERE, "node_modules"), join(deploy, "node_modules"));
  writeFileSync(join(dist, "index.html"), HOME);
  writeFileSync(join(dist, "404.html"), "<h1>not here</h1>");
  writeFileSync(join(dist, "media", "og.jpg"), Buffer.from([0xff, 0xd8, 0xff, 0xd9]));
  for (const f of ["favicon.ico", "apple-touch-icon.png", "site.webmanifest"]) writeFileSync(join(dist, f), f);
  writeFileSync(join(dist, "media", "f.mp4"), Buffer.alloc(1000, 7));
  writeFileSync(join(dist, "release.json"), JSON.stringify({ commit: COMMIT }));
});
after(() => {
  server.close();
  rmSync(root, { recursive: true, force: true });
});
beforeEach(() => {
  seen = [];
  head = COMMIT;
  duringUpload = () => {};
  deployment = {
    id: "d1",
    created_on: new Date().toISOString(),
    source: "wrangler",
    strategy: "percentage",
    author_email: "ci@example.test",
    versions: [{ version_id: OLD_VERSION, percentage: 100 }],
    annotations: { "workers/message": `development ${"d".repeat(40)}` },
  };
});

/** Runs a script as the job does, with nothing of this machine's environment but PATH, and checks no token shows. */
async function run(script, { args = [], env = {} } = {}) {
  const api = `http://127.0.0.1:${server.address().port}`;
  const output = join(root, "github-output");
  writeFileSync(output, "");
  const child = spawn(process.execPath, [script, ...args], {
    cwd: deploy,
    env: {
      PATH: process.env.PATH,
      HOME: root,
      TMPDIR: root,
      CI: "true",
      CLOUDFLARE_API_BASE_URL: `${api}/client/v4`,
      CLOUDFLARE_API_TOKEN: HOST_TOKEN,
      CLOUDFLARE_ACCOUNT_ID: ACCOUNT,
      GITHUB_API_URL: `${api}/github`,
      GITHUB_REPOSITORY: "owner/repo",
      GITHUB_REF: "refs/heads/development",
      GITHUB_OUTPUT: output,
      GH_TOKEN: GITHUB_TOKEN,
      COMMIT,
      ...env,
    },
  });
  let log = "";
  for (const s of [child.stdout, child.stderr]) s.setEncoding("utf8").on("data", (d) => (log += d));
  const code = await new Promise((r) => child.on("close", r));
  const written = readFileSync(output, "utf8");
  for (const token of [HOST_TOKEN, GITHUB_TOKEN]) assert.ok(!(log + written).includes(token), `${token} in the output`);
  return { code, log, outputs: Object.fromEntries(written.split("\n").filter(Boolean).map((l) => l.split("="))) };
}
const requests = () => seen.map((s) => s.at);
const changes = () => requests().filter((at) => !at.startsWith("GET "));

test("publish uploads a version and moves all traffic to it, through the Worker's own endpoints only", async () => {
  const r = await run("publish.mjs");
  assert.equal(r.code, 0, r.log);
  assert.deepEqual(r.outputs, { result: "published", version_id: NEW_VERSION, previous_version_id: OLD_VERSION });
  assert.deepEqual(deployment.versions, [{ version_id: NEW_VERSION, percentage: 100 }]);
  assert.equal(deployment.annotations["workers/message"], `development ${COMMIT}`);
  assert.deepEqual(requests().filter((at) => at !== `GET ${HEAD}` && !ALLOWED(at.split(" ")[1])), []);
  if (process.env.SHOW_REQUESTS) console.log([...new Set(requests())].join("\n").replaceAll(ACCOUNT, "<account>"));
});

test("the branch is asked again between the upload and the deploy", async () => {
  await run("publish.mjs");
  const order = requests().filter((at) => [`GET ${HEAD}`, `POST ${WORKER}/versions`, `POST ${WORKER}/deployments`].includes(at));
  assert.deepEqual(order, [`GET ${HEAD}`, `POST ${WORKER}/versions`, `GET ${HEAD}`, `POST ${WORKER}/deployments`]);
});

test("the host's token never goes to GitHub, nor GitHub's to the host", async () => {
  await run("publish.mjs");
  for (const s of seen) {
    const want = s.path === HEAD ? GITHUB_TOKEN : s.path === ASSETS_UPLOAD ? "upload-session" : HOST_TOKEN;
    assert.equal(s.auth, `Bearer ${want}`, s.at);
    assert.ok(!s.headers.includes(s.path === HEAD ? HOST_TOKEN : GITHUB_TOKEN), s.at);
  }
});

test("when development moves during the upload, the old version keeps serving", async () => {
  duringUpload = () => (head = NEWER);
  const was = deployment;
  const r = await run("publish.mjs");
  assert.equal(r.code, 0, r.log);
  assert.deepEqual(r.outputs, { result: "stale", head: NEWER, previous_version_id: OLD_VERSION, uploaded_version_id: NEW_VERSION });
  assert.equal(deployment, was);
  assert.ok(requests().includes(`POST ${WORKER}/versions`));
  assert.ok(!requests().includes(`POST ${WORKER}/deployments`));
  assert.match(r.log, /::notice::Not deployed: development is at f{40} now, not e{40}\. Version 1{8}\S+ keeps serving; version 2{8}/);
});

test("when development moved before the upload, nothing is uploaded, by hand either", async () => {
  head = NEWER;
  for (const FORCE of ["false", "true"]) {
    const r = await run("publish.mjs", { env: { FORCE } });
    assert.equal(r.code, 0, r.log);
    assert.deepEqual(r.outputs, { result: "stale", head: NEWER, previous_version_id: OLD_VERSION });
    assert.deepEqual(changes(), []);
  }
});

test("when GitHub does not answer after the upload, the run fails and the old version keeps serving", async () => {
  duringUpload = () => (head = null);
  const r = await run("publish.mjs");
  assert.equal(r.code, 1);
  assert.deepEqual(r.outputs, {});
  assert.match(r.log, /::error::GitHub API .*HTTP 503/);
  assert.ok(!requests().includes(`POST ${WORKER}/deployments`));
});

test("a commit that is already live is published again only by hand", async () => {
  deployment.annotations = { "workers/message": `development ${COMMIT}` };
  const again = await run("publish.mjs");
  assert.deepEqual(again.outputs, { result: "already-live", version_id: OLD_VERSION });
  assert.deepEqual(changes(), []);
  const forced = await run("publish.mjs", { env: { FORCE: "true" } });
  assert.deepEqual(forced.outputs, { result: "published", version_id: NEW_VERSION, previous_version_id: OLD_VERSION });
});

test("publish refuses without its secrets, a full commit id or the build's stamp", async () => {
  for (const [env, want] of [
    [{ COMMIT: "abc" }, /full commit id/],
    [{ CLOUDFLARE_API_TOKEN: "" }, /CLOUDFLARE_API_TOKEN is not set/],
    [{ CLOUDFLARE_ACCOUNT_ID: "" }, /CLOUDFLARE_ACCOUNT_ID is not set/],
    [{ COMMIT: "9".repeat(40) }, /is not for 9{40}/],
    [{ GITHUB_REF: "refs/heads/main" }, /publish runs only on refs\/heads\/development, not refs\/heads\/main/],
    [{ GITHUB_REF: "refs/tags/development" }, /publish runs only on refs\/heads\/development/],
    [{ GITHUB_REF: "" }, /publish runs only on refs\/heads\/development/],
  ]) {
    const r = await run("publish.mjs", { env });
    assert.equal(r.code, 1);
    assert.match(r.log, want);
  }
  assert.deepEqual(seen, []);
});

test("a build without its share card, icons or manifest is never uploaded over the live site", async () => {
  const home = readFileSync(join(dist, "index.html"), "utf8");
  try {
    for (const [page, want] of [
      [home.replace(/<meta property="og:image"[^>]*>/, ""), /names no og:image/],
      [home.replace(/<link rel="icon"[^>]*>/, ""), /names no icon/],
      [home.replace(/<link rel="manifest"[^>]*>/, ""), /names no manifest/],
      [home.replace("/media/og.jpg", "/media/gone.jpg"), /the og:image \/media\/gone\.jpg is not in the build/],
      [home.replace("/apple-touch-icon.png", "/gone.png"), /an apple-touch-icon \/gone\.png is not in the build/],
      [home.replace("/media/og.jpg", "/site.webmanifest"), /is not a JPEG, PNG or WebP image/],
    ]) {
      writeFileSync(join(dist, "index.html"), page);
      const r = await run("publish.mjs");
      assert.equal(r.code, 1, r.log);
      assert.match(r.log, want);
    }
  } finally {
    writeFileSync(join(dist, "index.html"), home);
  }
  assert.deepEqual(seen, [], "nothing asked of the host or GitHub");
});

test("rollback puts the earlier version back, unless a newer deploy went out", async () => {
  deployment.versions = [{ version_id: NEW_VERSION, percentage: 100 }];
  const late = await run("rollback.mjs", { args: ["--from", "33333333-3333-4333-8333-333333333333", "--to", OLD_VERSION, "--reason", "test"] });
  assert.equal(late.code, 1);
  assert.match(late.log, /Nothing changed/);
  assert.deepEqual(changes(), []);
  const r = await run("rollback.mjs", { args: ["--from", NEW_VERSION, "--to", OLD_VERSION, "--reason", "test"] });
  assert.equal(r.code, 0, r.log);
  assert.deepEqual(deployment.versions, [{ version_id: OLD_VERSION, percentage: 100 }]);
  assert.equal(deployment.annotations["workers/message"], "test");
});
