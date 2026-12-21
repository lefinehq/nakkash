// summary.sh: what a run says it did. A rollback command appears only for a version that went live in that run.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { test } from "node:test";

const SCRIPT = join(dirname(fileURLToPath(import.meta.url)), "..", "summary.sh");
const OLD = "11111111-1111-4111-8111-111111111111";
const NEW = "22222222-2222-4222-8222-222222222222";
// As the workflow passes them: an output the publish step did not set is an empty string.
const summary = (env) =>
  execFileSync("bash", [SCRIPT], {
    encoding: "utf8",
    env: {
      PATH: process.env.PATH,
      COMMIT: "e".repeat(40),
      SITE_ORIGIN: "https://site.test",
      GITHUB_SERVER_URL: "https://git.test",
      GITHUB_REPOSITORY: "owner/repo",
      OUTCOME: "success",
      ...{ RESULT: "", HEAD: "", VERSION: "", PREVIOUS: "", UPLOADED: "" },
      ...env,
    },
  });

test("a published version comes with its rollback, also when the live check failed", () => {
  for (const OUTCOME of ["success", "failure"]) {
    const s = summary({ RESULT: "published", VERSION: NEW, PREVIOUS: OLD, OUTCOME });
    assert.match(s, new RegExp(`^### Site deploy: ${OUTCOME}\n`));
    assert.ok(s.includes(`node rollback.mjs --from ${NEW} --to ${OLD} --reason`), s);
  }
});

test("traffic that was split before has no one version to go back to", () => {
  assert.doesNotMatch(summary({ RESULT: "published", VERSION: NEW, PREVIOUS: `${OLD}@50% ${NEW}@50%` }), /rollback/);
});

test("a stale commit is said not to be deployed, with no rollback", () => {
  const s = summary({ RESULT: "stale", HEAD: "f".repeat(40), PREVIOUS: OLD, UPLOADED: NEW });
  assert.match(s, /^### Site deploy: not deployed/);
  assert.ok(s.includes(`Still serving: version \`${OLD}\``), s);
  assert.ok(s.includes(`Version \`${NEW}\` was uploaded and gets no traffic`), s);
  assert.doesNotMatch(s, /rollback/);
  assert.doesNotMatch(summary({ RESULT: "stale", HEAD: "f".repeat(40), PREVIOUS: OLD }), /uploaded/);
});

test("nothing published, or a failed publish, has no rollback either", () => {
  assert.match(summary({ RESULT: "already-live", VERSION: OLD }), /Already live as version/);
  assert.match(summary({ OUTCOME: "failure" }), /^### Site deploy: failure[\s\S]*Publishing failed/);
  for (const env of [{ RESULT: "already-live", VERSION: OLD }, { OUTCOME: "failure" }]) assert.doesNotMatch(summary(env), /rollback/);
});
