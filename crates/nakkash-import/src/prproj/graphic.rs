//! The texts and shapes of a graphic, as their parameters keep them. A
//! text's document and a shape's paints are JSON in UTF-16 behind a byte
//! count in older files, and packed tables ([`tables`]) in newer ones; a
//! shape's outline, and a mask's, is packed floats in both.
//!
//! In the JSON a character style is one list per attribute, each entry the
//! index of the first character (in UTF-16 units) a value holds from. The
//! lists go one entry past the text, for the closing paragraph break.

use serde::{Deserialize, Serialize};

use crate::model::{
    AlphaStop, BaselineOption, Caps, CharacterStyle, Color, ColorStop, GradientStops,
    Justification, LineJoin, ParagraphStyle, Path, Run, TextDocument, TextFrame, Vertex,
};

mod tables;

/// A text of a graphic: its document, and what surrounds its characters.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Text {
    /// The words and their styles. It stores no lines: the project keeps
    /// none.
    pub document: TextDocument,
    /// Its strokes past the first, from the letter outwards.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub more_strokes: Vec<Stroke>,
    /// The shadow it casts.
    pub shadow: Option<Shadow>,
    /// The box of colour behind it.
    pub backdrop: Option<Backdrop>,
    /// Whether it masks what is below it in its graphic, and how.
    pub mask: Option<Masking>,
    /// What its document sets that the reader knows and cannot carry over.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unsupported: Vec<&'static str>,
}

/// The paints of a shape.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ShapeStyle {
    /// What fills it.
    pub fill: Option<Paint>,
    /// Its strokes, the first nearest the shape.
    pub strokes: Vec<Stroke>,
    /// How stroke corners are joined.
    pub join: LineJoin,
    /// Its line caps: 0 cut, 1 round, 2 square.
    pub cap: u32,
    /// Where a sharp corner is cut off.
    pub miter: f64,
    /// The shadow it casts.
    pub shadow: Option<Shadow>,
    /// Whether it masks what is below it in its graphic, and how.
    pub mask: Option<Masking>,
    /// What they set that the reader knows and cannot carry over.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unsupported: Vec<&'static str>,
}

/// What fills a shape.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Paint {
    /// One colour.
    Solid(Color),
    /// Colours along a line or out from a point.
    Gradient {
        /// It runs out from its start rather than along the line.
        radial: bool,
        /// Where it starts, in the shape's px.
        start: [f64; 2],
        /// Where it ends, in the shape's px.
        end: [f64; 2],
        /// Its colours and opacities.
        stops: GradientStops,
    },
}

/// A stroke.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Stroke {
    /// Its colour.
    pub color: Color,
    /// Its width in px.
    pub width: f64,
}

/// A shadow.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Shadow {
    /// Its colour.
    pub color: Color,
    /// How much of it shows, in percent.
    pub opacity: f64,
    /// Where it falls, in degrees clockwise from up.
    pub angle: f64,
    /// How far it falls, in px.
    pub distance: f64,
    /// How far it grows past what casts it, in px.
    pub size: f64,
    /// How soft it is, in px.
    pub blur: f64,
}

/// A box of colour behind a text.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Backdrop {
    /// Its colour.
    pub color: Color,
    /// How much of it shows, in percent.
    pub opacity: f64,
    /// How far it reaches past the text, in px.
    pub size: f64,
    /// How round its corners are, in px.
    pub radius: f64,
}

/// How a text or shape masks what is below it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Masking {
    /// It keeps what is outside it.
    pub inverted: bool,
}

/// The JSON of a blob: a byte count, then UTF-16.
fn json(blob: &[u8]) -> Option<String> {
    let (count, rest) = blob.split_first_chunk::<8>()?;
    let count = usize::try_from(u64::from_le_bytes(*count)).ok()?;
    let units: Vec<u16> = rest
        .get(..count)?
        .chunks_exact(2)
        .map(|unit| u16::from_le_bytes([unit[0], unit[1]]))
        .collect();
    String::from_utf16(&units).ok()
}

