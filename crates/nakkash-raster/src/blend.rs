//! Blend modes: how a layer's colours combine with what is below it. The
//! names, their vello equivalents and the formulas the float canvas lays
//! them with are one table, [`BLEND_MODES`].
//!
//! The formulas are those of the W3C compositing and blending module, on
//! colours from 0 to 1: a mode mixes the colour below `b` with the layer's
//! `s`, unpremultiplied, and the mix is laid "source-over"; `add` is the
//! clamped sum of both, alpha included. `linear-light` and `subtract` mix
//! by the formulas image editors share, `b + 2s - 1` and `b - s`, held to
//! 0 to 1.
//!
//! The stencils and silhouettes do not lay the layer at all: they keep
//! what is below by a share the layer gives at each pixel, its alpha or its
//! luma, or cut it out by that share. They change every pixel below, also
//! where the layer draws nothing, so a stencil clears what lies outside it.
//!
//! The render context draws the modes it has; the others
//! ([`BlendMode::laid_in_floats`]) are only laid on the float canvas.

use nakkash_format::{Diagnostic, Result};
use vello_cpu::peniko::{self, Compose, Mix};

use crate::composite;

/// How a layer combines with the layers below it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum BlendMode {
    /// The layer covers what is below.
    #[default]
    Normal,
    /// Multiplies colours: never lighter.
    Multiply,
    /// Inverts, multiplies and inverts back: never darker.
    Screen,
    /// Multiply or screen, depending on the colour below.
    Overlay,
    /// The darker of the two colours.
    Darken,
    /// The lighter of the two colours.
    Lighten,
    /// Brightens the colour below to reflect the layer.
    ColorDodge,
    /// Darkens the colour below to reflect the layer.
    ColorBurn,
    /// Multiply or screen, depending on the layer's colour.
    HardLight,
    /// A softer hard light.
    SoftLight,
    /// The absolute difference of the colours.
    Difference,
    /// Like difference, with lower contrast.
    Exclusion,
    /// The layer's hue with the saturation and luminosity below.
    Hue,
    /// The layer's saturation with the hue and luminosity below.
    Saturation,
    /// The layer's hue and saturation with the luminosity below.
    Color,
    /// The layer's luminosity with the hue and saturation below.
    Luminosity,
    /// Adds the colours, clamped: a linear dodge.
    Add,
    /// Burns or dodges by the layer's colour: `b + 2s - 1`, held to 0 to 1.
    LinearLight,
    /// Takes the layer's colour away from the colour below, down to 0.
    Subtract,
    /// The colour below divided by the layer's.
    Divide,
    /// Darkens by both colours: `b + s - 1`, down to 0.
    LinearBurn,
    /// A colour burn by twice a dark layer's colour, a dodge by a light one's.
    VividLight,
    /// The darker of the colours where the layer is dark, the lighter where
    /// it is light.
    PinLight,
    /// Each channel full where both colours add up to 1 or more, else empty.
    HardMix,
    /// Whichever colour has the larger sum of its channels.
    LighterColor,
    /// Whichever colour has the smaller sum of its channels.
    DarkerColor,
    /// Whichever colour has the higher luma of HD video.
    LighterLuma,
    /// As [`BlendMode::Hue`], but by the weights of HD video, the hue of a
    /// grey layer red, and with channels that pass an end stopped there.
    HueClamped,
    /// As [`BlendMode::Saturation`], the same way.
    SaturationClamped,
    /// As [`BlendMode::Color`], but by the weights of SD video, and with
    /// channels that pass an end stopped there.
    ColorClamped,
    /// As [`BlendMode::Luminosity`], the same way.
    LuminosityClamped,
    /// Keeps what is below where the layer has alpha, and clears it where
    /// the layer has none.
    StencilAlpha,
    /// Keeps what is below as far as the layer is bright.
    StencilLuma,
    /// Cuts what is below out where the layer has alpha.
    SilhouetteAlpha,
    /// Cuts what is below out as far as the layer is bright.
    SilhouetteLuma,
}

/// One blend mode: its name, the vello mode that draws it, if vello has
/// it, and how the float canvas lays it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlendSpec {
    /// The name scenes use.
    pub name: &'static str,
    /// The mode.
    pub mode: BlendMode,
    vello: Option<peniko::BlendMode>,
    laying: Laying,
    /// How many times a change in the layer's colour its mix makes at most
    /// in what is laid: 1 for most modes, 2 for one that doubles it, or
    /// infinity when unbounded.
    slope: f32,
    /// How many times a change in the backdrop's colour its mix makes at
    /// most in what is laid: 1 for most modes, or infinity when unbounded.
    below_slope: f32,
}

