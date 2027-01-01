//! Text style: the character and paragraph keys a text layer's `style`, its
//! `runs` and its `paragraphs` set, as one table ([`STYLE_KEYS`]) of names,
//! levels, accepted values and typed setters.

use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;

use serde_json::Value as Json;

use crate::doc::{Number, Shorthand, ValueDoc};
use crate::item::Item;
use crate::shorthand::Font;
pub use crate::shorthand::TextFit;
use crate::table::{self, Named};
use crate::units::Time;
use crate::value::{Value, ValueType};
use crate::{Diagnostic, Kind, Result, fmt_num};

/// A text layer's content: the words and how they are set.
#[derive(Debug, Clone, PartialEq)]
pub struct TextContent {
    /// The words; `\n` ends a paragraph.
    pub text: String,
    /// The style of the whole text, before any run.
    pub base: CharacterStyle,
    /// The style of every character, as runs that cover the text in order.
    pub runs: Vec<TextRun>,
    /// One style per paragraph, in order.
    pub paragraphs: Vec<ParagraphStyle>,
    /// Box text's box in the layer's own coordinates, or `None` for point
    /// text.
    pub frame: Option<kurbo::Rect>,
    /// How the words are made to fit the size laid out for them, or `None`
    /// to set them as written; it suits the frame (`ShrinkToBox` for box
    /// text, the others for point text).
    pub fit: Option<TextFit>,
    /// Its animators, applied in order.
    pub animators: Vec<Item>,
    /// What the whole text sets once: the anchors its parts take and how
    /// its paints stack.
    pub whole: WholeStyle,
    /// The words it shows over time, from `anim.text`, in time order: each
    /// held from its key to the next, the first before it ([D92]). Empty when
    /// its words do not change.
    ///
    /// [D92]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D092-a-text-layer-words-may-be-keyed.md
    pub keys: Vec<TextKey>,
}

/// A key of a text layer's words: from `time` on, until the next key, the
/// layer shows `text`.
#[derive(Debug, Clone, PartialEq)]
pub struct TextKey {
    /// When it starts to hold, in the layer's own time.
    pub time: Time,
    /// The words; `\n` ends a paragraph.
    pub text: String,
}

impl TextContent {
    /// The content showing `words` instead of its own, as a key of its
    /// words shows them: every character in the base style, every paragraph
    /// in the first paragraph's, the same box, fit, animators and whole-text
    /// style, and no keys of its own ([D92]). The layer's runs and paragraph
    /// styles count the characters and paragraphs of its own words, so they
    /// do not carry over to others.
    ///
    /// [D92]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D092-a-text-layer-words-may-be-keyed.md
    pub fn with_words(&self, words: &str) -> TextContent {
        let paragraph = self.paragraphs.first().cloned().unwrap_or_default();
        TextContent {
            text: words.to_owned(),
            base: self.base.clone(),
            runs: vec![TextRun {
                range: 0..words.chars().count(),
                style: self.base.clone(),
                source: None,
            }],
            paragraphs: vec![paragraph; words.split('\n').count()],
            frame: self.frame,
            fit: self.fit,
            animators: self.animators.clone(),
            whole: self.whole.clone(),
            keys: Vec::new(),
        }
    }

    /// The style of the first character, or the base style of empty text.
    pub fn first_style(&self) -> &CharacterStyle {
        &self.runs[0].style
    }

    /// The content with every length that goes with the size scaled by
    /// `scale`, as a fit sets it: each style's size, leading in px,
    /// baseline shift and stroke width, and each paragraph's indents and
    /// spacing. Tracking is in thousandths of an em, so it follows.
    pub fn scaled(&self, scale: f64) -> TextContent {
        let mut out = self.clone();
        for style in std::iter::once(&mut out.base).chain(out.runs.iter_mut().map(|r| &mut r.style))
        {
            style.font.size *= scale;
            style.stroke_width *= scale;
            style.baseline *= scale;
            if let Leading::Px(px) = &mut style.leading {
                *px *= scale;
            }
        }
        if let Some(boxed) = &mut out.whole.boxed {
            boxed.pad = boxed.pad.map(|pad| pad * scale);
            boxed.round *= scale;
            boxed.stroke_width *= scale;
        }
        if let Some(gradient) = &mut out.whole.gradient {
            gradient.pad = gradient.pad.map(|pad| pad * scale);
        }
        for paragraph in &mut out.paragraphs {
            paragraph.indent_first *= scale;
            paragraph.indent_start *= scale;
            paragraph.indent_end *= scale;
            paragraph.space_before *= scale;
            paragraph.space_after *= scale;
        }
        out
    }
}

/// Characters that share one style; the range counts Unicode scalar values.
#[derive(Debug, Clone, PartialEq)]
pub struct TextRun {
    /// The characters, as indices of `char`s.
    pub range: Range<usize>,
    /// Their style.
    pub style: CharacterStyle,
    /// The index in the layer's `runs` of the last run that styled them, or
    /// `None` for the base style.
    pub source: Option<usize>,
}

/// The style of a run of characters.
#[derive(Debug, Clone, PartialEq)]
pub struct CharacterStyle {
    /// Family or PostScript name, size and weight.
    pub font: Font,
    /// The italic face of the family, rather than its upright one.
    pub italic: bool,
    /// The colour inside the glyphs, straight RGBA from 0 to 1.
    pub fill: [f64; 4],
    /// The colour along the glyphs' outlines; clear draws no stroke.
    pub stroke: [f64; 4],
    /// The stroke's width in px, centred on the outline.
    pub stroke_width: f64,
    /// The shape of the stroke's corners.
    pub stroke_join: StrokeJoin,
    /// What the stroke's width is measured in ([D481]).
    ///
    /// [D481]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D481-a-stroke-may-be-measured-on-its-canvas.md
    pub stroke_space: StrokeSpace,
    /// How the stroke is broken into dashes.
    pub dashes: Dashes,
    /// Which of fill and stroke is drawn on top.
    pub paint: PaintOrder,
    /// Extra space after each character, in thousandths of an em.
    pub tracking: f64,
    /// How much wider than the font draws them the characters are set:
    /// their advances, tracking and glyphs scale across by it.
    pub scale_x: f64,
    /// How much taller than the font draws them the glyphs are drawn, up from
    /// their baseline; the lines' spacing does not change.
    pub scale_y: f64,
    /// Whether the font's kerning pairs space the characters.
    pub kerning: Kerning,
    /// The kerns [`Kerning::Optical`] gives pairs of characters whatever
    /// their shapes, in thousandths of an em.
    pub optical_pairs: PairKerns,
    /// The distance from the previous baseline.
    pub leading: Leading,
    /// How far the baseline is raised, in px.
    pub baseline: f64,
    /// Capitals.
    pub caps: Caps,
    /// Script position: baseline, superscript or subscript.
    pub script: Script,
    /// A bold drawn by thickening the glyphs, for a face without a bold.
    pub faux_bold: bool,
    /// How far the glyphs lean right of upright, in degrees, for a face
    /// without an italic; 0 for none.
    pub faux_italic: f64,
    /// The outline format the glyphs are drawn as.
    pub outlines: Outlines,
    /// What becomes of a character the font has no glyph for.
    pub missing_glyphs: MissingGlyphs,
    /// The language of the words, as a tag such as `tr` or `pt-BR`: how
    /// capitals are made and which of the font's local forms are used.
    pub lang: Option<String>,
}

