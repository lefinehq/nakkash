// site-deploy.yml as GitHub runs it (tests/github-model.mjs), in a repository whose default branch is `main` and whose
// environment `nakkash-production` admits only `development`: the end of each run of CI and Site starts the copy on
// `main`, whose dispatch job starts the copy on `development`, whose gate, build and publish deploy. Pull requests,
// forks, the merge queue, `main`, tags, failed runs and stale commits never reach publish; only publish sees the
// deploy secrets. Also checks the file itself: permissions per job, pinned actions, no expression inside a script, and
// that the job names the gate requires are CI's.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { beforeEach, test } from "node:test";
import { parse } from "yaml";
import { BRANCH, CI_FILE, PUSH_CI_JOBS, REQUIRED_CI_JOBS, SITE_FILE, SKIPPABLE_CI_JOBS, dispatchRequest, pushRun, shouldDispatch, verdict } from "../gate.mjs";
import { dispatchInputs, expression, runJobs, truthy, workflowRunStarts } from "./github-model.mjs";

const WORKFLOWS = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "..", ".github", "workflows");
const read = (file) => readFileSync(join(WORKFLOWS, file), "utf8");
const deploy = parse(read("site-deploy.yml"));
const ci = parse(read(CI_FILE));
const site = parse(read(SITE_FILE));

const REPO = "owner/nakkash";
const SHA = "a".repeat(40);
const NEWER = "b".repeat(40);
const MAIN_SHA = "c".repeat(40);
const ENVIRONMENTS = {
  "nakkash-production": { branches: ["development"], secrets: { CLOUDFLARE_API_TOKEN: "host-token", CLOUDFLARE_ACCOUNT_ID: "account" } },
};
const REPOSITORY_SECRETS = { TG_BOT_TOKEN: "telegram" };

// --- A repository: development's head, the runs of CI and Site, and what got dispatched and published. -------------

let head, runs, ciJobs, dispatched, published, ranOn;
beforeEach(() => {
  head = SHA;
  runs = [];
  ciJobs = [...REQUIRED_CI_JOBS, ...PUSH_CI_JOBS, ...SKIPPABLE_CI_JOBS].map((name) => ({ name, conclusion: SKIPPABLE_CI_JOBS.includes(name) ? "skipped" : "success" }));
  dispatched = [];
  published = [];
  ranOn = [];
});

let nextId = 1;
/** A finished run of CI or Site, as the workflow_run event and the runs API both describe it. */
function finish(name, over = {}) {
  const r = {
    id: nextId++,
    run_number: nextId,
    run_attempt: 1,
    name,
    event: "push",
    head_branch: BRANCH,
    head_sha: SHA,
    head_repository: { full_name: REPO },
    repository: { full_name: REPO },
    status: "completed",
    conclusion: "success",
    updated_at: new Date(Date.UTC(2026, 11, 21, 10, 0, nextId)).toISOString(),
    html_url: `https://example.test/runs/${nextId}`,
    ...over,
  };
  runs.push(r);
  return r;
}
const newest = (name, sha) => pushRun(runs.filter((r) => r.name === name), { sha, repository: REPO });

