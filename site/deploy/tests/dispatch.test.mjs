// gate.mjs run as the workflow runs it, against a stand-in for GitHub's API: `gate.mjs dispatch` from the default
// branch at the end of each push run of CI and Site, and `gate.mjs` in the deploy run on development. Covers the two
// runs ending in either order or together, a failed run and its re-run, a commit the branch moved past, a dry run and
// GitHub not answering. Fake token; nothing leaves the machine.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createServer } from "node:http";
import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { after, before, beforeEach, test } from "node:test";
import { REQUIRED_CI_JOBS } from "../gate.mjs";

const GATE = join(dirname(fileURLToPath(import.meta.url)), "..", "gate.mjs");
const REPO = "owner/repo";
const TOKEN = "fake-github-token-for-tests";
const SHA = "a".repeat(40);
const NEWER = "b".repeat(40);
const CI_ID = 101;
const SITE_ID = 202;

// What the stand-in holds: development's head, the runs by workflow file, CI's jobs, and what was asked of it.
let head, runs, ciJobs, seen, dispatches, down;
const json = (res, body, status = 200) => res.writeHead(status, { "content-type": "application/json" }).end(JSON.stringify(body));
const server = createServer(async (req, res) => {
  const chunks = [];
  for await (const c of req) chunks.push(c);
  const url = new URL(req.url, "http://x");
  seen.push({ at: `${req.method} ${url.pathname}`, auth: req.headers.authorization ?? "", query: url.search });
  if (down) return res.writeHead(502).end();
  if (req.method === "GET" && url.pathname === `/repos/${REPO}/branches/development`) return json(res, { commit: { sha: head } });
  const list = new RegExp(`^/repos/${REPO}/actions/workflows/(ci|site)\\.yml/runs$`).exec(url.pathname);
  if (req.method === "GET" && list) {
    const sha = url.searchParams.get("head_sha");
    return json(res, { workflow_runs: runs[list[1]].filter((r) => r.head_sha === sha) });
  }
  if (req.method === "GET" && url.pathname === `/repos/${REPO}/actions/runs/${CI_ID}/jobs`) return json(res, { jobs: ciJobs });
  if (req.method === "POST" && url.pathname === `/repos/${REPO}/actions/workflows/site-deploy.yml/dispatches`) {
    dispatches.push(JSON.parse(Buffer.concat(chunks).toString("utf8")));
    return res.writeHead(204).end();
  }
  json(res, { message: "Not Found" }, 404);
});

const run = (id, over = {}) => ({
  id,
  run_number: id,
  run_attempt: 1,
  event: "push",
  head_branch: "development",
  head_sha: SHA,
  head_repository: { full_name: REPO },
  status: "completed",
  conclusion: "success",
  updated_at: "2026-12-21T10:00:00Z",
  html_url: `https://example.test/runs/${id}`,
  ...over,
});
const passedJobs = () =>
  [...REQUIRED_CI_JOBS, "coverage", "fmt"].map((name) => ({ name, conclusion: name === "fmt" ? "skipped" : "success", html_url: "https://example.test/j" }));

let root;
before(async () => {
  await new Promise((r) => server.listen(0, "127.0.0.1", r));
  root = mkdtempSync(join(tmpdir(), "dispatch-"));
});
after(() => server.close());
beforeEach(() => {
  head = SHA;
  runs = { ci: [run(CI_ID)], site: [run(SITE_ID)] };
  ciJobs = passedJobs();
  seen = [];
  dispatches = [];
  down = false;
});

/** Runs gate.mjs as a workflow step does, with only PATH of this machine's environment; returns its code, log and outputs. */
async function gate(args, env) {
  const output = join(root, "output");
  writeFileSync(output, "");
  const child = spawn(process.execPath, [GATE, ...args], {
    env: {
      PATH: process.env.PATH,
      GITHUB_API_URL: `http://127.0.0.1:${server.address().port}`,
      GITHUB_REPOSITORY: REPO,
      GITHUB_OUTPUT: output,
      GH_TOKEN: TOKEN,
      ...env,
    },
  });
  let log = "";
  for (const s of [child.stdout, child.stderr]) s.setEncoding("utf8").on("data", (d) => (log += d));
  const code = await new Promise((r) => child.on("close", r));
  assert.ok(!log.includes(TOKEN), "the token in the log");
  const written = readFileSync(output, "utf8");
  return { code, log, outputs: Object.fromEntries(written.split("\n").filter(Boolean).map((l) => l.split("="))) };
}
const dispatch = (id, sha = SHA, env = {}) => gate(["dispatch"], { TRIGGER_RUN_ID: String(id), TRIGGER_SHA: sha, ...env });
const deployRun = (env) => gate([], { GITHUB_REF: "refs/heads/development", GITHUB_SHA: SHA, WANT_SHA: SHA, TRIGGER: "checks-passed", FORCE: "false", ...env });
const WANT = [{ ref: "development", inputs: { sha: SHA, trigger: "checks-passed" } }];