impl BlendSpec {
    /// This mode with measured source and backdrop slopes.
    const fn with_slopes(mut self, slope: f32, below_slope: f32) -> Self {
        self.slope = slope;
        self.below_slope = below_slope;
        self
    }
}

/// An unpremultiplied colour, red, green and blue from 0 to 1.
type Rgb = [f32; 3];

/// How a mode lays a layer's px on the px below, in floats.
#[derive(Debug, Clone, Copy)]
enum Laying {
    /// The colours mixed by the function, from the colour below and the
    /// layer's, laid source-over.
    Over(fn(Rgb, Rgb) -> Rgb),
    /// The sum of both, clamped to 1.
    Plus,
    /// What is below, every channel multiplied by the share the function
    /// gives of the layer's premultiplied px, laid also where the layer
    /// draws nothing.
    Keep(fn([f32; 4]) -> f32),
}

impl PartialEq for Laying {
    fn eq(&self, other: &Laying) -> bool {
        match (self, other) {
            (Laying::Over(a), Laying::Over(b)) => std::ptr::fn_addr_eq(*a, *b),
            (Laying::Plus, Laying::Plus) => true,
            (Laying::Keep(a), Laying::Keep(b)) => std::ptr::fn_addr_eq(*a, *b),
            _ => false,
        }
    }
}

const fn spec(
    name: &'static str,
    mode: BlendMode,
    (mix, laying): (Mix, Laying),
    compose: Compose,
) -> BlendSpec {
    BlendSpec {
        name,
        mode,
        vello: Some(peniko::BlendMode { mix, compose }),
        laying,
        slope: 1.0,
        below_slope: 1.0,
    }
}

/// A mode the render context does not draw: the float canvas lays it.
const fn floats_only(name: &'static str, mode: BlendMode, laying: Laying) -> BlendSpec {
    BlendSpec {
        name,
        mode,
        vello: None,
        laying,
        slope: 1.0,
        below_slope: 1.0,
    }
}