impl CharacterStyle {
    /// `font` filled with `fill`, with every other key at its default.
    pub fn new(font: Font, fill: [f64; 4]) -> CharacterStyle {
        CharacterStyle {
            font,
            italic: false,
            fill,
            stroke: [0.0; 4],
            stroke_width: 1.0,
            stroke_join: StrokeJoin::Miter,
            stroke_space: StrokeSpace::Layer,
            dashes: Dashes::default(),
            paint: PaintOrder::FillOver,
            tracking: 0.0,
            scale_x: 1.0,
            scale_y: 1.0,
            kerning: Kerning::Font,
            optical_pairs: PairKerns::default(),
            leading: Leading::Auto,
            baseline: 0.0,
            caps: Caps::Normal,
            script: Script::Normal,
            faux_bold: false,
            faux_italic: 0.0,
            outlines: Outlines::Font,
            missing_glyphs: MissingGlyphs::Error,
            lang: None,
        }
    }
}

/// The style of a paragraph.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParagraphStyle {
    /// How its lines align.
    pub align: Align,
    /// The first line's extra indent, in px.
    pub indent_first: f64,
    /// The indent at the start of every line, in px.
    pub indent_start: f64,
    /// The indent at the end of every line of box text, in px.
    pub indent_end: f64,
    /// Space above the paragraph, after the first, in px.
    pub space_before: f64,
    /// Space below the paragraph, before the next, in px.
    pub space_after: f64,
    /// Automatic leading, as a multiple of the size.
    pub auto_leading: f64,
    /// Which text layout composer aligns unwrapped point lines ([D523]).
    ///
    /// [D523]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D523-multi-script-composer-point-lines-align-less-twice-trailing-tracking.md
    pub composer: Composer,
}

impl Default for ParagraphStyle {
    fn default() -> ParagraphStyle {
        ParagraphStyle {
            align: Align::Left,
            indent_first: 0.0,
            indent_start: 0.0,
            indent_end: 0.0,
            space_before: 0.0,
            space_after: 0.0,
            auto_leading: 1.2,
            composer: Composer::Latin,
        }
    }
}

/// What a text sets once for all its characters: the anchor each part
/// scales and turns about, how fills and strokes stack across characters,
/// and the outline it is set along, if any.
#[derive(Debug, Clone, PartialEq)]
pub struct WholeStyle {
    /// Whose anchor each character takes: its own, its word's, its line's
    /// or the whole text's.
    pub anchor_by: AnchorBy,
    /// How far every anchor moves from the middle of its baseline, as
    /// fractions of its part's width and of its font's size: `[-0.5, 0]`
    /// is the start of the part's baseline, `[0, -0.5]` half a size above
    /// it.
    pub anchor_align: [f64; 2],
    /// How fills and strokes stack across characters.
    pub paint_across: PaintAcross,
    /// The outline its characters stand along, if it is set on one ([D302]).
    ///
    /// [D302]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D302-text-may-be-set-along-one-of-its-layer-masks.md
    pub path: TextPath,
    /// The boxes drawn behind it, if any.
    pub boxed: Option<TextBox>,
    /// The gradient its letters are painted with, if any.
    pub gradient: Option<TextGradient>,
}

/// A gradient the letters of a text are painted with, laid anew over each
/// part of it ([D455]).
///
/// [D455]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D455-what-the-originals-own-frames-of-a-drp-settle.md
#[derive(Debug, Clone, PartialEq)]
pub struct TextGradient {
    /// Its colours, each with how far along it is, 0 to 1, in order.
    pub stops: Vec<(f64, [f64; 4])>,
    /// Where it runs, in degrees clockwise from left to right, in the box of
    /// a part drawn as a square.
    pub angle: f64,
    /// How long it is: 1 crosses the box.
    pub scale: f64,
    /// What it is laid over, each time anew.
    pub around: BoxAround,
    /// How far the box goes past the part, as [`TextBox::pad`].
    pub pad: [f64; 2],
    /// What it paints.
    pub of: GradientOf,
}

/// What a gradient of a text paints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GradientOf {
    /// The letters' fill.
    Fill,
    /// The letters' stroke.
    Stroke,
    /// The boxes behind the text.
    Box,
}

/// The names of [`GradientOf`].
const GRADIENTS_OF: [(&str, GradientOf); 3] = [
    ("fill", GradientOf::Fill),
    ("stroke", GradientOf::Stroke),
    ("box", GradientOf::Box),
];

/// Boxes drawn behind a text, as large as what they are around ([D455]).
///
/// [D455]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D455-what-the-originals-own-frames-of-a-drp-settle.md
#[derive(Debug, Clone, PartialEq)]
pub struct TextBox {
    /// What each box is around.
    pub around: BoxAround,
    /// How far it goes past that on the left and right, and above and below,
    /// in px; less than nothing where it is smaller.
    pub pad: [f64; 2],
    /// The radius of its corners, in px.
    pub round: f64,
    /// Its colour; clear by default.
    pub fill: [f64; 4],
    /// The colour of its edge; clear by default.
    pub stroke: [f64; 4],
    /// How wide its edge is, in px, centred on it.
    pub stroke_width: f64,
    /// How its edge is broken into dashes, clockwise from its top left.
    pub dashes: Dashes,
    /// Where one px to the right and one px down go, `[a, b, c, d]`: how it
    /// is turned, slanted and sized about its middle ([D456]).
    ///
    /// [D456]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D456-texts-of-a-composition-of-nodes-stand-in-space.md
    pub matrix: [f64; 4],
}

/// What each box behind a text is around, from the ascent of its first line
/// to the descent of its last.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoxAround {
    /// All of it.
    Text,
    /// Each line.
    Line,
    /// Each word.
    Word,
    /// Each character that is not a space.
    Char,
}

impl Default for WholeStyle {
    fn default() -> WholeStyle {
        WholeStyle {
            anchor_by: AnchorBy::Char,
            anchor_align: [0.0, 0.0],
            paint_across: PaintAcross::Each,
            path: TextPath::default(),
            boxed: None,
            gradient: None,
        }
    }
}

