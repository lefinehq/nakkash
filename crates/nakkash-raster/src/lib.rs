//! Step 4 (Draw): turns a frame's display list into pixels with `vello_cpu`
//! ([D2], [D34]).
//!
//! A [`Frame`] is a tree of [`Layer`]s with paths, glyph runs and pictures
//! as leaves; a [`Picture`] is an image file decoded once, for every frame
//! that draws it.
//! [`render`] draws it into an [`Image`], which [`Image::to_png`] encodes.
//! Effects are rows of [`EFFECTS`]; blend modes, caps, joins and fill rules
//! are tables too, so callers map names to them without branching.
//!
//! The crate knows nothing about scenes or time: evaluating a scene at a
//! frame and writing its display list happens before it.
//!
//! [D2]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D002-vello-as-the-rasteriser.md
//! [D34]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D034-a-layer-tree-renderer-on-vello-cpu.md

mod accel;
mod across;
#[cfg(test)]
#[path = "../tests/unit/allocator.rs"]
mod allocator;
mod blend;
mod blur;
mod bmp;
mod cells;
mod channel;
mod colour;
mod composite;
mod contour;
mod crossing;
mod cycle;
mod directional;
mod distort;
mod echo;
mod effect;
mod emboss;
mod extract;
mod extrude;
mod fine;
mod finish;
mod generate;
mod glyph;
mod grade;
mod grain;
mod homography;
mod identity;
mod image;
mod key;
mod lens;
mod light;
mod light_sweep;
mod line;
mod list;
mod mask;
pub mod memory;
mod mosaic;
mod noise;
#[cfg(test)]
mod oracle;
mod par;
mod particles;
mod pen;
mod picture;
mod pixels;
mod plan;
mod prism;
mod projected;
mod radial;
mod reads;
mod render;
mod roll;
mod roughen;
mod screen;
pub mod shade;
pub mod shadow;
mod sheet;
mod simplex;
mod slip;
mod solid;
mod sound;
mod sphere;
mod starfield;
mod stills;
mod stroke;
mod style;
mod stylize;
pub mod taper;
mod to_layer;
mod total;
mod vector;

pub use accel::{
    Accelerator, Amount, DeviceHeld, Resident, Share, Tally, Texels, project_on_cpu, shade_on_cpu,
};
pub use blend::{BLEND_MODES, BlendMode, BlendSpec};
pub use blur::Edges;
pub use blur::{FindEdges, Minimax, MinimaxChannel, MinimaxOperation, Sharpen};
pub use channel::{LayerBox, Level, Reading, SetMatte, ShiftChannels};
pub use colour::{BRIGHTNESS_SHAPE, BRIGHTNESS_STEEPNESS, LEAST_CONTRAST, LUMA};
pub use colour::{
    BlackWhite, BoxTest, BrightnessContrast, CurveTable, Curves, Exposure, Fill, HueSaturation,
    Invert, Levels, Posterize, Tint, Tritone,
};
pub use composite::{BoxCover, OPERATIONS, Operation, OperationSpec, SolidComposite};
pub use cycle::ColorCycle;
pub use directional::{DirectionalBlur, Parallels};
pub use distort::{
    BezierWarp, DisplacementMap, Distortion, Lay, LensDistortion, LensField, MapEdges, MapLevel,
    Mirror, MotionTile, Pinning, PolarCoordinates, RepeatTile, RoundLens, Spherize,
    TURBULENCE_Y_SEED, TileJoints, Tiling, Turbulence, TurbulentDisplace, WARP_PIECES, WarpMesh,
    WavePinning, WaveShape, WaveWarp, Wrap, distortion_box,
};
pub use echo::{EchoSample, TIME_DISPLACE_MOST_STEPS, time_displace_steps};
pub use effect::{
    Apply, Curve, Drawing, EFFECTS, Effect, EffectContext, EffectSpec, Growth, Input, Move,
    ParamSpec, ParamType, ParamValue, Reach, Space,
};
pub use emboss::Emboss;
pub use extract::{EXTRACT_LEVELS, Extract};
pub use finish::SIGMA_PER_SHADOW_SIZE;
pub use generate::{
    BLOCK_SEED, Beam, BeamStroke, BlockDissolve, FourColor, Fractal, FractalNoise, GridLines,
    IrisWipe, LinearWipe, NOISE_CELL, NoiseKind, Overflow, RAMP_SCATTER_DIVISOR, RAMP_SCATTER_SEED,
    Ramp, VenetianBlinds,
};
pub use grade::{
    GAMMA as GRADE_GAMMA, Grade, LUMINANCE as GRADE_LUMINANCE, SHOULDER as GRADE_SHOULDER,
};
pub use homography::Homography;
pub use identity::{frame_identity, node_identity, reused as drawings_reused, verify_hit};
pub use image::Image;
pub use key::{ColorKey, Match, SOFTNESS_REACH};
pub use lens::{IRIS_ROWS, Iris, LensBlur, LensMap, Level as LensLevel, Row as IrisRow};
pub use light::Bevel;
pub use list::{
    BevelFinish, BevelStyle, Blending, Clip, Finish, Frame, Glyph, GlyphDraw,
    GradientOverlayFinish, GradientStyle, ImageDraw, InsetFinish, InsetSource, Layer, LayerMask,
    MaskMode, Matte, MatteMode, Node, OutlineFinish, OutlinePosition, PathDraw, Projection,
    ShadowFinish, Shared,
};
pub use mask::{MaskCoverage, MaskStep, SIGMA_PER_FEATHER, combine_on_cpu};
pub use mosaic::{BlockColor, Cells, MOST_BLOCKS, Mosaic, OUTSIDE};
pub use noise::{Clipping as NoiseClipping, Noise};
pub use picture::{Picture, unmatte_to_premultiplied};
pub use pixels::{Pixel, Pixels, footprint};
pub use plan::{
    Blur, Glow, GlowBase, GlowColors, GlowComposite, GlowLooping, GlowRamp, PLANS, Passes, Plan,
    PlanSpec, Shadow,
};
pub use projected::{Filter, Landing};
pub use radial::{
    FAST_RADIAL_STEP, Fade as RadialFade, FastRadialMode, RadialBlur, RadialKind, Rays, Ring,
    Rings, Stretch as RadialStretch,
};
pub use render::{Quality, RenderOptions, Simd, render, render_on, render_with, simd_level};
pub use roll::RollDraw;
pub use roughen::{RoughenEdge, RoughenEdges};
pub use solid::{PROFILES, Profile, SolidDraw, profile_index};
pub use sound::{Heard, level};
pub use sphere::{SphereDraw, Sweep};
pub use stills::decode_image;
pub use style::{
    CAPS, Cap, Color, Dashes, DrawStyle, FILL_RULES, FINEST_DASH_PERIOD, FillRule, Gradient,
    GradientShape, JOINS, Join, PAST_ENDS, Paint, PastEnds, Stop, StrokeStyle, WIDTH_SPACES,
    WidthSpace,
};
pub use taper::{TAPER_UNITS, Taper, TaperEnd, TaperUnits, WAVE_UNITS, Wave, WaveUnits};
pub use to_layer::ToLayer;
pub use total::{Total, TotalPiece};
pub use vector::{Level as VectorLevel, Streak as VectorStreak, VectorBlur};
/// The geometry and font types display lists are made of: vocabulary crates
/// the rasteriser shares, named from themselves so it stays private ([D37]).
///
/// [D37]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D037-engines-stay-behind-our-own-types.md
pub use {kurbo, peniko};
