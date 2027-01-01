//! [`Typesetter`]: lays out a [`StyledText`] with Parley, paragraph by
//! paragraph, and places the lines as project files do (see
//! [`crate::layout`] for the coordinates).
//!
//! Parley shapes (HarfRust), breaks lines, indents the first line and aligns
//! box text. Baselines are placed here: each line sits one leading below the
//! previous baseline, so the result does not depend on how a line box splits
//! its leading, and box text's first line sits the height of its faces' `d`
//! below the box's top (`first.rs`). Every face is registered under a family
//! name of its own, so a run gets exactly the face it asks for; a run that
//! Parley had to fall back from, or a glyph the font lacks, is an error. A
//! face of a font collection is registered as a collection of that face
//! alone, since registering a collection registers all its faces.

use std::borrow::Cow;
use std::ops::Range;
use std::sync::Arc;

use kurbo::Size;
use nakkash_format::{Diagnostic, Kind, Result};
use parley::FontData;
use parley::fontique::{
    Blob, Collection, CollectionOptions, FontInfoOverride, FontStyle as Style, FontWeight,
    SourceCache,
};
use parley::{
    Alignment, AlignmentOptions, BreakReason, FontContext, FontFamily, FontFeatures, FontVariation,
    FontVariations, IndentOptions, Language, Layout, LayoutContext, LineHeight,
    PositionedLayoutItem, StyleProperty, WordBreak,
};

use crate::caps::{self, Cased};
use crate::first;
use crate::font::{Face, Slant};
use crate::layout::{Glyph, GlyphRun, Line, TextLayout};
use crate::optical::Profiles;
use crate::set::FontSet;
use crate::style::{
    CharacterStyle, Composer, FAUX_BOLD_TRACKING, Justification, Kerning, Leading, MissingGlyphs,
    ParagraphStyle, StyledText, TextFrame,
};

/// How one justification lays out: Parley's alignment in a box, the last
/// line's, and for point text where the line sits on the origin (0 starts
/// there, 0.5 is centred on it, 1 ends there) and which indent moves it.
struct JustificationRule {
    justification: Justification,
    in_box: Alignment,
    last_line: Option<Alignment>,
    point_anchor: f64,
    point_indent: PointIndent,
}

/// Which of its paragraph's indents moves a point-text line:
/// the start indent moves a line that starts on the
/// origin to the right, the end indent moves one that ends there to the
/// left, and a centred line moves with neither. The layouts `.aep` projects
/// store show it: lines with start and end indents of 53 px
/// start 53 px right of the origin flush left, end 53 px left of it flush
/// right, and centre on it, as do centred lines with only an end indent.
#[derive(Clone, Copy)]
enum PointIndent {
    /// The start indent, added.
    Start,
    /// The end indent, taken away.
    End,
    /// Neither.
    Neither,
}

impl PointIndent {
    /// How far the indent moves a line of `style`, in pixels.
    fn shift(self, style: &ParagraphStyle) -> f64 {
        match self {
            PointIndent::Start => style.start_indent,
            PointIndent::End => -style.end_indent,
            PointIndent::Neither => 0.0,
        }
    }
}

/// How far into the space a line leaves Parley's `alignment` moves it: 0 for
/// flush left (and a justified line, which leaves none), 0.5 centred, 1
/// flush right.
fn alignment_anchor(alignment: Alignment) -> f64 {
    match alignment {
        Alignment::Center => 0.5,
        Alignment::Right | Alignment::End => 1.0,
        Alignment::Left | Alignment::Start | Alignment::Justify => 0.0,
    }
}

/// Every justification, as data. A point-text line is its paragraph's last
/// line, so a justified one aligns as its last line would.
const JUSTIFICATIONS: &[JustificationRule] = &[
    JustificationRule {
        justification: Justification::Left,
        in_box: Alignment::Left,
        last_line: None,
        point_anchor: 0.0,
        point_indent: PointIndent::Start,
    },
    JustificationRule {
        justification: Justification::Right,
        in_box: Alignment::Right,
        last_line: None,
        point_anchor: 1.0,
        point_indent: PointIndent::End,
    },
    JustificationRule {
        justification: Justification::Center,
        in_box: Alignment::Center,
        last_line: None,
        point_anchor: 0.5,
        point_indent: PointIndent::Neither,
    },
    JustificationRule {
        justification: Justification::JustifyLastLeft,
        in_box: Alignment::Justify,
        last_line: Some(Alignment::Left),
        point_anchor: 0.0,
        point_indent: PointIndent::Start,
    },
    JustificationRule {
        justification: Justification::JustifyLastRight,
        in_box: Alignment::Justify,
        last_line: Some(Alignment::Right),
        point_anchor: 1.0,
        point_indent: PointIndent::End,
    },
    JustificationRule {
        justification: Justification::JustifyLastCenter,
        in_box: Alignment::Justify,
        last_line: Some(Alignment::Center),
        point_anchor: 0.5,
        point_indent: PointIndent::Neither,
    },
    JustificationRule {
        justification: Justification::JustifyAll,
        in_box: Alignment::Justify,
        last_line: Some(Alignment::Justify),
        point_anchor: 0.0,
        point_indent: PointIndent::Start,
    },
];

fn rule(justification: Justification) -> &'static JustificationRule {
    JUSTIFICATIONS
        .iter()
        .find(|r| r.justification == justification)
        .expect("every justification has a rule")
}

