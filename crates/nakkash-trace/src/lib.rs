//! Raster to vector ([D125]): a flat-colour picture (a drawing of flat
//! fills and ink lines) traced into a nakkash scene of shape layers, one
//! layer a colour, with the ink above them.
//!
//! The steps, each in its own module:
//!
//! 1. **Colour.** Pixels go to CIE Lab (`colour`), grain is smoothed by
//!    an edge-preserving average (`smooth`), and a palette is found by
//!    k-means from seeds chosen far apart, its colours at least a merge ΔE
//!    apart (`quantize`); or the palette is given.
//! 2. **Regions.** Antialiased rims between two colours go to the two, and
//!    specks under a minimum area join their closest neighbour, unless
//!    clearly distinct in colour (`regions`).
//! 3. **Ink.** The darkest neutral colour is the ink. Where it runs in a
//!    band no wider than the ink width it is ink; where it is wider, a dark
//!    fill, found by a distance transform (`ink`, `distance`). The ink
//!    is lifted out, and the fills are extended under it to its middle,
//!    so they meet each other without it.
//! 4. **Outlines.** The fills' boundaries are one planar map, each boundary
//!    traced once and shared by both its regions (`planar`), and fitted
//!    once with béziers (`fit`). The ink has a map of its own.
//! 5. **Layers.** One layer per colour, the largest at the bottom, then the
//!    ink. Where a colour meets one drawn above it, it is spread under the
//!    other by a stroke along the shared boundary (a trap), so the upper
//!    colour's antialiased edge lies over the lower colour and never over
//!    the background: no hairline gaps.
//! 6. **Strokes** ([D126]). By default the ink is drawn as strokes: its
//!    skeleton (`skeleton`) is cut into lines that run on through
//!    junctions by good continuation, each line's middle and width read
//!    from the antialiasing across it and fitted, the width as a stroke's
//!    taper (`profile`), and what no stroke draws left as filled outlines
//!    (`strokes`).
//!
//! 7. **Parts for a rig** ([`rig`], [D141]). A figure split into named
//!    parts along its medial axis, each on its own bone, filled in under
//!    its children's joints.
//!
//! A trace is deterministic: the same picture and options give the same
//! scene, byte for byte, on every platform. It holds to the memory budget
//! ([`nakkash_raster::memory::budget`]), refusing a picture whose work
//! would pass it.
//!
//! [D125]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d125-a-raster-picture-is-traced-into-shared-boundary-colour-regions-under-its-ink
//! [D141]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d141-a-traced-figure-is-split-into-rig-parts-along-its-medial-axis
//! [D126]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d126-ink-is-traced-as-strokes-along-its-centrelines-their-width-a-taper

mod colour;
mod distance;
mod fit;
mod grid;
mod ink;
mod planar;
mod profile;
mod quantize;
mod regions;
pub mod report;
pub mod rig;
mod skeleton;
mod smooth;
mod split;
mod strokes;
mod subpixel;

use std::collections::BTreeMap;

use nakkash_format::{Diagnostic, Kind, Result, fmt_num};
use nakkash_raster::Image;
use nakkash_raster::taper::Taper;
use serde_json::{Map as JsonMap, Value, json};

pub use colour::{Lab, delta_e_2000, delta_e_2000_weighted, hex};
pub use report::Report;

use crate::fit::{Curve, Fit, Segment};
use crate::grid::Grid;
use crate::planar::{Map, Side};
use crate::quantize::TRANSPARENT;

/// The most bytes a trace holds a pixel at its peak: the colours (the
/// picture's, in Lab, smoothed), the classes and region labels, and a
/// distance transform's grids.
pub const BYTES_PER_PIXEL: u64 = 96;

/// Which colour is the ink.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Ink {
    /// The darkest palette colour, when it is dark and near neutral
    /// ([`INK_LIGHTNESS`], [`INK_CHROMA`]).
    #[default]
    Auto,
    /// No ink: every colour is a fill.
    Off,
    /// The palette colour nearest this one.
    Colour([u8; 3]),
}

/// The lightest an automatic ink may be, in L\*.
pub const INK_LIGHTNESS: f32 = 35.0;
/// The most chroma an automatic ink may have.
pub const INK_CHROMA: f32 = 20.0;

/// How the ink is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InkForm {
    /// As strokes along its centrelines, each with its width along it as
    /// a taper; what no line explains (a blob) as filled outlines.
    #[default]
    Strokes,
    /// As filled outlines, each piece of ink a closed path with its holes.
    Fills,
}

/// What becomes of the colour around the picture's edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Background {
    /// The colour most of the picture's border is becomes the scene's
    /// background, and its regions touching the border are not drawn.
    #[default]
    Auto,
    /// Every region is drawn; the background is still that colour.
    Keep,
}