/** What each job of site-deploy.yml does, given its evaluated environment: gate.mjs's rules, against `runs` and `head`. */
const hooks = {
  dispatch({ env, secrets, github }) {
    ranOn.push(["dispatch", github.ref]);
    assert.equal(env.CLOUDFLARE_API_TOKEN, undefined);
    assert.ok(!("CLOUDFLARE_API_TOKEN" in secrets), "the dispatch job sees no deploy secret");
    const trigger = { id: Number(env.TRIGGER_RUN_ID), sha: env.TRIGGER_SHA };
    const d = shouldDispatch({ trigger, head, ci: newest("CI", trigger.sha), ciJobs, site: newest("Site", trigger.sha) });
    if (d.dispatch) dispatched.push(dispatchRequest(head));
    return { result: "success", why: d.reason };
  },
  gate({ env, github }) {
    ranOn.push(["gate", github.ref]);
    const v = verdict({
      ref: github.ref,
      runSha: github.sha,
      want: env.WANT_SHA,
      trigger: env.TRIGGER,
      force: env.FORCE === "true",
      head,
      ci: newest("CI", github.sha),
      ciJobs,
      site: newest("Site", github.sha),
    });
    return { result: v.fail ? "failure" : "success", steps: { gate: { outputs: { ready: String(v.ready), sha: v.sha, force: String(v.force) } } }, why: v.reason };
  },
  build({ env, secrets, github }) {
    ranOn.push(["build", github.ref]);
    assert.ok(!("CLOUDFLARE_API_TOKEN" in secrets), "the build sees no deploy secret");
    assert.equal(env.COMMIT, github.sha);
    return { result: "success" };
  },
  publish({ env, github }) {
    ranOn.push(["publish", github.ref]);
    published.push({ commit: env.COMMIT, ref: github.ref, force: env.FORCE, token: env.CLOUDFLARE_API_TOKEN });
    return { result: "success" };
  },
};

/** The copy on `development` started for `request` (a dispatch), as GitHub starts it: the branch's head now, typed inputs. */
function onDispatch(request) {
  const ref = request.ref.startsWith("refs/") ? request.ref : `refs/heads/${request.ref}`;
  const sha = ref === `refs/heads/${BRANCH}` ? head : MAIN_SHA;
  const inputs = dispatchInputs(deploy, request.inputs);
  return runJobs(deploy, {
    github: { event_name: "workflow_dispatch", ref, sha, repository: REPO, event: { inputs } },
    inputs,
    environments: ENVIRONMENTS,
    repositorySecrets: REPOSITORY_SECRETS,
    hooks,
  });
}

/** The end of `run`: the copy on the default branch starts, if its filters take the run, with `main` as its ref. */
function onRunEnd(run) {
  if (!workflowRunStarts(deploy, run)) return null;
  const jobs = runJobs(deploy, {
    github: { event_name: "workflow_run", ref: "refs/heads/main", sha: MAIN_SHA, repository: REPO, event: { workflow_run: run } },
    environments: ENVIRONMENTS,
    repositorySecrets: REPOSITORY_SECRETS,
    hooks,
  });
  // Main's copy never builds or publishes, whatever it is asked.
  for (const id of ["gate", "build", "publish"]) assert.equal(jobs[id].result, "skipped", `${id} on main: ${jobs[id].why}`);
  // Each dispatch starts the copy on development.
  const deploys = dispatched.splice(0).map(onDispatch);
  return { jobs, deploys };
}

// --- The flow ------------------------------------------------------------------------------------------------------

test("a push to development whose CI and Site pass deploys once, from development, with the secrets only in publish", () => {
  const a = onRunEnd(finish("Site"));
  assert.equal(a.jobs.dispatch.result, "success");
  assert.match(a.jobs.dispatch.why, /CI has no push run/);
  assert.deepEqual(a.deploys, []);
  const b = onRunEnd(finish("CI"));
  assert.equal(b.deploys.length, 1);
  const [jobs] = b.deploys;
  assert.equal(jobs.dispatch.result, "skipped");
  assert.deepEqual([jobs.gate.result, jobs.build.result, jobs.publish.result], ["success", "success", "success"]);
  assert.deepEqual(published, [{ commit: SHA, ref: "refs/heads/development", force: "false", token: "host-token" }]);
  assert.deepEqual(ranOn, [
    ["dispatch", "refs/heads/main"],
    ["dispatch", "refs/heads/main"],
    ["gate", "refs/heads/development"],
    ["build", "refs/heads/development"],
    ["publish", "refs/heads/development"],
  ]);
});

test("the end of the earlier run, delivered after the later one ended, does not deploy twice", () => {
  const s = finish("Site");
  const c = finish("CI");
  assert.equal(onRunEnd(c).deploys.length, 1);
  assert.equal(onRunEnd(s).deploys.length, 0);
  assert.equal(published.length, 1);
});