/// Lays out text in the faces of one [`FontSet`]. It keeps Parley's caches,
/// so one typesetter per thread serves many layouts.
pub struct Typesetter {
    fonts: FontSet,
    font_cx: FontContext,
    layout_cx: LayoutContext<usize>,
    /// The family each face is registered under, parallel to the set's faces.
    families: Vec<String>,
    /// The axis values each face is set at, parallel to the set's faces.
    variations: Vec<Vec<FontVariation>>,
    /// The font data each face is registered with, parallel to the set's
    /// faces, once text first asks for it ([`Typesetter::register`]).
    registered: Vec<Option<FontData>>,
    /// How far below a box's top each face puts the first baseline
    /// ([`first::below_top`]), parallel to the set's faces, once box text
    /// first asks for it.
    below_top: Vec<Option<first::BelowTop>>,
    /// The glyph profiles optical kerning has measured.
    profiles: Profiles,
}

impl std::fmt::Debug for Typesetter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Typesetter")
            .field("faces", &self.fonts.faces().len())
            .finish_non_exhaustive()
    }
}

impl Typesetter {
    /// A typesetter that sets text in `fonts` and nothing else.
    pub fn new(fonts: FontSet) -> Typesetter {
        let families = (0..fonts.faces().len())
            .map(|i| format!("nakkash-face-{i}"))
            .collect::<Vec<_>>();
        // A named instance is set at its own axis values, not where the font's
        // weight and slant would place it.
        let variations = fonts
            .faces()
            .iter()
            .map(|face| {
                face.variations
                    .iter()
                    .map(|&(tag, value)| {
                        FontVariation::new(parlance::Tag::from_bytes(tag.to_be_bytes()), value)
                    })
                    .collect()
            })
            .collect();
        Typesetter {
            registered: vec![None; fonts.faces().len()],
            below_top: vec![None; fonts.faces().len()],
            fonts,
            font_cx: FontContext {
                collection: Collection::new(CollectionOptions {
                    shared: false,
                    system_fonts: false,
                }),
                source_cache: SourceCache::default(),
            },
            layout_cx: LayoutContext::new(),
            profiles: Profiles::default(),
            families,
            variations,
        }
    }

    /// Registers face `index` under its own family, once: its font's data
    /// for a lone font, else a copy of its collection that lists only it
    /// ([`alone`]). Faces are registered when text first asks for them, so
    /// a large collection is copied only for the faces set.
    fn register(&mut self, index: usize) {
        if self.registered[index].is_some() {
            return;
        }
        let face = &self.fonts.faces()[index];
        let data = alone(&face.data);
        self.font_cx.collection.register_fonts(
            data.data.clone(),
            Some(FontInfoOverride {
                family_name: Some(&self.families[index]),
                weight: Some(FontWeight::new(face.weight)),
                style: Some(font_style(face.slant)),
                axes: None,
                width: None,
            }),
        );
        self.registered[index] = Some(data);
    }

    /// The fonts it sets text in.
    pub fn fonts(&self) -> &FontSet {
        &self.fonts
    }

    /// Lays out `text`, made to fit as its [`Fit`](crate::Fit) says.
    ///
    /// # Errors
    /// A [`Diagnostic`] when the text breaks a rule of [`StyledText::check`],
    /// names a font the set does not have, or holds a character its font
    /// has no glyph for.
    pub fn layout(&mut self, text: &StyledText) -> Result<TextLayout> {
        text.check()?;
        match text.fit {
            None => self.set(text, None),
            Some(fit) => self.fitted(text, fit),
        }
    }

    /// Lays out `text` as written, leaving its [`Fit`](crate::Fit) out: the
    /// layout whose [`TextLayout::size`] a fit's size is measured against,
    /// as an import writes it from the original text.
    ///
    /// # Errors
    /// As [`Typesetter::layout`].
    pub fn layout_as_written(&mut self, text: &StyledText) -> Result<TextLayout> {
        let written = StyledText {
            fit: None,
            ..text.clone()
        };
        written.check()?;
        self.set(&written, None)
    }

    /// Lays out `text`, checked, at the sizes it is written in; point text
    /// breaks its lines at `wrap` pixels when one is given.
    pub(crate) fn set(&mut self, text: &StyledText, wrap: Option<f64>) -> Result<TextLayout> {
        if text.runs.is_empty() {
            // Only an empty text has no runs, and it has nothing to lay out.
            return Ok(TextLayout::empty());
        }
        let faces = text
            .runs
            .iter()
            .enumerate()
            .map(|(i, run)| {
                self.fonts
                    .position(&run.style.font)
                    .map_err(|d| d.at(format!("runs[{i}].style.font")))
            })
            .collect::<Result<Vec<usize>>>()?;
        for &face in &faces {
            self.register(face);
            if let TextFrame::Box { .. } = text.frame {
                let measured = &mut self.below_top[face];
                measured.get_or_insert_with(|| first::below_top(&self.fonts.faces()[face]));
            }
        }
        let cased = caps::apply(text);
        let mut out = TextLayout::empty();
        let mut cursor = Cursor::new(text.frame);
        for (index, source) in text.paragraph_ranges().into_iter().enumerate() {
            let paragraph = Paragraph {
                index,
                style: &text.paragraphs[index],
                set: set_range(&cased, &source),
                source,
            };
            self.paragraph(
                text,
                wrap,
                &cased,
                &faces,
                &paragraph,
                &mut cursor,
                &mut out,
            )?;
        }
        Ok(out)
    }

    /// The width and height `text` covers.
    ///
    /// # Errors
    /// As [`Typesetter::layout`].
    pub fn measure(&mut self, text: &StyledText) -> Result<Size> {
        self.layout(text).map(|layout| layout.size())
    }

