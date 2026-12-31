//! Distortions: effects that move a layer's pixels about. Each works out,
//! for every pixel, the point of the layer's own coordinates it shows, and
//! reads the layer's drawing there, between pixels.
//!
//! Those that tile, wrap or pin at the layer's edges use its box
//! ([`Space::bounds`]); a layer without one, such as shapes or text, uses
//! the frame's box seen from the layer.

use vello_cpu::kurbo::{Affine, Point, Rect, Vec2};

use crate::blur::Edges;
use crate::channel::{Level, Reading};
use crate::colour::{choice, number};
use crate::effect::{ParamValue, Space};
use crate::generate::value_noise;
use crate::pixels::Pixels;

/// The point in `values[i]`.
fn point(values: &[ParamValue], i: usize) -> [f32; 2] {
    match values[i] {
        ParamValue::Point(p) => p,
        _ => unreachable!("`Effect::new` checks the parameter types"),
    }
}

/// The layer's box in its own coordinates: its own, or the frame's.
pub(crate) fn layer_box(pixels: &Pixels, space: &Space) -> Rect {
    distortion_box(space, pixels.width(), pixels.height())
}

/// The box a distortion tiles, wraps or pins at on a grid of `width` by
/// `height` pixels in `space`, in the layer's own coordinates: the layer's
/// own box, or, for a layer without one, the canvas it sits on, else the
/// grid's box seen from the layer.
pub fn distortion_box(space: &Space, width: u16, height: u16) -> Rect {
    space.layer_box().unwrap_or_else(|| {
        let frame = Rect::new(0.0, 0.0, f64::from(width), f64::from(height));
        space.to_layer().bounding_box(frame)
    })
}

/// A distortion's plan: what its values come to. Points and lengths stay
/// in the layer's own coordinates, as the CPU reads them; the box they
/// meet is [`distortion_box`] of the pixels it runs on.
#[derive(Debug, Clone, PartialEq)]
pub enum Distortion {
    /// `displacement-map`.
    DisplacementMap(DisplacementMap),
    /// `turbulent-displace`.
    TurbulentDisplace(TurbulentDisplace),
    /// `polar-coordinates`.
    PolarCoordinates(PolarCoordinates),
    /// `lens-distortion`.
    LensDistortion(LensDistortion),
    /// `repeat-tile`.
    RepeatTile(RepeatTile),
    /// `motion-tile`.
    MotionTile(MotionTile),
    /// `wrap`.
    Wrap(Wrap),
    /// `mirror`.
    Mirror(Mirror),
    /// `bezier-warp`.
    BezierWarp(BezierWarp),
    /// `spherize`.
    Spherize(Spherize),
}

/// `motion-tile`'s plan: the box shrunk to `tile` of itself and repeated
/// around `center`, over `output` of the box about its middle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MotionTile {
    /// Where a tile is centred, in the layer's coordinates.
    pub center: [f32; 2],
    /// A tile's width and height, as shares of the box's.
    pub tile: [f32; 2],
    /// How far the tiles reach, as shares of the box, about its middle.
    pub output: [f32; 2],
    /// What every other column (or row) shifts by, in turns.
    pub phase: f32,
    /// Whether every other tile flips.
    pub mirror: bool,
    /// Whether there is one tile alone, its outermost px drawn out past it
    /// ([D476]).
    ///
    /// [D476]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D476-two-sizes-and-what-lies-past-the-edge.md
    pub hold: bool,
    /// Whether the phase shifts rows rather than columns.
    pub rows: bool,
}

/// `wrap`'s plan: the content moved so the box's middle lands on `to`,
/// wrapping around the box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wrap {
    /// Where the box's middle lands, in the layer's coordinates.
    pub to: [f32; 2],
    /// How much of the layer as it was is kept, 0 to 1; none at 0 or less.
    pub blend: f32,
}

/// `mirror`'s plan: the side of a line its normal faces shows the other
/// side reflected.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mirror {
    /// A point of the line, in the layer's coordinates.
    pub center: [f32; 2],
    /// The sine of the angle of the line's normal from the x axis.
    pub sin: f32,
    /// Its cosine.
    pub cos: f32,
}

/// `polar-coordinates`' plan.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PolarCoordinates {
    /// How far each pixel goes towards where the conversion takes it.
    pub amount: f32,
    /// Whether rings unroll into rows (`polar-to-rect`), rather than rows
    /// rolling into rings.
    pub unroll: bool,
}

/// The span of the box a lens's field of view covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LensField {
    /// Its width.
    Horizontal,
    /// Its height.
    Vertical,
    /// Its diagonal.
    Diagonal,
}

/// `lens-distortion`'s plan.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LensDistortion {
    /// The field of view, in degrees, at most just short of a half turn.
    pub degrees: f64,
    /// Where the lens's axis meets the layer.
    pub center: [f32; 2],
    /// Whether the lens is removed, rather than added.
    pub remove: bool,
    /// The span the field of view covers.
    pub field: LensField,
    /// How many times its width and height the box may grow to; 1 when it
    /// keeps its size.
    pub grow: f64,
}

impl LensDistortion {
    /// Its lens's focal length over `bounds`, in px of the layer; `None`
    /// when it bends nothing.
    pub fn focal(&self, bounds: Rect) -> Option<f64> {
        Lens::new(self, bounds).map(|lens| lens.focal)
    }

    /// The box it draws in, once run on `bounds`: `bounds`, or grown to
    /// hold what the lens draws of it, up to `grow` times its size.
    pub fn shown(&self, bounds: Rect) -> Rect {
        lens_box_of(bounds, self)
    }
}

/// How `repeat-tile` lays its tiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tiling {
    /// Every tile is the box.
    Repeat,
    /// Every other column flips across, every other row upside down.
    Unfold,
    /// Every other row shifts by half a tile.
    Brick,
    /// None: the box only grows.
    Empty,
}

/// `repeat-tile`'s plan.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RepeatTile {
    /// How far the tiles reach right, left, down and up of the box.
    pub reach: [f32; 4],
    /// How they lie.
    pub tiling: Tiling,
}

/// The displacements of `turbulent-displace`, in the order of its choices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Turbulence {
    /// Each axis by its own noise.
    Turbulent,
    /// The same, its finer octaves at half weight.
    TurbulentSmoother,
    /// Out along the noise's slope.
    Bulge,
    /// The same, smoother.
    BulgeSmoother,
    /// Across the slope, round the noise's hills.
    Twist,
    /// The same, smoother.
    TwistSmoother,
    /// Along x only.
    Horizontal,
    /// Along y only.
    Vertical,
    /// Both axes by one noise.
    Cross,
}

/// The wave shape of `wave-warp`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaveShape {
    /// Smooth sinusoidal wave.
    Sine,
    /// Two-level step wave.
    Square,
    /// Piecewise linear saw-back wave.
    Triangle,
    /// Linear ramp dropping once per cycle.
    Sawtooth,
    /// Alternating upper and lower circular arches.
    Circle,
    /// Repeated upper semicircular arch.
    Semicircle,
    /// Unpinned wave along the axis.
    Unpinned,
    /// Piecewise constant random value per cycle.
    Noise,
    /// Smoothly interpolated random value per cycle.
    SmoothNoise,
}

impl WaveShape {
    /// Sample this waveform at `cycle` in `-1.0..=1.0`.
    pub fn sample(self, cycle: f32) -> f32 {
        let f = cycle.rem_euclid(1.0);
        match self {
            WaveShape::Sine | WaveShape::Unpinned => (std::f32::consts::TAU * f).sin(),
            WaveShape::Square => {
                if f < 0.5 {
                    1.0
                } else {
                    -1.0
                }
            }
            WaveShape::Triangle => {
                if f < 0.25 {
                    4.0 * f
                } else if f < 0.75 {
                    2.0 - 4.0 * f
                } else {
                    4.0 * f - 4.0
                }
            }
            WaveShape::Sawtooth => 2.0 * f - 1.0,
            WaveShape::Circle => {
                let sign = if f < 0.5 { 1.0 } else { -1.0 };
                let s = 4.0 * (f % 0.5) - 1.0;
                sign * (1.0 - s * s).max(0.0).sqrt()
            }
            WaveShape::Semicircle => {
                let s = 2.0 * f - 1.0;
                2.0 * (1.0 - s * s).max(0.0).sqrt() - 1.0
            }
            WaveShape::Noise => cycle_hash(cycle.floor() as i64) * 2.0 - 1.0,
            WaveShape::SmoothNoise => {
                let i = cycle.floor() as i64;
                let a = cycle_hash(i) * 2.0 - 1.0;
                let b = cycle_hash(i + 1) * 2.0 - 1.0;
                let t = f * f * (3.0 - 2.0 * f);
                a + (b - a) * t
            }
        }
    }
}

/// Deterministic unit float in `0.0..=1.0` for an integer wave cycle index.
fn cycle_hash(idx: i64) -> f32 {
    let mut x = (idx as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    (x >> 40) as f32 / ((1u32 << 24) as f32)
}

/// Which edges of the box `wave-warp` pins.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WavePinning {
    /// No edge pinned.
    None,
    /// All four edges pinned.
    All,
    /// Left edge pinned.
    Left,
    /// Right edge pinned.
    Right,
    /// Top edge pinned.
    Top,
    /// Bottom edge pinned.
    Bottom,
    /// Left and right edges pinned.
    LeftRight,
    /// Top and bottom edges pinned.
    TopBottom,
}

impl WavePinning {
    /// Attenuation factor in `0.0..=1.0` for `p` inside `bounds` over `margin` px.
    pub fn weight(self, p: [f32; 2], bounds: Rect, margin: f32) -> f32 {
        let fade = |d: f64| ((d as f32) / margin.max(1.0)).clamp(0.0, 1.0);
        let x = f64::from(p[0]);
        let y = f64::from(p[1]);
        let left = fade(x - bounds.x0);
        let right = fade(bounds.x1 - x);
        let top = fade(y - bounds.y0);
        let bottom = fade(bounds.y1 - y);
        match self {
            WavePinning::None => 1.0,
            WavePinning::All => left.min(right).min(top).min(bottom),
            WavePinning::Left => left,
            WavePinning::Right => right,
            WavePinning::Top => top,
            WavePinning::Bottom => bottom,
            WavePinning::LeftRight => left.min(right),
            WavePinning::TopBottom => top.min(bottom),
        }
    }
}

/// `wave-warp`'s plan.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WaveWarp {
    /// Peak-to-trough amplitude in px of the layer.
    pub height: f32,
    /// Wavelength in px of the layer, at least 1.
    pub width: f32,
    /// Wave travel direction in degrees clockwise from straight up.
    pub direction: f32,
    /// Wave cycles per second.
    pub speed: f32,
    /// Phase offset in degrees.
    pub phase: f32,
    /// Waveform shape.
    pub shape: WaveShape,
    /// Which edges stay put.
    pub pinning: WavePinning,
    /// Layer time in seconds.
    pub time: f32,
}

impl Turbulence {
    /// Whether its finer octaves weigh half.
    pub fn smoother(self) -> bool {
        matches!(
            self,
            Turbulence::TurbulentSmoother | Turbulence::BulgeSmoother | Turbulence::TwistSmoother
        )
    }
}

/// Which edges of the box `turbulent-displace` pins.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pinning {
    /// Every edge.
    All,
    /// The left and right edges.
    LeftRight,
    /// The top and bottom edges.
    TopBottom,
    /// None.
    Free,
}

/// `turbulent-displace`'s plan.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TurbulentDisplace {
    /// How far a pixel is read from, as a share of `size`.
    pub amount: f32,
    /// The noise's cell, in px of the layer, at least 1.
    pub size: f32,
    /// Where the noise's lattice starts.
    pub offset: [f32; 2],
    /// How many octaves, at least 1; the last weighs its fraction.
    pub complexity: f32,
    /// The noise's third coordinate, in turns.
    pub evolution: f32,
    /// The noise's seed.
    pub seed: u32,
    /// How the noise moves pixels.
    pub turbulence: Turbulence,
    /// Which edges stay put.
    pub pinning: Pinning,
}

impl TurbulentDisplace {
    /// How many octaves of noise it sums.
    pub fn octaves(&self) -> u32 {
        self.complexity.ceil() as u32
    }
}

/// A level a displacement reads from its map, 0 to 1, 0.5 moving nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapLevel {
    /// The red of the map's straight colour.
    Red,
    /// Its green.
    Green,
    /// Its blue.
    Blue,
    /// Its alpha.
    Alpha,
    /// Its luma, by Rec. 601 weights.
    Luminance,
    /// Its hue.
    Hue,
    /// The mean of its largest and smallest colour.
    Lightness,
    /// Its saturation, as the hue-lightness-saturation model measures it.
    Saturation,
    /// The most one way.
    Full,
    /// Half of that.
    Half,
    /// Nothing.
    Off,
}

/// `displacement-map`'s plan.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DisplacementMap {
    /// The most a pixel moves along x and y, in px of the layer.
    pub most: [f32; 2],
    /// What moves it along x and along y.
    pub from: [MapLevel; 2],
    /// How the map's box lies on the layer's.
    pub lay: Lay,
    /// What a pixel moved past the box reads.
    pub edges: MapEdges,
    /// The levels of the map along x and along y that move nothing.
    pub rest: [f32; 2],
    /// What the map draws nearer to a point, if it does.
    pub zoom: Option<MapZoom>,
}

impl DisplacementMap {
    /// Whether it does no more than move pixels both ways from mid grey,
    /// which is all the kernels do.
    pub fn is_plain(&self) -> bool {
        self.rest == [0.5; 2] && self.zoom.is_none() && self.edges != MapEdges::Repeat
    }
}

/// What a pixel that a displacement map moves past the layer's box reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapEdges {
    /// Nothing.
    Clear,
    /// The other side of the box.
    Wrap,
    /// The box's edge, for a pixel in the box.
    Repeat,
}

/// How a displacement map draws the layer nearer to a point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MapZoom {
    /// How much nearer a pixel is read where the level is 1, as a share of
    /// how far it is.
    pub share: f32,
    /// The point, in the layer's coordinates.
    pub center: [f32; 2],
    /// Which level of the map says how much.
    pub from: MapLevel,
}

/// `bezier-warp`'s plan.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BezierWarp {
    /// How far each of its twelve points moves from where it rests, in px
    /// of the layer: round the box clockwise from its top-left corner, the
    /// corners and the handles a third of the way along each side.
    pub moves: [[f32; 2]; 12],
}