/// Every blend mode, in the order tools usually list them.
pub const BLEND_MODES: &[BlendSpec] = &[
    spec(
        "normal",
        BlendMode::Normal,
        (Mix::Normal, Laying::Over(normal)),
        Compose::SrcOver,
    ),
    spec(
        "multiply",
        BlendMode::Multiply,
        (Mix::Multiply, Laying::Over(multiply)),
        Compose::SrcOver,
    ),
    spec(
        "screen",
        BlendMode::Screen,
        (Mix::Screen, Laying::Over(screen)),
        Compose::SrcOver,
    ),
    spec(
        "overlay",
        BlendMode::Overlay,
        (Mix::Overlay, Laying::Over(overlay)),
        Compose::SrcOver,
    )
    .with_slopes(1.0, 2.0),
    spec(
        "darken",
        BlendMode::Darken,
        (Mix::Darken, Laying::Over(darken)),
        Compose::SrcOver,
    ),
    spec(
        "lighten",
        BlendMode::Lighten,
        (Mix::Lighten, Laying::Over(lighten)),
        Compose::SrcOver,
    ),
    // `b / (1 - s)`: unbounded as `s -> 1`.
    spec(
        "color-dodge",
        BlendMode::ColorDodge,
        (Mix::ColorDodge, Laying::Over(color_dodge)),
        Compose::SrcOver,
    )
    .with_slopes(f32::INFINITY, f32::INFINITY),
    // `1 - (1 - b) / s`: unbounded as `s -> 0`.
    spec(
        "color-burn",
        BlendMode::ColorBurn,
        (Mix::ColorBurn, Laying::Over(color_burn)),
        Compose::SrcOver,
    )
    .with_slopes(f32::INFINITY, f32::INFINITY),
    spec(
        "hard-light",
        BlendMode::HardLight,
        (Mix::HardLight, Laying::Over(hard_light)),
        Compose::SrcOver,
    )
    .with_slopes(2.0, 1.0),
    spec(
        "soft-light",
        BlendMode::SoftLight,
        (Mix::SoftLight, Laying::Over(soft_light)),
        Compose::SrcOver,
    )
    .with_slopes(1.0, 4.0),
    spec(
        "difference",
        BlendMode::Difference,
        (Mix::Difference, Laying::Over(difference)),
        Compose::SrcOver,
    ),
    spec(
        "exclusion",
        BlendMode::Exclusion,
        (Mix::Exclusion, Laying::Over(exclusion)),
        Compose::SrcOver,
    ),
    // `set_sat(s, sat(b))`: unbounded as `sat(s) -> 0`.
    spec(
        "hue",
        BlendMode::Hue,
        (Mix::Hue, Laying::Over(hue)),
        Compose::SrcOver,
    )
    .with_slopes(f32::INFINITY, 5.3),
    // `set_sat(b, sat(s))`: unbounded as `sat(b) -> 0`.
    spec(
        "saturation",
        BlendMode::Saturation,
        (Mix::Saturation, Laying::Over(saturation)),
        Compose::SrcOver,
    )
    .with_slopes(1.0, f32::INFINITY),
    spec(
        "color",
        BlendMode::Color,
        (Mix::Color, Laying::Over(color)),
        Compose::SrcOver,
    )
    .with_slopes(5.3, 5.4),
    spec(
        "luminosity",
        BlendMode::Luminosity,
        (Mix::Luminosity, Laying::Over(luminosity)),
        Compose::SrcOver,
    )
    .with_slopes(8.9, 5.3),
    // Porter-Duff "plus": the sum of both, which the pipeline clamps.
    spec(
        "add",
        BlendMode::Add,
        (Mix::Normal, Laying::Plus),
        Compose::Plus,
    ),
    // `b + 2s - 1`: twice the layer's colour.
    floats_only(
        "linear-light",
        BlendMode::LinearLight,
        Laying::Over(linear_light),
    )
    .with_slopes(2.0, 1.0),
    floats_only("subtract", BlendMode::Subtract, Laying::Over(subtract)),
    // `b / s`: unbounded as `s -> 0`.
    floats_only("divide", BlendMode::Divide, Laying::Over(divide))
        .with_slopes(f32::INFINITY, f32::INFINITY),
    floats_only(
        "linear-burn",
        BlendMode::LinearBurn,
        Laying::Over(linear_burn),
    ),
    // A burn or a dodge by twice the layer's colour.
    floats_only(
        "vivid-light",
        BlendMode::VividLight,
        Laying::Over(vivid_light),
    )
    .with_slopes(f32::INFINITY, f32::INFINITY),
    floats_only("pin-light", BlendMode::PinLight, Laying::Over(pin_light)).with_slopes(2.0, 1.0),
    // The next four step from one colour to another.
    floats_only("hard-mix", BlendMode::HardMix, Laying::Over(hard_mix))
        .with_slopes(f32::INFINITY, f32::INFINITY),
    floats_only(
        "lighter-color",
        BlendMode::LighterColor,
        Laying::Over(lighter_color),
    )
    .with_slopes(f32::INFINITY, f32::INFINITY),
    floats_only(
        "darker-color",
        BlendMode::DarkerColor,
        Laying::Over(darker_color),
    )
    .with_slopes(f32::INFINITY, f32::INFINITY),
    floats_only(
        "lighter-luma",
        BlendMode::LighterLuma,
        Laying::Over(lighter_luma),
    )
    .with_slopes(f32::INFINITY, f32::INFINITY),
    // Unbounded where the colour that is stretched is grey.
    floats_only(
        "hue-clamped",
        BlendMode::HueClamped,
        Laying::Over(hue_clamped),
    )
    .with_slopes(f32::INFINITY, 5.0),
    floats_only(
        "saturation-clamped",
        BlendMode::SaturationClamped,
        Laying::Over(saturation_clamped),
    )
    .with_slopes(4.0, f32::INFINITY),
    // A channel of the one, and the difference of two luminosities.
    floats_only(
        "color-clamped",
        BlendMode::ColorClamped,
        Laying::Over(color_clamped),
    )
    .with_slopes(2.0, 1.0),
    floats_only(
        "luminosity-clamped",
        BlendMode::LuminosityClamped,
        Laying::Over(luminosity_clamped),
    )
    .with_slopes(1.0, 2.0),
    floats_only(
        "stencil-alpha",
        BlendMode::StencilAlpha,
        Laying::Keep(alpha),
    ),
    floats_only("stencil-luma", BlendMode::StencilLuma, Laying::Keep(luma)),
    floats_only(
        "silhouette-alpha",
        BlendMode::SilhouetteAlpha,
        Laying::Keep(no_alpha),
    ),
    floats_only(
        "silhouette-luma",
        BlendMode::SilhouetteLuma,
        Laying::Keep(no_luma),
    ),
];