/// How a picture is traced. [`Options::default`] suits a drawing of about
/// a megapixel.
#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    /// The most colours, ink included; `None` keeps every colour at least
    /// [`merge`](Self::merge) apart.
    pub colors: Option<usize>,
    /// A fixed palette: every pixel takes the nearest of these colours, and
    /// they are drawn as given.
    pub palette: Option<Vec<[u8; 3]>>,
    /// Regions under this many pixels join their closest neighbour.
    pub min_area: u32,
    /// Unless their colour is this far from every neighbour's, by CIEDE2000
    /// with lightness weighed half (its textile factor, `kL = 2`).
    pub keep: f64,
    /// Colours closer than this (CIEDE2000) are one.
    pub merge: f64,
    /// The colour range of the grain smoothing, in ΔE; 0 smooths nothing.
    pub denoise: f32,
    /// Which colour is the ink.
    pub ink: Ink,
    /// How the ink is drawn.
    pub ink_form: InkForm,
    /// The widest dark band that is ink, in px; `None` takes three times
    /// the ink's typical line width.
    pub ink_width: Option<f64>,
    /// The farthest an outline may stray from the pixels' edge, in px.
    pub tolerance: f64,
    /// The least turn that is a corner, in degrees.
    pub corner: f64,
    /// The width of the strokes that spread a colour under the colours
    /// above it, in px; 0 for none.
    pub trap: f64,
    /// What becomes of the background.
    pub background: Background,
}

/// The default [`Options::min_area`], in px.
pub const MIN_AREA: u32 = 16;
/// The default [`Options::keep`], in ΔE (CIEDE2000, lightness weighed
/// half).
pub const KEEP: f64 = 12.0;
/// The default [`Options::merge`], in ΔE.
pub const MERGE: f64 = 8.0;
/// The default [`Options::denoise`], in ΔE.
pub const DENOISE: f32 = 6.0;
/// The default [`Options::tolerance`], in px.
pub const TOLERANCE: f64 = 0.5;
/// The default [`Options::corner`], in degrees.
pub const CORNER: f64 = 60.0;
/// The default [`Options::trap`], in px.
pub const TRAP: f64 = 2.0;

impl Default for Options {
    fn default() -> Options {
        Options {
            colors: None,
            palette: None,
            min_area: MIN_AREA,
            keep: KEEP,
            merge: MERGE,
            denoise: DENOISE,
            ink: Ink::Auto,
            ink_form: InkForm::Strokes,
            ink_width: None,
            tolerance: TOLERANCE,
            corner: CORNER,
            trap: TRAP,
            background: Background::Auto,
        }
    }
}

/// What a layer of a trace is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// A flat colour.
    Fill,
    /// The ink's colour where it is wider than a line: a dark fill.
    DarkFill,
    /// The ink, above every fill.
    Ink,
}

/// One layer of a trace: a colour's outlines.
#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    /// Its id in the scene: `fill-01` upwards, `dark-fill`, `ink`.
    pub id: String,
    /// What it is.
    pub role: Role,
    /// Its colour.
    pub colour: [u8; 3],
    /// Its outlines, one closed path each, outer ones and holes running
    /// opposite ways (`nonzero`).
    pub outlines: Vec<String>,
    /// The boundaries it spreads under the colours above it, open paths.
    pub traps: Vec<String>,
    /// Its strokes: the ink's lines, when it is drawn as strokes.
    pub strokes: Vec<Stroke>,
}

/// A stroke of the ink: its centreline, its width and its taper, drawn
/// with round caps and joins.
#[derive(Debug, Clone, PartialEq)]
pub struct Stroke {
    /// The centreline: an open path, or a closed one ending in ` Z`.
    pub path: String,
    /// The full width, in px.
    pub width: f64,
    /// How the width changes along it, its lengths in px.
    pub taper: Taper,
}

/// Counts of a trace.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Stats {
    /// Colours in the palette.
    pub colours: usize,
    /// Fill regions drawn.
    pub fill_regions: usize,
    /// Ink regions drawn (pieces of ink, each with its holes).
    pub ink_regions: usize,
    /// Closed paths of the fills.
    pub fill_paths: usize,
    /// Open paths of the traps.
    pub trap_paths: usize,
    /// Closed paths of the ink: its outlines, or with strokes, its blobs'.
    pub ink_paths: usize,
    /// Strokes of the ink.
    pub ink_strokes: usize,
    /// Béziers and lines in the ink's outlines and strokes.
    pub ink_segments: usize,
    /// Boundaries fitted (each shared by its two regions).
    pub edges: usize,
    /// Béziers and lines in all of them.
    pub segments: usize,
    /// The widest dark band taken as ink, in px.
    pub ink_width: f64,
    /// The bytes the trace was allowed for its work.
    pub bytes: u64,
}

/// A traced picture.
#[derive(Debug, Clone, PartialEq)]
pub struct Trace {
    /// Width in px.
    pub width: u32,
    /// Height in px.
    pub height: u32,
    /// The scene's background: a colour, or `None` for transparent.
    pub background: Option<[u8; 3]>,
    /// The layers, bottom first.
    pub layers: Vec<Layer>,
    /// Counts.
    pub stats: Stats,
    /// The width of the trap strokes, in px.
    pub trap: f64,
    /// How the ink is drawn.
    pub ink_form: InkForm,
    /// Which pixels the trace took as ink, row by row.
    pub ink_mask: Vec<bool>,
}