/// How a text stands along one of its layer's masks ([D302]): each
/// character's middle at the point of the outline as far along it, by arc
/// length, as the character is along its line, its baseline on the outline.
///
/// [D302]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D302-text-may-be-set-along-one-of-its-layer-masks.md
#[derive(Debug, Clone, PartialEq)]
pub struct TextPath {
    /// The id of the layer's mask whose outline the text stands along;
    /// `None` sets it on straight lines.
    pub mask: Option<String>,
    /// Whether it runs from the outline's end back to its start, standing
    /// on the other side of it.
    pub reverse: bool,
    /// Whether each character turns to stand square to the outline where
    /// it stands; else it stays upright.
    pub perpendicular: bool,
    /// Whether the characters spread so that the first starts at the first
    /// margin and the last ends at the last, whatever the alignment.
    pub force_align: bool,
    /// How far from the outline's start the line begins and from its end
    /// it ends, in px: aligned left a line starts at the first, right it
    /// ends at the last, centred it centres between them.
    pub margins: [f64; 2],
}

impl Default for TextPath {
    fn default() -> TextPath {
        TextPath {
            mask: None,
            reverse: false,
            perpendicular: true,
            force_align: false,
            margins: [0.0, 0.0],
        }
    }
}

/// Whose anchor each character scales and turns about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnchorBy {
    /// Its own: the middle of its own baseline.
    Char,
    /// Its word's: the middle of the word's baseline.
    Word,
    /// Its line's: the middle of the line's baseline.
    Line,
    /// The whole text's: the middle of its first baseline across all its lines.
    All,
}

/// How fills and strokes stack across characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaintAcross {
    /// Character by character, each in its own `paint` order, so a later
    /// character covers an earlier one.
    Each,
    /// Every stroke first, then every fill, so no stroke covers a fill.
    FillsOver,
    /// Every fill first, then every stroke, so no fill covers a stroke.
    StrokesOver,
}

/// The distance from one baseline to the next.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Leading {
    /// The paragraph's automatic leading times the size.
    Auto,
    /// A fixed distance, in px.
    Px(f64),
}

/// How pairs of characters are spaced beyond their own widths.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kerning {
    /// By the font's kerning pairs.
    Font,
    /// Not at all: each character advances by its own width.
    None,
    /// By the characters' shapes, the font's kerning pairs left out.
    Optical,
}

/// Kerns by the two characters they stand between, as they are drawn, in
/// thousandths of an em. Shared, since a style is copied for each run.
pub type PairKerns = Arc<BTreeMap<(char, char), f64>>;

/// Which paint is on top.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaintOrder {
    /// The fill over the stroke, so the stroke shows only outside the glyph.
    FillOver,
    /// The stroke over the fill.
    StrokeOver,
}

/// The shape of a text's stroke at a corner of a glyph.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StrokeJoin {
    /// Sharp, and cut off where it would reach far.
    Miter,
    /// Rounded.
    Round,
    /// Cut straight across.
    Bevel,
}

/// What the width of a text's stroke is measured in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StrokeSpace {
    /// The layer's own px, scaled with it and by a camera's distance.
    Layer,
    /// Px of the frame, at any scale and distance.
    Screen,
    /// Px of the composition a 3D layer sits in, at any distance; of a flat
    /// one, its own.
    Canvas,
}

/// Capitals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Caps {
    /// As typed.
    Normal,
    /// Lower-case letters become small capitals.
    Small,
    /// Every letter becomes a capital.
    All,
    /// Every letter becomes a small capital.
    AllSmall,
}

/// Baseline script position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Script {
    /// On the baseline at the style's size.
    Normal,
    /// Reduced and raised above the baseline.
    Superscript,
    /// Reduced and lowered below the baseline.
    Subscript,
}

/// The outline format glyphs are drawn as. Glyphs of `CFF ` outlines are
/// drawn slightly larger than their advances, so text made with one build of
/// a font and set in the other keeps its look by naming the first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outlines {
    /// The format of the font the text is set in.
    Font,
    /// Cubic outlines, as in a `CFF ` table.
    Cff,
    /// Quadratic outlines, as in a `glyf` table.
    TrueType,
}

/// What becomes of a character its font has no glyph for ([D417]).
///
/// [D417]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D417-a-text-may-draw-boxes-for-characters-its-font-lacks.md
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MissingGlyphs {
    /// The text is not drawn: it is an error.
    Error,
    /// The font's own sign for a missing glyph, mostly a box, is drawn.
    Box,
}

/// How a paragraph's lines align.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    /// Flush left.
    Left,
    /// Flush right.
    Right,
    /// Centred.
    Center,
    /// Justified, the last line flush left.
    JustifyLeft,
    /// Justified, the last line flush right.
    JustifyRight,
    /// Justified, the last line centred.
    JustifyCenter,
    /// Justified, the last line too.
    JustifyAll,
}

/// The names of [`PaintOrder`].
pub const PAINT_ORDERS: [(&str, PaintOrder); 2] = [
    ("fill-over", PaintOrder::FillOver),
    ("stroke-over", PaintOrder::StrokeOver),
];

/// How a text's stroke, or the edge of a box behind it, is broken into
/// dashes along each outline, from where that starts ([D456]).
///
/// [D456]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D456-texts-of-a-composition-of-nodes-stand-in-space.md
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Dashes {
    /// The lengths of a dash, a gap, a dash and so on, in px; none for a
    /// line without gaps.
    pub lengths: Vec<f64>,
    /// The shape of their ends.
    pub cap: StrokeCap,
}

/// The shape of the ends of a dash.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StrokeCap {
    /// Flat, where the dash ends.
    #[default]
    Butt,
    /// Half a circle past it.
    Round,
    /// Half a square past it.
    Square,
}

/// The names of [`StrokeCap`].
pub const STROKE_CAPS: [(&str, StrokeCap); 3] = [
    ("butt", StrokeCap::Butt),
    ("round", StrokeCap::Round),
    ("square", StrokeCap::Square),
];

/// The most lengths of a pattern of dashes.
const MOST_DASHES: usize = 16;

/// Reads the lengths of a pattern of dashes.
fn dashes(written: &Json) -> Result<Vec<f64>> {
    let expected = format!("up to {MOST_DASHES} lengths in px, each at least 0 and not all 0");
    let wrong = |what: String| Diagnostic::new(Kind::Invalid, what).expected(expected.clone());
    let listed = written
        .as_array()
        .filter(|listed| listed.len() <= MOST_DASHES)
        .ok_or_else(|| wrong(format!("`{written}` is no pattern of dashes")))?;
    let lengths = listed.iter().map(|length| at_least(length, 0.0));
    let lengths = lengths.collect::<Result<Vec<f64>>>()?;
    match lengths.is_empty() || lengths.iter().any(|length| *length > 0.0) {
        true => Ok(lengths),
        false => Err(wrong("a pattern of dashes without a length".to_owned())),
    }
}

