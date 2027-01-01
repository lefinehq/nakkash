### D523. Multi-script composer point lines align less twice their trailing tracking

**Status:** accepted, 2026-12-31.

**Context.** [D111](D111-text-lines-are-placed-as-the-stored-layouts-say.md) noted a small set of centred point text lines (`m548`, `m549`, `m645`, `m760`) whose stored layouts aligned them on their full advance less *twice* the tracking after their last character, whereas all other point lines aligned on their full advance less *once* that trailing tracking. Scanning every text document in the 198-sample corpus shows that paragraph style sheet key `/35` in `LIST:btdk` separates the two behaviours cleanly:

- `/35 = 0` (standard Latin composer; 169 samples) or `/35` absent (4 samples: `m604`, `m627`, `m793`, `m794`): 255/255 centred tracked point lines (plus 3/3 with `/35` absent) align on `advance - trailing_tracking`, 21/21 left-aligned lines align at `0`, and 44/44 right-aligned lines align on `-(advance - trailing_tracking)`.
- `/35 = 1` (multi-script composer; 9 samples: `m548`, `m549`, `m550`, `m561`, `m645`, `m648`, `m757`, `m760`, `m786`): 17/17 centred tracked point lines (both positive and negative tracking, across `m548`, `m549`, `m645`, `m757`, `m760`) align on `advance - 2 * trailing_tracking`.
- Wrapped box lines in `m757` and `m760` with `/35 = 1` do not subtract double trailing tracking.

**Decision.**

- Decode paragraph key `/35` (defaulting to `0` when omitted) into `nakkash_import::Composer` (`Latin = 0`, `MultiScript = 1`) on `ParagraphStyle`.
- Add `composer` (`"latin"` default, or `"multi-script"`) as a paragraph-level text style key in `nakkash-format` and `nakkash-text`, mapped through `nakkash-scene` and `nakkash-import` (only `"multi-script"` is emitted on import, leaving scenes with `/35 = 0` or absent byte-for-byte unchanged).
- In `nakkash-text`'s `Typesetter`, subtract `2.0 * placed.advance_trailing` instead of `placed.advance_trailing` when placing unwrapped `TextFrame::Point` lines with `Composer::MultiScript`. Leave box text, wrapped point lines, and `faux-bold` extra advance unchanged.
- Add `composer` to `nakkash-fuzz`'s style key table and exercise both values in `crates/nakkash-format/tests/compat/v1/text-composer.json`.

**Why.**

- It resolves the exact open item left in D111 with zero special cases: a single decoded paragraph property predicts all 255/255 Latin and 17/17 multi-script centred tracked point lines in the corpus.
- Exposing `composer` as an explicit paragraph style key keeps hand-authored scenes and existing snapshots unaffected (`"latin"` is the default) while preserving round-trip fidelity for imported scenes.
- Only unwrapped point lines are adjusted; the multi-script box-text layers in `m757` and `m760` stay unchanged.

**Measured locally (release build, text geometry and single-frame renders).**

- `m760` (`mixkit-co`): line offset `0.3211 -> 0.0011 px` (symmetric with `dwidth = +0.0023 px`); `f06` MAE `0.00682 -> 0.00543` (`-4118` failing pixels), `f09` MAE `0.00701 -> 0.00563` (`-4363` failing pixels).
- `m548`: `album-love` (`-15.3000 -> +0.0000 px`), `tale-of-us` (`-3.4200 -> -0.0000 px`), `faitless` (`-1.8675 -> +0.0000 px`), all `off = 0.0000 px`; `f05` MAE `0.07291 -> 0.07037` (`-9089` failing pixels), `f08` MAE `0.08275 -> 0.08025` (`-6783` failing pixels).
- `m549` (`singer-name`): `dstart` `-2.0025 -> +0.0000 px`, `off = 0.0000 px`.
- `m645` (`subscribe`): `dstart` `-41.8361 -> -38.9111 px` (symmetric with `dwidth = +77.8223 px` from substitute font width).
- `m604`, `m627`, `m793`, `m794` (no `/35` key): import cleanly as `latin` (`multi-script` omitted).