/// Redraws every pixel from the point of the layer `from` gives for the
/// layer point at its centre, or transparent where it gives none. The
/// pixels are drawn into a grid of their own and take the place of the
/// ones they were read from, which are handed back: no copy is made to
/// read from.
fn remap(
    pixels: &mut Pixels,
    space: &Space,
    from: impl Fn([f32; 2]) -> Option<[f32; 2]> + Sync,
) -> Pixels {
    remap_reading(pixels, space, |p, _| from(p))
}

/// [`remap`], with `from` also given the pixels as they were, which a
/// distortion that reads its own layer reads.
fn remap_reading(
    pixels: &mut Pixels,
    space: &Space,
    from: impl Fn([f32; 2], &Pixels) -> Option<[f32; 2]> + Sync,
) -> Pixels {
    remap_with(pixels, space, Edges::Transparent, from)
}

/// [`remap_reading`], reading nothing or the edge px repeated (`edges`)
/// where a source falls past the grid.
fn remap_with(
    pixels: &mut Pixels,
    space: &Space,
    edges: Edges,
    from: impl Fn([f32; 2], &Pixels) -> Option<[f32; 2]> + Sync,
) -> Pixels {
    let source = &*pixels;
    let to: Affine = space.transform;
    let back = space.to_layer();
    // A transform with no inverse flattens the layer to a line or a point:
    // no pixel shows any point of it, so the distortion draws nothing.
    if !back.is_finite() {
        let drawn = Pixels::made(source.width(), source.height(), |_| [0.0; 4]);
        return std::mem::replace(pixels, drawn);
    }
    let width = usize::from(source.width());
    let drawn = Pixels::made(source.width(), source.height(), |i| {
        let at = back.pixel(i % width, i / width);
        match from([at.x as f32, at.y as f32], source) {
            Some([x, y]) => {
                let there = to * Point::new(f64::from(x), f64::from(y));
                match edges {
                    Edges::Transparent => source.sample(there.x, there.y),
                    Edges::Repeat | Edges::Mirror => source.sample_repeating(there.x, there.y),
                }
            }
            None => [0.0; 4],
        }
    });
    std::mem::replace(pixels, drawn)
}

/// [`MotionTile`] from `motion-tile`'s values.
pub(crate) fn motion_tile_plan(values: &[ParamValue]) -> MotionTile {
    let [tile_w, tile_h, out_w, out_h] = std::array::from_fn(|i| number(values, i + 1));
    MotionTile {
        center: point(values, 0),
        tile: [tile_w, tile_h],
        output: [out_w, out_h],
        phase: number(values, 5) / 360.0,
        mirror: choice(values, 6) == 1,
        hold: choice(values, 6) == 2,
        rows: choice(values, 7) == 1,
    }
}

/// The box `motion-tile` draws its tiles over, given the layer's box
/// `bounds`: `output-width` by `output-height` of it about its middle. It
/// is the layer's box after the effect, so tiles past the box are not cut
/// by its clip ([D205]).
///
/// [D205]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D205-motion-tile-draws-past-its-layer-box.md
pub(crate) fn motion_tile_box(bounds: Rect, values: &[ParamValue]) -> Rect {
    let [w, h] = motion_tile_plan(values).output.map(f64::from);
    Rect::from_center_size(bounds.center(), (bounds.width() * w, bounds.height() * h))
}

/// How `motion-tile` reads the box where two tiles meet ([D412]).
///
/// The box may end inside a px of the grid, which its drawing then covers
/// in part, and a point within half a px of its edge reads the clear px
/// past it: either would show through where two tiles meet. There the
/// tiles read the px the box fills instead. Where the tiles end, the box's
/// edge is their edge, and is read as it is.
///
/// [D412]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D412-where-two-tiles-meet-nothing-shows-through.md
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TileJoints {
    /// The least a tile reads, in the layer's coordinates.
    pub least: [f32; 2],
    /// The most it reads.
    pub most: [f32; 2],
    /// How far from the middle of the tiles this holds, each way; nothing
    /// is that near where it never does.
    pub within: [f32; 2],
}

impl TileJoints {
    /// The joints of tiles of the size `tile` over `output`, of the box
    /// `bounds` drawn on a grid in `space`. A box that lies slanted on the
    /// grid, or fills no px, is read as it is.
    pub fn new(space: &Space, bounds: Rect, tile: [f32; 2], output: [f32; 2]) -> TileJoints {
        /// So a px read at its centre is not moved by rounding.
        const HAIR: f64 = 1.0 / 256.0;
        let [a, b, c, d, e, f] = space.transform.as_coeffs();
        let mut joints = TileJoints {
            least: [0.0; 2],
            most: [0.0; 2],
            within: [-1.0; 2],
        };
        if b != 0.0 || c != 0.0 || a == 0.0 || d == 0.0 {
            return joints;
        }
        for (k, (scale, shift, from, to)) in
            [(a, e, bounds.x0, bounds.x1), (d, f, bounds.y0, bounds.y1)]
                .into_iter()
                .enumerate()
        {
            let ends = [from * scale + shift, to * scale + shift];
            // The centres of the first and the last px it fills.
            let first = (ends[0].min(ends[1]) - HAIR).ceil() + 0.5 - HAIR;
            let last = (ends[0].max(ends[1]) + HAIR).floor() - 0.5 + HAIR;
            if first >= last {
                continue;
            }
            let back = |px: f64| (px - shift) / scale;
            let (one, other) = (back(first), back(last));
            let (least, most) = (one.min(other), one.max(other));
            let margin = (least - from).max(to - most) / (to - from) * f64::from(tile[k]);
            joints.least[k] = least as f32;
            joints.most[k] = most as f32;
            joints.within[k] = (f64::from(output[k]) / 2.0 - margin) as f32;
        }
        joints
    }

    /// The joints of one tile of the box `bounds` that is held past its
    /// edges: they hold everywhere, and are the box's own edges where the
    /// box is read as it is.
    #[must_use]
    pub fn held(mut self, bounds: Rect) -> TileJoints {
        for (k, (from, to)) in [(bounds.x0, bounds.x1), (bounds.y0, bounds.y1)]
            .into_iter()
            .enumerate()
        {
            if self.least[k] >= self.most[k] {
                (self.least[k], self.most[k]) = (from as f32, to as f32);
            }
            self.within[k] = f32::MAX;
        }
        self
    }
}

/// `motion-tile`: the layer's box shrunk to `tile-width` by `tile-height`
/// of itself and repeated around `center`, drawn over `output-width` by
/// `output-height` of the box about its middle; with `mirror`, every other
/// tile flips, and `phase` shifts every other column (or row, with `shift`
/// `horizontal`) by that share of a turn. With `hold` there is one tile, and
/// past it lies what is at its edge.
pub(crate) fn motion_tile(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let MotionTile {
        center,
        tile: [tile_w, tile_h],
        output: [out_w, out_h],
        phase,
        mirror,
        hold,
        rows,
    } = motion_tile_plan(values);
    let bounds = layer_box(pixels, space);
    let (origin, size) = (
        [bounds.x0 as f32, bounds.y0 as f32],
        [bounds.width() as f32, bounds.height() as f32],
    );
    let tile = [size[0] * tile_w, size[1] * tile_h].map(|t| t.max(1e-3));
    let output = [size[0] * out_w, size[1] * out_h];
    let middle = [origin[0] + size[0] / 2.0, origin[1] + size[1] / 2.0];
    let mut joints = TileJoints::new(space, bounds, tile, output);
    if hold {
        joints = joints.held(bounds);
    }
    remap(pixels, space, |[x, y]| {
        if (x - middle[0]).abs() > output[0] / 2.0 || (y - middle[1]).abs() > output[1] / 2.0 {
            return None;
        }
        let mut u = [
            (x - center[0]) / tile[0] + 0.5,
            (y - center[1]) / tile[1] + 0.5,
        ];
        // Every other column (or row) shifts by the phase.
        let (across, along) = if rows { (1, 0) } else { (0, 1) };
        if !hold && u[across].floor().rem_euclid(2.0) == 1.0 {
            u[along] += phase;
        }
        let at: [f32; 2] = std::array::from_fn(|i| {
            let f = if hold { u[i] } else { u[i].rem_euclid(1.0) };
            let flipped = mirror && u[i].floor().rem_euclid(2.0) == 1.0;
            let at = origin[i] + (if flipped { 1.0 - f } else { f }) * size[i];
            match ([x, y][i] - middle[i]).abs() < joints.within[i] {
                true => at.max(joints.least[i]).min(joints.most[i]),
                false => at,
            }
        });
        Some(at)
    });
}

/// [`Wrap`] from `wrap`'s values.
pub(crate) fn wrap_plan(values: &[ParamValue]) -> Wrap {
    Wrap {
        to: point(values, 0),
        blend: number(values, 1),
    }
}

/// `wrap`: the layer's content moved so the middle of its box lands on
/// `to`, wrapping around the box; `blend` keeps that much of the layer.
pub(crate) fn wrap(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let Wrap { to, blend } = wrap_plan(values);
    let bounds = layer_box(pixels, space);
    let (origin, size) = (
        [bounds.x0 as f32, bounds.y0 as f32],
        [bounds.width() as f32, bounds.height() as f32],
    );
    let shift = [
        to[0] - origin[0] - size[0] / 2.0,
        to[1] - origin[1] - size[1] / 2.0,
    ];
    let original = remap(pixels, space, |[x, y]| {
        let at = [x - shift[0], y - shift[1]];
        Some(std::array::from_fn(|i| match size[i] > 0.0 {
            true => origin[i] + (at[i] - origin[i]).rem_euclid(size[i]),
            false => at[i],
        }))
    });
    if blend > 0.0 {
        pixels.mix(&original, |_| blend);
    }
}

/// [`Mirror`] from `mirror`'s values.
pub(crate) fn mirror_plan(values: &[ParamValue]) -> Mirror {
    let (sin, cos) = number(values, 1).to_radians().sin_cos();
    Mirror {
        center: point(values, 0),
        sin,
        cos,
    }
}

/// `mirror`: the side of the line through `center` that `angle` faces
/// shows the other side reflected across the line. At 0° the line is
/// upright and the right side shows the left; the angle turns it
/// clockwise, so at 90° the bottom shows the top. Nothing shows outside
/// the layer's box, where the layer has nothing to reflect into.
pub(crate) fn mirror(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let Mirror { center, sin, cos } = mirror_plan(values);
    let bounds = layer_box(pixels, space);
    remap(pixels, space, |[x, y]| {
        if !bounds.contains(Point::new(f64::from(x), f64::from(y))) {
            return None;
        }
        // How far the point lies on the reflected side of the line.
        let beyond = (x - center[0]) * cos + (y - center[1]) * sin;
        Some(match beyond > 0.0 {
            true => [x - 2.0 * beyond * cos, y - 2.0 * beyond * sin],
            false => [x, y],
        })
    });
}

/// `spherize`'s plan: the disc of `radius` about `center` wrapped onto a
/// sphere seen from the front.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spherize {
    /// The sphere's centre, in px of the layer.
    pub center: [f32; 2],
    /// The sphere's radius, in px of the layer.
    pub radius: f32,
}

impl Spherize {
    /// The share of the radius from the centre at which the layer shows,
    /// for a point `share` of the radius out (0 to 1): the arc from the
    /// sphere's front to the point under it, as a share of the quarter
    /// turn to its rim, `asin(share) / (π/2)`. The disc keeps its rim, its
    /// middle swells by π/2 and the layer is squeezed towards the rim.
    pub fn source_share(share: f32) -> f32 {
        share.clamp(0.0, 1.0).asin() / std::f32::consts::FRAC_PI_2
    }

    /// The point of the layer that shows at `at`: inside the disc, the
    /// point along the same ray at [`Spherize::source_share`] of the
    /// radius; outside it, `at` itself.
    pub fn source(&self, at: [f32; 2]) -> [f32; 2] {
        let [dx, dy] = [at[0] - self.center[0], at[1] - self.center[1]];
        let distance = dx.hypot(dy);
        if self.radius <= 0.0 || distance >= self.radius || distance <= 0.0 {
            return at;
        }
        let scale = Self::source_share(distance / self.radius) * self.radius / distance;
        [self.center[0] + dx * scale, self.center[1] + dy * scale]
    }
}

/// [`Spherize`] from `spherize`'s values.
pub(crate) fn spherize_plan(values: &[ParamValue]) -> Spherize {
    Spherize {
        radius: number(values, 0),
        center: point(values, 1),
    }
}

/// `spherize`: the disc of `radius` about `center` drawn as the layer
/// wrapped onto a sphere seen from the front, see [`Spherize::source`];
/// the layer outside the disc stays as it is.
pub(crate) fn spherize(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let plan = spherize_plan(values);
    if plan.radius <= 0.0 {
        return;
    }
    remap(pixels, space, |at| Some(plan.source(at)));
}

/// `page-turn`'s plan: the layer as a page lifted off a line and rolled
/// round a cylinder of `radius`, seen from the front (D230).
///
/// [D230]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D230-a-turned-page-shows-its-flat-part-and-the-front-of-its-curl.md
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageTurn {
    /// A point of the fold line, in px of the layer.
    pub position: [f32; 2],
    /// The unit direction the page turns towards, across the fold line:
    /// the side it points to lies flat, the other side curls.
    pub towards: [f32; 2],
    /// The radius of the cylinder the page rolls round, in px of the layer.
    pub radius: f32,
}

impl PageTurn {
    /// The point of the layer that shows at `at`, or `None` where the
    /// front of the page does not show. On the flat side of the fold line
    /// the page shows as it is. Past the line it rolls up round the
    /// cylinder: a point `s` past the line shows the page `radius ×
    /// asin(s / radius)` past it, the arc the page has gone round to rise
    /// over that point, so the curl's front quarter squeezes the page
    /// towards its rim. Beyond `radius` the page faces away and shows
    /// nothing of its front.
    pub fn source(&self, at: [f32; 2]) -> Option<[f32; 2]> {
        let [dx, dy] = [at[0] - self.position[0], at[1] - self.position[1]];
        // How far `at` lies past the fold line, on the curling side.
        let past = -(dx * self.towards[0] + dy * self.towards[1]);
        if past <= 0.0 {
            return Some(at);
        }
        if past > self.radius {
            return None;
        }
        let arc = self.radius * (past / self.radius).asin();
        let along = arc - past;
        Some([
            at[0] - along * self.towards[0],
            at[1] - along * self.towards[1],
        ])
    }
}