/// A colour packed as `0xRRGGBB`.
fn packed(color: u32) -> Color {
    let channel = |shift: u32| f64::from((color >> shift) & 0xFF) / 255.0;
    Color {
        r: channel(16),
        g: channel(8),
        b: channel(0),
        a: 1.0,
    }
}

/// `a` when finite, else 0: JSON holds no other, but a sum may.
fn finite(a: f64) -> f64 {
    if a.is_finite() { a } else { 0.0 }
}

/// A text parameter's document.
#[derive(Deserialize)]
struct RawText {
    #[serde(rename = "mTextParam")]
    param: RawTextParam,
}

/// What a text's document sets for the whole text.
#[derive(Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct RawTextParam {
    m_style_sheet: RawSheet,
    m_alignment: i64,
    m_leading: f64,
    m_width: f64,
    m_height: f64,
    m_is_vertical_text: bool,
    #[serde(rename = "mRTL")]
    m_rtl: bool,
    m_back_fill_visible: bool,
    m_back_fill_color: u32,
    m_back_fill_opacity: f64,
    m_back_fill_size: f64,
    m_line_join_type: i64,
    m_ligatures: bool,
    #[serde(flatten)]
    around: RawAround,
}

impl Default for RawTextParam {
    fn default() -> RawTextParam {
        RawTextParam {
            m_style_sheet: RawSheet::default(),
            m_alignment: 0,
            m_leading: 0.0,
            m_width: 0.0,
            m_height: 0.0,
            m_is_vertical_text: false,
            m_rtl: false,
            m_back_fill_visible: false,
            m_back_fill_color: 0,
            m_back_fill_opacity: 100.0,
            m_back_fill_size: 0.0,
            m_line_join_type: 0,
            m_ligatures: false,
            around: RawAround::default(),
        }
    }
}

/// What a text and a shape both have: a shadow, and masking what is below.
#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct RawAround {
    m_is_mask: bool,
    m_is_mask_inverted: bool,
    m_shadow_visible: bool,
    m_shadow_color: u32,
    m_shadow_opacity: f64,
    m_shadow_angle: f64,
    m_shadow_offset: f64,
    m_shadow_size: f64,
    m_shadow_blur: f64,
}

impl RawAround {
    fn shadow(&self) -> Option<Shadow> {
        self.m_shadow_visible.then(|| Shadow {
            color: packed(self.m_shadow_color),
            opacity: self.m_shadow_opacity,
            angle: self.m_shadow_angle,
            distance: self.m_shadow_offset,
            size: self.m_shadow_size,
            blur: self.m_shadow_blur,
        })
    }

    fn mask(&self) -> Option<Masking> {
        self.m_is_mask.then_some(Masking {
            inverted: self.m_is_mask_inverted,
        })
    }
}

/// The values of one character attribute, each from its first character on.
#[derive(Deserialize)]
#[serde(bound(deserialize = "T: Deserialize<'de>"))]
struct Runs<T> {
    #[serde(rename = "mParamValues", default = "Vec::new")]
    values: Vec<(usize, T)>,
}

impl<T> Default for Runs<T> {
    fn default() -> Runs<T> {
        Runs { values: Vec::new() }
    }
}

impl<T: Clone> Runs<T> {
    /// The value at the character `unit`, or `rest` before the first.
    fn at(&self, unit: usize, rest: T) -> T {
        // In order, as files keep them; a text may have very many.
        let after = self.values.partition_point(|(from, _)| *from <= unit);
        after
            .checked_sub(1)
            .and_then(|last| self.values.get(last))
            .map_or(rest, |(_, value)| value.clone())
    }

    /// Where its values start.
    fn starts(&self) -> impl Iterator<Item = usize> + '_ {
        self.values.iter().map(|(from, _)| *from)
    }
}

