// A small model of how GitHub Actions runs a workflow file, for workflow.test.mjs: its expression language (the part
// the workflows use), the order of jobs and their implicit success(), environments limited to branches with their
// secrets, workflow_run starting only from the default branch, and workflow_dispatch with typed inputs. Jobs' steps do
// not run; a hook per job gets the job's evaluated step environment and says what the job did.

// --- Expressions -------------------------------------------------------------------------------------------------

const TOKEN = /\s*(?:(\d+(?:\.\d+)?)|'((?:[^']|'')*)'|(==|!=|&&|\|\||!|\(|\)|,)|([A-Za-z_][\w-]*(?:\.(?:[A-Za-z_][\w-]*|\*))*))/y;

function tokenize(src) {
  const out = [];
  TOKEN.lastIndex = 0;
  while (TOKEN.lastIndex < src.length) {
    if (/^\s*$/.test(src.slice(TOKEN.lastIndex))) break;
    const at = TOKEN.lastIndex;
    const m = TOKEN.exec(src);
    if (!m) throw new Error(`cannot read the expression at ${at}: ${src}`);
    if (m[1] !== undefined) out.push({ t: "lit", v: Number(m[1]) });
    else if (m[2] !== undefined) out.push({ t: "lit", v: m[2].replaceAll("''", "'") });
    else if (m[3] !== undefined) out.push({ t: m[3] });
    else if (["true", "false", "null"].includes(m[4])) out.push({ t: "lit", v: JSON.parse(m[4]) });
    else out.push({ t: "id", v: m[4] });
  }
  return out;
}

const STATUS = ["always", "success", "failure", "cancelled"];

/** Parses an expression into a tree; GitHub's precedence: ! over == != over && over ||. */
function parse(src) {
  const tokens = tokenize(src);
  let i = 0;
  const peek = () => tokens[i]?.t;
  const take = (t) => {
    if (peek() !== t) throw new Error(`expected ${t} in: ${src}`);
    return tokens[i++];
  };
  const or = () => {
    let left = and();
    while (peek() === "||") (i++, (left = { op: "||", left, right: and() }));
    return left;
  };
  const and = () => {
    let left = eq();
    while (peek() === "&&") (i++, (left = { op: "&&", left, right: eq() }));
    return left;
  };
  const eq = () => {
    let left = not();
    while (peek() === "==" || peek() === "!=") {
      const op = tokens[i++].t;
      left = { op, left, right: not() };
    }
    return left;
  };
  const not = () => (peek() === "!" ? (i++, { op: "!", arg: not() }) : primary());
  const primary = () => {
    const tok = tokens[i++];
    if (!tok) throw new Error(`unexpected end of: ${src}`);
    if (tok.t === "lit") return { lit: tok.v };
    if (tok.t === "(") {
      const e = or();
      take(")");
      return e;
    }
    if (tok.t === "id" && peek() === "(") {
      i++;
      const args = [];
      while (peek() !== ")") {
        args.push(or());
        if (peek() === ",") i++;
      }
      take(")");
      return { call: tok.v, args };
    }
    if (tok.t === "id") return { path: tok.v.split(".") };
    throw new Error(`unexpected ${tok.t} in: ${src}`);
  };
  const tree = or();
  if (i !== tokens.length) throw new Error(`trailing tokens in: ${src}`);
  return tree;
}

const toNumber = (v) => (v === null ? 0 : typeof v === "boolean" ? Number(v) : typeof v === "string" ? (v.trim() === "" ? 0 : Number(v)) : typeof v === "number" ? v : NaN);
/** GitHub's loose equality: strings ignore case; other types meet as numbers; NaN equals nothing. */
function equal(a, b) {
  if (typeof a === "string" && typeof b === "string") return a.toLowerCase() === b.toLowerCase();
  if (typeof a === typeof b && (typeof a === "object" || typeof a === "boolean" || typeof a === "number")) return a === b;
  if ((a !== null && typeof a === "object") || (b !== null && typeof b === "object")) return false;
  const x = toNumber(a);
  const y = toNumber(b);
  return !Number.isNaN(x) && !Number.isNaN(y) && x === y;
}
export const truthy = (v) => !(v === false || v === 0 || v === "" || v === null || v === undefined || Number.isNaN(v));

function evaluate(tree, ctx) {
  if ("lit" in tree) return tree.lit;
  if (tree.path) {
    let v = ctx;
    for (const key of tree.path) v = v !== null && typeof v === "object" && key in v ? v[key] : null;
    return v === undefined ? null : v;
  }
  if (tree.call) {
    const args = tree.args.map((a) => evaluate(a, ctx));
    const needs = Object.values(ctx.needs ?? {});
    switch (tree.call) {
      case "always":
        return true;
      case "success":
        return needs.every((n) => n.result === "success");
      case "failure":
        return needs.some((n) => n.result === "failure");
      case "cancelled":
        return false;
      case "contains":
        return Array.isArray(args[0]) ? args[0].some((x) => equal(x, args[1])) : String(args[0] ?? "").toLowerCase().includes(String(args[1] ?? "").toLowerCase());
      case "startsWith":
        return String(args[0] ?? "").toLowerCase().startsWith(String(args[1] ?? "").toLowerCase());
      default:
        throw new Error(`function ${tree.call} is not modelled`);
    }
  }
  if (tree.op === "!") return !truthy(evaluate(tree.arg, ctx));
  if (tree.op === "&&") {
    const l = evaluate(tree.left, ctx);
    return truthy(l) ? evaluate(tree.right, ctx) : l;
  }
  if (tree.op === "||") {
    const l = evaluate(tree.left, ctx);
    return truthy(l) ? l : evaluate(tree.right, ctx);
  }
  const l = evaluate(tree.left, ctx);
  const r = evaluate(tree.right, ctx);
  return tree.op === "==" ? equal(l, r) : !equal(l, r);
}

