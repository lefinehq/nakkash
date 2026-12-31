### D458. Optical kerning overhang cap, case targets, and small-size lift

**Status:** accepted, 2026-12-31.

**Context.** Extracting all 367 unique non-manual, exact-font optical kerning pair adjustments from the composed glyph caches of the 11 optically kerned corpus samples (`m565`, `m595`, `m596`, `m603`, `m646`, `m647`, `m713`, `m714`, `m715`, `m716`, `m769`; 10 font families) exposed three generic defects in `crates/nakkash-text/src/optical.rs` ([D176](D176-optical-kerning-from-glyph-profiles.md), [D216](D216-optical-kerning-soft-minimum-and-text-layout-refinements.md)):

1. `CAP = 0.2` em clipped wide open overhangs (`AT = -79.8`, `LY = -105.2`, `T. = -81.5`, `FA = -60.0`, `DA = -43.5` thousandths of an em) to roughly half of their measured pull. On `m716` (`DATE`, `f0018..f0020`), `A`–`T` sat `38 px` too wide on screen (`204 px` vs `166 px` reference at `y = 680`).
2. Pure inked-height interpolation (`0.5 * (a.top + b.top)` with a single `OO_SHARE = 0.9`) misclassified lowercase ascenders (`b`, `d`, `f`, `h`, `i`, `k`, `l`, `t`) as full capitals—setting pairs such as `"mixkit"`, `"hexagon"`, `"available"`, `"Discover"`, and `"Inspiration"` `15–20` thousandths of an em too loose—while uncased punctuation (`.`, `'`, `!`) pulled adjacent capitals (`W.`, `.M`, `T.`, `.C`, `1.`, `.0`, `O'`, `'C`) halfway down toward lowercase `oo`.
3. Optical target gaps lacked clearance lift below display sizes (`< 72 px`). Comparing identical facing contours across sizes in `m769` (`27 px` vs `82 px`: `I`–`B = +0.5` vs `N`–`N = -15.6`, `C`–`R = -14.7` vs `C`–`H = -31.9`), `m647` (`40 px`: `+7.9` thousandths of an em), and `m716` (`60 px`: `+2.1` thousandths of an em) showed ~`1.0 px` of extra target clearance relative to `72 px`.

**Decision.**

- Raise the per-band gap cap from `0.2` to `0.4` em (`CAP = 0.4`) and sharpen the Log-Sum-Exp soft-minimum temperature from `0.03` to `0.025` em (`SOFTNESS = 0.025`). Keep `BANDS = 32`, `PULL = 0.5`, and `TARGET = 0.12`.
- Replace `OO_SHARE = 0.9` with separate lower-case and capital reference shares: `LOWER_SHARE = 0.88` on `oo` and `UPPER_SHARE = 0.94` on `OO`.
- Interpolate between the `oo` and `OO` targets by character tier (`char_tier`):
  - uppercase characters take `1.0`,
  - lowercase characters take `ASCENDER_BLEND = 0.35` when their highest inked band sits above the midpoint between `o` and `O` heights, and `0.0` otherwise,
  - numeric characters take `1.0` above that midpoint and `0.0` otherwise,
  - other alphabetic characters fall back to height interpolation between `o` and `O`,
  - uncased punctuation and symbols return `None` and inherit their partner's tier (falling back to mean inked-height interpolation only when neither character has a tier).
- Add a small-size optical clearance lift to the target gap: `(1.0 / size.max(6.0) - 1.0 / 72.0).max(0.0)` em for finite `size < 72.0` px (`0.0` at or above `72.0` px or for non-finite sizes), passing the run's unstretched glyph point size (`style.size * small_caps_scale? * script.scale()`) from `Typesetter::optical` into `Profiles::kern`.