/// [`PageTurn`] from `page-turn`'s values. The direction is in degrees
/// clockwise from up (`classic`), or derived from the selected corner of
/// `bounds` pulled towards `position`.
pub(crate) fn page_turn_plan(values: &[ParamValue], bounds: Option<Rect>) -> Option<PageTurn> {
    let pos = point(values, 0);
    let radius = number(values, 2).max(0.0);
    let controls = values.get(3).map_or(0, |v| match *v {
        ParamValue::Choice(c) => c,
        _ => 0,
    });
    if controls == 0 {
        let (sin, cos) = number(values, 1).to_radians().sin_cos();
        return Some(PageTurn {
            position: pos,
            towards: [sin, -cos],
            radius,
        });
    }
    let b = bounds?;
    let corner = match controls {
        1 => [b.x0 as f32, b.y0 as f32],
        2 => [b.x1 as f32, b.y0 as f32],
        3 => [b.x0 as f32, b.y1 as f32],
        _ => [b.x1 as f32, b.y1 as f32],
    };
    let dx = pos[0] - corner[0];
    let dy = pos[1] - corner[1];
    let dist = dx.hypot(dy);
    if dist < 1e-6 {
        return None;
    }
    Some(PageTurn {
        position: [(corner[0] + pos[0]) * 0.5, (corner[1] + pos[1]) * 0.5],
        towards: [dx / dist, dy / dist],
        radius,
    })
}

/// `page-turn`: the front of the layer turned as a page, see
/// [`PageTurn::source`].
pub(crate) fn page_turn(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let bounds = layer_box(pixels, space);
    let Some(plan) = page_turn_plan(values, Some(bounds)) else {
        return;
    };
    remap(pixels, space, |at| plan.source(at));
}

/// `lens`' plan: the disc of `radius` about `center` bent radially by a
/// quadratic curve in normalized radius (`convergence` above 0 swells the
/// middle outward, below 0 gathers more of the layer inward); nothing shows
/// outside the disc ([D156], [D514]).
///
/// [D156]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D156-a-lens-bends-a-disc-by-a-share-of-the-sphere-and-cuts-the-rest.md
/// [D514]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D514-lens-diagonal-radius-quadratic-convergence-and-bulge-bezier-warp.md
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoundLens {
    /// The lens' centre, in px of the layer.
    pub center: [f32; 2],
    /// The lens' radius, in px of the layer.
    pub radius: f32,
    /// How strongly it bends, -2 to 1: 1 swells the middle outward and
    /// converges the rim to the centre, 0 bends nothing, -2 gathers up to
    /// three radii into the disc.
    pub convergence: f32,
}

impl RoundLens {
    /// How far from the centre the layer shows, in radii, for a point
    /// `share` of the radius out (0 to 1), bent by `convergence`:
    /// `s * (1 - convergence * s * s)`. At 0 nothing bends; near the centre
    /// every bend keeps the layer's own size (slope 1). Below 0 it gathers
    /// more of the layer inward (up to 3 radii at the rim for `-2`); above
    /// 0 it swells the middle outward (reaching 0 at the rim for `1`).
    pub fn source_share(share: f32, convergence: f32) -> f32 {
        let share = share.clamp(0.0, 1.0);
        share * (1.0 - convergence * share * share)
    }

    /// The point of the layer that shows at `at`: inside the disc, the
    /// point along the same ray at [`RoundLens::source_share`] of the radius;
    /// outside it, none.
    pub fn source(&self, at: [f32; 2]) -> Option<[f32; 2]> {
        let [dx, dy] = [at[0] - self.center[0], at[1] - self.center[1]];
        let distance = dx.hypot(dy);
        if self.radius <= 0.0 || distance >= self.radius {
            return None;
        }
        if distance <= 0.0 {
            return Some(at);
        }
        let share = Self::source_share(distance / self.radius, self.convergence);
        let scale = share * self.radius / distance;
        Some([self.center[0] + dx * scale, self.center[1] + dy * scale])
    }
}

/// [`RoundLens`] from `lens`' values: its radius and centre in px of the
/// layer, as the import works them out from the original's Size and the
/// layer's effect space, so the lens is the same however much of the
/// layer a grid holds.
pub(crate) fn round_lens_plan(values: &[ParamValue]) -> RoundLens {
    RoundLens {
        radius: number(values, 0),
        center: point(values, 1),
        convergence: number(values, 2),
    }
}

/// `lens`: the disc of [`RoundLens`] drawn from its sources, the rest of the
/// layer cleared. A source past the grid reads the grid's edge px: the
/// lens gathers the layer from beyond the px it was given, and a layer
/// that fills the frame goes on past it, where a layer that ends inside
/// the grid is clear at its edges anyway.
pub(crate) fn round_lens(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let plan = round_lens_plan(values);
    remap_with(pixels, space, Edges::Repeat, |at, _| plan.source(at));
}

/// [`PolarCoordinates`] from `polar-coordinates`' values.
pub(crate) fn polar_coordinates_plan(values: &[ParamValue]) -> PolarCoordinates {
    PolarCoordinates {
        amount: number(values, 0),
        unroll: choice(values, 1) == 1,
    }
}

/// `polar-coordinates`: with `rect-to-polar`, the point at angle φ
/// counterclockwise from straight up of the box's middle, `r` px from it,
/// shows the layer's point φ/2π of the way across the box and 2·`r` px
/// down from its top: rows become rings, the top row the middle, and the
/// columns run round them from straight up. The bottom row rings the
/// middle at half the box's height (D235). `polar-to-rect`
/// is the inverse, rings unrolled into rows. Each pixel goes
/// `interpolation` of the way from where it is towards where the
/// conversion takes it, and nothing shows outside the box.
pub(crate) fn polar_coordinates(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let PolarCoordinates { amount, unroll } = polar_coordinates_plan(values);
    let bounds = layer_box(pixels, space);
    let (left, top) = (bounds.x0 as f32, bounds.y0 as f32);
    let (width, height) = (bounds.width() as f32, bounds.height() as f32);
    let middle = [left + width / 2.0, top + height / 2.0];
    let turn = std::f32::consts::TAU;
    remap(pixels, space, |[x, y]| {
        if !bounds.contains(Point::new(f64::from(x), f64::from(y))) {
            return None;
        }
        let converted = match unroll {
            false => {
                let (dx, dy) = (x - middle[0], y - middle[1]);
                let angle = (-dx).atan2(-dy).rem_euclid(turn);
                [left + width * angle / turn, top + 2.0 * dx.hypot(dy)]
            }
            true => {
                let angle = turn * (x - left) / width.max(1e-3);
                let radius = (y - top) / 2.0;
                let (sin, cos) = angle.sin_cos();
                [middle[0] - radius * sin, middle[1] - radius * cos]
            }
        };
        Some([
            x + (converted[0] - x) * amount,
            y + (converted[1] - y) * amount,
        ])
    });
}

/// The lens of `lens-distortion`: a lens that draws a ray at angle φ from
/// its axis `focal` · sin φ from the axis, where a pinhole draws it
/// `focal` · tan φ away. Its focal length makes the field of view span the
/// width, height or diagonal of the layer's box as `field` says, from one
/// end to the other.
struct Lens {
    /// Where its axis meets the layer.
    center: Point,
    /// Its focal length, in px of the layer.
    focal: f64,
}

impl Lens {
    /// The lens of the plan, over `bounds`; `None` when it bends nothing:
    /// a field of view of 0, or a box with no span.
    fn new(plan: &LensDistortion, bounds: Rect) -> Option<Lens> {
        let degrees = plan.degrees;
        let half_span = match plan.field {
            LensField::Horizontal => bounds.width() / 2.0,
            LensField::Vertical => bounds.height() / 2.0,
            LensField::Diagonal => bounds.width().hypot(bounds.height()) / 2.0,
        };
        if degrees <= 0.0 || half_span <= 0.0 {
            return None;
        }
        let [x, y] = plan.center;
        Some(Lens {
            center: Point::new(f64::from(x), f64::from(y)),
            focal: half_span / (degrees / 2.0).to_radians().tan(),
        })
    }

    /// How far from the axis the lens draws what a pinhole draws `r` px
    /// from it: always nearer.
    fn bent(&self, r: f64) -> f64 {
        r / (1.0 + (r / self.focal).powi(2)).sqrt()
    }

    /// How far from the axis a pinhole draws what the lens draws `r` px
    /// from it; `None` from the focal length out, which the lens draws
    /// from rays at a right angle to its axis or wider.
    fn unbent(&self, r: f64) -> Option<f64> {
        let left = 1.0 - (r / self.focal).powi(2);
        (left > 0.0).then(|| r / left.sqrt())
    }

    /// Where the point `p` of what it reads shows once drawn, removing
    /// the lens or adding it; `None` where it goes beyond every distance.
    fn moved(&self, p: Point, remove: bool) -> Option<Point> {
        let d = p - self.center;
        let r = d.hypot();
        if r <= 0.0 {
            return Some(p);
        }
        let to = match remove {
            true => self.unbent(r)?,
            false => self.bent(r),
        };
        Some(self.center + d * (to / r))
    }

    /// The point read for the drawn point `p`, removing the lens or adding
    /// it: the inverse of [`Lens::moved`].
    fn read(&self, p: Point, remove: bool) -> Option<Point> {
        let d = p - self.center;
        let r = d.hypot();
        if r <= 0.0 {
            return Some(p);
        }
        let from = match remove {
            true => self.bent(r),
            false => self.unbent(r)?,
        };
        Some(self.center + d * (from / r))
    }
}

/// The layer's box once `lens-distortion` has run on `bounds`: as it was
/// with `grow` `off`; else grown to hold all the lens draws of the box,
/// but no more than twice (`2x`) or four times (`4x`) its width and
/// height about its middle.
pub(crate) fn lens_box(bounds: Rect, values: &[ParamValue]) -> Rect {
    lens_box_of(bounds, &lens_distortion_plan(values))
}

/// [`lens_box`] of a plan.
fn lens_box_of(bounds: Rect, plan: &LensDistortion) -> Rect {
    if plan.grow == 1.0 {
        return bounds;
    }
    let most = plan.grow;
    let Some(lens) = Lens::new(plan, bounds) else {
        return bounds;
    };
    let remove = plan.remove;
    let cap = Rect::from_center_size(bounds.center(), bounds.size() * most);
    // The image of the box's outline holds the image of the box: the lens
    // moves every point along its ray from the axis, keeping their order.
    let corners = [
        Point::new(bounds.x0, bounds.y0),
        Point::new(bounds.x1, bounds.y0),
        Point::new(bounds.x1, bounds.y1),
        Point::new(bounds.x0, bounds.y1),
    ];
    const STEPS: usize = 256;
    let mut held = bounds;
    for side in 0..4 {
        let (from, to) = (corners[side], corners[(side + 1) % 4]);
        for step in 0..STEPS {
            let p = from.lerp(to, step as f64 / STEPS as f64);
            let shown = match lens.moved(p, remove) {
                Some(shown) => shown,
                // Out to infinity along its ray: as far as the cap.
                None => ray_exit(lens.center, p - lens.center, cap).unwrap_or(p),
            };
            held = held.union_pt(shown);
        }
    }
    held.intersect(cap)
}

/// Where the ray from `from` along `along` leaves `rect`, if it starts in
/// it.
fn ray_exit(from: Point, along: Vec2, rect: Rect) -> Option<Point> {
    if !rect.contains(from) {
        return None;
    }
    let reach = |p: f64, d: f64, lo: f64, hi: f64| match d {
        d if d > 0.0 => (hi - p) / d,
        d if d < 0.0 => (lo - p) / d,
        _ => f64::INFINITY,
    };
    let t = reach(from.x, along.x, rect.x0, rect.x1).min(reach(from.y, along.y, rect.y0, rect.y1));
    t.is_finite().then(|| from + along * t)
}

/// [`LensDistortion`] from `lens-distortion`'s values.
pub(crate) fn lens_distortion_plan(values: &[ParamValue]) -> LensDistortion {
    LensDistortion {
        // Just short of a half turn, where the focal length would be 0.
        degrees: f64::from(number(values, 0)).min(179.9),
        center: point(values, 1),
        remove: choice(values, 2) == 1,
        field: match choice(values, 3) {
            0 => LensField::Horizontal,
            1 => LensField::Vertical,
            _ => LensField::Diagonal,
        },
        grow: match choice(values, 4) {
            1 => 2.0,
            2 => 4.0,
            _ => 1.0,
        },
    }
}

/// `lens-distortion`: the layer bent about `center` as a lens whose field
/// of view, `field-of-view` degrees, spans the box's width, height or
/// diagonal (`field`) draws it, or, with `distortion` `remove`, unbent as a
/// pinhole would draw what the lens drew ([`Lens`]). What it draws stays
/// in the box, or the box `grow` lets it reach ([`lens_box`]), and it reads
/// only the box.
pub(crate) fn lens_distortion(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let plan = lens_distortion_plan(values);
    let bounds = layer_box(pixels, space);
    let Some(lens) = Lens::new(&plan, bounds) else {
        return;
    };
    let remove = plan.remove;
    let shown = lens_box_of(bounds, &plan);
    remap(pixels, space, |[x, y]| {
        let p = Point::new(f64::from(x), f64::from(y));
        if !shown.contains(p) {
            return None;
        }
        let at = lens.read(p, remove)?;
        bounds.contains(at).then_some([at.x as f32, at.y as f32])
    });
}

/// Where each of `bezier-warp`'s twelve points rests, in fractions of the
/// layer's box: the corners, and the handles a third of the way along
/// each side, so that at rest each side is straight and the warp changes
/// nothing. In the order of its parameters: round the box clockwise from
/// the top-left corner.
const WARP_REST: [[f64; 2]; 12] = [
    [0.0, 0.0],
    [1.0 / 3.0, 0.0],
    [2.0 / 3.0, 0.0],
    [1.0, 0.0],
    [1.0, 1.0 / 3.0],
    [1.0, 2.0 / 3.0],
    [1.0, 1.0],
    [2.0 / 3.0, 1.0],
    [1.0 / 3.0, 1.0],
    [0.0, 1.0],
    [0.0, 2.0 / 3.0],
    [0.0, 1.0 / 3.0],
];