/// Traces `image`.
///
/// # Errors
/// An out-of-range diagnostic for a picture whose work would pass the
/// memory budget, or for options out of their ranges.
pub fn trace(image: &Image, options: &Options) -> Result<Trace> {
    check(options)?;
    let classified = classify(image, options)?;
    Ok(outline(&classified, options))
}

/// A picture's pixels as the trace classed them (steps 1 to 3): what the
/// outlines of a whole picture, or of a part of it ([`rig`]), are drawn
/// from.
#[derive(Debug, Clone)]
pub(crate) struct Classified {
    /// The pixels' colours.
    pub rgb: Grid<[u8; 3]>,
    /// Each pixel's colour of the palette, the ink's included, or
    /// [`TRANSPARENT`].
    pub class: Grid<u16>,
    /// Each pixel's fill: the ink's pixels take the fill under them.
    pub fills: Grid<u16>,
    /// Which pixels are ink.
    pub ink_mask: Grid<bool>,
    /// The palette's colours as drawn.
    pub colours: Vec<[u8; 3]>,
    /// The ink's colour of the palette.
    pub ink_class: Option<u16>,
    /// The widest dark band taken as ink, in px.
    pub ink_width: f64,
    /// The bytes the work was allowed.
    pub bytes: u64,
}

/// Steps 1 to 3 of a trace: colour, regions and ink.
pub(crate) fn classify(image: &Image, options: &Options) -> Result<Classified> {
    let (width, height) = (image.width() as usize, image.height() as usize);
    let bytes = within_budget(
        width,
        height,
        BYTES_PER_PIXEL,
        nakkash_raster::memory::budget(),
    )?;
    let pixels = image.pixels();
    let rgb = Grid::from_fn(width, height, |x, y| {
        let at = (y * width + x) * 4;
        [pixels[at], pixels[at + 1], pixels[at + 2]]
    });
    let opaque = Grid::from_fn(width, height, |x, y| pixels[(y * width + x) * 4 + 3] >= 128);
    let lab = rgb.map(Lab::from_srgb);

    // 1. Colour.
    let fixed = options
        .palette
        .as_ref()
        .map(|p| p.iter().map(|c| Lab::from_srgb(*c)).collect::<Vec<_>>());
    let smoothed = smooth::denoise(&lab, &opaque, options.denoise);
    let mut palette = match &fixed {
        Some(p) => p.clone(),
        None => {
            let floor = u64::from(regions::keep_floor(options.min_area));
            quantize::palette(&smoothed, &opaque, options.merge, options.colors, floor)
        }
    };
    let mut class = quantize::assign(&smoothed, &opaque, &palette);
    let held = match fixed {
        Some(_) => Vec::new(),
        None => split::split(
            &mut class,
            &smoothed,
            &mut palette,
            options.min_area,
            options.colors,
        ),
    };
    drop(smoothed);

    // 2. Regions.
    let srgb: Vec<[u8; 3]> = palette.iter().map(|c| c.to_srgb()).collect();
    regions::dissolve_fringes(&mut class, &rgb, &srgb);
    let rule = regions::Despeckle {
        min_area: options.min_area,
        keep: options.keep,
    };
    regions::despeckle(&mut class, &palette, &srgb, rule);
    if fixed.is_none() {
        palette = recolour(&class, &lab, palette.len());
        palette = join_close(&mut class, &lab, palette, options.merge, &held);
    }
    let (class, palette) = compact(class, palette);
    let colours: Vec<[u8; 3]> = match &options.palette {
        Some(given) => {
            let fixed = fixed.as_ref().expect("a fixed palette");
            palette
                .iter()
                .map(|c| given[quantize::nearest(fixed, *c)])
                .collect()
        }
        None => palette.iter().map(|c| c.to_srgb()).collect(),
    };

    // 3. Ink.
    let ink_class = ink::choose(&palette, options.ink);
    let split = ink_class.map(|c| ink::split(&class, c, options.ink_width));
    let ink_mask = match (&split, ink_class) {
        (Some(s), Some(c)) => {
            // With the lines drawn too faintly to take the ink's colour.
            let faint = ink::faint(&class, &rgb, &colours, c, &s.ink);
            let mut mask = s.ink.clone();
            for (m, f) in mask.cells.iter_mut().zip(&faint.cells) {
                *m |= *f;
            }
            mask
        }
        _ => Grid::filled(width, height, false),
    };
    let fills = ink::under(&class, &ink_mask);
    Ok(Classified {
        rgb,
        class,
        fills,
        ink_mask,
        colours,
        ink_class,
        ink_width: split.as_ref().map_or(0.0, |s| s.width),
        bytes,
    })
}