impl BlendMode {
    /// The mode called `name` in [`BLEND_MODES`].
    ///
    /// # Errors
    /// An unknown-name diagnostic listing every mode.
    pub fn named(name: &str) -> Result<BlendMode> {
        BLEND_MODES
            .iter()
            .find(|s| s.name == name)
            .map(|s| s.mode)
            .ok_or_else(|| {
                Diagnostic::unknown("blend mode", name, BLEND_MODES.iter().map(|s| s.name))
            })
    }

    /// The mode's row in [`BLEND_MODES`].
    pub fn spec(self) -> &'static BlendSpec {
        BLEND_MODES
            .iter()
            .find(|s| s.mode == self)
            .expect("every blend mode has a row")
    }

    /// The mode's name.
    pub fn name(self) -> &'static str {
        self.spec().name
    }

    /// Whether only the float canvas lays it: the render context has no
    /// such mode, so a layer blending by it is drawn alone and laid in
    /// floats, at either quality.
    pub fn laid_in_floats(self) -> bool {
        self.spec().vello.is_none()
    }

    /// Whether its mix moves what is laid farther than the layer's colour
    /// moves, so the 8-bit rounding of a layer drawn `fast` would show
    /// past a level: such a layer is drawn in floats at either quality
    /// ([D274], [D315]).
    ///
    /// [D274]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D274-a-layer-laid-by-a-steep-blend-is-drawn-in-floats.md
    /// [D315]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D315-steep-blends-keep-float-precision-at-fast-quality.md
    pub fn steep(self) -> bool {
        self.spec().slope > 1.0
    }

    /// Maximum output sensitivity to a change in the source (`over`) colour.
    pub(crate) fn slope(self) -> f32 {
        self.spec().slope
    }

    /// Maximum output sensitivity to a change in the backdrop (`under`) colour.
    pub(crate) fn below_slope(self) -> f32 {
        self.spec().below_slope
    }

    /// Whether its mix moves what is laid far enough for a change in the
    /// backdrop's colour that 8-bit backdrop rounding at `fast` would show
    /// past two levels: the pending backdrop is rendered in floats before
    /// blending ([D315]).
    ///
    /// [D315]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D315-steep-blends-keep-float-precision-at-fast-quality.md
    pub fn steep_below(self) -> bool {
        self.spec().below_slope > 4.0
    }

    /// Whether it changes what is below also where the layer draws
    /// nothing: a stencil or a silhouette.
    pub fn keeps_below(self) -> bool {
        matches!(self.spec().laying, Laying::Keep(_))
    }

    /// The vello mode that draws it. Only a mode the context draws reaches
    /// the context ([`BlendMode::laid_in_floats`]).
    pub(crate) fn to_vello(self) -> peniko::BlendMode {
        self.spec()
            .vello
            .expect("a mode laid in floats is never drawn by the context")
    }

    /// `source`, premultiplied, laid on `below` by this mode, both from 0
    /// to 1: the float canvas's compositing of one px.
    #[inline]
    pub(crate) fn lay(self, below: [f32; 4], source: [f32; 4]) -> [f32; 4] {
        let (source_alpha, below_alpha) = (source[3], below[3]);
        match self.spec().laying {
            Laying::Plus => std::array::from_fn(|c| (below[c] + source[c]).min(1.0)),
            Laying::Keep(share) => {
                let kept = share(source).clamp(0.0, 1.0);
                below.map(|c| c * kept)
            }
            // The common case, without dividing.
            Laying::Over(_) if self == BlendMode::Normal => {
                std::array::from_fn(|c| source[c] + below[c] * (1.0 - source_alpha))
            }
            Laying::Over(mix) => {
                if source_alpha <= 0.0 {
                    return below;
                }
                let unmultiplied = |p: [f32; 4], a: f32| -> Rgb {
                    match a > 0.0 {
                        true => std::array::from_fn(|c| (p[c] / a).clamp(0.0, 1.0)),
                        false => [0.0; 3],
                    }
                };
                let mixed = mix(
                    unmultiplied(below, below_alpha),
                    unmultiplied(source, source_alpha),
                );
                let rgb: Rgb = std::array::from_fn(|c| {
                    source[c] * (1.0 - below_alpha)
                        + below[c] * (1.0 - source_alpha)
                        + source_alpha * below_alpha * mixed[c]
                });
                [
                    rgb[0],
                    rgb[1],
                    rgb[2],
                    source_alpha + below_alpha * (1.0 - source_alpha),
                ]
            }
        }
    }
}