/// The surface `bezier-warp` lays the layer's box on: a patch bounded by
/// four cubic curves, each side of the box bent through its two handles,
/// filled between them by blending the opposite sides (a Coons patch).
struct Patch {
    /// Its twelve points, in the order of `bezier-warp`'s parameters.
    points: [Point; 12],
    /// The top side from the top-left corner, the right side from the
    /// top-right one, the bottom side from the bottom-left one and the
    /// left side from the top-left one, each as its four control points.
    top: [Point; 4],
    right: [Point; 4],
    bottom: [Point; 4],
    left: [Point; 4],
}

impl Patch {
    /// The patch of the values over `bounds`: each point rests where
    /// [`WARP_REST`] puts it and moves by its value.
    fn new(plan: &BezierWarp, bounds: Rect) -> Patch {
        Patch::of(std::array::from_fn(|i| {
            let [dx, dy] = plan.moves[i];
            let [fx, fy] = WARP_REST[i];
            Point::new(
                bounds.x0 + fx * bounds.width() + f64::from(dx),
                bounds.y0 + fy * bounds.height() + f64::from(dy),
            )
        }))
    }

    /// The patch its twelve points `p` bound.
    fn of(p: [Point; 12]) -> Patch {
        Patch {
            points: p,
            top: [p[0], p[1], p[2], p[3]],
            right: [p[3], p[4], p[5], p[6]],
            bottom: [p[9], p[8], p[7], p[6]],
            left: [p[0], p[11], p[10], p[9]],
        }
    }

    /// The point at `u` across and `v` down, 0 to 1 each way; beyond them
    /// the blend runs on as the same polynomials.
    fn at(&self, u: f64, v: f64) -> Point {
        let curve = |c: &[Point; 4], t: f64| {
            let s = 1.0 - t;
            let w = [s * s * s, 3.0 * s * s * t, 3.0 * s * t * t, t * t * t];
            c.iter()
                .zip(w)
                .fold(Vec2::ZERO, |sum, (p, w)| sum + p.to_vec2() * w)
        };
        let corners = (self.top[0].to_vec2() * (1.0 - u) + self.top[3].to_vec2() * u) * (1.0 - v)
            + (self.bottom[0].to_vec2() * (1.0 - u) + self.bottom[3].to_vec2() * u) * v;
        let across = curve(&self.top, u) * (1.0 - v) + curve(&self.bottom, u) * v;
        let down = curve(&self.left, v) * (1.0 - u) + curve(&self.right, v) * u;
        (across + down - corners).to_point()
    }

    /// How fast the patch moves on the grid `to` takes it to, across and
    /// down, at `u` across and `v` down: in px of the grid for the whole
    /// of `u` or `v`.
    fn speed(&self, to: Affine, u: f64, v: f64) -> (f64, f64) {
        let on_grid = |u: f64, v: f64| to * self.at(u, v);
        let h = 1e-3;
        (
            (on_grid(u + h, v) - on_grid(u - h, v)).hypot() / (2.0 * h),
            (on_grid(u, v + h) - on_grid(u, v - h)).hypot() / (2.0 * h),
        )
    }
}

/// `bezier-warp`'s patch laid on a grid: the pieces it is cut into, flat,
/// and the box it reads.
#[derive(Debug, Clone, PartialEq)]
pub struct WarpMesh {
    /// The patch's twelve points in the layer's coordinates, in the order
    /// of `bezier-warp`'s parameters: round the box clockwise from its
    /// top-left corner, the corners and the handles a third of the way
    /// along each side. The patch blends its four sides, each a cubic
    /// curve through two corners and their side's handles (a Coons
    /// patch).
    pub points: [Point; 12],
    /// How far the pieces reach past each side, as a share of the patch,
    /// across and down: a pixel and a half on the grid, at most a quarter.
    pub margin: [f64; 2],
    /// The corners of the pieces on the grid, [`WARP_PIECES`] + 1 rows of
    /// [`WARP_PIECES`] + 1, row by row: column `i` of row `j` is the
    /// patch's point at [`WarpMesh::uv`] of `i`, `j`.
    pub corners: Vec<Point>,
    /// The part of the box it reads: half a pixel of the grid inside it, so
    /// its edge is smoothed once, by the outline.
    pub inset: Rect,
}

impl WarpMesh {
    /// How far across and down the patch the corner in column `i` of row
    /// `j` lies.
    pub fn uv(&self, i: usize, j: usize) -> (f64, f64) {
        let ([mu, mv], n) = (self.margin, WARP_PIECES);
        (
            -mu + (1.0 + 2.0 * mu) * i as f64 / n as f64,
            -mv + (1.0 + 2.0 * mv) * j as f64 / n as f64,
        )
    }
}

impl BezierWarp {
    /// Its mesh over `bounds`, on the grid `to` takes the layer's
    /// coordinates to; `None` for a box with no area, which it leaves as
    /// it is.
    pub fn mesh(&self, bounds: Rect, to: Affine) -> Option<WarpMesh> {
        if bounds.width() <= 0.0 || bounds.height() <= 0.0 {
            return None;
        }
        let patch = Patch::new(self, bounds);
        let speed = |u: f64, v: f64| patch.speed(to, u, v);
        // A margin past each side, a pixel and a half wide on the grid, so
        // the outline's smoothing has room outside it.
        let slowest = (0..=16)
            .flat_map(|i| {
                let t = i as f64 / 16.0;
                [speed(0.0, t), speed(1.0, t), speed(t, 0.0), speed(t, 1.0)]
            })
            .fold((f64::INFINITY, f64::INFINITY), |(a, b), (u, v)| {
                (a.min(u), b.min(v))
            });
        let margin = |s: f64| (1.5 / s.max(1e-6)).min(0.25);
        let mut mesh = WarpMesh {
            points: patch.points,
            margin: [margin(slowest.0), margin(slowest.1)],
            corners: Vec::new(),
            inset: bounds,
        };
        let n = WARP_PIECES;
        mesh.corners = (0..=n)
            .flat_map(|j| (0..=n).map(move |i| (i, j)))
            .map(|(i, j)| {
                let (u, v) = mesh.uv(i, j);
                to * patch.at(u, v)
            })
            .collect();
        let half = [
            to.as_coeffs()[0].hypot(to.as_coeffs()[1]),
            to.as_coeffs()[2].hypot(to.as_coeffs()[3]),
        ]
        .map(|s| 0.5 / s.max(1e-6));
        mesh.inset = Rect::new(
            bounds.x0 + half[0].min(bounds.width() / 2.0),
            bounds.y0 + half[1].min(bounds.height() / 2.0),
            bounds.x1 - half[0].min(bounds.width() / 2.0),
            bounds.y1 - half[1].min(bounds.height() / 2.0),
        );
        Some(mesh)
    }
}

/// How many pieces `bezier-warp` cuts each side of its patch into: enough
/// that a piece drawn flat strays from the curved patch by well under a
/// pixel for patches of a few thousand px.
pub const WARP_PIECES: usize = 128;

/// [`BezierWarp`] from `bezier-warp`'s values.
pub(crate) fn bezier_warp_plan(values: &[ParamValue]) -> BezierWarp {
    BezierWarp {
        moves: std::array::from_fn(|i| point(values, i)),
    }
}

/// `bezier-warp`: the layer's box laid on the [`Patch`] its twelve points
/// bound, each point moved by its value from where it rests on the box
/// ([`WARP_REST`]): what lies `u` across and `v` down the box shows `u`
/// across and `v` down the patch. Where the patch folds over itself, the
/// part nearer its bottom right shows. Its outline is smoothed over a
/// pixel.
pub(crate) fn bezier_warp(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let bounds = layer_box(pixels, space);
    let to = space.transform;
    let Some(mesh) = bezier_warp_plan(values).mesh(bounds, to) else {
        return;
    };
    let patch = Patch::of(mesh.points);
    let speed = |u: f64, v: f64| patch.speed(to, u, v);
    let n = WARP_PIECES;
    let uv = |i: usize, j: usize| mesh.uv(i, j);
    let (corners, inset) = (&mesh.corners, mesh.inset);
    // Which point of the patch each pixel centre shows, piece by piece.
    let (width, height) = (usize::from(pixels.width()), usize::from(pixels.height()));
    let mut shows: Vec<Option<(f64, f64)>> = vec![None; width * height];
    for j in 0..n {
        for i in 0..n {
            let at = |di: usize, dj: usize| {
                let (u, v) = uv(i + di, j + dj);
                (corners[(j + dj) * (n + 1) + i + di], u, v)
            };
            let quad = [at(0, 0), at(1, 0), at(1, 1), at(0, 1)];
            for tri in [[quad[0], quad[1], quad[2]], [quad[0], quad[2], quad[3]]] {
                cover(&mut shows, width, height, tri);
            }
        }
    }
    let source = pixels.clone();
    for (i, pixel) in pixels.data_mut().iter_mut().enumerate() {
        *pixel = match shows[i] {
            None => [0.0; 4],
            Some((u, v)) => {
                // How far inside the outline the pixel centre lies, in px.
                let (su, sv) = speed(u.clamp(0.0, 1.0), v.clamp(0.0, 1.0));
                let inside = (u.min(1.0 - u) * su).min(v.min(1.0 - v) * sv);
                let kept = (0.5 + inside).clamp(0.0, 1.0) as f32;
                // Read half a pixel inside the box at most, so its edge is
                // smoothed once, by the outline.
                let at = to
                    * Point::new(
                        (bounds.x0 + u * bounds.width()).clamp(inset.x0, inset.x1),
                        (bounds.y0 + v * bounds.height()).clamp(inset.y0, inset.y1),
                    );
                source.sample(at.x, at.y).map(|c| c * kept)
            }
        };
    }
}

/// Marks each pixel whose centre lies in the triangle `tri` of grid points
/// with the patch point there, `u` and `v` interpolated across it.
fn cover(
    shows: &mut [Option<(f64, f64)>],
    width: usize,
    height: usize,
    tri: [(Point, f64, f64); 3],
) {
    let [(a, ua, va), (b, ub, vb), (c, uc, vc)] = tri;
    let area = (b - a).cross(c - a);
    if area.abs() < 1e-12 {
        return;
    }
    let lo = |f: fn(&Point) -> f64| [a, b, c].iter().map(f).fold(f64::INFINITY, f64::min);
    let hi = |f: fn(&Point) -> f64| [a, b, c].iter().map(f).fold(f64::NEG_INFINITY, f64::max);
    let x0 = (lo(|p| p.x) - 0.5).ceil().max(0.0) as usize;
    let y0 = (lo(|p| p.y) - 0.5).ceil().max(0.0) as usize;
    let x1 = ((hi(|p| p.x) - 0.5).floor() + 1.0).clamp(0.0, width as f64) as usize;
    let y1 = ((hi(|p| p.y) - 0.5).floor() + 1.0).clamp(0.0, height as f64) as usize;
    // A hair of overlap so neighbouring triangles leave no gap.
    let eps = -1e-9;
    for y in y0..y1 {
        for x in x0..x1 {
            let p = Point::new(x as f64 + 0.5, y as f64 + 0.5);
            let wa = (b - p).cross(c - p) / area;
            let wb = (c - p).cross(a - p) / area;
            let wc = 1.0 - wa - wb;
            if wa >= eps && wb >= eps && wc >= eps {
                shows[y * width + x] =
                    Some((wa * ua + wb * ub + wc * uc, wa * va + wb * vb + wc * vc));
            }
        }
    }
}

/// [`RepeatTile`] from `repeat-tile`'s values.
pub(crate) fn repeat_tile_plan(values: &[ParamValue]) -> RepeatTile {
    RepeatTile {
        reach: std::array::from_fn(|i| number(values, i)),
        tiling: match choice(values, 4) {
            1 => Tiling::Unfold,
            2 => Tiling::Brick,
            3 => Tiling::Empty,
            _ => Tiling::Repeat,
        },
    }
}

/// `repeat-tile`: the layer's box repeated around itself, as far as
/// `right`, `left`, `down` and `up` reach beyond it. With `repeat` every
/// tile is the box; with `unfold` every other column of tiles flips
/// across and every other row upside down, so neighbours meet at their
/// edges; with `brick` every other row shifts by half a tile; with `none`
/// the box only grows, for the effects after it, and nothing shows
/// outside the box.
pub(crate) fn repeat_tile(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let RepeatTile {
        reach: [right, left, down, up],
        tiling,
    } = repeat_tile_plan(values);
    let bounds = layer_box(pixels, space);
    let reach = Rect::new(
        bounds.x0 - f64::from(left),
        bounds.y0 - f64::from(up),
        bounds.x1 + f64::from(right),
        bounds.y1 + f64::from(down),
    );
    let (origin, size) = (
        [bounds.x0 as f32, bounds.y0 as f32],
        [bounds.width() as f32, bounds.height() as f32],
    );
    if size[0] <= 0.0 || size[1] <= 0.0 {
        return;
    }
    remap(pixels, space, |[x, y]| {
        if !reach.contains(Point::new(f64::from(x), f64::from(y))) {
            return None;
        }
        let row = ((y - origin[1]) / size[1]).floor();
        if tiling == Tiling::Empty && !bounds.contains(Point::new(f64::from(x), f64::from(y))) {
            return None;
        }
        let shift = match tiling == Tiling::Brick && row.rem_euclid(2.0) == 1.0 {
            true => size[0] / 2.0,
            false => 0.0,
        };
        let column = ((x - origin[0] - shift) / size[0]).floor();
        let along = [
            x - origin[0] - shift - column * size[0],
            y - origin[1] - row * size[1],
        ];
        let flips = [column, row].map(|n| tiling == Tiling::Unfold && n.rem_euclid(2.0) == 1.0);
        Some(std::array::from_fn(|i| {
            origin[i]
                + if flips[i] {
                    size[i] - along[i]
                } else {
                    along[i]
                }
        }))
    });
}

/// What the seed of `turbulent-displace`'s noise along y is crossed with,
/// so the two axes move apart.
pub const TURBULENCE_Y_SEED: u32 = 0x5bd1_e995;

/// [`TurbulentDisplace`] from `turbulent-displace`'s values.
pub(crate) fn turbulent_displace_plan(values: &[ParamValue]) -> TurbulentDisplace {
    use Turbulence::*;
    // In the order of `displacement`'s choices; any other moves as the
    // first.
    const TURBULENCES: [Turbulence; 9] = [
        Turbulent,
        TurbulentSmoother,
        Bulge,
        BulgeSmoother,
        Twist,
        TwistSmoother,
        Horizontal,
        Vertical,
        Cross,
    ];
    TurbulentDisplace {
        amount: number(values, 0) / 100.0,
        size: number(values, 1).max(1.0),
        offset: point(values, 2),
        complexity: number(values, 3).max(1.0),
        evolution: number(values, 4) / 360.0,
        seed: number(values, 5).max(0.0) as u32,
        turbulence: TURBULENCES
            .get(choice(values, 6))
            .copied()
            .unwrap_or(Turbulent),
        pinning: match choice(values, 7) {
            0 => Pinning::All,
            1 => Pinning::LeftRight,
            2 => Pinning::TopBottom,
            _ => Pinning::Free,
        },
    }
}

