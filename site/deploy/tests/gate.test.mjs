// gate.mjs: which commits may go to production.
import assert from "node:assert/strict";
import { test } from "node:test";
import { decide, owner, preflight, pushRun, REQUIRED_CI_JOBS, shouldDispatch, verdict } from "../gate.mjs";

const REPO = "owner/repo";
const SHA = "a".repeat(40);
const OLD = "b".repeat(40);

const run = (over = {}) => ({
  id: 1,
  run_number: 10,
  run_attempt: 1,
  event: "push",
  head_branch: "development",
  head_sha: SHA,
  head_repository: { full_name: REPO },
  status: "completed",
  conclusion: "success",
  html_url: "https://example.test/run",
  ...over,
});
const jobs = (over = {}) =>
  [...REQUIRED_CI_JOBS, "fmt", "coverage"].map((name) => ({
    name,
    conclusion: name in over ? over[name] : name === "fmt" ? "skipped" : "success",
    html_url: `https://example.test/${name}`,
  }));
const green = (over = {}) => ({ sha: SHA, head: SHA, ci: run(), ciJobs: jobs(), site: run({ id: 2 }), ...over });

test("a head whose push runs passed is ready", () => {
  const v = decide(green());
  assert.equal(v.ready, true, v.reason);
});

test("fmt may be skipped or pass, not fail", () => {
  assert.equal(decide(green({ ciJobs: jobs({ fmt: "skipped" }) })).ready, true);
  assert.equal(decide(green({ ciJobs: jobs({ fmt: "success" }) })).ready, true);
  assert.equal(decide(green({ ciJobs: jobs({ fmt: "failure" }) })).ready, false);
});

// The four required jobs can all pass in a CI run that did not: `coverage` is not one of them, and a run can be
// cancelled after they finish.
test("a CI run that failed holds the deploy, its required jobs green or not", () => {
  const v = decide(green({ ci: run({ conclusion: "failure" }), ciJobs: jobs({ coverage: "failure" }) }));
  assert.equal(v.ready, false);
  assert.match(v.reason, /CI ended failure/);
});

test("only success will do, for CI and for Site", () => {
  const others = ["failure", "cancelled", "skipped", "neutral", "timed_out", "action_required", "stale", "startup_failure", null, undefined];
  for (const [key, name] of [["ci", "CI"], ["site", "Site"]]) {
    for (const conclusion of others) {
      const v = decide(green({ [key]: run({ conclusion }) }));
      assert.equal(v.ready, false, `${name} ${conclusion}`);
      assert.match(v.reason, new RegExp(`^${name} ended ${conclusion ?? "without a conclusion"} `));
    }
  }
});

test("a commit that is no longer the head is not deployed", () => {
  const v = decide(green({ head: OLD }));
  assert.equal(v.ready, false);
  assert.match(v.reason, /development is at b{40}/);
});

test("a missing or running run holds the deploy", () => {
  assert.match(decide(green({ site: null })).reason, /Site has no push run/);
  assert.match(decide(green({ ci: null })).reason, /CI has no push run/);
  assert.match(decide(green({ ci: run({ status: "in_progress", conclusion: null }) })).reason, /CI is still in_progress/);
  assert.match(decide(green({ site: run({ status: "queued", conclusion: null }) })).reason, /Site is still queued/);
});

test("every required CI job must have passed", () => {
  for (const name of REQUIRED_CI_JOBS) {
    for (const conclusion of ["failure", "cancelled", "skipped", null]) {
      const v = decide(green({ ciJobs: jobs({ [name]: conclusion }) }));
      assert.equal(v.ready, false, `${name} ${conclusion}`);
    }
    const v = decide(green({ ciJobs: jobs().filter((j) => j.name !== name) }));
    assert.match(v.reason, new RegExp(`no job "${name.replace(/[()]/g, "\\$&")}"`));
  }
});

test("only a push to development from this repository, for this commit, counts", () => {
  const ok = run({ run_number: 5 });
  const others = [
    run({ run_number: 9, event: "pull_request" }),
    run({ run_number: 9, event: "merge_group" }),
    run({ run_number: 9, event: "workflow_dispatch" }),
    run({ run_number: 9, head_branch: "main" }),
    run({ run_number: 9, head_sha: OLD }),
    run({ run_number: 9, head_repository: { full_name: "fork/repo" } }),
  ];
  assert.equal(pushRun([...others, ok], { sha: SHA, repository: REPO }), ok);
  assert.equal(pushRun(others, { sha: SHA, repository: REPO }), null);
});

test("the newest push run counts, its latest attempt first", () => {
  const older = run({ run_number: 5, conclusion: "success" });
  const newer = run({ run_number: 6, conclusion: "failure" });
  const pick = pushRun([older, newer], { sha: SHA, repository: REPO });
  assert.equal(pick, newer);
  assert.equal(decide(green({ site: pick })).ready, false);
  const retried = run({ run_number: 6, run_attempt: 2, conclusion: "success" });
  assert.equal(pushRun([newer, retried], { sha: SHA, repository: REPO }), retried);
});

test("a malformed commit id is refused", () => {
  assert.equal(decide(green({ sha: "abc", head: "abc" })).ready, false);
});

test("coverage must be there and have passed, like the four the queue requires", () => {
  for (const conclusion of ["failure", "cancelled", "skipped", null]) {
    assert.equal(decide(green({ ciJobs: jobs({ coverage: conclusion }) })).ready, false, `coverage ${conclusion}`);
  }
  assert.match(decide(green({ ciJobs: jobs().filter((j) => j.name !== "coverage") })).reason, /no job "coverage"/);
});