for (const [what, over] of [
  ["a pull request from this repository", { event: "pull_request" }],
  ["a pull request from a fork whose branch is called development", { event: "pull_request", head_repository: { full_name: "fork/nakkash" } }],
  ["a push in a fork", { head_repository: { full_name: "fork/nakkash" } }],
  ["the merge queue", { event: "merge_group", head_branch: "gh-readonly-queue/development/pr-9-aaaa" }],
  ["a push to main", { head_branch: "main" }],
  ["a tag", { head_branch: "v1.0.0" }],
  ["a run started by hand", { event: "workflow_dispatch" }],
  ["a failed run", { conclusion: "failure" }],
  ["a cancelled run", { conclusion: "cancelled" }],
  ["a run that timed out", { conclusion: "timed_out" }],
]) {
  test(`${what} deploys nothing`, () => {
    finish("Site", over);
    const r = onRunEnd(finish("CI", over));
    if (r) assert.equal(r.jobs.dispatch.result, "skipped", r.jobs.dispatch.why);
    assert.deepEqual(published, []);
  });
}

test("when development moved on, the older commit's runs deploy nothing and the newer one's do", () => {
  finish("Site");
  head = NEWER;
  assert.deepEqual(onRunEnd(finish("CI")).deploys, []);
  finish("Site", { head_sha: NEWER });
  onRunEnd(finish("CI", { head_sha: NEWER }));
  assert.deepEqual(published.map((p) => p.commit), [NEWER]);
});

test("a dispatch for a commit development has since left stops at the gate without failing", () => {
  finish("Site");
  finish("CI");
  head = NEWER;
  const jobs = onDispatch(dispatchRequest(SHA));
  assert.equal(jobs.gate.result, "success");
  assert.match(jobs.gate.why, /asked for a{40}, but development was at b{40}/);
  assert.deepEqual([jobs.build.result, jobs.publish.result], ["skipped", "skipped"]);
});

test("a failed coverage holds the deploy, even with CI's other jobs green", () => {
  ciJobs = ciJobs.map((j) => (j.name === "coverage" ? { ...j, conclusion: "failure" } : j));
  finish("Site");
  onRunEnd(finish("CI"));
  assert.deepEqual(published, []);
});

test("by hand on development: the head goes out if it passed, forced only when asked", () => {
  finish("Site");
  finish("CI");
  head = SHA;
  const plain = onDispatch({ ref: "development", inputs: {} });
  assert.equal(plain.publish.result, "success");
  const forced = onDispatch({ ref: "development", inputs: { force: true } });
  assert.equal(forced.publish.result, "success");
  assert.deepEqual(published.map((p) => p.force), ["false", "true"]);
  // The automatic trigger never forces, whatever else is sent.
  onDispatch({ ref: "development", inputs: { sha: SHA, trigger: "checks-passed", force: true } });
  assert.equal(published.at(-1).force, "false");
});

test("by hand on main or a tag: the gate fails, nothing builds or publishes", () => {
  for (const ref of ["main", "refs/tags/v1.0.0"]) {
    const jobs = onDispatch({ ref, inputs: {} });
    assert.equal(jobs.gate.result, "failure", ref);
    assert.deepEqual([jobs.build.result, jobs.publish.result], ["skipped", "skipped"], ref);
  }
  assert.deepEqual(published, []);
});