/// The character styles of a text.
#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct RawSheet {
    m_text: String,
    m_font_name: Runs<String>,
    m_font_size: Runs<f64>,
    m_faux_bold: Runs<bool>,
    m_faux_italic: Runs<bool>,
    m_caps_option: Runs<i64>,
    m_baseline_option: Runs<i64>,
    m_baseline_shift: Runs<f64>,
    m_tracking: Runs<f64>,
    m_kerning: Runs<f64>,
    m_tsumi: Runs<f64>,
    m_underline: Runs<bool>,
    m_fill_visible: Runs<bool>,
    m_fill_color: Runs<u32>,
    m_fill_over_stroke: Runs<bool>,
    m_stroke_visible: Runs<bool>,
    m_stroke_color: Runs<u32>,
    m_stroke_width: Runs<f64>,
    m_additional_stroke_color: Vec<Runs<u32>>,
    m_additional_stroke_visible: Vec<Runs<bool>>,
    m_additional_stroke_width: Vec<Runs<f64>>,
}

/// How far apart lines are without extra leading, in font sizes, which the
/// extra leading a document sets is added to.
const AUTO_LEADING: f64 = 1.2;

impl RawSheet {
    /// The style of the character `unit`.
    fn style(&self, unit: usize, param: &RawTextParam) -> CharacterStyle {
        let size = self.m_font_size.at(unit, 100.0);
        let fill = self
            .m_fill_visible
            .at(unit, true)
            .then(|| packed(self.m_fill_color.at(unit, 0x00FF_FFFF)));
        let stroke = self
            .m_stroke_visible
            .at(unit, false)
            .then(|| packed(self.m_stroke_color.at(unit, 0x00FF_FFFF)));
        CharacterStyle {
            faux_bold: self.m_faux_bold.at(unit, false),
            faux_italic: self.m_faux_italic.at(unit, false),
            auto_leading: param.m_leading == 0.0,
            leading: finite(size * AUTO_LEADING + param.m_leading),
            tracking: self.m_tracking.at(unit, 0.0),
            baseline_shift: self.m_baseline_shift.at(unit, 0.0),
            caps: Caps::from(self.m_caps_option.at(unit, 0)),
            baseline_option: BaselineOption::from(self.m_baseline_option.at(unit, 0)),
            ligatures: param.m_ligatures,
            tsume: self.m_tsumi.at(unit, 0.0) / 100.0,
            stroke_over_fill: !self.m_fill_over_stroke.at(unit, true),
            stroke_width: match stroke {
                Some(_) => self.m_stroke_width.at(unit, 0.0),
                None => 0.0,
            },
            line_join: LineJoin::from(param.m_line_join_type),
            fill,
            stroke,
            ..CharacterStyle::plain(named(&self.m_font_name.at(unit, String::new())), size)
        }
    }

    /// Where a character's style may differ from the one before it.
    fn starts(&self) -> Vec<usize> {
        let mut starts: Vec<usize> = std::iter::once(0)
            .chain(self.m_font_name.starts())
            .chain(self.m_font_size.starts())
            .chain(self.m_faux_bold.starts())
            .chain(self.m_faux_italic.starts())
            .chain(self.m_caps_option.starts())
            .chain(self.m_baseline_option.starts())
            .chain(self.m_baseline_shift.starts())
            .chain(self.m_tracking.starts())
            .chain(self.m_tsumi.starts())
            .chain(self.m_fill_visible.starts())
            .chain(self.m_fill_color.starts())
            .chain(self.m_fill_over_stroke.starts())
            .chain(self.m_stroke_visible.starts())
            .chain(self.m_stroke_color.starts())
            .chain(self.m_stroke_width.starts())
            .collect();
        starts.sort_unstable();
        starts.dedup();
        starts
    }