// The dispatch: each end of a push run of CI or Site asks, and only the end of the later of the two starts the deploy.
const T0 = "2026-12-21T10:00:00Z";
const T1 = "2026-12-21T10:05:00Z";
const both = (ciAt, siteAt, over = {}) => ({
  head: SHA,
  ci: run({ id: 1, updated_at: ciAt }),
  ciJobs: jobs(),
  site: run({ id: 2, updated_at: siteAt }),
  ...over,
});

test("of two passed runs, only the end of the later one dispatches", () => {
  const s = both(T0, T1);
  assert.equal(shouldDispatch({ ...s, trigger: { id: 2, sha: SHA } }).dispatch, true);
  const early = shouldDispatch({ ...s, trigger: { id: 1, sha: SHA } });
  assert.equal(early.dispatch, false);
  assert.match(early.reason, /finished later/);
  const r = both(T1, T0);
  assert.equal(shouldDispatch({ ...r, trigger: { id: 1, sha: SHA } }).dispatch, true);
  assert.equal(shouldDispatch({ ...r, trigger: { id: 2, sha: SHA } }).dispatch, false);
});

test("two runs that ended at the same moment dispatch once, from CI", () => {
  const s = both(T0, T0);
  assert.equal(owner(s).id, 1);
  const dispatched = [1, 2].filter((id) => shouldDispatch({ ...s, trigger: { id, sha: SHA } }).dispatch);
  assert.deepEqual(dispatched, [1]);
});

test("the first run to end does not dispatch while the other is still going", () => {
  const s = both(T0, T1, { site: run({ id: 2, status: "in_progress", conclusion: null, updated_at: T1 }) });
  const d = shouldDispatch({ ...s, trigger: { id: 1, sha: SHA } });
  assert.equal(d.dispatch, false);
  assert.match(d.reason, /Site is still in_progress/);
});

test("a failed run, a stale commit or an older run of the commit dispatches nothing", () => {
  const failed = both(T0, T1, { ci: run({ id: 1, conclusion: "failure", updated_at: T0 }) });
  assert.equal(shouldDispatch({ ...failed, trigger: { id: 2, sha: SHA } }).dispatch, false);
  const coverage = both(T0, T1, { ciJobs: jobs({ coverage: "failure" }) });
  assert.equal(shouldDispatch({ ...coverage, trigger: { id: 2, sha: SHA } }).dispatch, false);
  const stale = shouldDispatch({ ...both(T0, T1), head: OLD, trigger: { id: 2, sha: SHA } });
  assert.equal(stale.dispatch, false);
  assert.match(stale.reason, /development is at b{40}/);
  const older = shouldDispatch({ ...both(T0, T1), trigger: { id: 7, sha: SHA } });
  assert.equal(older.dispatch, false);
  assert.match(older.reason, /not the newest push run/);
});

test("a re-run that passes later dispatches from its own end", () => {
  // CI failed first; its second attempt ends after Site.
  const s = both("2026-12-21T11:00:00Z", T1, { ci: run({ id: 1, run_attempt: 2, updated_at: "2026-12-21T11:00:00Z" }) });
  assert.equal(shouldDispatch({ ...s, trigger: { id: 1, sha: SHA } }).dispatch, true);
  assert.equal(shouldDispatch({ ...s, trigger: { id: 2, sha: SHA } }).dispatch, false);
});

// The deploy run on development.
const gate = (over = {}) =>
  verdict({ ref: "refs/heads/development", runSha: SHA, want: SHA, trigger: "checks-passed", force: false, ...green(), ...over });

test("a dispatched run for the head that passed is ready, and never forced", () => {
  assert.deepEqual(gate(), { ready: true, reason: gate().reason, sha: SHA, force: false, fail: false });
  assert.equal(gate({ force: true }).force, false);
});

test("by hand, force counts, and the head is the commit when none is named", () => {
  const v = gate({ trigger: "by-hand", want: "", force: true });
  assert.equal(v.ready, true);
  assert.equal(v.force, true);
  assert.equal(v.sha, SHA);
  assert.equal(gate({ trigger: "by-hand", want: "" }).force, false);
});

test("only refs/heads/development publishes: main, a tag or a pull request fail before GitHub is asked", () => {
  for (const ref of ["refs/heads/main", "refs/tags/development", "refs/pull/1/merge", "refs/heads/Development", "refs/heads/gh-readonly-queue/development/pr-1", undefined]) {
    for (const trigger of ["by-hand", "checks-passed"]) {
      const v = preflight({ ref, runSha: SHA, want: "", trigger });
      assert.equal(v.ready, false, ref);
      assert.equal(v.fail, true, ref);
      assert.deepEqual(gate({ ref, trigger }), v);
    }
  }
});

test("a run that checked out another commit than the one asked for does not go on", () => {
  const dispatched = gate({ runSha: OLD, want: SHA, head: OLD });
  assert.equal(dispatched.ready, false);
  assert.equal(dispatched.fail, false, "a dispatched run just stops: the newer commit's own runs deploy it");
  assert.match(dispatched.reason, /asked for a{40}, but development was at b{40}/);
  assert.equal(gate({ runSha: OLD, want: SHA, head: OLD, trigger: "by-hand" }).fail, true);
  assert.equal(gate({ want: "abc", trigger: "by-hand" }).fail, true);
});

test("not ready fails a run by hand and only stops a dispatched one", () => {
  const site = run({ id: 2, status: "in_progress", conclusion: null });
  assert.deepEqual([gate({ site }).ready, gate({ site }).fail], [false, false]);
  assert.deepEqual([gate({ site, trigger: "by-hand" }).ready, gate({ site, trigger: "by-hand" }).fail], [false, true]);
  assert.equal(gate({ head: OLD }).ready, false);
});

test("an unknown trigger is refused", () => {
  assert.equal(gate({ trigger: "push" }).fail, true);
  assert.equal(gate({ trigger: "" }).ready, false);
});