/// The names of [`StrokeJoin`].
pub const STROKE_JOINS: [(&str, StrokeJoin); 3] = [
    ("miter", StrokeJoin::Miter),
    ("round", StrokeJoin::Round),
    ("bevel", StrokeJoin::Bevel),
];

/// The names of [`StrokeSpace`].
pub const STROKE_SPACES: [(&str, StrokeSpace); 3] = [
    ("layer", StrokeSpace::Layer),
    ("screen", StrokeSpace::Screen),
    ("canvas", StrokeSpace::Canvas),
];

/// The names of [`BoxAround`].
pub const BOXES_AROUND: [(&str, BoxAround); 4] = [
    ("text", BoxAround::Text),
    ("line", BoxAround::Line),
    ("word", BoxAround::Word),
    ("char", BoxAround::Char),
];

/// The names of [`AnchorBy`].
pub const ANCHORS_BY: [(&str, AnchorBy); 4] = [
    ("char", AnchorBy::Char),
    ("word", AnchorBy::Word),
    ("line", AnchorBy::Line),
    ("all", AnchorBy::All),
];

/// The names of [`PaintAcross`].
pub const PAINTS_ACROSS: [(&str, PaintAcross); 3] = [
    ("each", PaintAcross::Each),
    ("fills-over", PaintAcross::FillsOver),
    ("strokes-over", PaintAcross::StrokesOver),
];
/// The names of [`Kerning`].
pub const KERNINGS: [(&str, Kerning); 3] = [
    ("font", Kerning::Font),
    ("none", Kerning::None),
    ("optical", Kerning::Optical),
];

/// The names of [`Caps`].
pub const CAPS: [(&str, Caps); 4] = [
    ("normal", Caps::Normal),
    ("small", Caps::Small),
    ("all", Caps::All),
    ("all-small", Caps::AllSmall),
];

/// The names of [`Script`].
pub const SCRIPTS: [(&str, Script); 3] = [
    ("normal", Script::Normal),
    ("superscript", Script::Superscript),
    ("subscript", Script::Subscript),
];

/// The names of [`MissingGlyphs`].
pub const MISSING_GLYPHS: [(&str, MissingGlyphs); 2] =
    [("error", MissingGlyphs::Error), ("box", MissingGlyphs::Box)];

/// The names of [`Outlines`].
pub const OUTLINES: [(&str, Outlines); 3] = [
    ("font", Outlines::Font),
    ("cff", Outlines::Cff),
    ("truetype", Outlines::TrueType),
];

/// Which text layout composer aligns unwrapped point lines ([D523]).
///
/// [D523]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D523-multi-script-composer-point-lines-align-less-twice-trailing-tracking.md
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Composer {
    /// The standard Latin composer: unwrapped point lines align on their
    /// advance less the tracking after their last character.
    Latin,
    /// The multi-script composer: unwrapped point lines align on their
    /// advance less twice the tracking after their last character.
    MultiScript,
}

/// The names of [`Composer`].
pub const COMPOSERS: [(&str, Composer); 2] = [
    ("latin", Composer::Latin),
    ("multi-script", Composer::MultiScript),
];

/// The names of [`Align`].
pub const ALIGNS: [(&str, Align); 7] = [
    ("left", Align::Left),
    ("right", Align::Right),
    ("center", Align::Center),
    ("justify-left", Align::JustifyLeft),
    ("justify-right", Align::JustifyRight),
    ("justify-center", Align::JustifyCenter),
    ("justify-all", Align::JustifyAll),
];

/// Whether a key styles characters, paragraphs or the whole text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// It may be set on the whole text and on runs.
    Character,
    /// It may be set on the whole text and on paragraphs.
    Paragraph,
    /// It may be set on the whole text only.
    Text,
}

/// What a style key sets.
pub enum Setter {
    /// A key of a character style.
    Character(fn(&mut CharacterStyle, &Json) -> Result<()>),
    /// A key of a paragraph style.
    Paragraph(fn(&mut ParagraphStyle, &Json) -> Result<()>),
    /// A key of the whole text.
    Text(fn(&mut WholeStyle, &Json) -> Result<()>),
}

/// One style key.
pub struct StyleKey {
    /// The key scene files write.
    pub name: &'static str,
    /// The values it accepts, with an example.
    pub form: &'static str,
    /// What it means, for people and agents.
    pub doc: &'static str,
    /// Whether the layer itself sets it, never a style: the base font and
    /// fill every text writes. Runs may still change it.
    pub on_layer: bool,
    /// What it sets.
    pub set: Setter,
}

impl StyleKey {
    /// Whether `value` changes nothing on a style that leaves this key out,
    /// so a writer may leave it out too. A key the layer sets has no
    /// default; a value the key rejects is not one.
    pub fn is_default(&self, value: &Json) -> bool {
        if self.on_layer {
            return false;
        }
        match self.set {
            Setter::Character(set) => {
                // The font and fill are the layer's, never compared here.
                let font = Font {
                    family: String::new(),
                    size: 1.0,
                    weight: 400,
                };
                let unset = CharacterStyle::new(font, [0.0; 4]);
                let mut style = unset.clone();
                set(&mut style, value).is_ok() && style == unset
            }
            Setter::Paragraph(set) => {
                let mut style = ParagraphStyle::default();
                set(&mut style, value).is_ok() && style == ParagraphStyle::default()
            }
            Setter::Text(set) => {
                let mut style = WholeStyle::default();
                set(&mut style, value).is_ok() && style == WholeStyle::default()
            }
        }
    }

    /// Whether it styles characters, paragraphs or the whole text.
    pub fn level(&self) -> Level {
        match self.set {
            Setter::Character(_) => Level::Character,
            Setter::Paragraph(_) => Level::Paragraph,
            Setter::Text(_) => Level::Text,
        }
    }
}

impl std::fmt::Debug for StyleKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StyleKey")
            .field("name", &self.name)
            .field("level", &self.level())
            .finish_non_exhaustive()
    }
}

impl Named for StyleKey {
    fn name(&self) -> &str {
        self.name
    }
}

/// Reads `written` as a finite number of at least `lo`.
fn at_least(written: &Json, lo: f64) -> Result<f64> {
    let Number(n) = crate::de::from_value(written)?;
    if n.is_finite() && n >= lo {
        return Ok(n);
    }
    Err(Diagnostic::new(
        Kind::OutOfRange,
        format!("{} is below {}", fmt_num(n), fmt_num(lo)),
    )
    .expected(format!("a number of at least {}", fmt_num(lo))))
}