    /// The strokes past the first, as the first character has them.
    fn more_strokes(&self) -> Vec<Stroke> {
        self.m_additional_stroke_visible
            .iter()
            .enumerate()
            .filter(|(_, visible)| visible.at(0, false))
            .map(|(i, _)| Stroke {
                color: packed(
                    self.m_additional_stroke_color
                        .get(i)
                        .map_or(0x00FF_FFFF, |runs| runs.at(0, 0x00FF_FFFF)),
                ),
                width: self
                    .m_additional_stroke_width
                    .get(i)
                    .map_or(0.0, |runs| runs.at(0, 0.0)),
            })
            .collect()
    }
}

/// The font of characters whose own the file leaves out, as it does for a
/// text without any: the one that ships with nakkash.
const UNNAMED: &str = "InterVariable";

/// What is said of a text set in [`UNNAMED`].
const NAMELESS: &str = "a text whose font the project does not name (set in the built-in one)";

/// `font`, or [`UNNAMED`] when it is empty.
fn named(font: &str) -> String {
    if font.is_empty() { UNNAMED } else { font }.to_owned()
}

/// The most characters a text may hold, so its runs stay few.
const MAX_CHARACTERS: usize = 1 << 20;

impl Text {
    /// Reads the text a Source Text parameter keeps in `blob`, or `None`
    /// when it is laid out other than the reader knows.
    pub(super) fn read(blob: &[u8]) -> Option<Text> {
        Text::packed(blob).or_else(|| Text::spelled(blob))
    }

    /// The text older files spell as JSON.
    fn spelled(blob: &[u8]) -> Option<Text> {
        let raw: RawText = serde_json::from_str(&json(blob)?).ok()?;
        let param = raw.param;
        let sheet = &param.m_style_sheet;
        let (text, bytes) = lines(&sheet.m_text)?;
        let byte = |unit: usize| bytes.get(unit).copied().unwrap_or(text.len());
        let starts: Vec<usize> = sheet
            .starts()
            .into_iter()
            .filter(|unit| *unit == 0 || byte(*unit) < text.len())
            .collect();
        let mut characters: Vec<Run<CharacterStyle>> = Vec::new();
        for (i, &unit) in starts.iter().enumerate() {
            let range = byte(unit)..starts.get(i + 1).map_or(text.len(), |&next| byte(next));
            let style = sheet.style(unit, &param);
            match characters.last_mut() {
                Some(last) if last.style == style => last.range.end = range.end,
                _ => characters.push(Run { range, style }),
            }
        }
        let used = |at: &dyn Fn(usize) -> bool| starts.iter().any(|&unit| at(unit));
        let unsupported = [
            (
                !text.is_empty()
                    && used(&|unit| sheet.m_font_name.at(unit, String::new()).is_empty()),
                NAMELESS,
            ),
            (param.m_is_vertical_text, "vertical text (set in lines)"),
            (param.m_rtl, "a right-to-left paragraph direction"),
            (
                used(&|unit| sheet.m_underline.at(unit, false)),
                "underlined text (drawn without its line)",
            ),
            (
                sheet
                    .m_kerning
                    .values
                    .iter()
                    .any(|(unit, k)| *k != 0.0 && byte(*unit) < text.len()),
                "kerning set between two characters (the font's is kept)",
            ),
        ];
        Some(Text {
            more_strokes: sheet.more_strokes(),
            shadow: param.around.shadow(),
            backdrop: param.m_back_fill_visible.then(|| Backdrop {
                color: packed(param.m_back_fill_color),
                opacity: param.m_back_fill_opacity,
                size: param.m_back_fill_size,
                radius: 0.0,
            }),
            mask: param.around.mask(),
            unsupported: unsupported
                .into_iter()
                .filter_map(|(found, what)| found.then_some(what))
                .collect(),
            document: TextDocument {
                paragraphs: vec![Run {
                    range: 0..text.len(),
                    style: ParagraphStyle::plain(Justification::from(param.m_alignment)),
                }],
                characters,
                frame: match param.m_width > 0.0 && param.m_height > 0.0 {
                    true => TextFrame::Box {
                        left: 0.0,
                        top: 0.0,
                        width: param.m_width,
                        height: param.m_height,
                    },
                    false => TextFrame::Point,
                },
                lines: Vec::new(),
                text,
            },
        })
    }
}