**Why.** Raising `CAP` unclips diagonal and overhang pairs so the soft minimum preserves pinch protection without capping `AT` or `LY` prematurely. Tier-based target selection separates lowercase ascenders from true capitals and keeps punctuation aligned with the surrounding word's rhythm without font- or pair-specific tables. The `1 / size` lift matches the observed small-size loosening across `Muli-Light`, `SourceSansPro-Regular`, `Montserrat-Regular`, and `Mulish-ExtraBold` while leaving display sizes (`>= 72 px`) untouched.

**Measured locally (release build, ground-truth pairs and single-frame renders).**

- Across all 367 unique non-manual, exact-font ground-truth pairs (10 font families): per-pair RMSE drops `8.75 -> 5.98` thousandths of an em (`-31.7%`), improving 9 of 10 families (`Muli` `11.54 -> 4.72`, `Mulish` `12.81 -> 7.64`, `SourceSansPro` `8.49 -> 4.78`, `Poppins` `10.06 -> 7.78`, `Montserrat` `7.70 -> 5.78`, `Roboto` `6.77 -> 5.28`, `SourceSerifPro` `7.09 -> 5.76`, `HelveticaNeue` `6.87 -> 6.79`, `KumbhSans` `5.72 -> 5.64`; `Arial` `4.19 -> 5.53`).
- True-alignment glyph X-position RMSE drops on all 9/9 exact-font samples (`m565` `2.06 -> 1.17`, `m596` `0.93 -> 0.90`, `m603` `2.08 -> 1.48`, `m647` `1.54 -> 0.71`, `m713` `2.39 -> 1.59`, `m714` `1.18 -> 1.04`, `m715` `1.93 -> 1.22`, `m716` `2.27 -> 1.30`, `m769` `1.22 -> 0.54` px).
- Single-frame renders against reference PNGs (before → after full-frame MAE and changed-region MAE):
  - `m716 f0018` (`fr=255`): `0.007122 -> 0.006099` (`-0.001023`, `changed=49,994 px`, `mae_ch 0.0280 -> 0.0091`); `DATE` horizontal edges at `y = 680` shift from `[170, 590, 793, 997, 1209]` to `[181, 603, 808, 982, 1196]` vs reference `[184, 606, 811, 977, 1191]`.
  - `m716 f0019` (`fr=270`): `0.007401 -> 0.006307` (`-0.001094`, `52,222 px`, `mae_ch 0.0292 -> 0.0099`).
  - `m716 f0020` (`fr=285`): `0.007332 -> 0.006291` (`-0.001041`, `51,622 px`, `mae_ch 0.0289 -> 0.0103`).
  - `m715 f0012` (`fr=165`): `0.007696 -> 0.007318` (`-0.000378`, `11,921 px`, `mae_ch 0.0905 -> 0.0613`).
  - `m715 f0016` (`fr=225`): `0.008405 -> 0.007632` (`-0.000772`, `12,520 px`, `mae_ch 0.1528 -> 0.0960`).
  - `m714 f0012` (`fr=165`): `0.008911 -> 0.008408` (`-0.000503`, `8,338 px`, `mae_ch 0.1484 -> 0.0928`).
  - `m713 f0012` (`fr=165`): `0.006708 -> 0.006675` (`-0.000033`, `4,007 px`, `mae_ch 0.1211 -> 0.1135`).
  - `m769 f0010` (`fr=135`) and `f0015` (`fr=210`): `0.007271 -> 0.007005` and `0.007217 -> 0.006952` (`-0.000265`, `6,386 px`, `mae_ch 0.1976 -> 0.1114`).
  - `m565 f0012` (`fr=330`): `0.000315 -> 0.000227` (`-0.000088`, `1,436 px`, `mae_ch 0.2525 -> 0.1259`).

**Consequences.** The compatibility snapshot `compat__v1__text-optical-kerning.snap` updates its pixel hashes (`7886bbd5956262af -> f526b43d2116a9ca`) with unchanged bounds and transforms. Optically kerned spaces, zero-width glyphs, missing glyphs, non-overlapping inked pairs, and cross-script pairs remain unkerned.