    /// Lays out one paragraph and appends its lines and runs to `out`; point
    /// text breaks its lines at `wrap` pixels when one is given.
    #[expect(
        clippy::too_many_arguments,
        reason = "the layout's state, passed down as the loop over paragraphs holds it"
    )]
    fn paragraph(
        &mut self,
        text: &StyledText,
        wrap: Option<f64>,
        cased: &Cased,
        faces: &[usize],
        paragraph: &Paragraph,
        cursor: &mut Cursor,
        out: &mut TextLayout,
    ) -> Result<()> {
        let mut layout = self.build(text, cased, faces, paragraph);
        let rule = rule(paragraph.style.justification);
        layout.set_text_indent(
            paragraph.style.first_line_indent as f32,
            IndentOptions::default(),
        );
        // Point text wraps only when its fit asks; its lines are anchored
        // below, so Parley sets them flush left. The fit's width is the
        // width its lines may take, as an import measures it from the lines
        // as written, so a point line's indents, which only move it, do not
        // narrow it (D190); a box's indents do.
        let inside = |width: f64| {
            (width - paragraph.style.start_indent - paragraph.style.end_indent).max(0.0) as f32
        };
        let (available, alignment, last_line) = match text.frame {
            TextFrame::Point => (wrap.map(|w| w.max(0.0) as f32), Alignment::Left, None),
            TextFrame::Box { width, .. } => (Some(inside(width)), rule.in_box, rule.last_line),
        };
        layout.set_alignment(
            alignment,
            AlignmentOptions {
                align_when_overflowing: false,
                last_line_alignment: last_line,
            },
        );
        layout.break_all_lines(available);
        cursor.start_paragraph(paragraph.style);
        let reader = Reader {
            text,
            cased,
            faces,
            fonts: &self.fonts,
            registered: &self.registered,
            base: paragraph.set.start,
        };
        let count = layout.len();
        let is_rtl = layout.is_rtl();
        for (index, line) in layout.lines().enumerate() {
            let metrics = line.metrics();
            let ascent = f64::from(metrics.baseline - metrics.content_block_min_coord);
            let descent = f64::from(metrics.content_block_max_coord - metrics.baseline);
            let (ascent, descent) = stretched(text, &line, ascent, descent);
            let leading = line_leading(text, paragraph, &line);
            let baseline = cursor.next_baseline(leading, || {
                self.below_top(text, faces, paragraph, &line, ascent)
            });
            // Where Parley starts the line's first visual cluster, alignment
            // and hanging whitespace included.
            let content = f64::from(metrics.inline_min_coord + metrics.offset);
            // Where the line's indent starts before alignment or hanging
            // whitespace moves `metrics.offset` (for RTL lines Parley sets
            // `metrics.offset = -hanging_advance`, without `metrics.indent`).
            let indent_origin = f64::from(metrics.inline_min_coord + metrics.indent);
            let placed = {
                let hard_end = !matches!(
                    line.break_reason(),
                    BreakReason::Regular | BreakReason::Emergency
                );
                let line_alignment = match (index + 1 == count, rule.last_line) {
                    (true, Some(last)) => last,
                    _ => alignment,
                };
                let kern_end = hard_end
                    && !matches!(
                        (text.frame, line_alignment),
                        (TextFrame::Box { .. }, Alignment::Justify)
                    );
                reader.read(&line, out.lines.len(), baseline, is_rtl, kern_end)?
            };
            let (line_start, shift) = match text.frame {
                // A point line aligns on all it advances, trailing white
                // space included, less the tracking after its last
                // character, which that advance still holds. A line a fit
                // wrapped lets its white space hang, as a box line does.
                TextFrame::Point => {
                    let wrapped = matches!(
                        line.break_reason(),
                        BreakReason::Regular | BreakReason::Emergency
                    );
                    if wrapped {
                        let span = placed.width - placed.trailing;
                        let start = rule.point_indent.shift(paragraph.style) + indent_origin
                            - rule.point_anchor * span;
                        // On RTL lines trailing white space sits at the visual
                        // left (`placed.left_hang`) and hangs past `start`.
                        (start, start - (content + placed.left_hang))
                    } else {
                        let trailing = match paragraph.style.composer {
                            Composer::Latin => placed.advance_trailing,
                            Composer::MultiScript => 2.0 * placed.advance_trailing,
                        };
                        let span = placed.advance - trailing;
                        let origin = rule.point_indent.shift(paragraph.style) + indent_origin
                            - rule.point_anchor * span;
                        // Unwrapped lines align on their full advance; `line.x`
                        // still marks where the visible span starts.
                        (origin + placed.left_hang, origin - content)
                    }
                }
                // A box line aligns on what it shows: its width, trailing
                // white space left to hang past the box's edge, less the
                // tracking after its last shown character. Parley lets white
                // space hang only on a wrapped line, so the line is placed
                // here, from where Parley starts it before aligning it.
                TextFrame::Box {
                    left,
                    width: frame_width,
                    ..
                } => {
                    let alignment = match (index + 1 == count, rule.last_line) {
                        (true, Some(last)) => last,
                        _ => alignment,
                    };
                    let indent = f64::from(metrics.indent);
                    let free =
                        f64::from(inside(frame_width)) - indent - (placed.width - placed.trailing);
                    // A line too wide to align starts where its indents say.
                    let aligned = match free > 0.0 {
                        true => alignment_anchor(alignment) * free,
                        false => 0.0,
                    };
                    let start = left
                        + paragraph.style.start_indent
                        + f64::from(metrics.inline_min_coord)
                        + indent
                        + aligned;
                    (start, start - (content + placed.left_hang))
                }
            };
            out.runs.extend(placed.runs.into_iter().map(|mut run| {
                run.glyphs.iter_mut().for_each(|g| g.x += shift);
                run
            }));
            out.lines.push(Line {
                paragraph: paragraph.index,
                characters: text.text[placed.range.clone()].encode_utf16().count(),
                range: placed.range,
                x: line_start,
                baseline,
                width: placed.width,
                ascent,
                descent,
                advances: placed.advances,
            });
        }
        cursor.end_paragraph(paragraph.style);
        Ok(())
    }

    /// How far below its box's top a box's first line puts its baseline:
    /// the largest of its runs' [`first::below_top`]. A `d` is raised by
    /// faux bold's thickening ([`first::faux_bold_rise`]) and taken at its
    /// run's size as written, neither scale nor small capitals applied; a
    /// face without one takes the line's `ascent`, vertical scale applied,
    /// as box text did before. A line without glyphs, an empty paragraph's,
    /// takes the run its paragraph starts in.
    fn below_top(
        &self,
        text: &StyledText,
        faces: &[usize],
        paragraph: &Paragraph,
        line: &parley::Line<'_, usize>,
        ascent: f64,
    ) -> f64 {
        let at = |run: usize| {
            let style = &text.runs[run].style;
            match self.below_top[faces[run]].expect("box text's faces are measured") {
                first::BelowTop::D(em) => (em + first::faux_bold_rise(style)) * style.size,
                first::BelowTop::Ascent => ascent,
            }
        };
        line.items()
            .filter_map(|item| match item {
                PositionedLayoutItem::GlyphRun(glyph_run) => Some(at(glyph_run.style().brush)),
                PositionedLayoutItem::InlineBox(_) => None,
            })
            .reduce(f64::max)
            .unwrap_or_else(|| at(run_at(text, paragraph.source.start)))
    }

    /// Builds the Parley layout of one paragraph's set text. Each stretch
    /// carries its input run's index as its brush, so a glyph run never spans
    /// two input runs and knows which one it came from.
    fn build(
        &mut self,
        text: &StyledText,
        cased: &Cased,
        faces: &[usize],
        paragraph: &Paragraph,
    ) -> Layout<usize> {
        let set_text = &cased.text[paragraph.set.clone()];
        let optical = self.optical(text, cased, faces, paragraph);
        let styler = Styler {
            text,
            faces,
            families: &self.families,
            variations: &self.variations,
            fonts: &self.fonts,
            paragraph: paragraph.style,
        };
        let mut builder = self
            .layout_cx
            .ranged_builder(&mut self.font_cx, set_text, 1.0, false);
        // The run at the paragraph's start styles an empty paragraph's line.
        for property in styler.properties(run_at(text, paragraph.source.start), false) {
            builder.push_default(property);
        }
        for segment in segments(cased, &paragraph.set) {
            let range =
                segment.set.start - paragraph.set.start..segment.set.end - paragraph.set.start;
            for property in styler.properties(segment.run, segment.small) {
                builder.push(property, range.clone());
            }
        }
        for (range, spacing) in optical {
            builder.push(StyleProperty::LetterSpacing(spacing as f32), range);
        }
        builder.build(set_text)
    }
}