/// `stored` with every line break as `\n`, and the byte each of its UTF-16
/// units starts at; `None` for a text past [`MAX_CHARACTERS`].
fn lines(stored: &str) -> Option<(String, Vec<usize>)> {
    if stored.len() > MAX_CHARACTERS {
        return None;
    }
    let mut text = String::with_capacity(stored.len());
    let mut bytes = Vec::with_capacity(stored.len());
    let mut before = None;
    for c in stored.chars() {
        bytes.extend(std::iter::repeat_n(text.len(), c.len_utf16()));
        match c {
            // The second half of a break already written.
            '\n' if before == Some('\r') => {}
            '\r' | '\u{3}' => text.push('\n'),
            c => text.push(c),
        }
        before = Some(c);
    }
    Some((text, bytes))
}

/// A shape's appearance.
#[derive(Deserialize)]
struct RawAppearance {
    #[serde(rename = "mStyle")]
    style: RawStyle,
}

/// A shape's paints.
#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct RawStyle {
    m_fill_visible: bool,
    m_fill_color: u32,
    m_fill_color_type: i64,
    m_gradient_info: RawGradient,
    m_stroke_visible: bool,
    m_stroke_color: u32,
    m_stroke_width: f64,
    m_additional_strokes: Vec<RawStroke>,
    m_line_cap_type: u32,
    m_line_join_type: i64,
    m_miter_limit: f64,
    #[serde(flatten)]
    around: RawAround,
}

/// A stroke past the first.
#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct RawStroke {
    m_stroke_visible: bool,
    m_stroke_color: u32,
    m_stroke_width: f64,
}