test("CI ends first while Site runs, then Site ends: one dispatch, from Site's end", async () => {
  runs.site = [run(SITE_ID, { status: "in_progress", conclusion: null })];
  const first = await dispatch(CI_ID);
  assert.equal(first.code, 0, first.log);
  assert.match(first.log, /Not dispatched: Site is still in_progress/);
  assert.deepEqual(dispatches, []);
  runs.site = [run(SITE_ID, { updated_at: "2026-12-21T10:07:00Z" })];
  const second = await dispatch(SITE_ID);
  assert.equal(second.code, 0, second.log);
  assert.deepEqual(dispatches, WANT);
  // CI's end, delivered late, sees both finished and leaves it to Site's.
  const late = await dispatch(CI_ID);
  assert.match(late.log, /finished later/);
  assert.deepEqual(dispatches, WANT);
});

test("two runs that end together: both ends see both finished, one dispatches", async () => {
  await Promise.all([dispatch(CI_ID), dispatch(SITE_ID)]);
  assert.deepEqual(dispatches, WANT);
});

test("a failed run dispatches nothing; its passing re-run does", async () => {
  runs.ci = [run(CI_ID, { conclusion: "failure" })];
  ciJobs = passedJobs().map((j) => (j.name === "coverage" ? { ...j, conclusion: "failure" } : j));
  await dispatch(SITE_ID);
  assert.deepEqual(dispatches, []);
  runs.ci = [run(CI_ID, { run_attempt: 2, updated_at: "2026-12-21T11:00:00Z" })];
  ciJobs = passedJobs();
  await dispatch(SITE_ID);
  assert.deepEqual(dispatches, []);
  await dispatch(CI_ID);
  assert.deepEqual(dispatches, WANT);
});

test("the end of a run for a commit the branch moved past asks only for the head and dispatches nothing", async () => {
  head = NEWER;
  const r = await dispatch(SITE_ID);
  assert.equal(r.code, 0, r.log);
  assert.match(r.log, /development is at b{40}/);
  assert.deepEqual(dispatches, []);
  assert.deepEqual(seen.map((s) => s.at), [`GET /repos/${REPO}/branches/development`]);
});

test("pull request, merge queue, fork and other-branch runs of the commit do not count", async () => {
  runs.ci = [
    run(CI_ID, { event: "pull_request" }),
    run(CI_ID + 1, { head_branch: "gh-readonly-queue/development/pr-1-aaaa", event: "merge_group" }),
    run(CI_ID + 2, { head_repository: { full_name: "fork/repo" } }),
    run(CI_ID + 3, { head_branch: "main" }),
  ];
  for (const id of [CI_ID, CI_ID + 1, CI_ID + 2, CI_ID + 3, SITE_ID]) await dispatch(id);
  assert.deepEqual(dispatches, []);
});

test("a dry run says what it would dispatch and dispatches nothing", async () => {
  const r = await dispatch(CI_ID, SHA, { DRY_RUN: "true" });
  assert.equal(r.code, 0, r.log);
  assert.match(r.log, /Dry run: would POST \/repos\/owner\/repo\/actions\/workflows\/site-deploy\.yml\/dispatches \{"ref":"development","inputs":\{"sha":"a{40}","trigger":"checks-passed"\}\}/);
  assert.deepEqual(dispatches, []);
});

test("when GitHub does not answer, the dispatch fails and nothing starts", async () => {
  down = true;
  const r = await dispatch(CI_ID);
  assert.equal(r.code, 1);
  assert.match(r.log, /::error::GitHub API GET .* HTTP 502/);
  assert.deepEqual(dispatches, []);
});

test("the token goes to GitHub only, on every request; the dispatch needs no other secret", async () => {
  await dispatch(CI_ID);
  assert.ok(seen.length >= 4);
  for (const s of seen) assert.equal(s.auth, `Bearer ${TOKEN}`, s.at);
  assert.ok(seen.every((s) => !s.at.startsWith("POST") || s.at.endsWith("/site-deploy.yml/dispatches")));
});

test("the dispatched run goes on for the head that passed, never forced", async () => {
  const r = await deployRun({ FORCE: "true" });
  assert.equal(r.code, 0, r.log);
  assert.deepEqual(r.outputs, { ready: "true", sha: SHA, force: "false" });
});

test("a dispatched run that started after development moved stops without failing", async () => {
  head = NEWER;
  const r = await deployRun({ GITHUB_SHA: NEWER });
  assert.equal(r.code, 0, r.log);
  assert.deepEqual(r.outputs, { ready: "false", sha: NEWER, force: "false" });
  assert.deepEqual(seen, [], "it asks GitHub nothing");
});

test("by hand: forced when asked, failing when not ready, refused off development", async () => {
  const forced = await deployRun({ TRIGGER: "by-hand", WANT_SHA: "", FORCE: "true" });
  assert.deepEqual(forced.outputs, { ready: "true", sha: SHA, force: "true" });
  runs.site = [run(SITE_ID, { conclusion: "cancelled" })];
  const held = await deployRun({ TRIGGER: "by-hand", WANT_SHA: "" });
  assert.equal(held.code, 1);
  assert.match(held.log, /Not ready: Site ended cancelled/);
  seen = [];
  for (const GITHUB_REF of ["refs/heads/main", "refs/tags/v1.0.0"]) {
    const off = await deployRun({ TRIGGER: "by-hand", WANT_SHA: "", GITHUB_REF });
    assert.equal(off.code, 1);
    assert.equal(off.outputs.ready, "false");
  }
  assert.deepEqual(seen, [], "off development it asks GitHub nothing");
});
