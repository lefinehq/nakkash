### D323. Percent effect sliders evaluate expressions in percent

**Status:** accepted, 2026-12-21.

**Context.** Floating-point effect slider definitions (`pard` control type `10`) already decoded
their display flag bit `0` (`percent`) at offset `0x7E`, while fixed-point effect slider
definitions (`pard` control type `2`) discarded the corresponding display flag at offset `0x92`
and always stored `percent: false`. Meanwhile, `bake/host.rs` only converted four hard-coded match
names in `EXPRESSION_UNITS`, leaving effect sliders such as `ADBE Drop Shadow-0002` (`0..255` in
the file, shown as `0..100%`) and `ADBE Fill-0005` (`0..1` in the file, shown as `0..100%`) in raw
file units during expression evaluation.

In corpus sample `m556`, `ADBE Drop Shadow-0002` reads a `0..100` slider (`Glow Opacity = 75`)
directly. Dividing `75` by `255` yielded `0.294118` instead of `0.75`, making the outer ring glow
less than half as bright as the reference render (`all content_error 0.0159`, `settled 0.0203`). In
`m757`, `ADBE Fill-0005` reads a `0..100` slider (`overlay opacity = 100`) and was clamped across
all `152` frames (`100 > 1.0`). Scanning all `4,829` fixed-point `pard` chunks across the corpus
and test fixtures confirmed every chunk is at least `148` bytes (`0x94`).

**Decision.**

1. Decode `PardBody::FixedSlider.display: u16` at offset `0x92` in `nakkash-import/src/record.rs`
   and set `Control::Slider.percent = display & 0x01 != 0` in `decode/effect.rs`, matching
   `PardBody::FloatSlider`.
2. Add `slider_unit(control: &Control) -> Option<f64>` in `bake/host.rs`: for any slider control
   marked `percent: true`, `min >= -1` and `0 < max <= 1` scales between file units and expression
   units by `100.0`, while `min == 0` and `max == 255` scales by `100.0 / 255.0`; sliders already
   stored in `0..100` percent (`max >= 100`) and non-percent sliders (`percent: false`) keep `1.0`.
3. Apply `slider_unit` in `Build::children` (both stored properties and omitted defaults) and in
   `default_val`, falling back to `EXPRESSION_UNITS` when no effect definition is available. Keep
   the existing `EXPRESSION_UNITS` entries for built-in layer/mask properties and definition-free
   callers.

**Why.** The project file itself records whether a slider displays in percent and its valid range.
Deriving the expression scale from those decoded definition fields fixes `ADBE Drop Shadow-0002`,
`ADBE Fill-0005`, `ADBE Glo2-0002`, `ADBE Laser-0003/-0004/-0007`, and every other percent-displayed
effect slider uniformly, without maintaining a growing match-name table.

**Consequences.** Expression evaluation and baking now convert percent-displayed `0..1` and
`0..255` effect sliders between file units and `0..100%` expression units, matching what authors
see and drive with slider controls. `m556` imports `$glow-opacity` as `0.75` instead of `0.294118`,
and `m757` no longer reports `152/152` clamped frames on `ADBE Fill-0005`.