/// A gradient fill.
#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct RawGradient {
    m_start_x: f64,
    m_start_y: f64,
    m_end_x: f64,
    m_end_y: f64,
    m_color_stops: Vec<RawColorStop>,
    m_opacity_stops: Vec<RawOpacityStop>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawColorStop {
    m_color: u32,
    m_mid_point: f64,
    m_ramp_point: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawOpacityStop {
    m_opacity: f64,
    m_mid_point: f64,
    m_ramp_point: f64,
}

/// The code of a fill of one colour.
const SOLID: i64 = 0;
/// The code of a gradient out from a point; the one between is linear.
const RADIAL: i64 = 2;

impl ShapeStyle {
    /// Reads the paints an Appearance parameter keeps in `blob`, or `None`
    /// when they are laid out other than the reader knows.
    pub(super) fn read(blob: &[u8]) -> Option<ShapeStyle> {
        ShapeStyle::packed(blob).or_else(|| ShapeStyle::spelled(blob))
    }

    /// The paints older files spell as JSON.
    fn spelled(blob: &[u8]) -> Option<ShapeStyle> {
        let raw: RawAppearance = serde_json::from_str(&json(blob)?).ok()?;
        let style = raw.style;
        let gradient = &style.m_gradient_info;
        let fill = style.m_fill_visible.then(|| match style.m_fill_color_type {
            SOLID => Paint::Solid(packed(style.m_fill_color)),
            kind => Paint::Gradient {
                radial: kind == RADIAL,
                start: [gradient.m_start_x, gradient.m_start_y],
                end: [gradient.m_end_x, gradient.m_end_y],
                stops: GradientStops {
                    colors: gradient
                        .m_color_stops
                        .iter()
                        .map(|stop| {
                            let color = packed(stop.m_color);
                            ColorStop {
                                offset: stop.m_ramp_point,
                                midpoint: stop.m_mid_point,
                                color: [color.r, color.g, color.b, 1.0],
                            }
                        })
                        .collect(),
                    alphas: gradient
                        .m_opacity_stops
                        .iter()
                        .map(|stop| AlphaStop {
                            offset: stop.m_ramp_point,
                            midpoint: stop.m_mid_point,
                            alpha: stop.m_opacity,
                        })
                        .collect(),
                },
            },
        });
        let first = RawStroke {
            m_stroke_visible: style.m_stroke_visible,
            m_stroke_color: style.m_stroke_color,
            m_stroke_width: style.m_stroke_width,
        };
        Some(ShapeStyle {
            fill,
            strokes: std::iter::once(&first)
                .chain(&style.m_additional_strokes)
                .filter(|stroke| stroke.m_stroke_visible)
                .map(|stroke| Stroke {
                    color: packed(stroke.m_stroke_color),
                    width: stroke.m_stroke_width,
                })
                .collect(),
            join: LineJoin::from(style.m_line_join_type),
            cap: style.m_line_cap_type,
            miter: style.m_miter_limit,
            shadow: style.around.shadow(),
            mask: style.around.mask(),
            unsupported: Vec::new(),
        })
    }
}

/// The bytes of one vertex of an outline: whether it is smooth, then its
/// point and the handles into and out of it, each a point of its own.
const VERTEX: usize = 28;

/// How an outline's vertices are laid out in its value.
struct Layout {
    /// Where the first one is.
    from: usize,
    /// How many there are.
    count: usize,
    /// The bytes from one to the next.
    step: usize,
    /// The bytes after the last.
    rest: usize,
    /// Whether it is closed.
    closed: bool,
}

/// The layout of the outline in `blob`: a shape's, in px, or a mask's, in
/// fractions of the frame, of which there are three. `None` when it is none
/// of them.
fn layout(blob: &[u8]) -> Option<Layout> {
    let word = |at: usize| {
        let bytes: [u8; 4] = blob.get(at..at + 4)?.try_into().ok()?;
        Some(u32::from_le_bytes(bytes))
    };
    let count = |at: usize| usize::try_from(word(at)?).ok();
    let mask = |from: usize, count: usize, step: usize, rest: usize| Layout {
        from,
        count,
        step,
        rest,
        closed: true,
    };
    match blob.get(..4)? {
        b"kcin" if word(4)? == 1 => Some(mask(12, count(8)?, VERTEX, 0)),
        b"2cin" if word(4)? == 2 => Some(mask(16, count(12)?, VERTEX + 4, 0)),
        [2, 0, 0, 0] if word(4)? == 1 && blob.get(8) == Some(&0x56) && word(13)? == 2 => {
            Some(mask(21, count(17)?, VERTEX, 1))
        }
        [2, 0, 0, 0] => Some(Layout {
            from: 8,
            count: count(4)?,
            step: VERTEX,
            rest: 1,
            closed: blob.last() != Some(&0),
        }),
        _ => None,
    }
}

/// Reads the outline a Path parameter keeps in `blob`; `None` when it is
/// laid out other than the reader knows.
pub(super) fn outline(blob: &[u8]) -> Option<Path> {
    let layout = layout(blob)?;
    let length = layout.count.checked_mul(layout.step)?;
    if blob.len() != layout.from.checked_add(length)?.checked_add(layout.rest)? {
        return None;
    }
    let vertices = blob
        .get(layout.from..layout.from + length)?
        .chunks_exact(layout.step)
        .map(|vertex| {
            let number = |i: usize| {
                let at = 4 + i * 4;
                let bytes: [u8; 4] = vertex.get(at..at + 4)?.try_into().ok()?;
                Some(f64::from(f32::from_le_bytes(bytes))).filter(|n| n.is_finite())
            };
            let point = [number(0)?, number(1)?];
            Some(Vertex {
                point,
                in_tangent: [number(2)? - point[0], number(3)? - point[1]],
                out_tangent: [number(4)? - point[0], number(5)? - point[1]],
            })
        })
        .collect::<Option<Vec<Vertex>>>()?;
    Some(Path {
        closed: layout.closed,
        vertices,
    })
}

#[cfg(test)]
#[path = "../../tests/unit/prproj/graphic.rs"]
mod tests;