impl Typesetter {
    /// The letter spacing of each character of `paragraph` that optical
    /// kerning moves, by its bytes in the paragraph's set text: its run's
    /// tracking plus the kern between it and the next character, when both
    /// are optically kerned in one face. A segment's own spacing is its
    /// tracking, so a character without a kern keeps it.
    fn optical(
        &mut self,
        text: &StyledText,
        cased: &Cased,
        faces: &[usize],
        paragraph: &Paragraph,
    ) -> Vec<(Range<usize>, f64)> {
        let base = paragraph.set.start;
        let characters: Vec<(Range<usize>, char, usize, bool)> = segments(cased, &paragraph.set)
            .into_iter()
            .filter(|segment| text.runs[segment.run].style.kerning == Kerning::Optical)
            .flat_map(|segment| {
                cased.text[segment.set.clone()]
                    .char_indices()
                    .map(move |(at, c)| {
                        let start = segment.set.start + at - base;
                        (start..start + c.len_utf8(), c, segment.run, segment.small)
                    })
            })
            .collect();
        let mut out = Vec::new();
        for pair in characters.windows(2) {
            let [(range, first, run, small), (next, second, next_run, _)] = pair else {
                continue;
            };
            let face = faces[*run];
            let style = &text.runs[*run].style;
            if range.end != next.start
                || faces[*next_run] != face
                || text.runs[*next_run].style.script != style.script
            {
                continue;
            }
            let font_size = match small {
                true => style.size * text.small_caps_scale,
                false => style.size,
            } * style.script.scale();
            let kern = match style.optical_pairs.get(&(*first, *second)) {
                Some(kern) => kern / 1000.0,
                None => {
                    self.profiles
                        .kern(face, &self.fonts.faces()[face], *first, *second, font_size)
                }
            };
            if kern != 0.0 {
                let scale = style.horizontal_scale * style.script.scale();
                let size = font_size * style.horizontal_scale;
                let tracking = tracking(style) / 1000.0 * style.size * scale;
                out.push((range.clone(), tracking + kern * size));
            }
        }
        out
    }
}

/// Turns input runs into Parley styles.
struct Styler<'a> {
    text: &'a StyledText,
    faces: &'a [usize],
    families: &'a [String],
    variations: &'a [Vec<FontVariation>],
    fonts: &'a FontSet,
    paragraph: &'a ParagraphStyle,
}

