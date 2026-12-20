### D283. Transition preset control effects and expressions on ignored properties

**Context.** Built-in transition presets attach parameter-only control effects (`ADBE CM TransCard`, `ADBE CM TransFade`, `ADBE CM TransDissolve`) whose values are read by expressions on sibling effects (such as `APC CardWipeCam`) while drawing nothing themselves. Separately, when a mapped effect ignores a parameter (`To::Ignore`), an expression attached to that ignored parameter was still reported as an unsupported expression on a non-animated property before the row was ignored.

**Decision.** Classify `ADBE CM TransCard`, `ADBE CM TransFade`, and `ADBE CM TransDissolve` as `Policy::Control` alongside the other expression control effects, and skip the non-animated expression warning for rows mapped to `To::Ignore(_)`.

**Consequences.** Preset control layers and expressions on already-ignored parameters no longer emit false unsupported diagnostics while baked expressions referencing those controls continue to evaluate identically.
