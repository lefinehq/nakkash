// Decides whether a commit on `development` may go to production: it must be the branch's head, its push runs of CI and
// Site must each have ended in success on that exact commit, and every CI job the merge queue requires, and coverage,
// must be among the ones that passed. .github/workflows/site-deploy.yml runs it twice:
//
// - `node gate.mjs dispatch`, from the default branch, when a push run of CI or Site on `development` has ended. When
//   both have passed and the commit is still the head, the end of the later of the two starts site-deploy.yml on
//   `development` for that commit (`sha`, `trigger=checks-passed`); the earlier one's end stops, so a commit is
//   dispatched once. Nothing of the run that ended is checked out or run.
// - `node gate.mjs`, on `development`, in the run that dispatch or a person started: the same rule again, for the commit
//   that run checked out, which must be the one asked for. Its outputs say whether build and publish go on.
//
// `decide`, `shouldDispatch` and `verdict` are the rules; the rest reads GitHub's API and writes the step's outputs.
import { appendFileSync } from "node:fs";
import { pathToFileURL } from "node:url";

/** The CI jobs the merge queue requires, by their check names. A CI run's own conclusion must be success as well. */
export const REQUIRED_CI_JOBS = ["check (ubuntu-latest)", "examples", "deny", "hygiene"];
/** CI jobs that run on a push and not in the queue, and must pass too. */
export const PUSH_CI_JOBS = ["coverage"];
/** Jobs that may be skipped: `fmt` runs only in the merge queue, and on a push `check` runs `cargo fmt` itself. */
export const SKIPPABLE_CI_JOBS = ["fmt"];
export const BRANCH = "development";
export const REF = `refs/heads/${BRANCH}`;
/** The workflow files of the two runs, and of the deploy, as GitHub's API names them. */
export const CI_FILE = "ci.yml";
export const SITE_FILE = "site.yml";
export const DEPLOY_FILE = "site-deploy.yml";
/** Who started a deploy run: a person, or `gate.mjs dispatch` once the checks passed. Only a person may force. */
export const TRIGGERS = ["by-hand", "checks-passed"];

const SHA = /^[0-9a-f]{40}$/;

/** The newest run that is a push to the branch, from this repository, for this commit, or null. */
export function pushRun(runs, { sha, repository }) {
  const own = (runs ?? []).filter(
    (r) => r.event === "push" && r.head_branch === BRANCH && r.head_sha === sha && r.head_repository?.full_name === repository,
  );
  own.sort((a, b) => b.run_number - a.run_number || b.run_attempt - a.run_attempt);
  return own[0] ?? null;
}

/** Why a workflow's run holds the deploy, or null when it ended in success: no other conclusion will do. */
function held(name, run) {
  if (!run) return `${name} has no push run for this commit yet`;
  if (run.status !== "completed") return `${name} is still ${run.status} (${run.html_url})`;
  if (run.conclusion !== "success") return `${name} ended ${run.conclusion ?? "without a conclusion"} (${run.html_url})`;
  return null;
}

/**
 * Whether `sha` may be deployed. `head` is the branch's head now; `ci` and `site` are the newest push runs of the
 * two workflows for `sha` (see `pushRun`); `ciJobs` are the jobs of the CI run's latest attempt.
 * Returns `{ ready, reason }`.
 */
export function decide({ sha, head, ci, ciJobs, site }) {
  if (!SHA.test(sha ?? "")) return { ready: false, reason: `not a commit id: ${sha}` };
  if (head !== sha) return { ready: false, reason: `${BRANCH} is at ${head} now, not ${sha}: a run for the newer commit deploys it` };
  const reason = held("Site", site) ?? held("CI", ci);
  if (reason) return { ready: false, reason };
  const jobs = new Map((ciJobs ?? []).map((j) => [j.name, j]));
  for (const name of [...REQUIRED_CI_JOBS, ...PUSH_CI_JOBS]) {
    const job = jobs.get(name);
    if (!job) return { ready: false, reason: `CI run ${ci.html_url} has no job "${name}"` };
    if (job.conclusion !== "success") return { ready: false, reason: `CI job "${name}" ended ${job.conclusion} (${job.html_url})` };
  }
  for (const name of SKIPPABLE_CI_JOBS) {
    const job = jobs.get(name);
    if (job && job.conclusion !== "success" && job.conclusion !== "skipped") {
      return { ready: false, reason: `CI job "${name}" ended ${job.conclusion} (${job.html_url})` };
    }
  }
  return { ready: true, reason: `${sha} is ${BRANCH}'s head and passed CI (${ci.html_url}) and Site (${site.html_url})` };
}