/// `turbulent-displace`: every pixel read from up to `amount`/100 of `size`
/// px away, in a direction a smooth noise of cells `size` px wide gives,
/// in `complexity` octaves moved by `evolution`. Pinned edges of the
/// layer's box stay put, the displacement fading in from them over a cell.
pub(crate) fn turbulent_displace(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let plan = turbulent_displace_plan(values);
    let TurbulentDisplace {
        amount,
        size,
        offset,
        complexity,
        evolution,
        seed,
        turbulence: kind,
        pinning: pins,
    } = plan;
    let bounds = layer_box(pixels, space);
    let (smoother, octaves) = (kind.smoother(), plan.octaves());
    let field = |p: [f32; 2], seed: u32| {
        let (mut sum, mut total, mut weight, mut scale) = (0.0f32, 0.0f32, 1.0f32, 1.0f32);
        for octave in 0..octaves {
            let share = (complexity - octave as f32).min(1.0) * if smoother { 0.5 } else { 1.0 };
            let at = [
                (p[0] - offset[0]) / size * scale,
                (p[1] - offset[1]) / size * scale,
                evolution,
            ];
            sum += (value_noise(at, seed.wrapping_add(octave), 0) - 0.5) * weight * share;
            total += weight * share;
            weight *= 0.5;
            scale *= 2.0;
        }
        if total > 0.0 { 2.0 * sum / total } else { 0.0 }
    };
    // How much of the displacement each axis keeps near pinned edges.
    let pinned = |[x, y]: [f32; 2]| -> [f32; 2] {
        let fade = |d: f32| (d / size).clamp(0.0, 1.0);
        let (x, y) = (f64::from(x), f64::from(y));
        let edges = [
            fade((x - bounds.x0) as f32).min(fade((bounds.x1 - x) as f32)),
            fade((y - bounds.y0) as f32).min(fade((bounds.y1 - y) as f32)),
        ];
        let all = edges[0].min(edges[1]);
        match pins {
            Pinning::All => [all, all],
            Pinning::LeftRight => [edges[0], edges[0]],
            Pinning::TopBottom => [edges[1], edges[1]],
            Pinning::Free => [1.0, 1.0],
        }
    };
    let reach = amount * size;
    // The slope of the noise across a cell, each way.
    let slope = |p: [f32; 2]| {
        let e = size / 8.0;
        let at = |dx: f32, dy: f32| field([p[0] + dx, p[1] + dy], seed);
        [
            (at(e, 0.0) - at(-e, 0.0)) / (2.0 * e) * size / 4.0,
            (at(0.0, e) - at(0.0, -e)) / (2.0 * e) * size / 4.0,
        ]
    };
    remap(pixels, space, |p| {
        let keep = pinned(p);
        let d = match kind {
            // Bulges: out along the noise's slope.
            Turbulence::Bulge | Turbulence::BulgeSmoother => slope(p),
            // Twists: across it, round its hills.
            Turbulence::Twist | Turbulence::TwistSmoother => {
                let [x, y] = slope(p);
                [-y, x]
            }
            Turbulence::Horizontal => [field(p, seed), 0.0],
            Turbulence::Vertical => [0.0, field(p, seed)],
            Turbulence::Cross => {
                let n = field(p, seed);
                [n, n]
            }
            Turbulence::Turbulent | Turbulence::TurbulentSmoother => {
                [field(p, seed), field(p, seed ^ TURBULENCE_Y_SEED)]
            }
        };
        Some([p[0] + d[0] * reach * keep[0], p[1] + d[1] * reach * keep[1]])
    });
}

#[cfg(test)]
#[path = "../tests/unit/distort.rs"]
mod tests;

/// What a displacement reads from the map, for each choice of
/// `horizontal-from` and `vertical-from` (each lists its default first).
const MAP_CHANNELS: [[MapLevel; 11]; 2] = {
    use MapLevel::*;
    [
        [
            Red, Green, Blue, Alpha, Luminance, Hue, Lightness, Saturation, Full, Half, Off,
        ],
        [
            Green, Red, Blue, Alpha, Luminance, Hue, Lightness, Saturation, Full, Half, Off,
        ],
    ]
};

impl MapLevel {
    /// The level of the map's premultiplied `pixel`. Colour channels fade
    /// towards `rest`, the level that moves nothing, as alpha drops; alpha
    /// and constants are read directly.
    fn level(self, pixel: [f32; 4], rest: f32) -> f32 {
        let of = |level: Level| level.of(pixel, Reading::Straight);
        let raw = match self {
            MapLevel::Red => of(Level::Red),
            MapLevel::Green => of(Level::Green),
            MapLevel::Blue => of(Level::Blue),
            MapLevel::Alpha => return of(Level::Alpha),
            MapLevel::Luminance => of(Level::Luminance),
            MapLevel::Hue => of(Level::Hue),
            MapLevel::Lightness => of(Level::Lightness),
            MapLevel::Saturation => of(Level::Saturation),
            MapLevel::Full => return 1.0,
            MapLevel::Half => return 0.75,
            MapLevel::Off => return rest,
        };
        rest + (raw - rest) * pixel[3].clamp(0.0, 1.0)
    }
}

/// How one box, a map's or a matte's, lies on a layer's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lay {
    /// At its own size, its middle on the layer's.
    Center,
    /// Stretched over the layer's box, corner to corner.
    Stretch,
    /// At its own size from the layer's top-left corner, repeated on every side.
    Tile,
}

impl Lay {
    /// The point of `map`, a box in the layer's own coordinates, that the
    /// layer's point `[x, y]` reads, with `map` laid on `target`, the
    /// layer's box.
    pub(crate) fn point(self, target: Rect, map: Rect, [x, y]: [f64; 2]) -> [f64; 2] {
        match self {
            Lay::Stretch => [
                map.x0 + (x - target.x0) / target.width().max(1e-6) * map.width(),
                map.y0 + (y - target.y0) / target.height().max(1e-6) * map.height(),
            ],
            Lay::Tile if map.width() > 0.0 && map.height() > 0.0 => [
                map.x0 + (x - target.x0).rem_euclid(map.width()),
                map.y0 + (y - target.y0).rem_euclid(map.height()),
            ],
            Lay::Center | Lay::Tile => [
                x - target.center().x + map.center().x,
                y - target.center().y + map.center().y,
            ],
        }
    }
}

impl Lay {
    /// The part of the layer's box `target`, in the layer's own
    /// coordinates, that `map`, laid this way, reaches: the map's box
    /// moved onto the layer's middle, the layer's box when stretched over
    /// it, and none when tiled, which reaches everywhere.
    pub fn reach(self, target: Rect, map: Rect) -> Option<Rect> {
        match self {
            Lay::Center => Some(map + (target.center() - map.center())),
            Lay::Stretch => Some(target),
            Lay::Tile if map.width() > 0.0 && map.height() > 0.0 => None,
            // An empty map tiles nothing and lies as a centred one.
            Lay::Tile => Some(map + (target.center() - map.center())),
        }
    }
}

/// The placements of `displacement-map`'s `behaviour`, in the order of
/// its choices.
const MAP_LAYS: [Lay; 3] = [Lay::Center, Lay::Stretch, Lay::Tile];

/// [`DisplacementMap`] from `displacement-map`'s values.
pub(crate) fn displacement_map_plan(values: &[ParamValue]) -> DisplacementMap {
    DisplacementMap {
        most: [number(values, 0), number(values, 1)],
        from: [
            MAP_CHANNELS[0][choice(values, 6)],
            MAP_CHANNELS[1][choice(values, 7)],
        ],
        lay: MAP_LAYS[choice(values, 8)],
        edges: match choice(values, 9) {
            0 => MapEdges::Clear,
            1 => MapEdges::Wrap,
            _ => MapEdges::Repeat,
        },
        rest: [number(values, 2), number(values, 3)],
        zoom: (number(values, 4) != 0.0).then(|| MapZoom {
            share: number(values, 4),
            center: point(values, 5),
            from: ZOOM_CHANNELS[choice(values, 10)],
        }),
    }
}

/// Whether `displacement-map` reads a pixel level to shift pixels, amplifying
/// 8-bit input rounding past `fast` quality's two-level bound ([D502]).
///
/// [D502]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D502-steep-lighting-stylize-matte-and-map-effects-draw-their-input-in-floats.md
pub(crate) fn displacement_map_steep(values: &[ParamValue]) -> bool {
    let hx = number(values, 0);
    let vy = number(values, 1);
    let zoom = number(values, 4);
    (hx.is_finite() && hx != 0.0 && choice(values, 6) < 8)
        || (vy.is_finite() && vy != 0.0 && choice(values, 7) < 8)
        || (zoom.is_finite() && zoom != 0.0)
}

/// The levels of `displacement-map`'s `zoom-from`, in the order of its
/// choices.
const ZOOM_CHANNELS: [MapLevel; 5] = {
    use MapLevel::*;
    [Luminance, Red, Green, Blue, Alpha]
};

/// `displacement-map`: every pixel read from up to `horizontal` and
/// `vertical` px away, by levels of the map layer (its own drawing when it
/// names none) at the same place: 0.5 moves nothing, 1 the most one way
/// and 0 the other, or, with another level at rest, twice the most for each
/// 1 it is away from that. A `zoom` reads each pixel that much nearer to its
/// centre where the level is 1. The map's box sits centred on the layer's, stretched
/// over it, or tiled from its top-left corner, as `behaviour` says; a point the map's box
/// does not reach, such as the top and bottom of a tall layer under a
/// wide map centred on it, does not move; with `edges` `wrap`,
/// what moves past the layer's box comes back on the other side, and with
/// `repeat` a pixel of the box that would read past it reads its edge. The map of
/// a layer that adjusts lies on the canvas instead ([`Input::on`]).
///
/// [`Input::on`]: crate::Input::on
pub(crate) fn displacement_map(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let DisplacementMap {
        most: [most_x, most_y],
        from,
        lay,
        edges,
        rest,
        zoom,
    } = displacement_map_plan(values);
    let target = layer_box(pixels, space);
    // The map is read where it is: the layer it names, or the layer's own
    // pixels as they were before the move.
    let (input, map_box, map_origin) = match &space.input {
        Some(input) => (
            Some(input.pixels()),
            input.bounds.unwrap_or(target),
            input.origin,
        ),
        None => (None, target, [0.0, 0.0]),
    };
    let to = space.transform;
    // Under a layer that adjusts, the map lies on the canvas; what moves
    // past the edge still wraps round the layer's own box.
    let laid_on = space.input.as_ref().and_then(|input| input.on);
    let laid_on = laid_on.unwrap_or(target);
    let reach = lay.reach(laid_on, map_box);
    // Half a px of the grid, in the layer's units, is the middle of an edge
    // px.
    let half = {
        let [a, b, c, d, ..] = space.transform.as_coeffs();
        [a.hypot(b), c.hypot(d)].map(|scale| (0.5 / scale) as f32)
    };
    remap_reading(pixels, space, |p, own| {
        let at = p.map(f64::from);
        // Where the map does not reach, the top and bottom of a tall layer
        // under a wide map centred on it, nothing moves: the reference
        // leaves the layer there as it is.
        let d = match reach.is_none_or(|r| r.contains(Point::new(at[0], at[1]))) {
            true => {
                let [mx, my] = lay.point(laid_on, map_box, at);
                let there = to * Point::new(mx, my);
                let level = input
                    .unwrap_or(own)
                    .sample(there.x - map_origin[0], there.y - map_origin[1]);
                let away = |axis: usize| (from[axis].level(level, rest[axis]) - rest[axis]) * 2.0;
                let mut d = [away(0) * most_x, away(1) * most_y];
                if let Some(zoom) = zoom {
                    let share = zoom.share * zoom.from.level(level, 0.0);
                    for (axis, d) in d.iter_mut().enumerate() {
                        *d -= (p[axis] - zoom.center[axis]) * share;
                    }
                }
                d
            }
            false => [0.0; 2],
        };
        let at = [p[0] + d[0], p[1] + d[1]];
        let inside = target.contains(Point::new(f64::from(p[0]), f64::from(p[1])));
        if edges == MapEdges::Clear || (edges == MapEdges::Repeat && !inside) {
            return Some(at);
        }
        let (origin, size) = (
            [target.x0 as f32, target.y0 as f32],
            [target.width() as f32, target.height() as f32],
        );
        Some(std::array::from_fn(|i| match edges {
            MapEdges::Repeat => {
                let half = half[i].min(size[i] / 2.0);
                at[i].clamp(origin[i] + half, origin[i] + size[i] - half)
            }
            _ if size[i] > 0.0 => origin[i] + (at[i] - origin[i]).rem_euclid(size[i]),
            _ => at[i],
        }))
    });
}

/// [`WaveWarp`] from `wave-warp`'s values at the layer's time in `space`.
pub(crate) fn wave_warp_plan(values: &[ParamValue], space: &Space) -> WaveWarp {
    WaveWarp {
        height: number(values, 0),
        width: number(values, 1).max(1.0),
        direction: number(values, 2),
        speed: number(values, 3),
        phase: number(values, 4),
        shape: match choice(values, 5) {
            0 => WaveShape::Sine,
            1 => WaveShape::Square,
            2 => WaveShape::Triangle,
            3 => WaveShape::Sawtooth,
            4 => WaveShape::Circle,
            5 => WaveShape::Semicircle,
            6 => WaveShape::Unpinned,
            7 => WaveShape::Noise,
            _ => WaveShape::SmoothNoise,
        },
        pinning: match choice(values, 6) {
            0 => WavePinning::None,
            1 => WavePinning::All,
            2 => WavePinning::Left,
            3 => WavePinning::Right,
            4 => WavePinning::Top,
            5 => WavePinning::Bottom,
            6 => WavePinning::LeftRight,
            _ => WavePinning::TopBottom,
        },
        time: space.time as f32,
    }
}

