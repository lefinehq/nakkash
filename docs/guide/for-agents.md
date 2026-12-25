Status: Accepted · 2026-12-19

# For agents

How to hand nakkash to an AI agent: install its skill, then let it write a scene, check it and fix it with one-line edits, all in text.

The commands assume `nakkash` is on your `PATH` ([Install](install.md)). A test runs each command shown with its output and holds this page to what it prints.

## Install the skill

The agent skill teaches the loop below and the limits `check` holds a scene to. The binary carries it, so no checkout is needed:

```sh
nakkash skill install --to project
```

```text
created .agents/skills/nakkash/SKILL.md
created .agents/skills/nakkash-template/SKILL.md
created .agents/skills/nakkash-gradient-bg/SKILL.md
created .agents/skills/nakkash-gradient-bg/design.py
created .agents/skills/nakkash-gradient-bg/diffstats.py
created .agents/skills/nakkash-gradient-bg/edge.py
created .agents/skills/nakkash-gradient-bg/gradbg.py
created .agents/skills/nakkash-gradient-bg/motion_stats.py
created .agents/skills/nakkash-gradient-bg/rays.py
created .agents/skills/nakkash-gradient-bg/recipes/brand-exact.json
created .agents/skills/nakkash-gradient-bg/recipes/edge-hero.json
created .agents/skills/nakkash-gradient-bg/recipes/ember-story.json
created .agents/skills/nakkash-gradient-bg/recipes/rays-dawn.json
created .agents/skills/nakkash-gradient-bg/recipes/teal-mix.json
created .agents/skills/nakkash-gradient-bg/recipes/violet-wide.json
created .agents/skills/nakkash-gradient-bg/references/checks.md
created .agents/skills/nakkash-gradient-bg/references/edge.md
created .agents/skills/nakkash-gradient-bg/references/glow.md
created .agents/skills/nakkash-gradient-bg/references/rays.md
```

| Where | Command |
|---|---|
| `.agents/skills` in the current project, which Codex and many other agents read | `--to project` |
| `.agents/skills` in your home folder, for every project | `--to home` |
| `.claude/skills` in the current project, which Claude Code reads | `--to claude-project` |
| `.claude/skills` in your home folder, for Claude Code in every project | `--to claude-home` |
| Any other folder an agent reads skills from | `--dir <folder>` |

For a team on more than one agent, install into each folder: run the command once per `--to`.

`nakkash` writes a scene from a brief ([Writing a video from scratch](from-scratch.md)); `nakkash-template` fills a template without reading it ([Filling a template](fill-a-template.md)); `nakkash-gradient-bg` makes looping gradient backgrounds in three styles from a seed, with the Python scripts that draw and edit them and reference files an agent reads only when it needs them. Name one to install only it: `nakkash skill install nakkash --to project`. `--dry-run` prints what would be written and writes nothing. A file that is already there and differs, such as a skill you edited, is never written over: the install stops before writing anything, exits 2 and names the file, and `--force` replaces it. Run the command again after updating nakkash, so the skill matches the binary.

## The loop

A scene is a JSON file. The agent writes it, then checks it:

```sh
nakkash check scene.json
```

```text
E offscreen card 0-149f +120px; fix: card at="center 826"
OK 1
```

Each problem is one line: the severity (`E` error, `W` warning), the rule, the layer, the frames, how far off, and a `fix:` that is an edit line. `OK 1` counts the checks that passed. The agent applies the fix as written:

```sh
nakkash edit scene.json 'card at="center 826"'
```

```text
OK 2
```

`edit` changes only the values it names, saves the scene only when it is still valid, and prints what the edit added to the check: nothing here. The rules and their limits are in [Edits and checks](../design/edits-and-checks.md#checks).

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
| 1 | A check found an error: `check` found one, or `edit` added one ([Troubleshooting](troubleshooting.md#exit-codes)). |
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

- an MCP server and a Node library;
- `nakkash prompt`, `still`, `assert` and `explain`;
- Windows binaries, npm packages and additional platform distributions: macOS Apple Silicon and Linux x86_64 binaries ship in `v1.1.0` ([Rendering](../design/rendering.md#install-and-distribution)).
