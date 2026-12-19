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
| The behaviour of the home page, gallery and nav | `src/behaviour/` |
| The home page's words, scenes and numbers | `src/content/site.ts`, `src/content/scenes.ts`, `src/content/numbers.ts` |
| The agent loop the landing quotes | `proof/agent-loop.txt`, written by `scripts/capture-proof.sh` |
| The layout and search | `src/components/`, `src/routes/`, `src/global.css` |
| The live editor's engine (WebAssembly), worker and scenes | `public/engine/` |
| The title renders (entrance videos, final frames), their measurements and behaviour | `public/titles/`, `src/content/titles.json` (`scripts/measure-titles.mjs`), `src/styles/titles.css`, `src/behaviour/titles.js` |
| The star count the nav shows | `proof/github.json`, written by `scripts/capture-stars.sh` |
| The check of the built pages, and the design guard | `scripts/check-site.mjs`, `scripts/check-design.mjs` |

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

`.github/workflows/site-deploy.yml` builds and deploys the site when run by hand. It does nothing until the repository has the secrets and variables it lists.