test("even with its if taken away, publish off development is refused by the environment, secrets unseen", () => {
  const open = structuredClone(deploy);
  for (const id of ["gate", "build", "publish"]) delete open.jobs[id].if;
  open.jobs.build.needs = [];
  open.jobs.publish.needs = [];
  for (const [event_name, ref] of [["workflow_run", "refs/heads/main"], ["workflow_dispatch", "refs/heads/main"], ["pull_request", "refs/pull/9/merge"]]) {
    const jobs = runJobs(open, {
      github: { event_name, ref, sha: MAIN_SHA, repository: REPO, event: { workflow_run: finish("CI") } },
      environments: ENVIRONMENTS,
      repositorySecrets: REPOSITORY_SECRETS,
      hooks: { ...hooks, dispatch: () => ({ result: "skipped" }), build: () => ({ result: "success" }) },
    });
    assert.equal(jobs.publish.result, "failure", ref);
    assert.match(jobs.publish.why, /does not admit/);
  }
  assert.deepEqual(published, []);
});

test("a choice that is not an option, or an input that does not exist, is refused by GitHub", () => {
  assert.throws(() => dispatchInputs(deploy, { trigger: "push" }), /422/);
  assert.throws(() => dispatchInputs(deploy, { ref: "main" }), /422/);
  assert.deepEqual(dispatchInputs(deploy, {}), { sha: "", force: false, trigger: "by-hand" });
  assert.deepEqual(dispatchInputs(deploy, dispatchRequest(SHA).inputs), { sha: SHA, force: false, trigger: "checks-passed" });
});

// --- The file ------------------------------------------------------------------------------------------------------

const jobsOf = (wf) => Object.entries(wf.jobs);
const stepsText = (job) => JSON.stringify(job);

test("the workflow grants nothing by default, and each job only what it uses", () => {
  assert.deepEqual(deploy.permissions, {});
  assert.deepEqual(
    Object.fromEntries(jobsOf(deploy).map(([id, j]) => [id, j.permissions])),
    {
      dispatch: { actions: "write", contents: "read" },
      gate: { actions: "read", contents: "read" },
      build: { contents: "read" },
      publish: { contents: "read" },
    },
  );
});

test("only publish names a secret, and it runs in the environment, one deploy at a time, never cancelled", () => {
  for (const [id, job] of jobsOf(deploy)) {
    const names = [...stepsText(job).matchAll(/secrets\.([A-Z_]+)/g)].map((m) => m[1]);
    if (id === "publish") assert.deepEqual([...new Set(names)].sort(), ["CLOUDFLARE_ACCOUNT_ID", "CLOUDFLARE_API_TOKEN"]);
    else assert.deepEqual(names, [], id);
    assert.ok(!/secrets:\s*inherit/.test(stepsText(job)), id);
  }
  assert.deepEqual(deploy.jobs.publish.environment, { name: "nakkash-production", url: "https://nakkash.lefine.ai" });
  assert.deepEqual(deploy.jobs.publish.concurrency, { group: "nakkash-site-production", "cancel-in-progress": false });
});

test("the dispatch job checks out only site/deploy of main itself and builds, downloads and deploys nothing", () => {
  const steps = deploy.jobs.dispatch.steps;
  const checkout = steps.find((s) => s.uses?.startsWith("actions/checkout@"));
  assert.deepEqual(checkout.with, { "persist-credentials": false, "sparse-checkout": "site/deploy" });
  assert.ok(steps.every((s) => !/download-artifact|upload-artifact|pnpm|wrangler/.test(JSON.stringify(s))));
  assert.equal(steps.at(-1).run, "node site/deploy/gate.mjs dispatch");
  assert.equal(deploy.jobs.dispatch.environment, undefined);
});

test("publish installs only the deploy tooling, without its scripts, from the commit the gate named", () => {
  const steps = deploy.jobs.publish.steps;
  const checkout = steps.find((s) => s.uses?.startsWith("actions/checkout@"));
  assert.deepEqual(checkout.with, { ref: "${{ needs.gate.outputs.sha }}", "persist-credentials": false, "sparse-checkout": "site/deploy" });
  assert.ok(steps.some((s) => s.run === "pnpm install --frozen-lockfile --ignore-scripts"));
  assert.equal(steps.find((s) => s.id === "publish").env.FORCE, "${{ needs.gate.outputs.force }}");
});