impl<'a> Styler<'a> {
    /// The Parley style of input run `run`, at small-capital size when `small`.
    fn properties(&self, run: usize, small: bool) -> Vec<StyleProperty<'a, usize>> {
        let style = &self.text.runs[run].style;
        let face_index = self.faces[run];
        let face = &self.fonts.faces()[face_index];
        // Characters scaled across or set as super/subscript are set at
        // their scaled size, so their advances, tracking and glyphs all shrink
        // or widen by it; automatic leading stays a multiple of the unscaled
        // size.
        let across = style.horizontal_scale * style.script.scale();
        let size = if small {
            style.size * self.text.small_caps_scale
        } else {
            style.size
        } * across;
        let leading = match style.leading {
            Leading::Auto => {
                LineHeight::FontSizeRelative((self.paragraph.auto_leading / across) as f32)
            }
            Leading::Px(px) => LineHeight::Absolute(px as f32),
        };
        vec![
            StyleProperty::Brush(run),
            StyleProperty::FontFamily(FontFamily::named(&self.families[face_index])),
            StyleProperty::FontWeight(FontWeight::new(face.weight)),
            StyleProperty::FontStyle(font_style(face.slant)),
            StyleProperty::FontVariations(FontVariations::List(Cow::Borrowed(
                &self.variations[face_index],
            ))),
            StyleProperty::FontSize(size as f32),
            // Tracking follows every character, in thousandths of the run's em;
            // faux bold adds its own.
            StyleProperty::LetterSpacing((tracking(style) / 1000.0 * style.size * across) as f32),
            StyleProperty::LineHeight(leading),
            StyleProperty::WordBreak(word_break(style.lang.as_deref())),
            // Validated as a tag when the scene is read.
            StyleProperty::Locale(style.lang.as_deref().and_then(|l| Language::parse(l).ok())),
            // Optical kerning leaves the font's pairs out and spaces each
            // pair itself ([`Typesetter::optical`]).
            StyleProperty::FontFeatures(match style.kerning {
                Kerning::Font => FontFeatures::empty(),
                Kerning::None | Kerning::Optical => FontFeatures::Source(Cow::Borrowed(NO_KERNING)),
            }),
        ]
    }
}

/// Where a line of the language `lang` ends: Korean, which has spaces, only
/// at them, where the default lets its words be cut between any two
/// syllables ([D538]).
///
/// [D538]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D538-words-are-timed-and-broken-by-their-script.md
fn word_break(lang: Option<&str>) -> WordBreak {
    let primary = lang.and_then(|lang| lang.split(['-', '_']).next());
    match primary.is_some_and(|primary| primary.eq_ignore_ascii_case("ko")) {
        true => WordBreak::KeepAll,
        false => WordBreak::Normal,
    }
}

/// How much taller than its laid-out size a run of `style` is drawn: its
/// vertical scale over its horizontal one.
fn stretch(style: &CharacterStyle) -> f64 {
    style.vertical_scale / style.horizontal_scale
}

/// A line's `ascent` and `descent` as Parley measured them, with its
/// tallest run's stretch: each run's font ascent and descent, at its laid-out
/// size, grow by its [`stretch`], and the line's grow as its largest do. A
/// line without stretched runs keeps Parley's.
fn stretched(
    text: &StyledText,
    line: &parley::Line<'_, usize>,
    ascent: f64,
    descent: f64,
) -> (f64, f64) {
    let runs: Vec<(f64, f64, f64)> = line
        .items()
        .filter_map(|item| match item {
            PositionedLayoutItem::GlyphRun(glyph_run) => {
                let metrics = glyph_run.run().font_metrics();
                let k = stretch(&text.runs[glyph_run.style().brush].style);
                Some((f64::from(metrics.ascent), f64::from(metrics.descent), k))
            }
            PositionedLayoutItem::InlineBox(_) => None,
        })
        .collect();
    if runs.iter().all(|&(.., k)| k == 1.0) {
        return (ascent, descent);
    }
    let grown = |pick: fn(&(f64, f64, f64)) -> f64| {
        let plain = runs.iter().map(pick).fold(0.0, f64::max);
        let tall = runs.iter().map(|r| pick(r) * r.2).fold(0.0, f64::max);
        if plain > 0.0 { tall / plain } else { 1.0 }
    };
    (ascent * grown(|r| r.0), descent * grown(|r| r.1))
}

/// The vertical step from the previous line's baseline to `line`'s: the
/// largest run leading among runs shown on `line`, unscaled by horizontal or
/// script scale; an empty line takes the run its paragraph starts in.
fn line_leading(text: &StyledText, paragraph: &Paragraph, line: &parley::Line<'_, usize>) -> f64 {
    let of_run = |run: usize| {
        let style = &text.runs[run].style;
        match style.leading {
            Leading::Auto => style.size * paragraph.style.auto_leading,
            Leading::Px(px) => px,
        }
    };
    line.items()
        .filter_map(|item| match item {
            PositionedLayoutItem::GlyphRun(glyph_run) => Some(of_run(glyph_run.style().brush)),
            PositionedLayoutItem::InlineBox(_) => None,
        })
        .reduce(f64::max)
        .unwrap_or_else(|| of_run(run_at(text, paragraph.source.start)))
}
/// The font feature setting that turns the font's kerning pairs off, in the
/// form CSS writes it.
const NO_KERNING: &str = "\"kern\" 0";

/// The tag a font collection's file starts with.
const COLLECTION_TAG: &[u8; 4] = b"ttcf";

/// `data` as a font of one face: as it is when its bytes are a lone font,
/// else a copy of its collection whose header lists only its face, as
/// face 0. The copy keeps every other byte, so the face's tables are where
/// its table directory says.
fn alone(data: &FontData) -> FontData {
    let bytes = data.data.data();
    let index = data.index as usize;
    // The header: tag, version, the number of faces, then each face's offset.
    let offset = 12 + 4 * index;
    if !bytes.starts_with(COLLECTION_TAG) || bytes.len() < offset + 4 {
        return data.clone();
    }
    let mut copy = bytes.to_vec();
    // Version 1 has no signature fields after the offsets.
    copy[4..8].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    copy[8..12].copy_from_slice(&1u32.to_be_bytes());
    copy.copy_within(offset..offset + 4, 12);
    FontData::new(Blob::new(Arc::new(copy)), 0)
}