/**
 * Of the two finished runs, the one whose end dispatches the deploy: the one that ended later (`updated_at`), CI when
 * both ended at the same moment. Each end sees the same two runs, so at most one of them dispatches.
 */
export function owner({ ci, site }) {
  const t = (run) => Date.parse(run.updated_at ?? "") || 0;
  return t(site) > t(ci) ? site : ci;
}

/**
 * Whether the end of the run `trigger` (`{ id, sha }`) dispatches the deploy, given the branch's head and the newest
 * push runs for that commit. Returns `{ dispatch, reason }`.
 */
export function shouldDispatch({ trigger, head, ci, ciJobs, site }) {
  if (trigger.sha !== head) return { dispatch: false, reason: `this run is for ${trigger.sha}, ${BRANCH} is at ${head}: a run for the head deploys it` };
  const v = decide({ sha: head, head, ci, ciJobs, site });
  if (!v.ready) return { dispatch: false, reason: v.reason };
  if (trigger.id !== ci.id && trigger.id !== site.id) {
    return { dispatch: false, reason: `run ${trigger.id} is not the newest push run of CI or Site for ${head}; the newest ones decide` };
  }
  const last = owner({ ci, site });
  if (last.id !== trigger.id) return { dispatch: false, reason: `the end of ${last.html_url}, which finished later, dispatches ${head}` };
  return { dispatch: true, reason: v.reason };
}

/** What the dispatch asks GitHub for: this workflow on the branch, for `sha`, as the checks' own start (never forced). */
export const dispatchRequest = (sha) => ({ ref: BRANCH, inputs: { sha, trigger: "checks-passed" } });

/**
 * What refuses a deploy run before GitHub is asked anything, or null. `ref` and `runSha` are the run's own
 * (GITHUB_REF, GITHUB_SHA: what it checked out), `want` the commit it was asked for (empty by hand: the run's own),
 * `trigger` its input. Same shape as `verdict`.
 */
export function preflight({ ref, runSha, want, trigger }) {
  const no = (reason, fail = trigger === "by-hand") => ({ ready: false, reason, sha: runSha ?? "", force: false, fail });
  if (ref !== REF) return no(`Site deploy publishes only ${REF}; this run is on ${ref}`, true);
  if (!TRIGGERS.includes(trigger)) return no(`unknown trigger "${trigger}"`, true);
  if (!SHA.test(runSha ?? "")) return no(`this run has no commit id: ${runSha}`, true);
  if (want && !SHA.test(want)) return no(`sha must be a full commit id, got "${want}"`, true);
  // Development moved between the dispatch and this run's start: the newer commit's own runs dispatch it.
  if (want && want !== runSha) return no(`asked for ${want}, but ${BRANCH} was at ${runSha} when this run started: a run for the newer commit deploys it`);
  return null;
}

/**
 * The deploy run's verdict: `preflight`, then `decide` for the run's own commit. `force` (an input) counts only by
 * hand. Returns `{ ready, reason, sha, force, fail }`; `fail` when the run should end in failure.
 */
export function verdict({ ref, runSha, want, trigger, force, head, ci, ciJobs, site }) {
  const refused = preflight({ ref, runSha, want, trigger });
  if (refused) return refused;
  const byHand = trigger === "by-hand";
  const v = decide({ sha: runSha, head, ci, ciJobs, site });
  return { ready: v.ready, reason: v.reason, sha: runSha, force: v.ready && byHand && force === true, fail: !v.ready && byHand };
}

/** GitHub's API, with the workflow's own token when it has one (without, a local dry run reads the public repository). */
export async function api(path, { method = "GET", body } = {}) {
  const headers = { accept: "application/vnd.github+json", "x-github-api-version": "2022-11-28", "user-agent": "nakkash-site-deploy" };
  if (process.env.GH_TOKEN) headers.authorization = `Bearer ${process.env.GH_TOKEN}`;
  if (body) headers["content-type"] = "application/json";
  const res = await fetch(`${process.env.GITHUB_API_URL || "https://api.github.com"}${path}`, {
    method,
    headers,
    body: body && JSON.stringify(body),
    signal: AbortSignal.timeout(20_000),
  });
  if (!res.ok) throw new Error(`GitHub API ${method} ${path}: HTTP ${res.status}`);
  const text = await res.text();
  return text ? JSON.parse(text) : null;
}