/// `wave-warp`: bends the layer along a periodic wave of peak-to-trough
/// `height` px and wavelength `width` px travelling along `direction`,
/// advancing `speed` cycles per second from `phase` degrees; pinned edges
/// of the layer's box stay put.
pub(crate) fn wave_warp(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let plan = wave_warp_plan(values, space);
    if plan.height == 0.0 {
        return;
    }
    let bounds = layer_box(pixels, space);
    let center = bounds.center();
    let origin = [center.x as f32, center.y as f32];
    let rad = plan.direction.to_radians();
    let (sin, cos) = rad.sin_cos();
    // Travel vector (clockwise from straight up); perpendicular is `[cos, sin]`.
    let travel = [sin, -cos];
    let perp = [cos, sin];
    let half_height = plan.height * 0.5;
    let time_phase = plan.speed * plan.time + plan.phase / 360.0;
    remap(pixels, space, |p| {
        let along = (p[0] - origin[0]) * travel[0] + (p[1] - origin[1]) * travel[1];
        let cycle = along / plan.width - time_phase;
        let weight = plan.pinning.weight(p, bounds, plan.width);
        let disp = half_height * plan.shape.sample(cycle) * weight;
        Some([p[0] - perp[0] * disp, p[1] - perp[1] * disp])
    });
}

/// `ripple`: displaces pixels with concentric waves radiating from `center`
/// within `radius` % of the layer's half-diagonal ([D246]).
///
/// [D246]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D246-ripple-displaces-pixels-along-concentric-animated-waves.md
pub(crate) fn ripple(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let radius = number(values, 0);
    let height = number(values, 4);
    if radius <= 0.0 || height <= 0.0 {
        return;
    }
    let center = point(values, 1);
    let speed = number(values, 2);
    let width = number(values, 3).max(0.1);
    let phase = number(values, 5).to_radians();
    let symmetric = choice(values, 6) == 1;
    let bounds = layer_box(pixels, space);
    let max_r = (radius / 100.0) * 0.5 * (bounds.width().hypot(bounds.height()) as f32);
    if max_r <= 0.0 {
        return;
    }
    let wavelength = width * 2.0;
    let amp = height * 0.5;
    let time_phase = (space.time as f32) * speed * std::f32::consts::TAU;
    remap(pixels, space, |p| {
        let dx = p[0] - center[0];
        let dy = p[1] - center[1];
        let dist = dx.hypot(dy);
        if dist <= 1e-4 || dist >= max_r {
            return Some(p);
        }
        let env = 1.0 - dist / max_r;
        if symmetric {
            let wave = (std::f32::consts::TAU * dist / wavelength - time_phase + phase).sin();
            let d = amp * env * wave;
            Some([p[0] + dx / dist * d, p[1] + dy / dist * d])
        } else {
            let ax = (std::f32::consts::TAU * dx / wavelength - time_phase + phase).sin();
            let ay = (std::f32::consts::TAU * dy / wavelength - time_phase + phase).sin();
            Some([p[0] + amp * env * ay, p[1] + amp * env * ax])
        }
    });
}

/// Deterministic splitmix64 mixer returning a uniform value in `[-1.0, 1.0]`.
#[inline]
fn scatter_hash(x0: i32, y0: i32, seed: u64, channel: u64) -> f32 {
    let mut z = ((x0 as u32 as u64) << 32)
        ^ (y0 as u32 as u64)
        ^ seed.wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ channel.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    let u = (z >> 40) as f32 / ((1u32 << 24) as f32);
    u * 2.0 - 1.0
}

/// `scatter`: deterministically relocates pixels by a pseudo-random offset
/// within `amount` px along `grain` axes ([D247]).
///
/// [D247]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D247-scatter-relocates-pixels-by-a-deterministic-random-offset.md
pub(crate) fn scatter(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let amount = number(values, 0);
    if amount <= 0.0 {
        return;
    }
    let grain = choice(values, 1);
    let randomize = choice(values, 2) == 1;
    let seed = if randomize {
        space.time.to_bits()
    } else {
        0x5CA7_7E41_u64
    };
    let bounds = layer_box(pixels, space);
    let (x_lo, x_hi) = (
        bounds.x0 as f32 + 0.5,
        (bounds.x1 as f32 - 0.5).max(bounds.x0 as f32 + 0.5),
    );
    let (y_lo, y_hi) = (
        bounds.y0 as f32 + 0.5,
        (bounds.y1 as f32 - 0.5).max(bounds.y0 as f32 + 0.5),
    );
    remap(pixels, space, |p| {
        let x0 = p[0].floor() as i32;
        let y0 = p[1].floor() as i32;
        let dx = if grain == 2 {
            0.0
        } else {
            (scatter_hash(x0, y0, seed, 0) * amount).round()
        };
        let dy = if grain == 1 {
            0.0
        } else {
            (scatter_hash(x0, y0, seed, 1) * amount).round()
        };
        Some([(p[0] + dx).clamp(x_lo, x_hi), (p[1] + dy).clamp(y_lo, y_hi)])
    });
}

/// `twirl`: rotates pixels around `center` by `angle` degrees with
/// raised-cosine radial falloff `0.5 * (1 + cos(pi * dist / max_r))` to
/// zero at `radius` % of the layer's longer side ([D248], [D511]).
///
/// [D248]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D248-twirl-rotates-pixels-around-a-centre-with-radial-falloff.md
/// [D511]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D511-twirl-uses-longer-side-radius-and-raised-cosine-falloff.md
pub(crate) fn twirl(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let angle = number(values, 0);
    let radius = number(values, 1);
    if angle == 0.0 || radius <= 0.0 {
        return;
    }
    let center = point(values, 2);
    let bounds = layer_box(pixels, space);
    let max_r = (radius / 100.0) * (bounds.width().max(bounds.height()) as f32);
    if !max_r.is_finite() || max_r <= 0.0 {
        return;
    }
    let angle_rad = angle.to_radians();
    remap(pixels, space, |p| {
        let dx = p[0] - center[0];
        let dy = p[1] - center[1];
        let dist = dx.hypot(dy);
        if dist >= max_r {
            return Some(p);
        }
        let u = dist / max_r;
        let falloff = 0.5 * (1.0 + (std::f32::consts::PI * u).cos());
        let theta = -angle_rad * falloff;
        let (s, c) = theta.sin_cos();
        Some([center[0] + dx * c - dy * s, center[1] + dx * s + dy * c])
    });
}

/// `scale-wipe`: stretches pixels on the `direction` side of `center` along
/// `direction` (degrees clockwise from up) by `1 + stretch` ([D249]).
///
/// [D249]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D249-scale-wipe-stretches-pixels-across-a-directed-line.md
pub(crate) fn scale_wipe(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let stretch = number(values, 0);
    if stretch <= 0.0 {
        return;
    }
    let center = point(values, 1);
    let rad = number(values, 2).to_radians();
    // Unit vector pointing along `direction` (clockwise from up).
    let axis = [rad.sin(), -rad.cos()];
    let pull = stretch / (1.0 + stretch);
    remap(pixels, space, |p| {
        let d = (p[0] - center[0]) * axis[0] + (p[1] - center[1]) * axis[1];
        if d <= 0.0 {
            return Some(p);
        }
        let shift = d * pull;
        Some([p[0] - axis[0] * shift, p[1] - axis[1] * shift])
    });
}

/// `tiler`: scales the layer about `center` by `scale` and wraps coordinates
/// modulo the layer's bounds, blending back with the original by `blend`.
pub(crate) fn tiler(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let scale = number(values, 0);
    let blend = number(values, 2).clamp(0.0, 1.0);
    if (scale - 1.0).abs() <= 1e-6 || scale <= 1e-4 || blend >= 1.0 {
        return;
    }
    let center = point(values, 1);
    let Some(bounds) = space.bounds else {
        return;
    };
    let w = (bounds.x1 - bounds.x0) as f32;
    let h = (bounds.y1 - bounds.y0) as f32;
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let x0 = bounds.x0 as f32;
    let y0 = bounds.y0 as f32;
    let before = (blend > 0.0).then(|| pixels.clone());
    remap(pixels, space, |p| {
        let tx = (p[0] - center[0]) / scale + center[0];
        let ty = (p[1] - center[1]) / scale + center[1];
        let sx = x0 + (tx - x0).rem_euclid(w);
        let sy = y0 + (ty - y0).rem_euclid(h);
        Some([sx, sy])
    });
    if let Some(orig) = before {
        for (dst, src) in pixels.data_mut().iter_mut().zip(orig.data()) {
            for c in 0..4 {
                dst[c] = dst[c] * (1.0 - blend) + src[c] * blend;
            }
        }
    }
}

/// How far one unit of a `bender`'s `amount` moves its most bent row, in px
/// of the layer, measured on a reference ([D297]).
///
/// [D297]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D297-a-bender-moves-its-most-bent-row-ten-px-a-unit.md
pub(crate) const BENDER_PX_PER_AMOUNT: f32 = 10.0;

/// `bender`: bends pixels laterally perpendicular to the spine from `base` to
/// `top` according to `curve` (`bend`, `marilyn`, `sharp`, `boxer`) and
/// `amount`.
///
/// Each unit of `amount` moves the most bent row [`BENDER_PX_PER_AMOUNT`] px,
/// however long the spine ([D297]); `proportional` `on` scales that by the
/// spine's length over 100 px. `marilyn` lifts the middle of the spine and
/// rests at both ends, `sin²(πt)`: the rows of a reference it bends are its
/// unbent rows shifted by that profile.
///
/// [D297]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D297-a-bender-moves-its-most-bent-row-ten-px-a-unit.md
pub(crate) fn bender(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let amount = number(values, 0);
    if amount.abs() <= 1e-6 {
        return;
    }
    let top = point(values, 1);
    let base = point(values, 2);
    let curve = choice(values, 3);
    let proportional = choice(values, 4) == 1;
    let vx = top[0] - base[0];
    let vy = top[1] - base[1];
    let len = vx.hypot(vy);
    if len <= 1e-4 {
        return;
    }
    let axis = [vx / len, vy / len];
    let perp = [-axis[1], axis[0]];
    let scale = amount * BENDER_PX_PER_AMOUNT * if proportional { len / 100.0 } else { 1.0 };
    remap(pixels, space, |p| {
        let along = (p[0] - base[0]) * axis[0] + (p[1] - base[1]) * axis[1];
        let t = along / len;
        let f = match curve {
            // marilyn: a smooth bulge between base (0) and top (1) that
            // leaves both ends at rest
            1 => {
                if (0.0..=1.0).contains(&t) {
                    (std::f32::consts::PI * t).sin().powi(2)
                } else {
                    0.0
                }
            }
            // sharp: linear cantilever above base
            2 => t.max(0.0),
            // boxer: constant step inside [0, 1]
            3 => {
                if (0.0..=1.0).contains(&t) {
                    1.0
                } else {
                    0.0
                }
            }
            // bend (default): smooth quadratic cantilever above base
            _ => {
                if t <= 0.0 {
                    0.0
                } else if t < 1.0 {
                    t * t
                } else {
                    2.0 * t - 1.0
                }
            }
        };
        let shift = f * scale;
        Some([p[0] - perp[0] * shift, p[1] - perp[1] * shift])
    });
}

/// `hex-tile`: maps each pixel into a regular flat-top hexagonal lattice of
/// circumradius `radius` rotated by `rotation` around `center`, tiling or
/// folding seamlessly back into the centre hexagon.
pub(crate) fn hex_tile(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let radius = number(values, 0);
    if radius <= 1e-3 {
        return;
    }
    let center = point(values, 1);
    let rot = number(values, 2).to_radians();
    let render = choice(values, 4);
    let lock_center = choice(values, 5) == 1;
    let (sin_r, cos_r) = rot.sin_cos();
    let sqrt3 = 3.0f32.sqrt();
    remap(pixels, space, |p| {
        let dx = p[0] - center[0];
        let dy = p[1] - center[1];
        // Rotate into lattice coordinates
        let u = dx * cos_r + dy * sin_r;
        let v = -dx * sin_r + dy * cos_r;
        // Fractional axial coordinates for flat-top hexes
        let qf = (2.0 / 3.0) * u / radius;
        let rf = ((-1.0 / 3.0) * u + (sqrt3 / 3.0) * v) / radius;
        let sf = -qf - rf;
        // Cube rounding to nearest hex centre
        let mut qi = qf.round();
        let mut ri = rf.round();
        let si = sf.round();
        let dq = (qi - qf).abs();
        let dr = (ri - rf).abs();
        let ds = (si - sf).abs();
        if dq > dr && dq > ds {
            qi = -ri - si;
        } else if dr > ds {
            ri = -qi - si;
        }
        let hx = radius * 1.5 * qi;
        let hy = radius * sqrt3 * (ri + 0.5 * qi);
        let mut lu = u - hx;
        let mut lv = v - hy;
        let is_center = qi == 0.0 && ri == 0.0;
        match render {
            // fold-aligned
            1 => {
                if (qi as i32) & 1 != 0 {
                    lu = -lu;
                }
                if (ri as i32) & 1 != 0 {
                    lv = -lv;
                }
            }
            // fold-seamlessly (6-fold dihedral symmetry)
            2 => {
                let d = lu.hypot(lv);
                let sector = std::f32::consts::FRAC_PI_3;
                let mut ang = lv.atan2(lu).rem_euclid(2.0 * sector);
                if ang > sector {
                    ang = 2.0 * sector - ang;
                }
                lu = d * ang.cos();
                lv = d * ang.sin();
            }
            // tile
            _ => {}
        }
        let (rx, ry) = if lock_center && is_center {
            (dx, dy)
        } else {
            (lu * cos_r - lv * sin_r, lu * sin_r + lv * cos_r)
        };
        Some([center[0] + rx, center[1] + ry])
    });
}

