### D370. Neutral structural section roles in brief and instances

**Status:** accepted, 2026-12-23.

**Context.** Under [D91](D091-an-agent-fills-a-template-through-a-pinned-instance-a-brief.md), `nakkash brief` inferred ad-funnel story roles (`hook`, `problem`, `feature`, `proof`, `cta`, `unknown`) from section names and timeline order, and `nakkash-edit`'s instance validator rejected any explicit `sections.<id>.role` outside that fixed 6-word list. Those names assume marketing/promo videos and mislabel documentaries, explainers, data stories, title sequences, and creative motion pieces (for example, tagging the closing credits of a documentary as `cta`).

**Decision.**

1. Replace the hardcoded ad-funnel inference vocabulary in `crates/nakkash-engine/src/brief.rs` with domain-neutral structural roles (`SECTION_ROLES = ["opening", "body", "transition", "closing", "section"]`) inferred purely from generic timeline structure and structural names.
2. In `crates/nakkash-edit/src/instance.rs`, accept any valid identifier (`nakkash_format::Id`) for explicit `sections.<id>.role` overrides (rejecting empty or malformed values), while retaining `STORY_ROLES` as a backwards-compatible alias of `SECTION_ROLES`.

**Why.** The engine stays domain-agnostic across every video genre while keeping existing template instances (including marketing templates that explicitly declare `"role": "hook"` or `"role": "cta"`) valid without breakage.

**Consequences.** Unannotated templates now report neutral structural roles (`opening?`, `body?`, `transition?`, `closing?`, `section?`) in `nakkash brief`, and instances can assign any valid custom identifier role (`chapter`, `credits`, `chorus`, `hook`, `cta`, etc.).
