Status: Accepted · 2026-12-19

# For agents

How to hand nakkash to an AI agent: install its skill, then let it write a scene, check it and fix it with one-line edits, all in text.

The commands assume `nakkash` is on your `PATH` ([Install](install.md)). A test runs each command shown with its output and holds this page to what it prints.

## Install the skill

The agent skill teaches the loop below and what `check` finds and measures. The binary carries it, so no checkout is needed:

```sh
nakkash skill install --to project
```

```text
created .agents/skills/nakkash/SKILL.md
created .agents/skills/nakkash-film/SKILL.md
created .agents/skills/nakkash-film/LICENSE.txt
created .agents/skills/nakkash-film/cuts/advancing-matte.json
created .agents/skills/nakkash-film/cuts/focus.json
created .agents/skills/nakkash-film/cuts/light-on-contact.json
created .agents/skills/nakkash-film/cuts/moving-bands.json
created .agents/skills/nakkash-film/cuts/open-a-seam.json
created .agents/skills/nakkash-film/cuts/passing-pictures.json
created .agents/skills/nakkash-film/cuts/resolution-cut.json
created .agents/skills/nakkash-film/cuts/shape-transfer.json
created .agents/skills/nakkash-film/references/argument.md
created .agents/skills/nakkash-film/references/cuts.md
created .agents/skills/nakkash-film/references/review.md
created .agents/skills/nakkash-launch/SKILL.md
created .agents/skills/nakkash-launch/LICENSE.txt
created .agents/skills/nakkash-shots/SKILL.md
created .agents/skills/nakkash-shots/LICENSE.txt
created .agents/skills/nakkash-shots/package.json
created .agents/skills/nakkash-shots/place.ts
created .agents/skills/nakkash-shots/shots/before-after.json
created .agents/skills/nakkash-shots/shots/card-fan.json
created .agents/skills/nakkash-shots/shots/crane-rise.json
created .agents/skills/nakkash-shots/shots/cursor-tour.json
created .agents/skills/nakkash-shots/shots/filter-to-one.json
created .agents/skills/nakkash-shots/shots/gather.json
created .agents/skills/nakkash-shots/shots/layers-apart.json
created .agents/skills/nakkash-shots/shots/letter-window.json
created .agents/skills/nakkash-shots/shots/lockup.json
created .agents/skills/nakkash-shots/shots/read-along.json
created .agents/skills/nakkash-shots/shots/retype.json
created .agents/skills/nakkash-shots/shots/row-to-card.json
created .agents/skills/nakkash-shots/shots/rows-land.json
created .agents/skills/nakkash-shots/shots/side-glide.json
created .agents/skills/nakkash-shots/shots/snap-zoom.json
created .agents/skills/nakkash-shots/shots/strip-away.json
created .agents/skills/nakkash-shots/shots/tape-stop.json
created .agents/skills/nakkash-shots/shots/theme-sweep.json
created .agents/skills/nakkash-shots/shots/thumb-slide.json
created .agents/skills/nakkash-shots/shots/tilt-up.json
created .agents/skills/nakkash-shots/shots/title-to-label.json
created .agents/skills/nakkash-shots/shots/word-slot.json
created .agents/skills/nakkash-data/SKILL.md
created .agents/skills/nakkash-data/LICENSE.txt
created .agents/skills/nakkash-data/chart.ts
created .agents/skills/nakkash-data/charts/bars.json
created .agents/skills/nakkash-data/charts/count.json
created .agents/skills/nakkash-data/charts/line.json
created .agents/skills/nakkash-data/charts/pair.json
created .agents/skills/nakkash-data/charts/race.json
created .agents/skills/nakkash-data/charts/share.json
created .agents/skills/nakkash-data/charts/stairs.json
created .agents/skills/nakkash-data/data/cycle-paths.csv
created .agents/skills/nakkash-data/data/farm.csv
created .agents/skills/nakkash-data/data/heating.csv
created .agents/skills/nakkash-data/data/ice-cream.csv
created .agents/skills/nakkash-data/data/lemons.csv
created .agents/skills/nakkash-data/data/lido.csv
created .agents/skills/nakkash-data/data/trees.csv
created .agents/skills/nakkash-data/package.json
created .agents/skills/nakkash-data/src/chart.ts
created .agents/skills/nakkash-data/src/charts/bars.ts
created .agents/skills/nakkash-data/src/charts/count.ts
created .agents/skills/nakkash-data/src/charts/line.ts
created .agents/skills/nakkash-data/src/charts/pair.ts
created .agents/skills/nakkash-data/src/charts/race.ts
created .agents/skills/nakkash-data/src/charts/share.ts
created .agents/skills/nakkash-data/src/charts/stairs.ts
created .agents/skills/nakkash-data/src/format.ts
created .agents/skills/nakkash-data/src/layout.ts
created .agents/skills/nakkash-data/src/numbers.ts
created .agents/skills/nakkash-data/src/page.ts
created .agents/skills/nakkash-data/src/table.ts
created .agents/skills/nakkash-data/src/tracks.ts
created .agents/skills/nakkash-data/src/type.ts
created .agents/skills/nakkash-sound/SKILL.md
created .agents/skills/nakkash-sound/LICENSE.txt
created .agents/skills/nakkash-sound/earshot.ts
created .agents/skills/nakkash-sound/master.ts
created .agents/skills/nakkash-sound/package.json
created .agents/skills/nakkash-sound/sound.ts
created .agents/skills/nakkash-template/SKILL.md
```

