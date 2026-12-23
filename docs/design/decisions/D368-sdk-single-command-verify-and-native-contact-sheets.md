### D368. Single-command SDK verify loop and native contact-sheet bridge

**Status:** accepted, 2026-12-23.

**Context.** In the initial `@nakkash/sdk` release ([D365](D365-typescript-sdk-for-parametric-scene-authoring.md)), `renderContactSheet` spawned `nakkash render --frame N` once per frame at full resolution and tiled the PNGs via an external `ffmpeg` subprocess, while `runCli` had no single-command check + sheet + change-detection workflow. Now that `nakkash` provides native single-session contact sheets (`--sheet`), sparse `--frames`, `--beat`, `--scale`, and structured `check --json` (D367), the SDK runner can collapse the authoring feedback loop into one call with zero external tools.

**Decision.**

1. Replace the multi-spawn `ffmpeg` implementation in `renderContactSheet` with a single `nakkash render --sheet` invocation supporting auto-sampled beat midpoints, `--beat <label>`, `--tile-width`, `--columns`, `--no-labels`, and `--gpu`.
2. Upgrade `checkScene` to consume `nakkash check --json` (returning structured rule, layer, frame range, numeric measure, limit, and `fix` fields) with graceful fallback to plain-text parsing for older binaries.
3. Add `verifyScene` and `runCli --verify` (with optional `--json`, `--beat <label>`, and `--state <file>` digest diffing across iterations) so one command checks the scene, renders one labeled contact sheet, and reports which sampled frames changed.

**Why.** Eliminating `N` cold CLI spawns and `ffmpeg` removes the external tool dependency from `@nakkash/sdk`, speeds up contact-sheet generation by an order of magnitude, and collapses check → tile → inspect into a single turn.

**Consequences.** `@nakkash/sdk` stays zero-dependency TypeScript runnable under Bun and Node 22+. Existing `checkScene`, `renderScene`, and `runCli` flags remain backwards-compatible.
