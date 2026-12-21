# Documentation site

The documentation site, built from the repository's own documents and code ([D100](../docs/design/decisions/D100-the-documentation-site-is-built-from-the-repository.md)). It is a static site: `pnpm run build` writes a folder of pages, `dist/`, that any static host serves.

```sh
cd site
pnpm install
pnpm run dev      # a local server that reads the documents as you edit them
pnpm run build    # dist/: the pages, the search index, then a check of every link
pnpm run preview  # serves dist/ on port 4185 with the headers from public/_headers
```

## Where things are

| What | Where |
|---|---|
| The sidebar, the site's origin and the repository's address | `site.config.ts` |
| Markdown to pages, and how each relative link resolves | `src/content/docs.ts`, `src/content/markdown.ts` |
| The pages generated from code | `src/content/generated.ts` |
| `llms.txt`, generated from the skills and the pages | `src/content/llms.ts` |
| The design rules, tokens and components | `DESIGN.md`, `src/styles/tokens.css`, `src/components/ui/` |
| The behaviour of the home page and nav | `src/behaviour/` |
| The home page's words and numbers | `src/content/site.ts`, `src/content/numbers.ts` |
| The agent loop the landing quotes | `proof/agent-loop.txt`, written by `scripts/capture-proof.sh` |
| The layout and search | `src/components/`, `src/routes/`, `src/global.css` |
| The title renders (entrance videos, final frames), their measurements and behaviour | `public/titles/`, `src/content/titles.json` (`scripts/measure-titles.mjs`), `src/styles/titles.css`, `src/behaviour/titles.js` |
| The star count the nav shows | `proof/github.json`, written by `scripts/capture-stars.sh` |
| The check of the built pages, and the design guard | `scripts/check-site.mjs`, `scripts/check-design.mjs` |
| Publishing to the host, the byte-range handler and the live-site check | `deploy/` (see [Deploying](#deploying)) |

## Adding a document

Write it under `docs/` and add its path to the sidebar in `site.config.ts`, unless it is a plan or a research note, which their folders' index pages list on their own. The build fails on a document that is in neither, and on any relative link that leads nowhere.

## The generated references

The command line reference and the scene catalogue are rendered from two committed snapshots:

- `crates/nakkash-cli/tests/unit/snapshots/nakkash__reference__the_cli_reference.snap`, the `nakkash` command tree;
- `crates/nakkash-format/tests/snapshots/reference__the_scene_catalogue.snap`, the scene format's tables.

A change to a command, a flag, a property or an item kind changes its snapshot, and its test fails until the new snapshot is accepted:

```sh
cargo test -p nakkash-cli --bin nakkash reference
cargo test -p nakkash-format --test reference
cargo insta review
```

## Deploying

The site is served at https://nakkash.lefine.ai by one Worker, `nakkash-site` ([D303](../docs/design/decisions/D303-the-site-deploys-from-development-after-its-checks-pass.md)). `deploy/wrangler.jsonc` says how it serves `dist/`, and `deploy/range.js` answers byte ranges on `/media/` and `/titles/`, which Safari needs to play a film.

**What happens.** [`site-deploy.yml`](../.github/workflows/site-deploy.yml) has two halves, because GitHub starts a workflow on another run's end only from the default branch, `main`, with `main` as its ref, and the environment `nakkash-production` admits only `development`:

1. Each time CI or Site ends, its `dispatch` job runs from the copy on `main`. It holds no secrets, builds nothing and checks out only `deploy/` of `main` itself, never the run that ended. `deploy/gate.mjs dispatch` goes on only for a push run on `development` from this repository, and only when the commit is still the branch's head and CI and Site have each ended in success on that commit's push runs: a failed or cancelled run holds it, whichever job failed. Among CI's jobs, `check (ubuntu-latest)`, `examples`, `deny`, `hygiene` and `coverage` must be there and have passed; `fmt` may be skipped, as it runs only in the merge queue. Of the two ends, only the later one's starts **Site deploy** on `development`, with the commit as `sha` and `trigger` `checks-passed`.
2. That run, on `refs/heads/development`, asks the same again (`deploy/gate.mjs`), for the commit it checked out, which must be the one asked for. It builds that commit with `SITE_ORIGIN=https://nakkash.lefine.ai`, writes the commit to `dist/release.json`, and publishes it from the environment `nakkash-production` (`deploy/publish.mjs`: a new version of the Worker, then all traffic to it). A build whose home page does not name a share card, icons and a manifest that are in it is refused before the upload. Last, `deploy/smoke.mjs` checks the live site: `/release.json`, the home page and a doc byte for byte against the build, a hashed asset, the share card and icons, a 206 for a film's byte range, and a 404. The zone adds an analytics beacon to the HTML it serves to some clients; the check leaves out exactly that one script element right before `</body>`, and any other difference fails. One deploy runs at a time and none is cancelled midway.

**When `development` moves during a deploy.** `publish.mjs` asks GitHub for the branch's head before it uploads, and again once the upload is done, before any traffic moves. If the head is another commit, the version that was live keeps serving, the live check is left out, and the run's summary says "not deployed" and names both commits; the newer commit's own run deploys it. A version uploaded by then stays on the Worker with no traffic. If GitHub does not answer, the run fails and no traffic moves. GitHub's page for the environment lists such a run as a deployment too: `/release.json` names the commit that is live.

The summary of a run that published names the commit, the new version and the one before it. A failed dispatch or deploy is reported by CI failure notify. A commit that is already live is not published again unless someone asks for it by hand.

**Setup, once.** The repository's environment `nakkash-production`, limited to `development`, holds two secrets:

- `CLOUDFLARE_API_TOKEN`: a token that may edit the Worker `nakkash-site` and nothing else: no DNS, routes or account settings. Never a personal login.
- `CLOUDFLARE_ACCOUNT_ID`: the account that holds the Worker.

The Worker and its route `nakkash.lefine.ai/*` already exist, and a deploy changes neither. The environment stays limited to `development`; `main` is never added to it.

**Turning it on.** The deploy half works as soon as this workflow is on `development`; the automatic start works only once the same file is on `main` too:

1. Merge the change into `development` through the merge queue. Nothing deploys yet: `main`'s copy has no `dispatch` job.
2. When CI and Site have passed on that commit, run **Site deploy** by hand on `development` once, `force` off (from the Actions page, or `gh workflow run site-deploy.yml --ref development`). Check the summary and the live site, its share card and icons.
3. Bring `development` into `main` as usual. From then on, the end of the later of CI and Site on each new head of `development` starts the deploy.

To deploy without waiting, run **Site deploy** by hand on `development`, leaving `sha` empty and `trigger` at `by-hand`: it publishes the branch's head if that commit passed, and with `force` even when it is already live. Run by hand on another branch, it fails at the gate. To stop the automatic deploys, disable the Site deploy workflow.

**When a deploy fails.**

- *Not dispatched*: the summary of the `dispatch` job on `main` says why (the other run still going, one that did not succeed, a missing or failed job, a newer head, or the other run's end dispatching instead). If the dispatch itself failed, re-run it or run Site deploy by hand.
- *Not ready*: run by hand, the gate fails and says why. Dispatched, it only stops, as when `development` moved between the dispatch and the run's start; the newer commit's own runs deploy it.
- *A secret is missing*: the publish job names it. Add it to the environment and re-run the job.
- *Publish failed*: if the error is about `versions deploy` or the live version, see what serves now with `pnpm exec wrangler deployments status` in `deploy/`; before that step nothing live has changed. Re-run the job.
- *The live check failed*: the new version is live. Its summary lists it and the one before. Fix forward with a new commit, or roll back.

**Rolling back.** From `site/deploy`, with the two secrets set in the shell:

```sh
pnpm install --frozen-lockfile --ignore-scripts
node rollback.mjs --from <live version> --to <earlier version> --reason "<why>"
```

It changes nothing when `<live version>` is no longer the live one, so it never undoes a newer deploy. The next commit that passes on `development` deploys over a rollback, and so does a re-run of CI or Site on the current one; to hold it longer, disable the Site deploy workflow until the fix lands.

**Locally.** `cd deploy && pnpm install && pnpm test` runs the tests of the gate and the dispatch, the live check, the byte-range handler and the run summary, of a publish and a rollback against a stand-in for the host's API and GitHub's (fake tokens, nothing leaves the machine), and of the workflow itself in a model of GitHub with `main` as the default branch and the environment limited to `development`. `GITHUB_REPOSITORY=<owner>/<repo> TRIGGER_RUN_ID=<run id> TRIGGER_SHA=<sha> DRY_RUN=true node gate.mjs dispatch` reads the public repository and says what the dispatch would do, starting nothing. To try the Worker on a build: write `dist/release.json` (`{"commit":"<sha>"}`), run `pnpm exec wrangler dev` in `deploy/`, then `node smoke.mjs --origin http://localhost:8787 --dist ../dist --commit <sha>`. `pnpm exec wrangler versions upload --dry-run` checks the Worker's bundle and configuration without publishing.