/// The space after each character of `style`, in thousandths of an em.
fn tracking(style: &CharacterStyle) -> f64 {
    match style.faux_bold {
        true => style.tracking + FAUX_BOLD_TRACKING,
        false => style.tracking,
    }
}

fn font_style(slant: Slant) -> Style {
    match slant {
        Slant::Normal => Style::Normal,
        Slant::Italic => Style::Italic,
        Slant::Oblique => Style::Oblique(None),
    }
}

/// One paragraph: its index, style, and its bytes in the source and set texts.
struct Paragraph<'a> {
    index: usize,
    style: &'a ParagraphStyle,
    source: Range<usize>,
    set: Range<usize>,
}

/// The input run that covers source byte `at`; past the end, the last.
fn run_at(text: &StyledText, at: usize) -> usize {
    text.runs
        .iter()
        .position(|r| r.range.contains(&at))
        .unwrap_or(text.runs.len() - 1)
}

/// The set-text bytes of the source paragraph `source`.
fn set_range(cased: &Cased, source: &Range<usize>) -> Range<usize> {
    let inside: Vec<&Range<usize>> = cased
        .spans
        .iter()
        .filter(|s| s.source.start >= source.start && s.source.end <= source.end)
        .map(|s| &s.set)
        .collect();
    match (inside.first(), inside.last()) {
        (Some(first), Some(last)) => first.start..last.end,
        _ => {
            // An empty paragraph: where the next character starts, or the end.
            let at = cased
                .spans
                .iter()
                .find(|s| s.source.start >= source.start)
                .map_or(cased.text.len(), |s| s.set.start);
            at..at
        }
    }
}

/// A stretch of set text in one input run at one size.
struct Segment {
    set: Range<usize>,
    run: usize,
    small: bool,
}

/// The stretches of set text inside `set`.
fn segments(cased: &Cased, set: &Range<usize>) -> Vec<Segment> {
    let mut out: Vec<Segment> = Vec::new();
    for span in cased
        .spans
        .iter()
        .filter(|s| s.set.start >= set.start && s.set.end <= set.end)
    {
        match out.last_mut() {
            Some(last)
                if last.set.end == span.set.start
                    && last.run == span.run
                    && last.small == span.small =>
            {
                last.set.end = span.set.end;
            }
            _ => out.push(Segment {
                set: span.set.clone(),
                run: span.run,
                small: span.small,
            }),
        }
    }
    out
}

/// Where the next baseline goes.
struct Cursor {
    frame: TextFrame,
    /// The last baseline, once there is one.
    last: Option<f64>,
    /// Space to add before the next line.
    pending: f64,
}

impl Cursor {
    fn new(frame: TextFrame) -> Cursor {
        Cursor {
            frame,
            last: None,
            pending: 0.0,
        }
    }

    fn start_paragraph(&mut self, style: &ParagraphStyle) {
        // Space before a paragraph counts only between paragraphs.
        if self.last.is_some() {
            self.pending += style.space_before;
        }
    }

    fn end_paragraph(&mut self, style: &ParagraphStyle) {
        self.pending += style.space_after;
    }

    /// The baseline of a line whose leading is `leading`: one leading below
    /// the last, or at the origin for point text's first line, and
    /// `below_top()` below the top for box text's.
    fn next_baseline(&mut self, leading: f64, below_top: impl FnOnce() -> f64) -> f64 {
        let baseline = match (self.last, self.frame) {
            (Some(last), _) => last + self.pending + leading,
            (None, TextFrame::Point) => 0.0,
            (None, TextFrame::Box { top, .. }) => top + below_top(),
        };
        self.pending = 0.0;
        self.last = Some(baseline);
        baseline
    }
}

/// A line's glyph runs and character advances, x still in Parley's coordinates.
struct Placed {
    range: Range<usize>,
    /// Trailing white space sitting at the visual left of an RTL line: where
    /// its visible content starts relative to `content` (`0.0` on LTR lines).
    left_hang: f64,
    /// Its visible width, trailing white space left out, the tracking after
    /// its visually last shown character included.
    width: f64,
    /// The tracking after that last character: its run's tracking, not the
    /// extra advance of faux bold, which aligns like an advance.
    trailing: f64,
    /// How far all its characters advance, trailing white space included:
    /// the width a project stores for it.
    advance: f64,
    /// The tracking after the last character of [`Placed::advance`].
    advance_trailing: f64,
    advances: Vec<f64>,
    runs: Vec<GlyphRun>,
}

/// One cluster of a line, in visual order.
struct ClusterInfo {
    /// Its Parley run's index on the line.
    run: usize,
    /// Whether its Parley run is right-to-left.
    rtl: bool,
    /// Its source bytes.
    source: Range<usize>,
    /// How many glyphs it owns: a ligature's start owns them all, its
    /// continuations none.
    glyphs: usize,
    /// Its advance, tracking and justification included.
    advance: f64,
    /// Whether it is white space, which a line's width leaves out at its end.
    blank: bool,
    /// Whether it is a control character, which shows nothing.
    control: bool,
    /// Whether it continues a ligature, whose glyphs it then shows too.
    continuation: bool,
    /// Where this cluster's emitted glyphs sit in the line's `Vec<GlyphRun>`:
    /// `(run_index, glyph_range)`.
    emitted: Option<(usize, Range<usize>)>,
}