/// Reads `written` as a finite number above zero.
fn above_zero(written: &Json) -> Result<f64> {
    let n = at_least(written, 0.0)?;
    if n > 0.0 {
        return Ok(n);
    }
    Err(Diagnostic::new(Kind::OutOfRange, "0 is not above 0").expected("a number above 0"))
}

/// Reads `written` as a finite number.
fn finite(written: &Json) -> Result<f64> {
    at_least(written, f64::MIN)
}

/// Reads `written` as a colour, in any form a colour value takes.
pub(crate) fn color(written: &Json) -> Result<[f64; 4]> {
    let doc: ValueDoc = crate::de::from_value(written)?;
    let value = match &doc {
        ValueDoc::Numbers(numbers) => Value::from_numbers(numbers, ValueType::Color, false)?,
        ValueDoc::Text(text) => Value::parse(text, ValueType::Color, false)?,
    };
    let c = value.components();
    if c.iter().all(|v| (0.0..=1.0).contains(v)) {
        return Ok([c[0], c[1], c[2], c[3]]);
    }
    Err(
        Diagnostic::new(Kind::OutOfRange, "a colour channel is outside 0 to 1")
            .expected(ValueType::Color.form()),
    )
}

/// Reads `written` as one of `names`.
fn choice<T: Copy>(written: &Json, what: &str, names: &'static [(&'static str, T)]) -> Result<T> {
    let name: String = crate::de::from_value(written)?;
    table::lookup(names, &name)
        .map(|(_, value)| *value)
        .ok_or_else(|| Diagnostic::unknown(what, &name, table::names(names)))
}

/// Reads `written` as kerns by pair of characters.
fn pair_kerns(written: &Json) -> Result<PairKerns> {
    let pairs: BTreeMap<String, Json> = crate::de::from_value(written)?;
    pairs
        .iter()
        .map(|(pair, kern)| {
            let mut characters = pair.chars();
            match (characters.next(), characters.next(), characters.next()) {
                (Some(first), Some(second), None) => Ok(((first, second), finite(kern)?)),
                _ => Err(Diagnostic::new(
                    Kind::Invalid,
                    format!("`{pair}` is not a pair of characters"),
                )
                .expected("two characters, e.g. `AT`")),
            }
        })
        .collect::<Result<BTreeMap<_, _>>>()
        .map(Arc::new)
}

/// Reads `written` as `true` or `false`.
fn flag(written: &Json) -> Result<bool> {
    crate::de::from_value(written)
}

/// How far `"faux-italic": true` slants glyphs, in degrees ([D196]).
///
/// [D196]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D196-faux-italic-slants-glyphs-ten-and-a-half-degrees.md
pub const FAUX_ITALIC_DEGREES: f64 = 10.5;

/// The most a faux italic slants glyphs, in degrees.
const FAUX_ITALIC_MOST: f64 = 45.0;

/// Reads `written` as a faux italic's slant in degrees: `true` for
/// [`FAUX_ITALIC_DEGREES`], `false` for none, or the angle itself.
fn slant(written: &Json) -> Result<f64> {
    if let Some(on) = written.as_bool() {
        return Ok(if on { FAUX_ITALIC_DEGREES } else { 0.0 });
    }
    let form = format!(
        "`true`, `false` or an angle from 0 to {}",
        fmt_num(FAUX_ITALIC_MOST)
    );
    let degrees = at_least(written, 0.0).map_err(|e| e.expected(form.clone()))?;
    if degrees <= FAUX_ITALIC_MOST {
        return Ok(degrees);
    }
    Err(Diagnostic::new(
        Kind::OutOfRange,
        format!(
            "{} is above {}",
            fmt_num(degrees),
            fmt_num(FAUX_ITALIC_MOST)
        ),
    )
    .expected(form))
}