/// Steps 4 to 6 of a trace: the outlines, the layers and the strokes.
pub(crate) fn outline(classified: &Classified, options: &Options) -> Trace {
    let Classified {
        rgb,
        class,
        fills,
        ink_mask,
        colours,
        ink_class,
        ink_width,
        bytes,
    } = classified;
    let (ink_class, bytes) = (*ink_class, *bytes);

    // 4 and 5. Outlines and layers.
    let regions = regions::label(fills);
    let region_class = {
        let mut out = vec![TRANSPARENT; regions.count];
        for (l, c) in regions.label.cells.iter().zip(&fills.cells) {
            out[*l as usize] = *c;
        }
        out
    };
    let background = background_of(fills);
    let touches_border = touching_border(&regions);
    let drawn: Vec<bool> = (0..regions.count)
        .map(|r| {
            let c = region_class[r];
            c != TRANSPARENT
                && !(options.background == Background::Auto
                    && Some(c) == background
                    && touches_border[r])
        })
        .collect();
    let fit = Fit {
        tolerance: options.tolerance,
        corner: options.corner,
        corner_reach: fit::CORNER_REACH,
    };
    let map = planar::build(&regions.label, |l| drawn[l as usize]);
    // A pixel's region's colour: what its side of a boundary is drawn in.
    let colour_at = |p: [i32; 2]| -> Option<[u8; 3]> {
        let l = regions.label.get(p[0] as isize, p[1] as isize)?;
        let c = region_class[l as usize];
        (c != TRANSPARENT).then(|| colours[c as usize])
    };
    let pair = move |a: [i32; 2], b: [i32; 2]| Some((colour_at(a)?, colour_at(b)?));
    let mut curves = Curves::new(&map, fit, rgb, Box::new(pair));
    let mut stats = Stats {
        colours: colours.len(),
        bytes,
        ink_width: *ink_width,
        ..Stats::default()
    };
    let covered: Vec<bool> = map
        .edges
        .iter()
        .map(|edge| under_ink(ink_mask, &edge.points))
        .collect();
    let mut layers = fill_layers(
        &map,
        &region_class,
        &drawn,
        &covered,
        colours,
        ink_class,
        options.trap,
        &mut curves,
        &mut stats,
    );
    if let Some(c) = ink_class {
        let ink_colour = colours[c as usize];
        // What is drawn as outlines, and the strokes.
        let (outlined, lines) = match options.ink_form {
            InkForm::Fills => (ink_mask.clone(), Vec::new()),
            InkForm::Strokes => {
                let cover = strokes::coverage(rgb, class, ink_mask, colours, c);
                let traced = strokes::trace(ink_mask, &cover, fit);
                (traced.blobs, traced.lines)
            }
        };
        let label = outlined.map(u32::from);
        let ink_map = planar::build(&label, |l| l == 1);
        // The outlined ink against the fill under the pixel beside it; a
        // stroke's ink beside it says nothing.
        let fill_at = |p: [i32; 2]| -> Option<[u8; 3]> {
            let f = fills.get(p[0] as isize, p[1] as isize)?;
            (f != TRANSPARENT).then(|| colours[f as usize])
        };
        let (mask, all) = (&outlined, &ink_mask);
        let pair = move |a: [i32; 2], b: [i32; 2]| -> Option<([u8; 3], [u8; 3])> {
            let at = |g: &Grid<bool>, p: [i32; 2]| g.get(p[0] as isize, p[1] as isize);
            match (at(mask, a)?, at(mask, b)?) {
                (true, false) if !at(all, b)? => Some((ink_colour, fill_at(b)?)),
                (false, true) if !at(all, a)? => Some((fill_at(a)?, ink_colour)),
                _ => None,
            }
        };
        let mut ink_curves = Curves::new(&ink_map, fit, rgb, Box::new(pair));
        // A blob's loop a pixel thin can fit to no area at all.
        let outlines: Vec<String> = ink_map
            .faces
            .iter()
            .flat_map(|f| f.loops.iter())
            .filter(|ring| options.ink_form == InkForm::Fills || ring_area(&ink_map, ring) > 2)
            .map(|ring| ink_curves.closed_path(ring))
            .collect();
        let strokes: Vec<Stroke> = lines.iter().map(stroke_of).collect();
        stats.ink_regions = pieces(ink_mask);
        stats.ink_paths = outlines.len();
        stats.ink_strokes = strokes.len();
        stats.edges += ink_curves.fitted + strokes.len();
        stats.ink_segments =
            ink_curves.segments + lines.iter().map(|l| l.curve.segments.len()).sum::<usize>();
        stats.segments += stats.ink_segments;
        if !outlines.is_empty() || !strokes.is_empty() {
            layers.push(Layer {
                id: "ink".to_owned(),
                role: Role::Ink,
                colour: ink_colour,
                outlines,
                traps: Vec::new(),
                strokes,
            });
        }
    }
    stats.edges += curves.fitted;
    stats.segments += curves.segments;
    Trace {
        width: class.width as u32,
        height: class.height as u32,
        background: background
            .filter(|c| *c != TRANSPARENT)
            .map(|c| colours[c as usize]),
        trap: options.trap,
        ink_form: options.ink_form,
        layers,
        stats,
        ink_mask: ink_mask.cells.clone(),
    }
}