/// Reads the Parley lines of one paragraph.
struct Reader<'a> {
    text: &'a StyledText,
    cased: &'a Cased,
    faces: &'a [usize],
    fonts: &'a FontSet,
    /// The font data each face is registered with.
    registered: &'a [Option<FontData>],
    /// Where the paragraph starts in the set text.
    base: usize,
}

impl Reader<'_> {
    /// Reads one line: its glyphs with their source clusters, checked against
    /// the faces they asked for, and each source character's advance.
    fn read(
        &self,
        line: &parley::Line<'_, usize>,
        line_index: usize,
        baseline: f64,
        is_rtl: bool,
        kern_end: bool,
    ) -> Result<Placed> {
        let mut clusters: Vec<ClusterInfo> = line
            .runs()
            .flat_map(|run| {
                let run_index = run.index();
                let rtl = run.is_rtl();
                run.visual_clusters()
                    .map(move |c| (run_index, rtl, c))
                    .collect::<Vec<_>>()
            })
            .map(|(run, rtl, c)| {
                let set = c.text_range();
                let source = self
                    .cased
                    .source_of(self.base + set.start..self.base + set.end);
                let shown = &self.text.text[source.clone()];
                ClusterInfo {
                    run,
                    rtl,
                    glyphs: c.glyphs().count(),
                    advance: c.advance().into(),
                    blank: c.is_space_or_nbsp() || shown.chars().all(char::is_whitespace),
                    control: !shown.is_empty() && shown.chars().all(char::is_control),
                    continuation: c.is_ligature_continuation(),
                    emitted: None,
                    source,
                }
            })
            .collect();
        let mut runs = self.glyph_runs(line, line_index, baseline, &mut clusters)?;
        if kern_end {
            self.apply_trailing_space_kern(&mut clusters, &mut runs);
        }
        // Each source character's own advance, by its first byte; a cluster's
        // advance is shared evenly by its characters.
        let mut by_char: Vec<(usize, f64)> = Vec::new();
        let mut pen = 0.0;
        let mut first_shown: Option<f64> = None;
        let mut ltr_width: f64 = 0.0;
        let mut trailing = 0.0;
        let mut advance = 0.0;
        let mut advance_trailing = 0.0;
        for cluster in &clusters {
            let chars: Vec<usize> = self.text.text[cluster.source.clone()]
                .char_indices()
                .map(|(o, _)| cluster.source.start + o)
                .collect();
            let share = cluster.advance / chars.len().max(1) as f64;
            for at in chars {
                match by_char.iter_mut().find(|(c, _)| *c == at) {
                    Some(entry) => entry.1 += share,
                    None => by_char.push((at, share)),
                }
            }
            if !cluster.blank && first_shown.is_none() {
                first_shown = Some(pen);
            }
            pen += cluster.advance;
            if !cluster.blank && pen >= ltr_width {
                ltr_width = pen;
                trailing = self.tracking_after(&cluster.source);
            }
            if !cluster.control {
                advance = pen;
                advance_trailing = self.tracking_after(&cluster.source);
            }
        }
        // Logical trailing white space sits at the visual right of an LTR
        // line and at the visual left of an RTL line (D363).
        let (left_hang, width, trailing) = if is_rtl {
            match first_shown {
                Some(hang) => (hang, (advance - hang).max(0.0), trailing),
                None => (0.0, 0.0, 0.0),
            }
        } else {
            (0.0, ltr_width, trailing)
        };
        let line_text = line.text_range();
        let range = self.trim_break(
            self.cased
                .source_of(self.base + line_text.start..self.base + line_text.end),
        );
        let mut total = 0.0;
        let advances = self.text.text[range.clone()]
            .char_indices()
            .map(|(o, _)| {
                let at = range.start + o;
                total += by_char
                    .iter()
                    .find(|(c, _)| *c == at)
                    .map_or(0.0, |(_, a)| *a);
                total
            })
            .collect();
        Ok(Placed {
            range,
            left_hang,
            width,
            trailing,
            advance,
            advance_trailing,
            advances,
            runs,
        })
    }

    /// The tracking that follows the cluster of source bytes `source`, in
    /// px: its run's tracking at the run's size, scaled across as the run
    /// is ([`Styler::properties`]), without faux bold's extra advance.
    fn tracking_after(&self, source: &Range<usize>) -> f64 {
        let style = &self.text.runs[run_at(self.text, source.start)].style;
        style.tracking / 1000.0 * style.size * style.horizontal_scale * style.script.scale()
    }

    /// Kerns a hard line's logically closing glyph against the font's space
    /// glyph when metric kerning is active ([D524]).
    ///
    /// [D524]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D524-paragraph-end-glyphs-kern-against-space.md
    fn apply_trailing_space_kern(&self, clusters: &mut [ClusterInfo], runs: &mut [GlyphRun]) {
        let Some((cluster_idx, _)) = clusters
            .iter()
            .enumerate()
            .filter(|(_, c)| {
                &self.text.text[c.source.clone()] != "\u{2028}"
                    && !(c.continuation && c.glyphs == 0)
            })
            .max_by_key(|(_, c)| c.source.end)
        else {
            return;
        };
        let cluster = &clusters[cluster_idx];
        if cluster.blank || cluster.control || cluster.glyphs == 0 {
            return;
        }
        let Some((run_idx, glyph_range)) = cluster.emitted.clone() else {
            return;
        };
        let glyph_run = &runs[run_idx];
        if self.text.runs[glyph_run.style_run].style.kerning != Kerning::Font {
            return;
        }
        let g_idx = if cluster.rtl {
            glyph_range.start
        } else {
            glyph_range.end - 1
        };
        let delta = crate::kern::before_space(
            &glyph_run.font,
            &glyph_run.coords,
            glyph_run.size,
            glyph_run.glyphs[g_idx].id,
        );
        if delta == 0.0 {
            return;
        }
        clusters[cluster_idx].advance += delta;
        for glyph in &mut runs[run_idx].glyphs[g_idx + 1..] {
            glyph.x += delta;
        }
        for run in &mut runs[run_idx + 1..] {
            for glyph in &mut run.glyphs {
                glyph.x += delta;
            }
        }
    }

    /// The line's glyph runs, each glyph tagged with the source bytes it shows.
    fn glyph_runs(
        &self,
        line: &parley::Line<'_, usize>,
        line_index: usize,
        baseline: f64,
        clusters: &mut [ClusterInfo],
    ) -> Result<Vec<GlyphRun>> {
        let mut next = clusters.iter_mut().peekable();
        let mut runs = Vec::new();
        for item in line.items() {
            let PositionedLayoutItem::GlyphRun(glyph_run) = item else {
                continue;
            };
            let style_run = glyph_run.style().brush;
            let face_index = self.faces[style_run];
            let face = &self.fonts.faces()[face_index];
            let run = glyph_run.run();
            let run_index = run.index();
            while next.peek().is_some_and(|c| c.run < run_index) {
                next.next();
            }
            let font = run.font();
            let same_face = self.registered[face_index]
                .as_ref()
                .is_some_and(|own| font.data.id() == own.data.id() && font.index == own.index);
            let style = &self.text.runs[style_run].style;
            let shift = style.baseline_shift + style.script.shift() * style.size;
            let positioned: Vec<parley::Glyph> = glyph_run.positioned_glyphs().collect();
            let mut glyphs: Vec<Glyph> = Vec::with_capacity(positioned.len());
            let mut taken = 0;
            // The glyphs of the last cluster that had any; LTR ligature continuations join them.
            let mut owner = 0..0;
            // In an RTL run, visual order visits a ligature's continuation clusters
            // before its glyph-bearing start cluster (D363); keep their source span
            // until the start cluster arrives.
            let mut pending_rtl: Option<Range<usize>> = None;
            while taken < positioned.len()
                || next.peek().is_some_and(|c| {
                    c.run == run_index && c.glyphs == 0 && !c.rtl && !owner.is_empty()
                })
            {
                let Some(cluster) = next.next() else { break };
                if cluster.glyphs == 0 {
                    // A glyphless cluster that is not part of a ligature (a line break) shows nothing.
                    if cluster.continuation {
                        if cluster.rtl {
                            pending_rtl = Some(match pending_rtl {
                                Some(range) => {
                                    range.start.min(cluster.source.start)
                                        ..range.end.max(cluster.source.end)
                                }
                                None => cluster.source.clone(),
                            });
                        } else {
                            for g in &mut glyphs[owner.clone()] {
                                g.cluster.end = g.cluster.end.max(cluster.source.end);
                            }
                        }
                    }
                    continue;
                }
                let own = &positioned[taken..(taken + cluster.glyphs).min(positioned.len())];
                taken += cluster.glyphs;
                let source = match pending_rtl.take() {
                    Some(pending) => {
                        cluster.source.start.min(pending.start)..cluster.source.end.max(pending.end)
                    }
                    None => cluster.source.clone(),
                };
                if cluster.control {
                    owner = glyphs.len()..glyphs.len();
                    continue;
                }
                let lacks = own.iter().any(|g| g.id == 0);
                if !same_face || lacks && style.missing_glyphs == MissingGlyphs::Error {
                    return Err(self.missing_glyph(&source, face, style_run));
                }
                let start = glyphs.len();
                glyphs.extend(own.iter().map(|g| Glyph {
                    id: g.id,
                    x: g.x.into(),
                    y: baseline + f64::from(g.y - glyph_run.baseline()) - shift,
                    advance: g.advance.into(),
                    cluster: source.clone(),
                }));
                owner = start..glyphs.len();
                if start < glyphs.len() {
                    cluster.emitted = Some((runs.len(), start..glyphs.len()));
                }
            }
            runs.push(GlyphRun {
                line: line_index,
                style_run,
                face: face_index,
                font: font.clone(),
                size: f64::from(run.font_size()),
                stretch: stretch(&self.text.runs[style_run].style),
                outlines: self.text.runs[style_run].style.outlines,
                coords: run
                    .normalized_coords()
                    .iter()
                    .map(|c| c.to_bits())
                    .collect(),
                glyphs,
            });
        }
        Ok(runs)
    }

    /// `range` without a closing `\n` (paragraphs are laid out without it).
    fn trim_break(&self, range: Range<usize>) -> Range<usize> {
        let end = if self.text.text[range.clone()].ends_with('\n') {
            range.end - 1
        } else {
            range.end
        };
        range.start..end
    }

    /// The error for source bytes `source` that `face` has no glyph for.
    fn missing_glyph(&self, source: &Range<usize>, face: &Face, run: usize) -> Diagnostic {
        let shown = &self.text.text[source.clone()];
        let points: Vec<String> = shown
            .chars()
            .map(|c| format!("U+{:04X}", u32::from(c)))
            .collect();
        Diagnostic::new(
            Kind::Missing,
            format!(
                "font `{}` has no glyph for `{shown}` ({})",
                face.postscript_name,
                points.join(" ")
            ),
        )
        .at(format!("runs[{run}]"))
        .expected("a font that covers every character of its run")
    }
}

#[cfg(test)]
#[path = "../tests/unit/typeset.rs"]
mod tests;