/// Every style key: characters, then paragraphs, then the whole text.
pub static STYLE_KEYS: [StyleKey; 42] = [
    StyleKey {
        name: "font",
        form: "`<family or PostScript name> <size> [<weight>]`, e.g. `Lato-Black 55`",
        doc: "the font, by family and weight or by PostScript name, and its size in px",
        on_layer: true,
        set: Setter::Character(|s, j| {
            s.font = crate::de::from_value::<Shorthand<Font>>(j)?.parse()?;
            Ok(())
        }),
    },
    StyleKey {
        name: "italic",
        form: "`true` or `false`",
        doc: "the family's italic face rather than its upright one",
        on_layer: false,
        set: Setter::Character(|s, j| {
            s.italic = flag(j)?;
            Ok(())
        }),
    },
    StyleKey {
        name: "fill",
        form: "a colour, e.g. `#FFFFFF` or `[1, 1, 1, 1]`",
        doc: "the colour inside the glyphs",
        on_layer: true,
        set: Setter::Character(|s, j| {
            s.fill = color(j)?;
            Ok(())
        }),
    },
    StyleKey {
        name: "stroke",
        form: "a colour, e.g. `#8F8F8F`",
        doc: "the colour along the glyphs' outlines; none unless set",
        on_layer: false,
        set: Setter::Character(|s, j| {
            s.stroke = color(j)?;
            Ok(())
        }),
    },
    StyleKey {
        name: "stroke-width",
        form: "a number of px, at least 0",
        doc: "the stroke's width, centred on the outline; 1 by default",
        on_layer: false,
        set: Setter::Character(|s, j| {
            s.stroke_width = at_least(j, 0.0)?;
            Ok(())
        }),
    },
    StyleKey {
        name: "stroke-join",
        form: "`miter`, `round` or `bevel`",
        doc: "the shape of the stroke at the corners of the glyphs; `miter` by default",
        on_layer: false,
        set: Setter::Character(|s, j| {
            s.stroke_join = choice(j, "stroke join", &STROKE_JOINS)?;
            Ok(())
        }),
    },
    StyleKey {
        name: "stroke-space",
        form: "`layer`, `screen` or `canvas`",
        doc: "what the stroke's lengths are measured in: `layer`, by default, the layer's own px, scaled with it and by a camera's distance; `screen`, px of the frame at any scale or distance; or `canvas`, for a 3D layer px of the composition it sits in at any distance, for a flat one as `layer`",
        on_layer: false,
        set: Setter::Character(|s, j| {
            s.stroke_space = choice(j, "stroke space", &STROKE_SPACES)?;
            Ok(())
        }),
    },
    StyleKey {
        name: "stroke-dash",
        form: "a list of px, e.g. `[12, 6]`",
        doc: "the lengths of the stroke's dashes and gaps in turn; none, so whole, by default",
        on_layer: false,
        set: Setter::Character(|s, j| {
            s.dashes.lengths = dashes(j)?;
            Ok(())
        }),
    },
    StyleKey {
        name: "stroke-cap",
        form: "`butt`, `round` or `square`",
        doc: "the shape of the ends of the stroke's dashes; `butt` by default",
        on_layer: false,
        set: Setter::Character(|s, j| {
            s.dashes.cap = choice(j, "stroke cap", &STROKE_CAPS)?;
            Ok(())
        }),
    },
    StyleKey {
        name: "paint",
        form: "`fill-over` or `stroke-over`",
        doc: "which of fill and stroke is drawn on top; the fill by default",
        on_layer: false,
        set: Setter::Character(|s, j| {
            s.paint = choice(j, "paint order", &PAINT_ORDERS)?;
            Ok(())
        }),
    },
    StyleKey {
        name: "tracking",
        form: "a number, in thousandths of an em",
        doc: "extra space after each character",
        on_layer: false,
        set: Setter::Character(|s, j| {
            s.tracking = finite(j)?;
            Ok(())
        }),
    },
    StyleKey {
        name: "kerning",
        form: "`font`, `none` or `optical`",
        doc: "how pairs of characters are spaced: by the font's kerning pairs (the default), not at all, or by their shapes",
        on_layer: false,
        set: Setter::Character(|s, j| {
            s.kerning = choice(j, "kerning", &KERNINGS)?;
            Ok(())
        }),
    },
    StyleKey {
        name: "optical-pairs",
        form: "pairs of characters and their kerns, in thousandths of an em, e.g. `{\"AT\": -80}`",
        doc: "the kerns optical kerning gives these pairs instead of the ones it measures, by the two characters as drawn (capitals under `caps: all`)",
        on_layer: false,
        set: Setter::Character(|s, j| {
            s.optical_pairs = pair_kerns(j)?;
            Ok(())
        }),
    },
    StyleKey {
        name: "horizontal-scale",
        form: "a number above 0, e.g. `0.93`",
        doc: "how much wider than the font draws them the characters are set: advances, tracking and glyphs; 1 by default",
        on_layer: false,
        set: Setter::Character(|s, j| {
            s.scale_x = above_zero(j)?;
            Ok(())
        }),
    },
    StyleKey {
        name: "vertical-scale",
        form: "a number above 0, e.g. `1.04`",
        doc: "how much taller than the font draws them the glyphs are drawn, up from the baseline; the lines' spacing stays; 1 by default",
        on_layer: false,
        set: Setter::Character(|s, j| {
            s.scale_y = above_zero(j)?;
            Ok(())
        }),
    },
    StyleKey {
        name: "leading",
        form: "`auto` or a number of px",
        doc: "the distance from the previous baseline; the paragraph's automatic leading by default",
        on_layer: false,
        set: Setter::Character(|s, j| {
            s.leading = match j.as_str() {
                Some("auto") => Leading::Auto,
                _ => Leading::Px(
                    at_least(j, 0.0).map_err(|e| e.expected("`auto` or a number of px"))?,
                ),
            };
            Ok(())
        }),
    },
    StyleKey {
        name: "baseline",
        form: "a number of px",
        doc: "how far the baseline is raised",
        on_layer: false,
        set: Setter::Character(|s, j| {
            s.baseline = finite(j)?;
            Ok(())
        }),
    },
    StyleKey {
        name: "caps",
        form: "`normal`, `small`, `all` or `all-small`",
        doc: "capitals: small capitals for lower case, every letter a capital, or every letter a small capital",
        on_layer: false,
        set: Setter::Character(|s, j| {
            s.caps = choice(j, "caps", &CAPS)?;
            Ok(())
        }),
    },
    StyleKey {
        name: "script",
        form: "`normal`, `superscript` or `subscript`",
        doc: "script position: on the baseline, or reduced and shifted as superscript or subscript",
        on_layer: false,
        set: Setter::Character(|s, j| {
            s.script = choice(j, "script", &SCRIPTS)?;
            Ok(())
        }),
    },
    StyleKey {
        name: "faux-bold",
        form: "`true` or `false`",
        doc: "thickens the glyphs, for a face without a bold",
        on_layer: false,
        set: Setter::Character(|s, j| {
            s.faux_bold = flag(j)?;
            Ok(())
        }),
    },
    StyleKey {
        name: "faux-italic",
        form: "`true`, `false` or an angle from 0 to 45, e.g. `11`",
        doc: "slants the glyphs, for a face without an italic: by 10.5 degrees, not at all, or by an angle in degrees",
        on_layer: false,
        set: Setter::Character(|s, j| {
            s.faux_italic = slant(j)?;
            Ok(())
        }),
    },
    StyleKey {
        name: "outlines",
        form: "`font`, `cff` or `truetype`",
        doc: "the outline format the glyphs are drawn as: the font's own (the default), or the one the text was made with; `cff` glyphs are drawn 0.7 % larger than their advances",
        on_layer: false,
        set: Setter::Character(|s, j| {
            s.outlines = choice(j, "outline format", &OUTLINES)?;
            Ok(())
        }),
    },
    StyleKey {
        name: "missing-glyphs",
        form: "`error` or `box`",
        doc: "what becomes of a character the font has no glyph for: an error (the default), or the box the font has for it",
        on_layer: false,
        set: Setter::Character(|s, j| {
            s.missing_glyphs = choice(j, "way with missing glyphs", &MISSING_GLYPHS)?;
            Ok(())
        }),
    },
    StyleKey {
        name: "lang",
        form: "a language tag such as `tr` or `pt-BR`",
        doc: "the language of the words: capitals in Turkish and Azerbaijani keep the dot on i (İ), and the font's local forms for the language are used",
        on_layer: false,
        set: Setter::Character(|s, j| {
            s.lang = Some(language(j)?);
            Ok(())
        }),
    },
    StyleKey {
        name: "align",
        form: "`left`, `right`, `center`, `justify-left`, `justify-right`, `justify-center` or `justify-all`",
        doc: "how the lines align; point text aligns about its origin",
        on_layer: false,
        set: Setter::Paragraph(|s, j| {
            s.align = choice(j, "alignment", &ALIGNS)?;
            Ok(())
        }),
    },
    StyleKey {
        name: "indent-first",
        form: "a number of px",
        doc: "the first line's extra indent",
        on_layer: false,
        set: Setter::Paragraph(|s, j| {
            s.indent_first = finite(j)?;
            Ok(())
        }),
    },
    StyleKey {
        name: "indent-start",
        form: "a number of px",
        doc: "the indent at the start of every line",
        on_layer: false,
        set: Setter::Paragraph(|s, j| {
            s.indent_start = finite(j)?;
            Ok(())
        }),
    },
    StyleKey {
        name: "indent-end",
        form: "a number of px",
        doc: "the indent at the end of every line of box text",
        on_layer: false,
        set: Setter::Paragraph(|s, j| {
            s.indent_end = finite(j)?;
            Ok(())
        }),
    },
    StyleKey {
        name: "space-before",
        form: "a number of px",
        doc: "space above the paragraph, after the first",
        on_layer: false,
        set: Setter::Paragraph(|s, j| {
            s.space_before = finite(j)?;
            Ok(())
        }),
    },
    StyleKey {
        name: "space-after",
        form: "a number of px",
        doc: "space below the paragraph, before the next",
        on_layer: false,
        set: Setter::Paragraph(|s, j| {
            s.space_after = finite(j)?;
            Ok(())
        }),
    },
    StyleKey {
        name: "auto-leading",
        form: "a number, at least 0",
        doc: "automatic leading as a multiple of the size; 1.2 by default",
        on_layer: false,
        set: Setter::Paragraph(|s, j| {
            s.auto_leading = at_least(j, 0.0)?;
            Ok(())
        }),
    },
    StyleKey {
        name: "composer",
        form: "`latin` or `multi-script`",
        doc: "which text layout composer aligns unwrapped point lines: `latin` (the default) aligns on the advance less the last character's tracking; `multi-script` less twice that tracking",
        on_layer: false,
        set: Setter::Paragraph(|s, j| {
            s.composer = choice(j, "composer", &COMPOSERS)?;
            Ok(())
        }),
    },
    StyleKey {
        name: "anchor-by",
        form: "`char`, `word`, `line` or `all`",
        doc: "whose anchor each character scales and turns about under animators: its own, its word's, its line's or the whole text's; its own by default",
        on_layer: false,
        set: Setter::Text(|s, j| {
            s.anchor_by = choice(j, "anchor grouping", &ANCHORS_BY)?;
            Ok(())
        }),
    },
    StyleKey {
        name: "anchor-align",
        form: "`[x, y]`, fractions, e.g. `[0, -0.3]`",
        doc: "how far every part's anchor moves from the middle of its baseline: across by fractions of the part's width, down by fractions of its font's size",
        on_layer: false,
        set: Setter::Text(|s, j| {
            let [Number(x), Number(y)]: [Number; 2] = crate::de::from_value(j)?;
            if !(x.is_finite() && y.is_finite()) {
                return Err(Diagnostic::new(Kind::Invalid, "a fraction is not finite")
                    .expected("two finite numbers"));
            }
            s.anchor_align = [x, y];
            Ok(())
        }),
    },
    StyleKey {
        name: "path",
        form: "the id of one of the layer's masks, e.g. `\"arc\"`",
        doc: "sets the characters along that mask's outline instead of on straight lines: each character's middle as far along the outline as it is along its line, its baseline on the outline",
        on_layer: false,
        set: Setter::Text(|s, j| {
            match j.as_str() {
                Some(id) if !id.is_empty() => s.path.mask = Some(id.to_owned()),
                _ => {
                    return Err(Diagnostic::new(Kind::Invalid, "not a mask id")
                        .expected("the id of one of the layer's masks"));
                }
            }
            Ok(())
        }),
    },
    StyleKey {
        name: "path-reverse",
        form: "`true` or `false`",
        doc: "runs `path` text from the outline's end back to its start, on the other side of it",
        on_layer: false,
        set: Setter::Text(|s, j| {
            s.path.reverse = flag(j)?;
            Ok(())
        }),
    },
    StyleKey {
        name: "path-perpendicular",
        form: "`true` or `false`",
        doc: "turns each character of `path` text square to the outline where it stands; `false` keeps them upright; `true` by default",
        on_layer: false,
        set: Setter::Text(|s, j| {
            s.path.perpendicular = flag(j)?;
            Ok(())
        }),
    },
    StyleKey {
        name: "path-force-align",
        form: "`true` or `false`",
        doc: "spreads `path` text so that its first character starts at the first margin and its last ends at the last",
        on_layer: false,
        set: Setter::Text(|s, j| {
            s.path.force_align = flag(j)?;
            Ok(())
        }),
    },
    StyleKey {
        name: "path-margins",
        form: "`[first, last]` in px, e.g. `[20, 0]`",
        doc: "how far from the outline's start `path` text begins and from its end it ends: aligned left a line starts at the first, right it ends at the last, centred it centres between them",
        on_layer: false,
        set: Setter::Text(|s, j| {
            let [Number(first), Number(last)]: [Number; 2] = crate::de::from_value(j)?;
            if !(first.is_finite() && last.is_finite()) {
                return Err(Diagnostic::new(Kind::Invalid, "a margin is not finite")
                    .expected("two finite numbers of px"));
            }
            s.path.margins = [first, last];
            Ok(())
        }),
    },
    StyleKey {
        name: "paint-across",
        form: "`each`, `fills-over` or `strokes-over`",
        doc: "how fills and strokes stack across characters: each character in its own `paint` order, every fill over every stroke, or every stroke over every fill; each by default",
        on_layer: false,
        set: Setter::Text(|s, j| {
            s.paint_across = choice(j, "paint across", &PAINTS_ACROSS)?;
            Ok(())
        }),
    },
    StyleKey {
        name: "box",
        form: "an object, e.g. `{\"around\":\"line\",\"pad\":[24,8],\"round\":12,\"fill\":\"#101418\"}`",
        doc: "draws a box behind the text, each `line`, each `word` or each `char`, from the ascent of its font to its descent and `pad` px past it across and down, with corners of the radius `round`, filled with `fill` and edged with `stroke`, `stroke-width` px wide; it follows the words as they change, and text along a `path` has none",
        on_layer: false,
        set: Setter::Text(|s, j| {
            s.boxed = Some(boxed(j)?);
            Ok(())
        }),
    },
    StyleKey {
        name: "gradient",
        form: "an object, e.g. `{\"stops\":[\"#FF5A36\",\"#7A2BFF\"],\"angle\":90,\"around\":\"line\"}`",
        doc: "paints the letters with a gradient of the colours `stops`, spread evenly or each written `[offset, colour]`, that runs at `angle` degrees clockwise from left to right (90 is downwards) across the box of the text, each `line`, each `word` or each `char` (`around`, the text by default), `scale` times as long as the box and `pad` px past it; `of` is the paint it takes the place of, `fill` or `stroke`",
        on_layer: false,
        set: Setter::Text(|s, j| {
            s.gradient = Some(gradient(j)?);
            Ok(())
        }),
    },
];