/// Each channel of `b` and `s` mixed by `f`.
fn each(b: Rgb, s: Rgb, f: impl Fn(f32, f32) -> f32) -> Rgb {
    std::array::from_fn(|c| f(b[c], s[c]))
}

fn normal(_: Rgb, s: Rgb) -> Rgb {
    s
}

fn multiply(b: Rgb, s: Rgb) -> Rgb {
    each(b, s, |b, s| b * s)
}

fn screen(b: Rgb, s: Rgb) -> Rgb {
    each(b, s, screen_one)
}

fn screen_one(b: f32, s: f32) -> f32 {
    b + s - b * s
}

fn hard_light_one(b: f32, s: f32) -> f32 {
    match s <= 0.5 {
        true => b * 2.0 * s,
        false => screen_one(b, 2.0 * s - 1.0),
    }
}

fn overlay(b: Rgb, s: Rgb) -> Rgb {
    // Hard light with the two colours swapped.
    each(b, s, |b, s| hard_light_one(s, b))
}

fn darken(b: Rgb, s: Rgb) -> Rgb {
    each(b, s, f32::min)
}

fn lighten(b: Rgb, s: Rgb) -> Rgb {
    each(b, s, f32::max)
}

fn color_dodge(b: Rgb, s: Rgb) -> Rgb {
    each(b, s, |b, s| match (b, s) {
        (b, _) if b <= 0.0 => 0.0,
        (_, s) if s >= 1.0 => 1.0,
        (b, s) => (b / (1.0 - s)).min(1.0),
    })
}

fn color_burn(b: Rgb, s: Rgb) -> Rgb {
    each(b, s, |b, s| match (b, s) {
        (b, _) if b >= 1.0 => 1.0,
        (_, s) if s <= 0.0 => 0.0,
        (b, s) => 1.0 - ((1.0 - b) / s).min(1.0),
    })
}

fn hard_light(b: Rgb, s: Rgb) -> Rgb {
    each(b, s, hard_light_one)
}

fn soft_light(b: Rgb, s: Rgb) -> Rgb {
    each(b, s, |b, s| match s <= 0.5 {
        true => b - (1.0 - 2.0 * s) * b * (1.0 - b),
        false => {
            let d = match b <= 0.25 {
                true => ((16.0 * b - 12.0) * b + 4.0) * b,
                false => b.sqrt(),
            };
            b + (2.0 * s - 1.0) * (d - b)
        }
    })
}

fn difference(b: Rgb, s: Rgb) -> Rgb {
    each(b, s, |b, s| (b - s).abs())
}

fn exclusion(b: Rgb, s: Rgb) -> Rgb {
    each(b, s, |b, s| b + s - 2.0 * b * s)
}

/// The luminosity of a colour, by the module's weights.
fn lum([r, g, b]: Rgb) -> f32 {
    0.3 * r + 0.59 * g + 0.11 * b
}

/// `c` brought within 0 to 1 keeping its luminosity.
fn clip_color(c: Rgb) -> Rgb {
    let l = lum(c);
    let (n, x) = (c[0].min(c[1]).min(c[2]), c[0].max(c[1]).max(c[2]));
    let mut c = c;
    if n < 0.0 {
        c = c.map(|v| l + (v - l) * l / (l - n));
    }
    if x > 1.0 {
        c = c.map(|v| l + (v - l) * (1.0 - l) / (x - l));
    }
    c
}

/// `c` with luminosity `l`.
fn set_lum(c: Rgb, l: f32) -> Rgb {
    let d = l - lum(c);
    clip_color(c.map(|v| v + d))
}

/// The saturation of a colour: its widest channel less its narrowest.
fn sat(c: Rgb) -> f32 {
    c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2])
}

/// `c` with saturation `s`, its channels keeping their order.
fn set_sat(c: Rgb, s: f32) -> Rgb {
    let (n, x) = (c[0].min(c[1]).min(c[2]), c[0].max(c[1]).max(c[2]));
    match x > n {
        true => c.map(|v| (v - n) * s / (x - n)),
        false => [0.0; 3],
    }
}

fn hue(b: Rgb, s: Rgb) -> Rgb {
    set_lum(set_sat(s, sat(b)), lum(b))
}

fn saturation(b: Rgb, s: Rgb) -> Rgb {
    set_lum(set_sat(b, sat(s)), lum(b))
}

fn color(b: Rgb, s: Rgb) -> Rgb {
    set_lum(s, lum(b))
}