/// `stereo-3d`: combines horizontally and vertically offset left and right
/// views in anaglyph, difference, interlaced, side-by-side, or over-under
/// stereoscopic modes.
pub(crate) fn stereo_3d(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let convergence = number(values, 0);
    let vertical = number(values, 1);
    let balance = number(values, 2).clamp(0.0, 1.0);
    let view = choice(values, 3);
    let swap = choice(values, 4) == 1;
    let units_percent = choice(values, 5) == 0;
    let Some(bounds) = space.bounds else {
        return;
    };
    let w = (bounds.x1 - bounds.x0) as f32;
    let h = (bounds.y1 - bounds.y0) as f32;
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let to: Affine = space.transform;
    let back = space.to_layer();
    if !back.is_finite() {
        return;
    }
    let scale_x = if units_percent { w } else { 1.0 };
    let scale_y = if units_percent { h } else { 1.0 };
    let sign = if swap { 1.0 } else { -1.0 };
    let dx = sign * 2.0 * convergence * scale_x;
    let dy = -sign * vertical * scale_y;
    if dx.abs() <= 1e-4 && dy.abs() <= 1e-4 && view == 8 {
        return;
    }
    let source = pixels.clone();
    let width = usize::from(source.width());
    let sample_at = |x: f32, y: f32| -> [f32; 4] {
        let there = to * Point::new(f64::from(x), f64::from(y));
        source.sample(there.x, there.y)
    };
    let luma = |p: [f32; 4]| 0.299 * p[0] + 0.587 * p[1] + 0.114 * p[2];
    let x0 = bounds.x0 as f32;
    let y0 = bounds.y0 as f32;
    let drawn = Pixels::made(source.width(), source.height(), |i| {
        let px = i % width;
        let py = i / width;
        let at = back.pixel(px, py);
        let (x, y) = (at.x as f32, at.y as f32);
        let l = sample_at(x - dx * 0.5, y);
        let r = sample_at(x + dx * 0.5, y + dy);
        let diff_a = l[3].max(r[3]);
        let a = 0.5 * (l[3] + r[3]);
        match view {
            // stereo-pair (side by side)
            0 => {
                let u = (x - x0) / w;
                if u < 0.5 {
                    sample_at(x0 + u * 2.0 * w - dx * 0.5, y)
                } else {
                    sample_at(x0 + (u - 0.5) * 2.0 * w + dx * 0.5, y + dy)
                }
            }
            // over-under
            1 => {
                let v = (y - y0) / h;
                if v < 0.5 {
                    sample_at(x - dx * 0.5, y0 + v * 2.0 * h)
                } else {
                    sample_at(x + dx * 0.5, y0 + (v - 0.5) * 2.0 * h + dy)
                }
            }
            // interlace
            2 => {
                if py & 1 == 0 {
                    l
                } else {
                    r
                }
            }
            // difference
            3 => [
                (l[0] - r[0]).abs(),
                (l[1] - r[1]).abs(),
                (l[2] - r[2]).abs(),
                diff_a,
            ],
            // red-green / balanced-red-green
            4 | 6 => {
                let lr = luma(l);
                let rg = luma(r);
                let damp = if view == 6 { 1.0 - 0.35 * balance } else { 1.0 };
                [(lr * damp).clamp(0.0, a), (rg * damp).clamp(0.0, a), 0.0, a]
            }
            // red-blue / balanced-red-blue
            5 | 7 => {
                let lr = luma(l);
                let rb = luma(r);
                let damp = if view == 7 { 1.0 - 0.35 * balance } else { 1.0 };
                [(lr * damp).clamp(0.0, a), 0.0, (rb * damp).clamp(0.0, a), a]
            }
            // balanced-colored-red-blue (code 12)
            _ => {
                let damp = 1.0 - 0.25 * balance;
                let out_r = (l[0] * damp + luma(l) * (1.0 - damp)).clamp(0.0, a);
                let out_g = r[1].clamp(0.0, a);
                let out_b = r[2].clamp(0.0, a);
                [out_r, out_g, out_b, a]
            }
        }
    });
    *pixels = drawn;
}

/// `card-wipe`: splits the layer into a `rows × columns` grid of cards that
/// foreshorten and flip away progressively as `completion` runs from 0 to 1,
/// viewed through a virtual perspective camera at `camera-distance` (2.0 =
/// unscaled 1:1) orbited by `(camera-rotation-x, camera-rotation-y,
/// camera-rotation-z)`.
pub(crate) fn card_wipe(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    const FOCAL: f32 = 2.0;

    let completion = number(values, 0).clamp(0.0, 1.0);
    let camera_distance = number(values, 7).clamp(0.05, 100.0);
    let camera_rx = number(values, 8).to_radians();
    let camera_ry = number(values, 9).to_radians();
    let camera_rz = number(values, 10).to_radians();
    let identity_camera = (camera_distance - FOCAL).abs() <= 1e-5
        && camera_rx.abs() <= 1e-5
        && camera_ry.abs() <= 1e-5
        && camera_rz.abs() <= 1e-5;
    if completion <= 0.0 && identity_camera {
        return;
    }
    if completion >= 1.0 {
        pixels.data_mut().fill([0.0; 4]);
        return;
    }
    let width_frac = number(values, 1).clamp(0.01, 1.0);
    let nrows = number(values, 2).round().clamp(1.0, 200.0) as usize;
    let ncols = number(values, 3).round().clamp(1.0, 200.0) as usize;
    let card_scale = number(values, 4).clamp(0.01, 10.0);
    let randomness = number(values, 5).clamp(0.0, 1.0);
    let seed = number(values, 6).max(0.0) as u32;
    let flip_axis = choice(values, 11);
    let order = choice(values, 13);

    let Some(bounds) = space.bounds else {
        return;
    };
    let w = (bounds.x1 - bounds.x0) as f32;
    let h = (bounds.y1 - bounds.y0) as f32;
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let x0 = bounds.x0 as f32;
    let y0 = bounds.y0 as f32;
    let center_x = x0 + 0.5 * w;
    let center_y = y0 + 0.5 * h;
    let cw = w / ncols as f32;
    let ch = h / nrows as f32;

    // Columns of R = R_z(rz) * R_y(ry) * R_x(rx): transformed plane basis U, V and normal N.
    let (sx, cx_r) = camera_rx.sin_cos();
    let (sy, cy_r) = camera_ry.sin_cos();
    let (sz, cz_r) = camera_rz.sin_cos();
    let basis_u = [cz_r * cy_r, sz * cy_r, -sy];
    let basis_v = [
        cz_r * sy * sx - sz * cx_r,
        sz * sy * sx + cz_r * cx_r,
        cy_r * sx,
    ];
    let normal = [
        cz_r * sy * cx_r + sz * sx,
        sz * sy * cx_r - cz_r * sx,
        cy_r * cx_r,
    ];

    let card_hash = |r: usize, c: usize, salt: u32| -> f32 {
        let mut h = (r as u32).wrapping_mul(0x9E37_79B9)
            ^ (c as u32).wrapping_mul(0x85EB_CA6B)
            ^ seed.wrapping_add(salt).wrapping_mul(0xC2B2_AE35);
        h ^= h >> 16;
        h = h.wrapping_mul(0x2C1B_3C6D);
        h ^= h >> 15;
        h = h.wrapping_mul(0x297A_2D39);
        ((h ^ (h >> 15)) >> 8) as f32 * (1.0 / 16_777_216.0)
    };

    remap(pixels, space, |p| {
        let q = if identity_camera {
            p
        } else {
            let dx = (p[0] - center_x) / w;
            let dy = (p[1] - center_y) / w;
            let denom = normal[0] * dx + normal[1] * dy + normal[2] * FOCAL;
            if denom.abs() <= 1e-6 {
                return None;
            }
            let t = (normal[2] * camera_distance) / denom;
            if t <= 1e-4 {
                return None;
            }
            let rx = t * dx;
            let ry = t * dy;
            let rz = t * FOCAL - camera_distance;
            let u = basis_u[0] * rx + basis_u[1] * ry + basis_u[2] * rz;
            let v = basis_v[0] * rx + basis_v[1] * ry + basis_v[2] * rz;
            [center_x + u * w, center_y + v * w]
        };

        let nx = (q[0] - x0) / w;
        let ny = (q[1] - y0) / h;
        if !(0.0..1.0).contains(&nx) || !(0.0..1.0).contains(&ny) {
            return None;
        }
        let col = ((nx * ncols as f32).floor() as usize).min(ncols - 1);
        let row = ((ny * nrows as f32).floor() as usize).min(nrows - 1);
        let u_ord = if ncols > 1 {
            col as f32 / (ncols - 1) as f32
        } else {
            0.5
        };
        let v_ord = if nrows > 1 {
            row as f32 / (nrows - 1) as f32
        } else {
            0.5
        };
        let ord = match order {
            // right-to-left
            1 => 1.0 - u_ord,
            // top-to-bottom
            2 => v_ord,
            // bottom-to-top
            3 => 1.0 - v_ord,
            // top-left-to-bottom-right
            4 => 0.5 * (u_ord + v_ord),
            // top-right-to-bottom-left
            5 => 0.5 * ((1.0 - u_ord) + v_ord),
            // bottom-left-to-top-right
            6 => 0.5 * (u_ord + (1.0 - v_ord)),
            // bottom-right-to-top-left
            7 => 0.5 * ((1.0 - u_ord) + (1.0 - v_ord)),
            // left-to-right / gradient fallback
            _ => u_ord,
        };
        let rand_t = card_hash(row, col, 1);
        let trigger = ord * (1.0 - randomness) + rand_t * randomness;
        let start = trigger * (1.0 - width_frac);
        let progress = ((completion - start) / width_frac).clamp(0.0, 1.0);
        if progress >= 0.5 {
            return None;
        }
        let cx = x0 + (col as f32 + 0.5) * cw;
        let cy = y0 + (row as f32 + 0.5) * ch;
        let mut lx = (q[0] - cx) / cw;
        let mut ly = (q[1] - cy) / ch;
        let cos_a = (std::f32::consts::PI * progress).cos().max(1e-4);
        let axis_y = match flip_axis {
            0 => false,
            1 => true,
            _ => card_hash(row, col, 7) >= 0.5,
        };
        if axis_y {
            lx /= cos_a * card_scale;
            ly /= card_scale;
        } else {
            lx /= card_scale;
            ly /= cos_a * card_scale;
        }
        if lx.abs() > 0.5 || ly.abs() > 0.5 {
            return None;
        }
        Some([cx + lx * cw, cy + ly * ch])
    });
}

/// Inverts the cubic Bezier axial bulge mapping
/// `u_dst = u_src * (1 + 0.5 * bend * (1 - u_src^2))` for `bend` in `[-1, 1]`.
fn invert_bulge_axis(u_dst: f32, bend: f32) -> f32 {
    let k = 0.5 * f64::from(bend);
    if k.abs() < 1e-6 {
        return u_dst;
    }
    let y = f64::from(u_dst);
    if k > 0.0 {
        if y.abs() > 1.0 {
            return u_dst;
        }
        let p = (1.0 + k) / k;
        let q = y / k;
        let r = 2.0 * (p / 3.0).sqrt();
        let arg = (3.0 * q / (p * r)).clamp(-1.0, 1.0);
        (r * (arg.asin() / 3.0).sin()) as f32
    } else {
        let m = -k;
        let p = (1.0 - m) / m;
        let q = y / m;
        let r = 2.0 * (p / 3.0).sqrt();
        (r * ((3.0 * q / (p * r)).asinh() / 3.0).sinh()) as f32
    }
}

/// `shape-warp`: parametric envelope distortion (`arc`, `arch`, `bulge`,
/// `flag`, `wave`, `fish`, `rise`, `fisheye`, `inflate`, `squeeze`, `twist`)
/// along horizontal or vertical axes with perspective distortion.
pub(crate) fn shape_warp(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let bend = number(values, 0).clamp(-1.0, 1.0);
    let h_dist = number(values, 1).clamp(-1.0, 1.0);
    let v_dist = number(values, 2).clamp(-1.0, 1.0);
    if bend.abs() <= 1e-6 && h_dist.abs() <= 1e-6 && v_dist.abs() <= 1e-6 {
        return;
    }
    let style = choice(values, 3);
    let vertical = choice(values, 4) == 1;
    let Some(bounds) = space.bounds else {
        return;
    };
    let w = (bounds.x1 - bounds.x0) as f32;
    let h = (bounds.y1 - bounds.y0) as f32;
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let cx = ((bounds.x0 + bounds.x1) * 0.5) as f32;
    let cy = ((bounds.y0 + bounds.y1) * 0.5) as f32;
    let hw = w * 0.5;
    let hh = h * 0.5;
    let pi = std::f32::consts::PI;

    remap(pixels, space, |p| {
        let nx = (p[0] - cx) / hw;
        let ny = (p[1] - cy) / hh;
        let (mut u, mut v) = if vertical { (ny, nx) } else { (nx, ny) };
        let (hd, vd) = if vertical {
            (v_dist, h_dist)
        } else {
            (h_dist, v_dist)
        };
        if hd.abs() > 1e-6 || vd.abs() > 1e-6 {
            let su = (1.0 + v * vd * 0.45).max(0.2);
            let sv = (1.0 + u * hd * 0.45).max(0.2);
            u /= su;
            v /= sv;
        }
        let (mut su, mut sv) = (u, v);
        match style {
            // arc / arch
            0 | 3 => {
                sv += bend * 0.35 * (1.0 - u * u);
            }
            // arc-lower / shell-lower
            1 | 5 => {
                let w_bot = ((v + 1.0) * 0.5).clamp(0.0, 1.0);
                sv += bend * 0.35 * (1.0 - u * u) * w_bot;
            }
            // arc-upper / shell-upper
            2 | 6 => {
                let w_top = ((1.0 - v) * 0.5).clamp(0.0, 1.0);
                sv += bend * 0.35 * (1.0 - u * u) * w_top;
            }
            // bulge: cubic Bezier envelope expanding (bend > 0) or pinching (bend < 0)
            // along and across the warp axis while keeping the box corners fixed (D514).
            4 => {
                su = invert_bulge_axis(u, bend);
                let lateral = (1.0 + 0.5625 * bend * (1.0 - su * su)).max(0.2);
                sv = v / lateral;
            }
            // flag
            7 => {
                sv -= bend * 0.25 * (pi * u).sin();
            }
            // wave
            8 => {
                sv -= bend * 0.25 * (pi * u).sin();
                su -= bend * 0.1 * (pi * v).sin();
            }
            // fish
            9 => {
                let norm = 1.0 + 0.4 * bend.abs();
                let s = ((1.0 + bend * 0.4 * (pi * u).sin()) / norm).max(0.2);
                sv /= s;
            }
            // rise
            10 => {
                sv -= bend * 0.25 * (u - 0.5 * (pi * u).sin());
            }
            // fisheye / inflate
            11 | 12 => {
                let r2 = (u * u + v * v).min(1.5);
                let norm = 1.0 + 0.45 * bend.max(0.0);
                let s = ((1.0 + bend * 0.45 * (1.0 - r2)) / norm).max(0.2);
                su /= s;
                sv /= s;
            }
            // squeeze
            13 => {
                let nx_norm = 1.0 + 0.35 * (-bend).max(0.0);
                let ny_norm = 1.0 + 0.35 * bend.max(0.0);
                let sx = ((1.0 - bend * 0.35 * (1.0 - v * v)) / nx_norm).max(0.2);
                let sy = ((1.0 + bend * 0.35 * (1.0 - u * u)) / ny_norm).max(0.2);
                su /= sx;
                sv /= sy;
            }
            // twist
            _ => {
                let r = u.hypot(v);
                let ang = bend * pi * (1.0 - r * 0.7).max(0.0);
                let (s, c) = ang.sin_cos();
                su = u * c - v * s;
                sv = u * s + v * c;
            }
        }
        let (ox, oy) = if vertical { (sv, su) } else { (su, sv) };
        if ox.abs() > 1.0 || oy.abs() > 1.0 {
            return None;
        }
        Some([cx + ox * hw, cy + oy * hh])
    });
}