/// Two finite numbers of px.
fn pad(written: &Json) -> Result<[f64; 2]> {
    let [Number(x), Number(y)]: [Number; 2] = crate::de::from_value(written)?;
    if !(x.is_finite() && y.is_finite()) {
        return Err(Diagnostic::new(Kind::Invalid, "a pad is not finite")
            .expected("two finite numbers of px"));
    }
    Ok([x, y])
}

/// Reads `written` as where one px to the right and one px down go.
fn matrix(written: &Json) -> Result<[f64; 4]> {
    let read: [Number; 4] = crate::de::from_value(written)?;
    let read = read.map(|Number(n)| n);
    if read.iter().any(|n| !n.is_finite()) {
        return Err(Diagnostic::new(Kind::Invalid, "a matrix is not finite")
            .expected("four finite numbers, `[a, b, c, d]`"));
    }
    Ok(read)
}

/// Reads `written` as the gradient of a text.
fn gradient(written: &Json) -> Result<TextGradient> {
    const KEYS: [&str; 6] = ["stops", "angle", "scale", "around", "pad", "of"];
    let wrong = |what: String| {
        Diagnostic::new(Kind::WrongType, what).expected("an object with two or more `stops`")
    };
    let Some(keys) = written.as_object() else {
        return Err(wrong(format!("`{written}` is not a gradient")));
    };
    let mut gradient = TextGradient {
        stops: Vec::new(),
        angle: 0.0,
        scale: 1.0,
        around: BoxAround::Text,
        pad: [0.0; 2],
        of: GradientOf::Fill,
    };
    for (key, value) in keys {
        let set = match key.as_str() {
            "stops" => stops(value).map(|v| gradient.stops = v),
            "angle" => at_least(value, f64::NEG_INFINITY).map(|v| gradient.angle = v),
            "scale" => at_least(value, 0.0).map(|v| gradient.scale = v),
            "around" => choice(value, "what a gradient is around", &BOXES_AROUND)
                .map(|v| gradient.around = v),
            "pad" => pad(value).map(|v| gradient.pad = v),
            "of" => choice(value, "what a gradient paints", &GRADIENTS_OF).map(|v| gradient.of = v),
            _ => Err(
                Diagnostic::new(Kind::UnknownName, format!("a gradient has no key `{key}`"))
                    .expected(KEYS.map(|key| format!("`{key}`")).join(", ")),
            ),
        };
        set.map_err(|e| e.under(key.as_str()))?;
    }
    match gradient.stops.len() {
        0 | 1 => Err(wrong("a gradient has fewer than two `stops`".to_owned())),
        _ => Ok(gradient),
    }
}