fn luminosity(b: Rgb, s: Rgb) -> Rgb {
    set_lum(b, lum(s))
}

/// The weights of the colours in the luma of HD video, and of SD video.
const HD: [f32; 3] = [0.2126, 0.7152, 0.0722];
const SD: [f32; 3] = [0.299, 0.587, 0.114];

/// `c` moved to the luma `of` has by `weights`, each channel stopped at 0
/// and 1.
fn stopped(c: Rgb, of: Rgb, weights: [f32; 3]) -> Rgb {
    let luma = |[r, g, b]: Rgb| weights[0] * r + weights[1] * g + weights[2] * b;
    let d = luma(of) - luma(c);
    c.map(|v| (v + d).clamp(0.0, 1.0))
}

/// As [`set_sat`], with a grey taken as a red.
fn stretched(c: Rgb, s: f32) -> Rgb {
    match sat(c) > 0.0 {
        true => set_sat(c, s),
        false => [s, 0.0, 0.0],
    }
}

fn hue_clamped(b: Rgb, s: Rgb) -> Rgb {
    stopped(stretched(s, sat(b)), b, HD)
}

fn saturation_clamped(b: Rgb, s: Rgb) -> Rgb {
    stopped(stretched(b, sat(s)), b, HD)
}

fn color_clamped(b: Rgb, s: Rgb) -> Rgb {
    stopped(s, b, SD)
}

fn luminosity_clamped(b: Rgb, s: Rgb) -> Rgb {
    stopped(b, s, SD)
}

fn linear_light(b: Rgb, s: Rgb) -> Rgb {
    each(b, s, |b, s| (b + 2.0 * s - 1.0).clamp(0.0, 1.0))
}

fn subtract(b: Rgb, s: Rgb) -> Rgb {
    each(b, s, |b, s| (b - s).max(0.0))
}

fn divide(b: Rgb, s: Rgb) -> Rgb {
    each(b, s, |b, s| match s > 0.0 {
        true => (b / s).min(1.0),
        // Nothing divided by nothing is still nothing.
        false if b <= 0.0 => 0.0,
        false => 1.0,
    })
}

fn linear_burn(b: Rgb, s: Rgb) -> Rgb {
    each(b, s, composite::linear_burn)
}

fn vivid_light(b: Rgb, s: Rgb) -> Rgb {
    each(b, s, composite::vivid_light)
}

fn pin_light(b: Rgb, s: Rgb) -> Rgb {
    each(b, s, composite::pin_light)
}

/// Less than a level of 16 bits: sums this close are the same.
const LEVEL: f32 = 1e-5;

fn hard_mix(b: Rgb, s: Rgb) -> Rgb {
    each(b, s, |b, s| f32::from(u8::from(b + s >= 1.0 - LEVEL)))
}

fn lighter_color(b: Rgb, s: Rgb) -> Rgb {
    match s.iter().sum::<f32>() >= b.iter().sum::<f32>() - LEVEL {
        true => s,
        false => b,
    }
}

fn lighter_luma(b: Rgb, s: Rgb) -> Rgb {
    let luma = |c: Rgb| c.iter().zip(HD).map(|(v, weight)| v * weight).sum::<f32>();
    match luma(s) >= luma(b) - LEVEL {
        true => s,
        false => b,
    }
}

fn darker_color(b: Rgb, s: Rgb) -> Rgb {
    match s.iter().sum::<f32>() <= b.iter().sum::<f32>() + LEVEL {
        true => s,
        false => b,
    }
}

/// The weights a stencil reads a layer's brightness by: those of the
/// effects' luma ([`crate::colour::LUMA`]).
const STENCIL_LUMA: [f32; 3] = crate::colour::LUMA;

/// A premultiplied px's alpha: what a stencil keeps.
fn alpha(p: [f32; 4]) -> f32 {
    p[3]
}

/// What a silhouette keeps where a px has alpha.
fn no_alpha(p: [f32; 4]) -> f32 {
    1.0 - p[3]
}

/// A premultiplied px's luma, so a transparent px reads as black.
fn luma(p: [f32; 4]) -> f32 {
    p[0] * STENCIL_LUMA[0] + p[1] * STENCIL_LUMA[1] + p[2] * STENCIL_LUMA[2]
}

/// What a silhouette keeps where a px is bright.
fn no_luma(p: [f32; 4]) -> f32 {
    1.0 - luma(p)
}

#[cfg(test)]
#[path = "../tests/unit/blend.rs"]
mod tests;