/// `sphere-map`: projects the layer equirectangularly onto a 3D sphere of
/// `radius` centred at `offset`, rotated by `(rotation-x, rotation-y,
/// rotation-z)` and shaded with Blinn-Phong lighting.
pub(crate) fn sphere_map(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let radius = number(values, 0);
    if radius <= 1e-3 {
        pixels.data_mut().fill([0.0; 4]);
        return;
    }
    let offset = point(values, 1);
    let rx = number(values, 2).to_radians();
    let ry = number(values, 3).to_radians();
    let rz = number(values, 4).to_radians();
    let light_intensity = number(values, 5).max(0.0);
    let light_color = crate::colour::rgb(values, 6);
    let light_elev = number(values, 7).clamp(-90.0, 90.0).to_radians();
    let light_dir = number(values, 8).to_radians();
    let ambient = number(values, 9).max(0.0);
    let diffuse = number(values, 10).max(0.0);
    let specular = number(values, 11).max(0.0);
    let roughness = number(values, 12).clamp(0.005, 1.0);
    let metal = number(values, 13).clamp(0.0, 1.0);
    let render_mode = choice(values, 14);

    let Some(bounds) = space.bounds else {
        return;
    };
    let w = (bounds.x1 - bounds.x0) as f32;
    let h = (bounds.y1 - bounds.y0) as f32;
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let x0 = bounds.x0 as f32;
    let y0 = bounds.y0 as f32;
    let to: Affine = space.transform;
    let back = space.to_layer();
    if !back.is_finite() {
        return;
    }

    let (sx_r, cx_r) = (-rx).sin_cos();
    let (sy_r, cy_r) = (-ry).sin_cos();
    let (sz_r, cz_r) = (-rz).sin_cos();

    let (sin_e, cos_e) = light_elev.sin_cos();
    let (sin_d, cos_d) = light_dir.sin_cos();
    let lx = cos_e * sin_d;
    let ly = -cos_e * cos_d;
    let lz = sin_e.max(0.05);
    let hx = lx;
    let hy = ly;
    let hz = lz + 1.0;
    let hlen = (hx * hx + hy * hy + hz * hz).sqrt().max(1e-6);
    let half_vec = [hx / hlen, hy / hlen, hz / hlen];
    let shininess = (2.0 / (roughness * roughness)).clamp(2.0, 256.0);

    let source = pixels.clone();
    let width = usize::from(source.width());
    let drawn = Pixels::made(source.width(), source.height(), |i| {
        let px = i % width;
        let py = i / width;
        let at = back.pixel(px, py);
        let nx = (at.x as f32 - offset[0]) / radius;
        let ny = (at.y as f32 - offset[1]) / radius;
        let r2 = nx * nx + ny * ny;
        if r2 >= 1.0 {
            return [0.0; 4];
        }
        let nz_front = (1.0 - r2).sqrt();
        let nz = if render_mode == 2 {
            -nz_front
        } else {
            nz_front
        };
        // Inverse Euler Z -> Y -> X rotation to map sphere point to texture space
        let (x1, y1, z1) = (nx * cz_r - ny * sz_r, nx * sz_r + ny * cz_r, nz);
        let (x2, y2, z2) = (x1 * cy_r + z1 * sy_r, y1, -x1 * sy_r + z1 * cy_r);
        let (tx, ty, tz) = (x2, y2 * cx_r - z2 * sx_r, y2 * sx_r + z2 * cx_r);

        let u = (tx.atan2(tz) / std::f32::consts::TAU + 0.5).rem_euclid(1.0);
        let v = (ty.clamp(-1.0, 1.0).asin() / std::f32::consts::PI + 0.5).clamp(0.0, 1.0);
        let there = to * Point::new(f64::from(x0 + u * w), f64::from(y0 + v * h));
        let sampled = source.sample_repeating(there.x, there.y);
        let a = sampled[3];
        if a <= 1e-6 {
            return [0.0; 4];
        }
        let inv_a = 1.0 / a;
        let base = [
            (sampled[0] * inv_a).clamp(0.0, 1.0),
            (sampled[1] * inv_a).clamp(0.0, 1.0),
            (sampled[2] * inv_a).clamp(0.0, 1.0),
        ];
        let shade_nz = nz_front;
        let ndotl = (nx * lx + ny * ly + shade_nz * lz).max(0.0);
        let ndoth = (nx * half_vec[0] + ny * half_vec[1] + shade_nz * half_vec[2]).max(0.0);
        let spec = ndoth.powf(shininess) * specular * light_intensity;
        let diff = (ambient + diffuse * ndotl * light_intensity).max(0.0);
        let mut out = [0.0f32; 4];
        for c in 0..3 {
            let spec_tint = 1.0 - metal + metal * base[c];
            let lit = (base[c] * diff * light_color[c] + spec * spec_tint * light_color[c])
                .clamp(0.0, 1.0);
            out[c] = lit * a;
        }
        out[3] = a;
        out
    });
    *pixels = drawn;
}

/// Deterministic 0..1 hash for a pixel-polly shard.
fn polly_hash(cx: i32, cy: i32, sub: u32, salt: u32) -> f32 {
    let mut h = (cx as u32).wrapping_mul(0x9E37_79B9)
        ^ (cy as u32).wrapping_mul(0x85EB_CA6B)
        ^ sub.wrapping_mul(0xC2B2_AE35)
        ^ salt.wrapping_mul(0x27D4_EB2D);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7FEB_352D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846C_A68B);
    h ^= h >> 16;
    (h >> 8) as f32 / ((1u32 << 24) as f32)
}

/// `pixel-polly`: shatters the layer into polygonal or square grid shards
/// propelled outward from `center` under `force`, `gravity`, and `spinning`
/// starting at `start-time`.
pub(crate) fn pixel_polly(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let force = number(values, 0);
    let gravity = number(values, 1);
    let spinning = number(values, 2);
    let center = point(values, 3);
    let dir_rand = number(values, 4).clamp(0.0, 1.0);
    let spd_rand = number(values, 5).clamp(0.0, 1.0);
    let spacing = number(values, 6).clamp(4.0, 200.0) as f64;
    let start_time = number(values, 7) as f64;
    let object = choice(values, 8);
    let t = (space.time - start_time) as f32;
    if t <= 0.0 {
        return;
    }

    let bounds = layer_box(pixels, space);
    if bounds.width() <= 0.0 || bounds.height() <= 0.0 {
        return;
    }

    let textured = object == 0 || object == 1;
    let triangles = object == 0 || object == 2;
    let cols = (bounds.width() / spacing).ceil().clamp(1.0, 256.0) as usize;
    let rows = (bounds.height() / spacing).ceil().clamp(1.0, 256.0) as usize;
    let cell_w = bounds.width() / cols as f64;
    let cell_h = bounds.height() / rows as f64;

    let src = pixels.clone();
    let (w, h) = (usize::from(pixels.width()), usize::from(pixels.height()));
    let mut out = vec![[0.0_f32; 4]; w * h];
    let to_grid = |x: f64, y: f64| -> [f64; 2] {
        let p = space.transform * Point::new(x, y);
        [p.x, p.y]
    };

    let mut draw_tri = |src_pts: [[f64; 2]; 3], dst_pts: [[f64; 2]; 3], flat: Option<[f32; 4]>| {
        let g0 = to_grid(dst_pts[0][0], dst_pts[0][1]);
        let g1 = to_grid(dst_pts[1][0], dst_pts[1][1]);
        let g2 = to_grid(dst_pts[2][0], dst_pts[2][1]);
        let area = (g1[0] - g0[0]) * (g2[1] - g0[1]) - (g2[0] - g0[0]) * (g1[1] - g0[1]);
        if area.abs() < 1e-4 {
            return;
        }
        let inv_area = 1.0 / area;
        let min_x = g0[0].min(g1[0]).min(g2[0]).floor().max(0.0) as usize;
        let max_x = g0[0].max(g1[0]).max(g2[0]).ceil().min(w as f64) as usize;
        let min_y = g0[1].min(g1[1]).min(g2[1]).floor().max(0.0) as usize;
        let max_y = g0[1].max(g1[1]).max(g2[1]).ceil().min(h as f64) as usize;
        if min_x >= max_x || min_y >= max_y {
            return;
        }
        for py in min_y..max_y {
            let cy = py as f64 + 0.5;
            for px in min_x..max_x {
                let cx = px as f64 + 0.5;
                let w0 = ((g1[0] - cx) * (g2[1] - cy) - (g2[0] - cx) * (g1[1] - cy)) * inv_area;
                let w1 = ((g2[0] - cx) * (g0[1] - cy) - (g0[0] - cx) * (g2[1] - cy)) * inv_area;
                let w2 = 1.0 - w0 - w1;
                if w0 < -1e-4 || w1 < -1e-4 || w2 < -1e-4 {
                    continue;
                }
                let sample = match flat {
                    Some(c) => c,
                    None => {
                        let sx = src_pts[0][0] * w0 + src_pts[1][0] * w1 + src_pts[2][0] * w2;
                        let sy = src_pts[0][1] * w0 + src_pts[1][1] * w1 + src_pts[2][1] * w2;
                        let sp = space.transform * Point::new(sx, sy);
                        src.sample(sp.x, sp.y)
                    }
                };
                if sample[3] <= 0.0 {
                    continue;
                }
                let dst = &mut out[py * w + px];
                let inv_a = 1.0 - sample[3].clamp(0.0, 1.0);
                for c in 0..4 {
                    dst[c] = sample[c] + dst[c] * inv_a;
                }
            }
        }
    };

    let move_shard = |pts: &[[f64; 2]], gx: i32, gy: i32, sub: u32| -> Vec<[f64; 2]> {
        let n = pts.len() as f64;
        let cx = pts.iter().map(|p| p[0]).sum::<f64>() / n;
        let cy = pts.iter().map(|p| p[1]).sum::<f64>() / n;
        let dx = cx - f64::from(center[0]);
        let dy = cy - f64::from(center[1]);
        let r_dir = polly_hash(gx, gy, sub, 1) * 2.0 - 1.0;
        let r_spd = polly_hash(gx, gy, sub, 2) * 2.0 - 1.0;
        let r_spin = polly_hash(gx, gy, sub, 3) * 2.0 - 1.0;
        let r_tilt = polly_hash(gx, gy, sub, 4) * 2.0 - 1.0;
        let base_ang = if dx.abs() + dy.abs() > 1e-4 {
            dy.atan2(dx)
        } else {
            f64::from(polly_hash(gx, gy, sub, 5) * std::f32::consts::TAU)
        };
        let ang = base_ang + f64::from(r_dir * dir_rand * std::f32::consts::PI);
        let speed = f64::from(force * 3.0 * (1.0 + r_spd * spd_rand).max(0.0));
        let shift_x = ang.cos() * speed * f64::from(t);
        let shift_y = ang.sin() * speed * f64::from(t)
            + 0.5 * f64::from(gravity * 500.0) * f64::from(t) * f64::from(t);
        let rot = f64::from(r_spin * spinning.to_radians() * t);
        let tilt = f64::from((r_tilt * spinning.to_radians() * t * 0.7).cos());
        let (sin_r, cos_r) = rot.sin_cos();
        pts.iter()
            .map(|p| {
                let lx = p[0] - cx;
                let ly = (p[1] - cy) * tilt;
                let rx = lx * cos_r - ly * sin_r;
                let ry = lx * sin_r + ly * cos_r;
                [cx + shift_x + rx, cy + shift_y + ry]
            })
            .collect()
    };

    for gy in 0..rows {
        let y0 = bounds.y0 + gy as f64 * cell_h;
        let y1 = y0 + cell_h;
        for gx in 0..cols {
            let x0 = bounds.x0 + gx as f64 * cell_w;
            let x1 = x0 + cell_w;
            // Fast empty-cell skip: check centre and corners.
            let mid = space.transform * Point::new(0.5 * (x0 + x1), 0.5 * (y0 + y1));
            let c0 = space.transform * Point::new(x0 + 0.5, y0 + 0.5);
            let c1 = space.transform * Point::new(x1 - 0.5, y1 - 0.5);
            let mid_px = src.sample(mid.x, mid.y);
            if mid_px[3] <= 0.001
                && src.sample(c0.x, c0.y)[3] <= 0.001
                && src.sample(c1.x, c1.y)[3] <= 0.001
            {
                continue;
            }
            let p00 = [x0, y0];
            let p10 = [x1, y0];
            let p11 = [x1, y1];
            let p01 = [x0, y1];
            if triangles {
                let tris = if (gx + gy) % 2 == 0 {
                    [[p00, p10, p11], [p00, p11, p01]]
                } else {
                    [[p00, p10, p01], [p10, p11, p01]]
                };
                for (sub, tri) in tris.into_iter().enumerate() {
                    let moved = move_shard(&tri, gx as i32, gy as i32, sub as u32);
                    let flat = if textured {
                        None
                    } else {
                        let tx = (tri[0][0] + tri[1][0] + tri[2][0]) / 3.0;
                        let ty = (tri[0][1] + tri[1][1] + tri[2][1]) / 3.0;
                        let sp = space.transform * Point::new(tx, ty);
                        Some(src.sample(sp.x, sp.y))
                    };
                    draw_tri(tri, [moved[0], moved[1], moved[2]], flat);
                }
            } else {
                let quad = [p00, p10, p11, p01];
                let moved = move_shard(&quad, gx as i32, gy as i32, 0);
                let flat = (!textured).then_some(mid_px);
                draw_tri([p00, p10, p11], [moved[0], moved[1], moved[2]], flat);
                draw_tri([p00, p11, p01], [moved[0], moved[2], moved[3]], flat);
            }
        }
    }

    pixels.data_mut().copy_from_slice(&out);
}