/// Reads the colours of a gradient, each alone or with its offset.
fn stops(written: &Json) -> Result<Vec<(f64, [f64; 4])>> {
    let Some(listed) = written.as_array() else {
        return Err(
            Diagnostic::new(Kind::WrongType, format!("`{written}` is no list of stops"))
                .expected("a list of colours, each alone or as `[offset, colour]`"),
        );
    };
    let last = listed.len().saturating_sub(1).max(1) as f64;
    let mut stops = Vec::with_capacity(listed.len());
    for (at, stop) in listed.iter().enumerate() {
        let read = match stop.as_array().map(Vec::as_slice) {
            Some([offset, paint]) => {
                at_least(offset, 0.0).and_then(|offset| Ok((offset.min(1.0), color(paint)?)))
            }
            _ => color(stop).map(|paint| (at as f64 / last, paint)),
        };
        stops.push(read.map_err(|e| e.under(at.to_string().as_str()))?);
    }
    stops.sort_by(|(a, _), (b, _)| a.total_cmp(b));
    Ok(stops)
}

/// Reads `written` as the boxes behind a text.
fn boxed(written: &Json) -> Result<TextBox> {
    const KEYS: [&str; 9] = [
        "around",
        "matrix",
        "pad",
        "round",
        "fill",
        "stroke",
        "stroke-width",
        "stroke-dash",
        "stroke-cap",
    ];
    let Some(keys) = written.as_object() else {
        return Err(
            Diagnostic::new(Kind::WrongType, format!("`{written}` is not a box"))
                .expected("an object with a `fill` or a `stroke`"),
        );
    };
    let mut boxed = TextBox {
        around: BoxAround::Text,
        pad: [0.0; 2],
        round: 0.0,
        fill: [0.0; 4],
        stroke: [0.0; 4],
        stroke_width: 1.0,
        dashes: Dashes::default(),
        matrix: [1.0, 0.0, 0.0, 1.0],
    };
    for (key, value) in keys {
        let set = match key.as_str() {
            "matrix" => matrix(value).map(|v| boxed.matrix = v),
            "around" => {
                choice(value, "what a box is around", &BOXES_AROUND).map(|v| boxed.around = v)
            }
            "pad" => pad(value).map(|v| boxed.pad = v),
            "round" => at_least(value, 0.0).map(|v| boxed.round = v),
            "fill" => color(value).map(|v| boxed.fill = v),
            "stroke" => color(value).map(|v| boxed.stroke = v),
            "stroke-width" => at_least(value, 0.0).map(|v| boxed.stroke_width = v),
            "stroke-dash" => dashes(value).map(|v| boxed.dashes.lengths = v),
            "stroke-cap" => choice(value, "stroke cap", &STROKE_CAPS).map(|v| boxed.dashes.cap = v),
            _ => Err(
                Diagnostic::new(Kind::UnknownName, format!("a box has no key `{key}`"))
                    .expected(KEYS.map(|key| format!("`{key}`")).join(", ")),
            ),
        };
        set.map_err(|e| e.under(key.as_str()))?;
    }
    Ok(boxed)
}

/// The style key called `name`, if there is one.
pub fn style_key(name: &str) -> Option<&'static StyleKey> {
    table::lookup(&STYLE_KEYS, name)
}

#[cfg(test)]
#[path = "../tests/unit/text.rs"]
mod tests;

/// A language tag: a language of two or three letters, then subtags of
/// one to eight letters or digits, each after a `-`.
fn language(j: &Json) -> Result<String> {
    let tag = j.as_str().unwrap_or_default();
    let mut parts = tag.split('-');
    let first = parts.next().unwrap_or_default();
    let fits = (2..=3).contains(&first.len())
        && first.chars().all(|c| c.is_ascii_alphabetic())
        && parts
            .all(|p| (1..=8).contains(&p.len()) && p.chars().all(|c| c.is_ascii_alphanumeric()));
    match fits {
        true => Ok(tag.to_owned()),
        false => Err(
            Diagnostic::new(Kind::WrongType, format!("`{j}` is not a language tag"))
                .expected("a language tag such as `tr` or `pt-BR`"),
        ),
    }
}