/** The commit `development` is at now. */
export async function developmentHead(repository) {
  const sha = (await api(`/repos/${repository}/branches/${BRANCH}`))?.commit?.sha;
  if (!SHA.test(sha ?? "")) throw new Error(`GitHub gave no commit for ${BRANCH}`);
  return sha;
}

/** The newest push runs of CI and Site for `sha`, and the jobs of CI's latest attempt once it has finished. */
async function runsFor(repository, sha) {
  const list = (file) => api(`/repos/${repository}/actions/workflows/${file}/runs?branch=${BRANCH}&event=push&head_sha=${sha}&per_page=30`);
  const [ciRuns, siteRuns] = await Promise.all([list(CI_FILE), list(SITE_FILE)]);
  const ci = pushRun(ciRuns?.workflow_runs, { sha, repository });
  const site = pushRun(siteRuns?.workflow_runs, { sha, repository });
  const ciJobs = ci?.status === "completed" ? (await api(`/repos/${repository}/actions/runs/${ci.id}/jobs?filter=latest&per_page=100`))?.jobs : [];
  return { ci, ciJobs, site };
}

const output = (lines) => process.env.GITHUB_OUTPUT && appendFileSync(process.env.GITHUB_OUTPUT, lines.map((l) => `${l}\n`).join(""));
const summary = (text) => process.env.GITHUB_STEP_SUMMARY && appendFileSync(process.env.GITHUB_STEP_SUMMARY, `${text}\n`);

/** From the default branch: start the deploy on development when this run's end is the one that should. */
async function dispatchMain(repository) {
  const trigger = { id: Number(process.env.TRIGGER_RUN_ID), sha: process.env.TRIGGER_SHA || "" };
  if (!(trigger.id > 0) || !SHA.test(trigger.sha)) throw new Error("TRIGGER_RUN_ID and TRIGGER_SHA are required");
  const head = await developmentHead(repository);
  const d = shouldDispatch({ trigger, head, ...(trigger.sha === head ? await runsFor(repository, head) : {}) });
  if (!d.dispatch) {
    console.log(`Not dispatched: ${d.reason}`);
    summary(`### Site deploy dispatch\n\nNot dispatched: ${d.reason}`);
    return;
  }
  const path = `/repos/${repository}/actions/workflows/${DEPLOY_FILE}/dispatches`;
  const request = dispatchRequest(head);
  if (process.env.DRY_RUN === "true") {
    console.log(`Dry run: would POST ${path} ${JSON.stringify(request)} (${d.reason})`);
    return;
  }
  await api(path, { method: "POST", body: request });
  console.log(`Dispatched ${DEPLOY_FILE} on ${BRANCH} for ${head}: ${d.reason}`);
  summary(`### Site deploy dispatch\n\nStarted Site deploy on \`${BRANCH}\` for ${head}: ${d.reason}`);
}

/** On development: may this run's commit go out? */
async function gateMain(repository) {
  const base = {
    ref: process.env.GITHUB_REF,
    runSha: process.env.GITHUB_SHA,
    want: process.env.WANT_SHA || "",
    trigger: process.env.TRIGGER || "by-hand",
    force: process.env.FORCE === "true",
  };
  const v = preflight(base) ?? verdict({ ...base, head: await developmentHead(repository), ...(await runsFor(repository, base.runSha)) });
  console.log(`${v.ready ? "Ready" : "Not ready"}: ${v.reason}`);
  output([`ready=${v.ready}`, `sha=${v.sha}`, `force=${v.force}`]);
  summary(`### Site deploy gate\n\n${v.ready ? "Ready" : "Not ready"}: ${v.reason}${v.force ? " (published again by hand even if live)" : ""}`);
  // A deploy asked for by hand that cannot go fails, so the person who asked sees why; a dispatched one just stops.
  if (v.fail) process.exitCode = 1;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const repository = process.env.GITHUB_REPOSITORY;
  const main = process.argv[2] === "dispatch" ? dispatchMain : gateMain;
  (repository ? main(repository) : Promise.reject(new Error("GITHUB_REPOSITORY is required"))).catch((e) => {
    console.error(`::error::${e.message}`);
    process.exitCode = 1;
  });
}