/// The bytes tracing a picture this size holds, or an out-of-range
/// diagnostic when that passes `budget`.
fn within_budget(width: usize, height: usize, per_pixel: u64, budget: u64) -> Result<u64> {
    let bytes = (width as u64) * (height as u64) * per_pixel;
    match bytes <= budget {
        true => Ok(bytes),
        false => Err(Diagnostic::new(
            Kind::OutOfRange,
            format!(
                "tracing a {width}x{height} picture needs about {} MiB, over the memory budget of {} MiB",
                bytes >> 20,
                budget >> 20
            ),
        )
        .expected("a smaller picture, or a larger budget with `--mem-mib`")),
    }
}

/// Refuses options out of their ranges.
fn check(options: &Options) -> Result<()> {
    let range = |name: &str, ok: bool, expected: &'static str| match ok {
        true => Ok(()),
        false => Err(
            Diagnostic::new(Kind::OutOfRange, format!("`{name}` is out of range"))
                .at(name.to_owned())
                .expected(expected),
        ),
    };
    range(
        "colors",
        options.colors.is_none_or(|n| (1..=256).contains(&n)),
        "1 to 256",
    )?;
    range(
        "palette",
        options
            .palette
            .as_ref()
            .is_none_or(|p| !p.is_empty() && p.len() < usize::from(TRANSPARENT)),
        "at least one colour",
    )?;
    range(
        "keep",
        options.keep.is_finite() && options.keep >= 0.0,
        "a ΔE of 0 or more",
    )?;
    range(
        "merge",
        options.merge.is_finite() && options.merge >= 0.0,
        "a ΔE of 0 or more",
    )?;
    range(
        "denoise",
        options.denoise.is_finite() && options.denoise >= 0.0,
        "a ΔE of 0 or more",
    )?;
    range(
        "ink-width",
        options.ink_width.is_none_or(|w| w.is_finite() && w >= 1.0),
        "px, 1 or more",
    )?;
    range(
        "tolerance",
        options.tolerance.is_finite() && options.tolerance > 0.0,
        "px, above 0",
    )?;
    range(
        "corner",
        options.corner.is_finite() && (0.0..=180.0).contains(&options.corner),
        "degrees, 0 to 180",
    )?;
    range(
        "trap",
        options.trap.is_finite() && options.trap >= 0.0,
        "px, 0 or more",
    )
}

/// Each class's colour: the mean of its pixels in Lab, leaving out its
/// pixels on a boundary (antialiased) where it has others.
fn recolour(class: &Grid<u16>, lab: &Grid<Lab>, count: usize) -> Vec<Lab> {
    let mut inner = vec![([0.0f64; 3], 0u64); count];
    let mut all = vec![([0.0f64; 3], 0u64); count];
    for y in 0..class.height {
        for x in 0..class.width {
            let c = class.at(x, y);
            if c == TRANSPARENT {
                continue;
            }
            let (xi, yi) = (x as isize, y as isize);
            let rim = [(xi - 1, yi), (xi + 1, yi), (xi, yi - 1), (xi, yi + 1)]
                .iter()
                .any(|&(nx, ny)| class.get(nx, ny).is_some_and(|n| n != c));
            let colour = lab.at(x, y);
            let add = |entry: &mut ([f64; 3], u64)| {
                entry.0[0] += f64::from(colour.l);
                entry.0[1] += f64::from(colour.a);
                entry.0[2] += f64::from(colour.b);
                entry.1 += 1;
            };
            add(&mut all[c as usize]);
            if !rim {
                add(&mut inner[c as usize]);
            }
        }
    }
    inner
        .iter()
        .zip(&all)
        .map(|(inner, all)| {
            let (sum, n) = if inner.1 > 0 { inner } else { all };
            let n = (*n).max(1) as f64;
            Lab {
                l: (sum[0] / n) as f32,
                a: (sum[1] / n) as f32,
                b: (sum[2] / n) as f32,
            }
        })
        .collect()
}