const unwrap = (s) => {
  const m = /^\s*\$\{\{([\s\S]*)\}\}\s*$/.exec(s);
  return m ? m[1] : s;
};
/** The value of an `if:`, with or without `${{ }}`. */
export const expression = (src, ctx) => evaluate(parse(unwrap(String(src))), ctx);
/** Whether `src` names a status function, which turns off the implicit success(). */
export const hasStatusCall = (src) => STATUS.some((f) => new RegExp(`\\b${f}\\s*\\(`).test(String(src)));
const asString = (v) => (v === null || v === undefined ? "" : typeof v === "object" ? JSON.stringify(v) : String(v));
/** A string with `${{ }}` in it, as a step's `env` or `with` has it. */
export const template = (src, ctx) => (typeof src !== "string" ? src : src.replace(/\$\{\{([\s\S]*?)\}\}/g, (_, e) => asString(evaluate(parse(e), ctx))));

// --- Runs ---------------------------------------------------------------------------------------------------------

/** The environment rules of the repository: name -> { branches, secrets }. */
export function environmentAdmits(environments, name, ref) {
  const env = environments[name];
  if (!env) return false;
  const branch = /^refs\/heads\/(.+)$/.exec(ref ?? "")?.[1];
  return branch !== undefined && env.branches.includes(branch);
}

/**
 * Runs the jobs of `workflow` (parsed YAML) for the context `github` (+ `inputs`), in file order. Each job that runs
 * calls `hooks[jobId]({ env, job, github, secrets })`, where `env` merges the evaluated `env` of the workflow, the job
 * and every step; it returns `{ result, steps }` (`steps.<id>.outputs`). Returns every job's `{ result, outputs, why }`.
 */
export function runJobs(workflow, { github, inputs = {}, environments, repositorySecrets = {}, hooks }) {
  const jobs = {};
  for (const [id, job] of Object.entries(workflow.jobs)) {
    const needIds = [job.needs ?? []].flat();
    const needs = Object.fromEntries(needIds.map((n) => [n, jobs[n]]));
    const ctx = { github, inputs, needs, env: workflow.env ?? {}, vars: {} };
    const implicit = job.if === undefined || !hasStatusCall(job.if);
    if (implicit && needIds.some((n) => jobs[n].result !== "success")) {
      jobs[id] = { result: "skipped", outputs: {}, why: "a job it needs did not succeed" };
      continue;
    }
    if (job.if !== undefined && !truthy(expression(job.if, ctx))) {
      jobs[id] = { result: "skipped", outputs: {}, why: "its if is false" };
      continue;
    }
    const envName = typeof job.environment === "string" ? job.environment : job.environment?.name;
    if (envName && !environmentAdmits(environments, envName, github.ref)) {
      jobs[id] = { result: "failure", outputs: {}, why: `the environment ${envName} does not admit ${github.ref}` };
      continue;
    }
    // Environment secrets only inside that environment; repository secrets everywhere.
    const secrets = { ...repositorySecrets, ...(envName ? environments[envName].secrets : {}) };
    const full = { ...ctx, secrets, job: { status: "success" }, steps: {} };
    const env = {};
    for (const [k, v] of Object.entries({ ...(workflow.env ?? {}), ...(job.env ?? {}) })) env[k] = template(v, full);
    full.env = { ...env };
    for (const step of job.steps ?? []) for (const [k, v] of Object.entries(step.env ?? {})) env[k] = template(v, full);
    const done = hooks[id]({ env, job, github, secrets });
    const outputs = {};
    for (const [k, v] of Object.entries(job.outputs ?? {})) outputs[k] = template(v, { ...full, steps: done.steps ?? {} });
    jobs[id] = { result: done.result, outputs, why: done.why ?? "" };
  }
  return jobs;
}

/** Whether a workflow_run event for `run` starts `workflow` at all: its workflows, types and branches filters. */
export function workflowRunStarts(workflow, run) {
  const on = workflow.on?.workflow_run;
  if (!on) return false;
  if (!(on.workflows ?? []).includes(run.name)) return false;
  if (on.types && !on.types.includes("completed")) return false;
  if (on.branches && !on.branches.includes(run.head_branch)) return false;
  return true;
}

/** The `inputs` of a workflow_dispatch: defaults filled, booleans typed, a choice that is not an option refused (HTTP 422). */
export function dispatchInputs(workflow, given = {}) {
  const spec = workflow.on?.workflow_dispatch?.inputs ?? {};
  for (const k of Object.keys(given)) if (!(k in spec)) throw new Error(`422: unexpected input ${k}`);
  const inputs = {};
  for (const [k, s] of Object.entries(spec)) {
    const v = k in given ? given[k] : s.default ?? (s.type === "boolean" ? false : "");
    if (s.type === "choice" && !s.options.includes(v)) throw new Error(`422: ${k} must be one of ${s.options}`);
    inputs[k] = s.type === "boolean" ? v === true || v === "true" : String(v);
  }
  return inputs;
}