test("every action is pinned to a commit, and no expression is spliced into a script", () => {
  for (const [id, job] of jobsOf(deploy)) {
    for (const step of job.steps) {
      if (step.uses) assert.match(step.uses, /^[\w.-]+\/[\w.-]+@[0-9a-f]{40}$/, `${id}: ${step.uses}`);
      if (step.run) assert.ok(!step.run.includes("${{"), `${id}: ${step.run}`);
    }
  }
});

test("the dispatch and the gate run on the triggers they are for, and the gate's job ifs read as meant", () => {
  const at = (event_name, ref, extra = {}) => ({ github: { event_name, ref, repository: REPO, event: extra }, needs: {} });
  const run = { event: "push", conclusion: "success", head_branch: BRANCH, head_repository: { full_name: REPO } };
  assert.equal(truthy(expression(deploy.jobs.dispatch.if, at("workflow_run", "refs/heads/main", { workflow_run: run }))), true);
  // GitHub compares strings without case: the gate.mjs rules, which compare exactly, still stop a `Development` branch.
  assert.equal(truthy(expression(deploy.jobs.dispatch.if, at("workflow_run", "refs/heads/main", { workflow_run: { ...run, head_branch: "Development" } }))), true);
  assert.equal(pushRun([{ ...run, head_branch: "Development", head_sha: SHA, run_number: 1 }], { sha: SHA, repository: REPO }), null);
  assert.equal(truthy(expression(deploy.jobs.dispatch.if, at("workflow_dispatch", "refs/heads/development"))), false);
  assert.equal(truthy(expression(deploy.jobs.gate.if, at("workflow_dispatch", "refs/heads/main"))), true);
  assert.equal(truthy(expression(deploy.jobs.gate.if, at("workflow_run", "refs/heads/main"))), false);
  // Build and publish each ask for development themselves, besides the gate's verdict and the environment.
  for (const id of ["build", "publish"]) {
    const ready = { gate: { result: "success", outputs: { ready: "true" } } };
    for (const [ref, want] of [["refs/heads/development", true], ["refs/heads/main", false], ["refs/tags/development", false]]) {
      assert.equal(truthy(expression(deploy.jobs[id].if, { ...at("workflow_dispatch", ref), needs: ready })), want, `${id} on ${ref}`);
    }
    assert.equal(truthy(expression(deploy.jobs[id].if, { ...at("workflow_dispatch", "refs/heads/development"), needs: { gate: { outputs: { ready: "false" } } } })), false);
  }
});

test("CI and Site keep their names, and the jobs the gate requires are CI's, on a push and in the queue", () => {
  assert.equal(ci.name, "CI");
  assert.equal(site.name, "Site");
  assert.deepEqual(deploy.on.workflow_run.workflows, [ci.name, site.name]);
  assert.deepEqual(deploy.on.workflow_run.branches, [BRANCH]);
  const runsOn = (event_name) =>
    jobsOf(ci)
      .filter(([, j]) => j.if === undefined || truthy(expression(j.if, { github: { event_name }, needs: {} })))
      .map(([id, j]) => j.name ?? id);
  const push = runsOn("push");
  const queue = runsOn("merge_group");
  for (const name of [...REQUIRED_CI_JOBS, ...PUSH_CI_JOBS]) assert.ok(push.includes(name), `${name} runs on a push`);
  for (const name of REQUIRED_CI_JOBS) assert.ok(queue.includes(name), `${name} runs in the merge queue`);
  for (const name of SKIPPABLE_CI_JOBS) assert.ok(!push.includes(name) && queue.includes(name), `${name} runs only in the queue`);
  assert.ok(ci.on.merge_group !== undefined, "CI still runs in the merge queue");
  assert.deepEqual(site.on.push.branches, ["main", "development"]);
});

test("the failure notice covers the deploy", () => {
  const notify = parse(read("ci-failure-notify.yml"));
  assert.ok(notify.on.workflow_run.workflows.includes(deploy.name));
});