/// Joins the two closest colours while closer than `merge`, as drawn:
/// classes found apart can end up alike once each is the mean of the
/// pixels it kept, and a palette's colours are `merge` apart by its rule.
/// The class with more pixels takes the other's.
fn join_close(
    class: &mut Grid<u16>,
    lab: &Grid<Lab>,
    mut palette: Vec<Lab>,
    merge: f64,
    held: &[[u16; 2]],
) -> Vec<Lab> {
    loop {
        let mut count = vec![0u64; palette.len()];
        for c in &class.cells {
            if *c != TRANSPARENT {
                count[*c as usize] += 1;
            }
        }
        let used: Vec<usize> = (0..palette.len()).filter(|&i| count[i] > 0).collect();
        let mut closest: Option<(usize, usize, f64)> = None;
        for (k, &i) in used.iter().enumerate() {
            for &j in &used[k + 1..] {
                let d = delta_e_2000(palette[i], palette[j]);
                let apart =
                    held.contains(&[i as u16, j as u16]) || held.contains(&[j as u16, i as u16]);
                if d < merge && !apart && closest.is_none_or(|(_, _, best)| d < best) {
                    closest = Some((i, j, d));
                }
            }
        }
        let Some((i, j, _)) = closest else {
            return palette;
        };
        let (keep, gone) = if count[j] > count[i] { (j, i) } else { (i, j) };
        for c in &mut class.cells {
            if *c as usize == gone {
                *c = keep as u16;
            }
        }
        palette = recolour(class, lab, palette.len());
    }
}

/// The classes renumbered without the colours no pixel kept.
fn compact(mut class: Grid<u16>, palette: Vec<Lab>) -> (Grid<u16>, Vec<Lab>) {
    let mut used = vec![false; palette.len()];
    for c in &class.cells {
        if *c != TRANSPARENT {
            used[*c as usize] = true;
        }
    }
    let mut renumber = vec![TRANSPARENT; palette.len()];
    let mut kept = Vec::new();
    for (i, colour) in palette.into_iter().enumerate() {
        if used[i] {
            renumber[i] = kept.len() as u16;
            kept.push(colour);
        }
    }
    for c in &mut class.cells {
        if *c != TRANSPARENT {
            *c = renumber[*c as usize];
        }
    }
    (class, kept)
}

/// The class most of the picture's border is (transparent included), the
/// lowest on a tie.
fn background_of(class: &Grid<u16>) -> Option<u16> {
    let mut count: BTreeMap<u16, u64> = BTreeMap::new();
    let (w, h) = (class.width, class.height);
    for y in 0..h {
        for x in 0..w {
            if x == 0 || y == 0 || x + 1 == w || y + 1 == h {
                *count.entry(class.at(x, y)).or_default() += 1;
            }
        }
    }
    count
        .into_iter()
        .max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0)))
        .map(|(c, _)| c)
}

/// How many 4-connected pieces of `true` a mask has.
fn pieces(mask: &Grid<bool>) -> usize {
    let regions = regions::label(mask);
    let mut seen = vec![false; regions.count];
    for (l, is) in regions.label.cells.iter().zip(&mask.cells) {
        seen[*l as usize] = *is;
    }
    seen.iter().filter(|s| **s).count()
}

/// Whether each region has a pixel on the picture's border.
fn touching_border(regions: &regions::Regions) -> Vec<bool> {
    let label = &regions.label;
    let mut out = vec![false; regions.count];
    for y in 0..label.height {
        for x in 0..label.width {
            if x == 0 || y == 0 || x + 1 == label.width || y + 1 == label.height {
                out[label.at(x, y) as usize] = true;
            }
        }
    }
    out
}

/// The colours of the regions either side of a crack, given the pixels
/// either side, or `None` where there is nothing to read.
type SideColours<'a> = Box<dyn Fn([i32; 2], [i32; 2]) -> Option<([u8; 3], [u8; 3])> + 'a>;

/// The fitted curve of each edge of a map, fitted the first time a loop
/// asks for it.
struct Curves<'a> {
    map: &'a Map,
    fit: Fit,
    rgb: &'a Grid<[u8; 3]>,
    colours: SideColours<'a>,
    curves: Vec<Option<Curve>>,
    fitted: usize,
    segments: usize,
}

