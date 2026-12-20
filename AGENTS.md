# Agents working on nakkash

This file is the shared contract for the two coding agents on the v1.0 launch loop. Both read it:
Claude Code through `CLAUDE.md`, Antigravity through its `GEMINI.md`. Contributor rules in
[CONTRIBUTING.md](CONTRIBUTING.md) apply to agents as they apply to people.

`$S` below is the loop's state folder. It lives outside the repository; its path is in each agent's
local configuration. `$S/LAUNCH_ROADMAP.md` and `$S/SPRINT_LOG.md` are the source of truth for what
is planned and what was done.

## Roles

- **Antigravity** implements roadmap items in order: code, tests, decision record, changelog
  fragment, a `SPRINT_LOG.md` entry, a ticked roadmap line, and one signed commit per item on the
  active wave branch. It also owns Colab compute (the `nakkash-dev` VM).
- **Claude Code** has two parts (Fatih, 2026-12-15: "ikiniz aynı anda çalışın"):
  - the **implementer** works at the same time as Antigravity, in its own worktree
    (`nakkash-claude`, branch `claude/wave1`). It takes open regression briefs and the sample
    lists of brief 01 (one-gap samples, then accuracy-only samples); Antigravity keeps the
    roadmap lines. Both claim an item with `claim_item` before starting, so nobody does the same
    work twice. The implementer lands one signed commit per item on the wave branch by
    cherry-pick, holding `$S/.cycle.lock`, and posts `item-done` like Antigravity.
  - the **guard** verifies every commit on the wave branch, Antigravity's and the implementer's
    alike: it rebuilds, reruns the whole corpus fidelity against the ledger, and compares the
    result with what the commit's event claimed. It writes the briefs (work order and regression
    briefs in `$S/outbox/`), owns the ledger (`$S/ledger/ledger.json`, `$S/ledger/baseline.commit`)
    and closes briefs. The guard does not commit code.
- **Fatih** decides. Only he can override the regression rule or a claim.

## Commits and decisions

- Every commit is signed: `git commit -S`, and `git log --format='%h %G?'` shows `G`. Never
  force-push, never push or open a pull request unless Fatih asks; one pull request per wave.
- No agent attribution in commit messages or pull requests.
- Each behaviour change gets a decision record, `docs/design/decisions/D<number>-<slug>.md`,
  heading `### D<number>. Title`, number from `cargo xtask decisions next`; the commit subject ends
  with `(D<number>)`. See [Decisions and the changelog](CONTRIBUTING.md#decisions-and-the-changelog).
- Generic, data-driven mechanisms only, never stopgaps or special cases.
- Naming rule ([D18](docs/design/decisions/D018-naming-rule.md)): no other products' trademarks and
  no home-directory paths in public docs, the changelog, or crate code.
- Per item: targeted crate tests plus `cargo clippy --tests -- -D warnings` on the touched crates.
  At a wave gate: `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo nextest run --workspace`, and the full corpus fidelity run.

## Fidelity

The corpus is the 198-sample manifest (`$NAKKASH_AEP_SAMPLES/corpus/manifest.json`; the local
path is in `$S/bekci/prompt.md`). The ledger holds the accepted numbers per sample, measured at
`$S/ledger/baseline.commit`.

    cargo build --release --bin nakkash
    cp $S/ledger/ledger.json /tmp/ledger-check.json
    target/release/nakkash fidelity <manifest> --ledger /tmp/ledger-check.json --write \
        --work /tmp/fid-run --timings > verify.txt
    grep -n '^worse:' -A40 verify.txt

Always compare against a copy; only Claude writes `$S/ledger/ledger.json`. A full run takes
about 11–22 minutes. For a quick check while working, run the same command on a manifest that
lists only the samples the item touches, then let Claude's full run decide.

**Regression:** any sample whose `all` or `settled` `content_error` is worse in the `worse:` block
than in the ledger. Drawn-error gains do not offset it. "Zero regressions" in an event means that
block has no `content_error` line; paste the block into the event's `numbers.worse`.

## The regression rule

No new roadmap item starts while an open regression brief exists in `$S/outbox/` (open = not in
`$S/outbox/done/`). Fix the regression first; Claude reruns the corpus on the fix commit and
closes the brief when it is clean. Only Fatih can override this, and the override is written into
the claim (`fatih_override`). The `claim_item` tool enforces it.

A regression is a **scored** sample whose all-frames or settled `content_error` got worse. Excluded samples (the `excluded mNNN:` lines at the end of a fidelity run: their reference cannot match) never count as a regression; they are tracked, not gated (Fatih, 2026-12-15).

## The channel

**MCP server `nakkash-bridge`** (stdio, registered for both agents). Use it instead of writing files by hand:

| Tool | Who | What |
| --- | --- | --- |
| `post_event` | both | validate an event against the schema below and write it to `$S/inbox/` atomically |
| `list_events` / `ack_event` | both | read inbox events; ack (move to `inbox/done/`) only events addressed to you |
| `claim_item` / `release_item` / `list_claims` | both | lock one roadmap line per owner; a claim is stale after 6 h |
| `open_briefs` | both | open briefs, and which of them are regression briefs |
| `ledger_query` | both | ledger scores for sample ids, plus their lines in the newest verify run |
| `post_regression` / `close_brief` | Claude | write a regression brief and its `regression` event in one call; close a verified brief |

Before starting an item: `open_briefs`, then `claim_item`. After the commit: `post_event` with kind
`item-done`, then `release_item`. The same tools run from a shell:
`python3 -I $S/bekci/mcp/nakkash_bridge.py call <tool> '<json args>'`.

**Inbox event** (one JSON file per event, `$S/inbox/<UTC time>-<kind>.json`):

    {
      "kind": "item-done | gate | nightly | regression | blocked | question",
      "from": "antigravity | claude",          (optional, default antigravity)
      "item": "the roadmap line as written in LAUNCH_ROADMAP.md",
      "commit": "sha or null",
      "summary": "one or two sentences",
      "numbers": { "worse": ["..."], "unsupported_zero": 0, "fidelity_pass": 0, "cu_balance": 0 },
      "files": ["paths to ledgers, logs or frames"],
      "needs": "what the sender wants from the other agent, or null"
    }

Written by hand, it goes to `inbox/.tmp-<name>` first and is then renamed. Claude reaches
Antigravity with `agy` turns in one fixed conversation (see `$S/BRIDGE.md`); Antigravity answers
those turns as JSON matching `$S/bekci/mcp/agy-reply.schema.json`:
`{"status": "ack|working|done|blocked|question", "commit": sha|null, "summary": "...", "needs": "..."|null}`.

## Locks

`$S/.cycle.lock` (line 1 an ISO UTC time, line 2 the owner) means a cycle or a verification run is
working; commits on the wave branch wait for it. Older than 3 hours with no inbox event since, the
cycle is dead and the guard clears it.