| Where | Command |
|---|---|
| `.agents/skills` in the current project, which Codex and many other agents read | `--to project` |
| `.agents/skills` in your home folder, for every project | `--to home` |
| `.claude/skills` in the current project, which Claude Code reads | `--to claude-project` |
| `.claude/skills` in your home folder, for Claude Code in every project | `--to claude-home` |
| Any other folder an agent reads skills from | `--dir <folder>` |

For a team on more than one agent, install into each folder: run the command once per `--to`.

`nakkash` writes a scene from a brief ([Writing a video from scratch](from-scratch.md)); `nakkash-film` directs a launch film, a product video or an explainer from an open brief, with eight cuts to build on ([skill](../../skills/nakkash-film/SKILL.md)); `nakkash-launch` reads the project in the folder, or a website, and makes its launch video without a brief ([skill](../../skills/nakkash-launch/SKILL.md)); `nakkash-shots` has twenty-two known film shots as ready scenes ([skill](../../skills/nakkash-shots/SKILL.md)); `nakkash-data` turns a small table into a chart film ([skill](../../skills/nakkash-data/SKILL.md)); `nakkash-sound` makes the sound effects, lays them on their frames and sets the mix ([skill](../../skills/nakkash-sound/SKILL.md)); `nakkash-template` fills a template without reading it ([Filling a template](fill-a-template.md)). Name one to install only it: `nakkash skill install nakkash --to project`. `--dry-run` prints what would be written and writes nothing. A file that is already there and differs, such as a skill you edited, is never written over: the install stops before writing anything, exits 2 and names the file, and `--force` replaces it. Run the command again after updating nakkash, so the skill matches the binary.

## TypeScript SDK (`@nakkash/sdk`)

For films with several beats, more than one size or data behind them, an agent can write the scene in TypeScript with `@nakkash/sdk` ([Films in TypeScript](sdk.md), [D365](../design/decisions/D365-typescript-sdk-for-parametric-scene-authoring.md), [D368](../design/decisions/D368-sdk-single-command-verify-and-native-contact-sheets.md)):

```sh
bun add @nakkash/sdk   # or: npm install @nakkash/sdk
bun run film.ts --verify --out /tmp/verify.png
```

`--verify` builds the JSON scene, runs structured `nakkash check --json`, and renders a native labeled contact sheet in one command without external tools.

## The loop

A scene is a JSON file. The agent writes it, then checks it:

```sh
nakkash check scene.json
```

```text
MEASURED 1: offscreen 1; list them with --measure
OK 1
```

What is broken, such as unsafe flashing or a clip that ran out, is an `E` (error) or `W` (warning) line of its own. Here nothing is: one number is past its reference, and whether that suits the scene is its maker's to say ([D493](../design/decisions/D493-check-says-what-is-broken-and-measures-the-rest.md)). `OK 1` counts the checks that found nothing. Asked for, the number is one line: the rule, the layer, the frames, how far, and an `edit:` that would bring it within its reference:

```sh
nakkash check scene.json --measure
```

```text
M offscreen card 0-149f +120px; edit: card at="center 826"
OK 1
```

The card was meant to stand whole, so the agent applies the edit as written:

```sh
nakkash edit scene.json 'card at="center 826"'
```

```text
OK 2
```

`edit` changes only the values it names, saves the scene only when it is still valid, and prints what the edit added to the check: nothing here. The rules and their references are in [Edits and checks](../design/edits-and-checks.md#checks).

## Ask without rendering

`at` answers where layers are at a moment, and what differs from their defaults there. On the example scene, half a second in, the kicker is still fading in; the title's characters move on their own, so the layer itself is at rest:

```sh
nakkash at examples/launch.json 0.5s kicker title
```

```text
kicker x=960 y=370 w=313.02 h=41.14 opacity=0.58
title x=960 y=580 w=1173.58 h=222.63
```

A time is frames (`45f`) or seconds (`1.5s`). When the agent must look, one frame is enough: `nakkash render scene.json --frame 45 --out frames` writes `frames/frame-00045.png`.

## Exit codes and output

| Code | Meaning |
|---|---|
| 0 | Done, and nothing new is wrong. |
| 1 | Something is broken: `check` found an error, or `edit` added one ([Troubleshooting](troubleshooting.md#exit-codes)). |
| 2 | The input is unusable: a missing file, a bad time or edit line, or a skill file that differs. |

Results go to stdout and logs to stderr, so a script reads stdout as it is. `--log info --log-format json` writes each log line as one JSON object:

```text
{"timestamp":"…","level":"INFO","fields":{"message":"running","command":"check","file":"scene.json"},"target":"nakkash"}
```

`--json` prints data instead of text on `brief`, `batch`, `vary`, `import`, `export`, `slots`, `roles`, `compact`, `inspect`, `diff` and `trace`, and on `check` of a template's instance. `nakkash <command> --help` lists every option, as does the command line reference on the documentation site, which is generated from the same parser.

## Same scene, same frames

On the CPU, the same scene, nakkash version, operating system and CPU type draw the same pixels, so `nakkash render scene.json --digest`, which prints each frame's SHA-256 and writes no file, compares two renders frame by frame. Encoded video files are not guaranteed identical, and `--gpu` frames are close to the CPU's, not equal ([Rendering](../design/rendering.md#repeatability)).

## Planned, not shipped

These are designed but not in the binary yet ([Scope](../design/scope.md#ways-to-drive-nakkash)):

- an MCP server;
- `nakkash prompt`, `still`, `assert` and `explain`;
- Windows binaries and additional platform distributions: macOS Apple Silicon and Linux x86_64 binaries ship in `v1.2.0` ([Rendering](../design/rendering.md#install-and-distribution)).