impl<'a> Curves<'a> {
    fn new(map: &'a Map, fit: Fit, rgb: &'a Grid<[u8; 3]>, colours: SideColours<'a>) -> Curves<'a> {
        Curves {
            map,
            fit,
            rgb,
            colours,
            curves: vec![None; map.edges.len()],
            fitted: 0,
            segments: 0,
        }
    }

    /// The curve along `side`, in the direction the loop runs.
    fn along(&mut self, side: Side) -> Curve {
        let at = side.edge as usize;
        if self.curves[at].is_none() {
            let edge = &self.map.edges[at];
            let placed = subpixel::place(&edge.points, edge.closed, self.rgb, &self.colours);
            let curve = fit::fit(&edge.points, &placed, edge.closed, self.fit);
            self.fitted += 1;
            self.segments += curve.segments.len();
            self.curves[at] = Some(curve);
        }
        let curve = self.curves[at].as_ref().expect("fitted above");
        match side.reversed {
            true => curve.reversed(),
            false => curve.clone(),
        }
    }

    /// The closed path of a loop.
    fn closed_path(&mut self, ring: &[Side]) -> String {
        let mut text = String::new();
        for (i, side) in ring.iter().enumerate() {
            let curve = self.along(*side);
            if i == 0 {
                text.push('M');
                text.push_str(&point(curve.start));
            }
            write_segments(&mut text, &curve.segments);
        }
        text.push_str(" Z");
        text
    }

    /// The open path of a run of sides, end to end.
    fn open_path(&mut self, run: &[Side]) -> String {
        let mut text = String::new();
        for (i, side) in run.iter().enumerate() {
            let curve = self.along(*side);
            if i == 0 {
                text.push('M');
                text.push_str(&point(curve.start));
            }
            write_segments(&mut text, &curve.segments);
        }
        text
    }
}

/// A line of the ink as the scene's stroke.
fn stroke_of(line: &strokes::Line) -> Stroke {
    let mut path = String::from("M");
    path.push_str(&point(line.curve.start));
    write_segments(&mut path, &line.curve.segments);
    if line.closed {
        path.push_str(" Z");
    }
    Stroke {
        path,
        width: line.profile.width,
        taper: line.profile.taper,
    }
}

/// A number rounded to `places` decimals, as the scene writes it.
fn rounded(v: f64, places: i32) -> f64 {
    let k = libm::pow(10.0, f64::from(places));
    libm::round(v * k) / k
}

/// A stroke's style item: its colour, width, round caps and joins, and
/// the taper's rows where it narrows an end.
fn stroke_style(colour: &str, stroke: &Stroke) -> Value {
    let mut style = JsonMap::new();
    style.insert("stroke".to_owned(), json!(colour));
    style.insert("width".to_owned(), json!(rounded(stroke.width, 2)));
    style.insert("cap".to_owned(), json!("round"));
    style.insert("join".to_owned(), json!("round"));
    let t = &stroke.taper;
    if t.changes() {
        style.insert("taper-units".to_owned(), json!("px"));
        for (name, end) in [("start", &t.start), ("end", &t.end)] {
            if end.length > 0.0 && end.width < 1.0 {
                style.insert(
                    format!("taper-{name}-length"),
                    json!(rounded(end.length, 2)),
                );
                style.insert(format!("taper-{name}-width"), json!(rounded(end.width, 3)));
                if end.ease != 0.0 {
                    style.insert(format!("taper-{name}-ease"), json!(rounded(end.ease, 3)));
                }
            }
        }
    }
    Value::Object(style)
}

/// `x,y` as the scene writes numbers.
fn point(p: fit::Point) -> String {
    format!("{},{}", fmt_num(p[0]), fmt_num(p[1]))
}

/// Appends ` L x,y` and ` C x1,y1 x2,y2 x,y` pieces.
fn write_segments(text: &mut String, segments: &[Segment]) {
    for segment in segments {
        match *segment {
            Segment::Line(p) => {
                text.push_str(" L");
                text.push_str(&point(p));
            }
            Segment::Cubic(a, b, p) => {
                text.push_str(" C");
                text.push_str(&point(a));
                text.push(' ');
                text.push_str(&point(b));
                text.push(' ');
                text.push_str(&point(p));
            }
        }
    }
}

/// The fill layers, one a colour, bottom first, with their traps.
#[allow(clippy::too_many_arguments)]
fn fill_layers(
    map: &Map,
    region_class: &[u16],
    drawn: &[bool],
    covered: &[bool],
    colours: &[[u8; 3]],
    ink_class: Option<u16>,
    trap: f64,
    curves: &mut Curves<'_>,
    stats: &mut Stats,
) -> Vec<Layer> {
    // Colours by the area they draw, largest first: the bottom layer.
    let mut area: BTreeMap<u16, i64> = BTreeMap::new();
    for face in &map.faces {
        let a: i64 = face.loops.iter().map(|ring| ring_area(map, ring)).sum();
        *area.entry(region_class[face.label as usize]).or_default() += a;
    }
    let mut order: Vec<u16> = area.keys().copied().collect();
    order.sort_by_key(|c| (std::cmp::Reverse(area[c]), *c));
    let rank: BTreeMap<u16, usize> = order.iter().enumerate().map(|(i, c)| (*c, i)).collect();
    let mut layers: Vec<Layer> = order
        .iter()
        .enumerate()
        .map(|(i, &c)| {
            let dark = Some(c) == ink_class;
            Layer {
                id: match dark {
                    true => "dark-fill".to_owned(),
                    false => format!("fill-{:02}", i + 1),
                },
                role: if dark { Role::DarkFill } else { Role::Fill },
                colour: colours[c as usize],
                outlines: Vec::new(),
                traps: Vec::new(),
                strokes: Vec::new(),
            }
        })
        .collect();
    for face in &map.faces {
        let own = region_class[face.label as usize];
        let layer = &mut layers[rank[&own]];
        stats.fill_regions += 1;
        for ring in &face.loops {
            layer.outlines.push(curves.closed_path(ring));
            if trap <= 0.0 {
                continue;
            }
            // The sides along a colour drawn above this one, where no ink
            // covers them.
            let under: Vec<bool> = ring
                .iter()
                .map(|side| {
                    let edge = &map.edges[side.edge as usize];
                    let other = if edge.left == face.label {
                        edge.right
                    } else {
                        edge.left
                    };
                    !covered[side.edge as usize]
                        && other != planar::OUTSIDE
                        && drawn[other as usize]
                        && rank[&region_class[other as usize]] > rank[&own]
                })
                .collect();
            for run in runs(&under) {
                let sides: Vec<Side> = run.iter().map(|&i| ring[i]).collect();
                let closed = run.len() == ring.len();
                let mut path = curves.open_path(&sides);
                if closed {
                    path.push_str(" Z");
                }
                layer.traps.push(path);
            }
        }
    }
    for layer in &layers {
        stats.fill_paths += layer.outlines.len();
        stats.trap_paths += layer.traps.len();
    }
    layers
}

/// Whether a boundary lies a whole pixel inside the ink all along: every
/// pixel around each of its points is ink, so the ink, opaque there,
/// hides whatever its two sides do along it.
fn under_ink(ink: &Grid<bool>, points: &[[i32; 2]]) -> bool {
    points.iter().all(|&[x, y]| {
        let (x, y) = (x as isize, y as isize);
        [(x - 1, y - 1), (x, y - 1), (x - 1, y), (x, y)]
            .iter()
            .all(|&(px, py)| ink.get(px, py) == Some(true))
    })
}

/// The runs of consecutive `true` in a ring, each as indices in order; a
/// ring all `true` is one run from its start.
fn runs(flags: &[bool]) -> Vec<Vec<usize>> {
    let n = flags.len();
    let Some(start) = (0..n).find(|&i| !flags[i]) else {
        return match n {
            0 => Vec::new(),
            _ => vec![(0..n).collect()],
        };
    };
    let mut out = Vec::new();
    let mut current: Vec<usize> = Vec::new();
    for k in 1..=n {
        let i = (start + k) % n;
        match flags[i] {
            true => current.push(i),
            false if !current.is_empty() => out.push(std::mem::take(&mut current)),
            false => {}
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

/// Twice the signed area a loop encloses, on the lattice.
fn ring_area(map: &Map, ring: &[Side]) -> i64 {
    let mut twice = 0i64;
    for side in ring {
        let points = &map.edges[side.edge as usize].points;
        let mut pairs = |a: [i32; 2], b: [i32; 2]| {
            twice += i64::from(a[0]) * i64::from(b[1]) - i64::from(b[0]) * i64::from(a[1]);
        };
        match side.reversed {
            false => points.windows(2).for_each(|w| pairs(w[0], w[1])),
            true => points.windows(2).rev().for_each(|w| pairs(w[1], w[0])),
        }
    }
    twice.abs()
}

impl Trace {
    /// The traced scene: one still frame the picture's size, its layers
    /// bottom first, each at the canvas's origin.
    pub fn scene(&self) -> Value {
        self.scene_of(|_| true)
    }

    /// The scene with only the ink, on a transparent background: what the
    /// report draws to measure the ink.
    pub fn ink_scene(&self) -> Value {
        let mut scene = self.scene_of(|layer| layer.role == Role::Ink);
        scene["bg"] = json!("#00000000");
        scene
    }

    /// A layer's shape items: its outlines as one filled group, a group
    /// for each stroke, and its traps.
    pub(crate) fn shapes_of(&self, layer: &Layer) -> Vec<Value> {
        let colour = hex(layer.colour);
        let mut outlines: Vec<Value> = layer
            .outlines
            .iter()
            .map(|p| json!({ "path": p }))
            .collect();
        outlines.push(json!({ "fill": colour }));
        let mut shapes = Vec::new();
        if outlines.len() > 1 {
            shapes.push(json!({ "group": outlines }));
        }
        for stroke in &layer.strokes {
            shapes
                .push(json!({ "group": [{ "path": stroke.path }, stroke_style(&colour, stroke)] }));
        }
        if !layer.traps.is_empty() {
            let mut traps: Vec<Value> = layer.traps.iter().map(|p| json!({ "path": p })).collect();
            traps.push(
                json!({ "stroke": colour, "width": self.trap, "cap": "butt", "join": "round" }),
            );
            shapes.push(json!({ "group": traps }));
        }
        shapes
    }

    fn scene_of(&self, keep: impl Fn(&Layer) -> bool) -> Value {
        let layers: Vec<Value> = self
            .layers
            .iter()
            .filter(|l| keep(l))
            .map(|layer| json!({ "id": layer.id, "at": "0 0", "shapes": self.shapes_of(layer) }))
            .collect();
        json!({
            "nakkash": 1,
            "size": format!("{}x{}", self.width, self.height),
            "fps": 24,
            "dur": "1f",
            "bg": self.background.map_or_else(|| "#00000000".to_owned(), hex),
            "layers": layers,
        })
    }
}

#[cfg(test)]
#[path = "../tests/unit/lib.rs"]
mod tests;
