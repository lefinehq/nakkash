// Publishes the built site (../dist) as a new version of the Worker `nakkash-site` and sends all of its traffic there,
// with `wrangler versions upload` and `wrangler versions deploy`. Those touch that one Worker's versions and
// deployments only: never its routes, its workers.dev settings or anything else in the account.
//
// The commit must be `development`'s head, asked of GitHub before the upload and again between the upload, which can be
// slow, and the deploy. When the branch has moved, the version that was serving keeps serving. A build whose home page
// does not name a share card, icons and a manifest that are in it is refused before anything is uploaded.
//
// Run by the publish job of .github/workflows/site-deploy.yml, from this folder's own install (nothing of the site's
// build runs here). Needs CLOUDFLARE_API_TOKEN, CLOUDFLARE_ACCOUNT_ID, GITHUB_REPOSITORY, COMMIT and GITHUB_REF, which
// must be refs/heads/development; GH_TOKEN is for the question to GitHub; FORCE=true publishes a commit that is
// already live. The host's token goes to wrangler only, and GitHub's to GitHub only. Writes to GITHUB_OUTPUT what
// `publish` returns.
import { spawn } from "node:child_process";
import { appendFileSync, existsSync, mkdtempSync, readFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { BRANCH, REF, developmentHead } from "./gate.mjs";

const HERE = dirname(fileURLToPath(import.meta.url));
/** The message every published version and deployment carries: the branch and the exact commit. */
export const message = (commit) => `${BRANCH} ${commit}`;

/** Runs this folder's wrangler, without GitHub's tokens in its environment, and resolves to its standard output. */
export function wrangler(args, extra = {}) {
  const { GH_TOKEN, GITHUB_TOKEN, ...env } = process.env;
  return new Promise((resolve, reject) => {
    const child = spawn(join(HERE, "node_modules", ".bin", "wrangler"), args, {
      cwd: HERE,
      env: { ...env, WRANGLER_SEND_METRICS: "false", ...extra },
      stdio: ["ignore", "pipe", "inherit"],
    });
    let out = "";
    child.stdout.setEncoding("utf8").on("data", (d) => (out += d));
    child.on("error", reject);
    child.on("close", (code, signal) =>
      code === 0 ? resolve(out) : reject(new Error(`wrangler ${args[0]} ${args[1]} failed (exit ${code ?? signal})`)),
    );
  });
}

/** The attributes of each `<tag ...>` in `html`, lower-cased names. */
function tags(html, tag) {
  return [...html.matchAll(new RegExp(`<${tag}\\b[^>]*>`, "gi"))].map((m) =>
    Object.fromEntries([...m[0].matchAll(/([a-z][\w:-]*)="([^"]*)"/gi)].map((a) => [a[1].toLowerCase(), a[2]])),
  );
}

/**
 * The share card and the icons the home page names, as paths in `dist`: the og:image, every icon, the apple-touch-icon
 * and the manifest. Throws when one is not named or not in the build, so a build without them is never uploaded over
 * a live site that has them.
 */
export function shareAssets(dist) {
  const html = readFileSync(join(dist, "index.html"), "utf8");
  const path = (url) => decodeURIComponent(new URL(url, "https://site.invalid").pathname);
  const card = tags(html, "meta").find((a) => a.property === "og:image")?.content;
  const links = tags(html, "link");
  const named = (rel) => links.filter((a) => (a.rel ?? "").toLowerCase().split(/\s+/).includes(rel)).map((a) => a.href);
  const want = [
    ["the og:image", card ? [card] : []],
    ["an icon", named("icon")],
    ["an apple-touch-icon", named("apple-touch-icon")],
    ["the manifest", named("manifest")],
  ];
  const paths = [];
  for (const [what, urls] of want) {
    if (urls.length === 0 || urls.some((u) => !u)) throw new Error(`the built home page names no ${what.replace(/^(the|an) /, "")}: refusing to publish`);
    for (const url of urls) {
      const p = path(url);
      if (!existsSync(join(dist, p)) || p.endsWith("/")) throw new Error(`${what} ${p} is not in the build: refusing to publish`);
      paths.push(p);
    }
  }
  if (!/\.(jpe?g|png|webp)$/i.test(paths[0])) throw new Error(`the og:image ${paths[0]} is not a JPEG, PNG or WebP image`);
  return paths;
}

/** The Worker's live deployment: its version when one has all the traffic, every version, and its message. */
export async function live() {
  const out = await wrangler(["deployments", "status", "--json"]);
  const deployment = JSON.parse(out.slice(out.indexOf("{")));
  const versions = deployment.versions ?? [];
  return {
    versionId: versions.length === 1 && versions[0].percentage === 100 ? versions[0].version_id : null,
    versions,
    message: deployment.annotations?.["workers/message"] ?? "",
  };
}

/**
 * Publishes `commit`. Resolves to one `result` and the versions it concerns:
 * - `published`: `version_id` serves now, `previous_version_id` did before;
 * - `already-live`: `version_id` was serving this commit; nothing was uploaded;
 * - `stale`: the branch is at `head` now, so `previous_version_id` keeps serving; `uploaded_version_id` is the version
 *   that was uploaded and gets no traffic, when it came to that.
 */
export async function publish({ commit, force = false }) {
  if (!/^[0-9a-f]{40}$/.test(commit ?? "")) throw new Error(`COMMIT must be a full commit id, got "${commit}"`);
  for (const name of ["CLOUDFLARE_API_TOKEN", "CLOUDFLARE_ACCOUNT_ID"]) {
    if (!process.env[name]) throw new Error(`${name} is not set: the environment nakkash-production needs it`);
  }
  const repository = process.env.GITHUB_REPOSITORY;
  if (!repository) throw new Error("GITHUB_REPOSITORY is required");
  // The environment admits only this ref too; a run on any other never publishes.
  if (process.env.GITHUB_REF !== REF) throw new Error(`publish runs only on ${REF}, not ${process.env.GITHUB_REF}`);
  const dist = join(HERE, "..", "dist");
  const stamp = join(dist, "release.json");
  if (!existsSync(join(dist, "index.html")) || !existsSync(stamp)) throw new Error(`no built site with release.json in ${dist}`);
  if (JSON.parse(readFileSync(stamp, "utf8")).commit !== commit) throw new Error(`${stamp} is not for ${commit}`);
  shareAssets(dist);

  const before = await live();
  const previous = before.versionId ?? before.versions.map((v) => `${v.version_id}@${v.percentage}%`).join(" ");
  const stale = (head, uploaded) => {
    const left = uploaded ? `; version ${uploaded} was uploaded and gets no traffic` : "";
    console.log(`::notice::Not deployed: ${BRANCH} is at ${head} now, not ${commit}. Version ${previous} keeps serving${left}.`);
    return { result: "stale", head, previous_version_id: previous, ...(uploaded && { uploaded_version_id: uploaded }) };
  };

  // The wait for the deploy slot can outlast the commit.
  const head = await developmentHead(repository);
  if (head !== commit) return stale(head);
  if (!force && before.message === message(commit)) {
    console.log(`${commit} is already live (version ${previous}); nothing to publish.`);
    return { result: "already-live", version_id: previous };
  }

  const out = join(mkdtempSync(join(tmpdir(), "nakkash-publish-")), "wrangler-output.json");
  const upload = ["versions", "upload", "--message", message(commit), "--tag", commit.slice(0, 12)];
  await wrangler(upload, { WRANGLER_OUTPUT_FILE_PATH: out });
  const uploaded = readFileSync(out, "utf8")
    .split("\n")
    .filter(Boolean)
    .map((line) => JSON.parse(line))
    .find((entry) => entry.type === "version-upload")?.version_id;
  if (!uploaded) throw new Error("wrangler versions upload reported no version id");

  // The upload can outlast it too. When GitHub does not answer, this throws and no traffic moves.
  const now = await developmentHead(repository);
  if (now !== commit) return stale(now, uploaded);
  await wrangler(["versions", "deploy", `${uploaded}@100%`, "--message", message(commit), "--yes"]);

  const after = await live();
  if (after.versionId !== uploaded) throw new Error(`the live version is ${after.versionId}, not ${uploaded}`);
  console.log(`Published ${commit} as version ${uploaded} (was ${previous}).`);
  return { result: "published", version_id: uploaded, previous_version_id: previous };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    const r = await publish({ commit: process.env.COMMIT, force: process.env.FORCE === "true" });
    const lines = Object.entries(r).map(([name, value]) => `${name}=${value}\n`);
    if (process.env.GITHUB_OUTPUT) appendFileSync(process.env.GITHUB_OUTPUT, lines.join(""));
  } catch (e) {
    console.error(`::error::${e.message}`);
    process.exitCode = 1;
  }
}
