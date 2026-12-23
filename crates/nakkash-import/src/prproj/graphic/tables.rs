//! A text's document and a shape's paints as newer files keep them, in
//! tables whose fields are known by slot. A field the file leaves out has
//! its default; one with an unknown slot is reported where it may show.

use super::{
    AUTO_LEADING, Backdrop, MAX_CHARACTERS, Masking, NAMELESS, Paint, Shadow, ShapeStyle, Stroke,
    Text, finite, lines, named,
};
use crate::model::{
    AlphaStop, BaselineOption, Caps, CharacterStyle, Color, ColorStop, GradientStops,
    Justification, LineJoin, ParagraphStyle, Run, TextDocument, TextFrame,
};
use crate::prproj::flat::Table;

/// The slots of a text's document.
mod document {
    pub(super) const RUNS: usize = 0;
    pub(super) const FONTS: usize = 1;
    pub(super) const WIDTH: usize = 2;
    pub(super) const HEIGHT: usize = 3;
    pub(super) const JUSTIFICATION: usize = 4;
    /// Where the lines stand in their box: 0 at its top, 1 in its middle,
    /// 2 at its bottom.
    pub(super) const VERTICAL: usize = 5;
    pub(super) const LEADING: usize = 6;
    /// Its colour, whether it shows, its opacity, angle, distance, size and
    /// blur.
    pub(super) const SHADOW: [usize; 7] = [10, 11, 12, 13, 14, 15, 16];
    /// Its colour, whether it shows, its opacity, size and radius.
    pub(super) const BACKDROP: [usize; 5] = [17, 18, 19, 20, 34];
    pub(super) const MASK: [usize; 2] = [21, 22];
}

/// The slots of a run of characters, and of its style.
mod run {
    pub(super) const TEXT: usize = 0;
    pub(super) const STYLE: usize = 1;
    pub(super) const FONT: usize = 0;
    pub(super) const SIZE: usize = 1;
    pub(super) const FILL: [usize; 2] = [2, 3];
    pub(super) const STROKE: [usize; 3] = [4, 5, 6];
    pub(super) const TRACKING: usize = 8;
    pub(super) const CAPS: usize = 12;
    /// Every slot above, and those that every file sets alike.
    pub(super) const KNOWN: [usize; 12] = [0, 1, 2, 3, 4, 5, 6, 8, 12, 21, 23, 24];
}

/// The slots of a shape's paints.
mod paints {
    pub(super) const FILL: [usize; 2] = [0, 1];
    pub(super) const STROKE: [usize; 3] = [2, 3, 4];
    pub(super) const SHADOW: [usize; 7] = [5, 6, 7, 8, 9, 10, 11];
    pub(super) const MASK: [usize; 2] = [12, 13];
    /// 0 one colour, 1 a linear gradient, 2 one out from its start.
    pub(super) const KIND: usize = 19;
    pub(super) const GRADIENT: usize = 20;
    /// Where a stroke is drawn: 0 on the outline's middle, 1 inside it,
    /// 2 outside it.
    pub(super) const PLACE: usize = 31;
}

/// The slots of a gradient, and of one of its stops.
mod gradient {
    pub(super) const START: [usize; 2] = [0, 1];
    pub(super) const END: [usize; 2] = [2, 3];
    pub(super) const COLORS: usize = 6;
    pub(super) const ALPHAS: usize = 7;
    pub(super) const VALUE: usize = 0;
    pub(super) const OFFSET: usize = 1;
    pub(super) const MIDPOINT: usize = 2;
}

/// The size of characters whose own the file leaves out, in px.
const SIZE: f64 = 100.0;

/// The level of a shape's fill whose colour the file leaves out.
const GREY: u8 = 128;

/// The colour in `slot` of `table`, white where the file leaves it out.
fn color(table: Table<'_>, slot: usize) -> Color {
    color_or(table, slot, u8::MAX)
}

/// The colour in `slot` of `table`, the grey `rest` where the file leaves it
/// out. A part of one it holds is full where it is left out.
fn color_or(table: Table<'_>, slot: usize, rest: u8) -> Color {
    let stored = table.table(slot);
    let part = |i: usize| {
        let level = stored.map_or(rest, |color| color.byte(i).unwrap_or(u8::MAX));
        f64::from(level) / 255.0
    };
    Color {
        r: part(0),
        g: part(1),
        b: part(2),
        a: 1.0,
    }
}

/// The shadow in `slots` of `table`, when it shows.
fn shadow(table: Table<'_>, slots: [usize; 7]) -> Option<Shadow> {
    let [paint, on, opacity, angle, distance, size, blur] = slots;
    let grey = Color {
        r: 0.25,
        g: 0.25,
        b: 0.25,
        a: 1.0,
    };
    let number = |slot: usize, rest: f64| table.number(slot).unwrap_or(rest);
    // What the file leaves out has the value older files spell out.
    table.on(on, false).then(|| Shadow {
        color: match table.table(paint) {
            Some(_) => color(table, paint),
            None => grey,
        },
        opacity: number(opacity, 75.0),
        angle: number(angle, 135.0),
        distance: number(distance, 7.0),
        size: number(size, 0.0),
        blur: number(blur, 40.0),
    })
}

/// How the text or shape of `table` masks, when it does.
fn mask(table: Table<'_>, [on, inverted]: [usize; 2]) -> Option<Masking> {
    table.on(on, false).then(|| Masking {
        inverted: table.on(inverted, false),
    })
}

/// The stroke in `slots` of `table`, when it shows.
fn stroke(table: Table<'_>, [paint, on, width]: [usize; 3]) -> Option<Stroke> {
    table.on(on, false).then(|| Stroke {
        color: color(table, paint),
        width: table.number(width).unwrap_or(4.0),
    })
}

impl Text {
    /// The text newer files keep in tables.
    pub(super) fn packed(blob: &[u8]) -> Option<Text> {
        let document = Table::root(blob)?.table(0)?;
        let fonts = document.texts(document::FONTS);
        let runs = document.tables(document::RUNS);
        let leading = document.number(document::LEADING).unwrap_or(0.0);
        let mut text = String::new();
        let mut characters: Vec<Run<CharacterStyle>> = Vec::new();
        let mut unsupported = Vec::new();
        for run in runs {
            let words = run.text(run::TEXT).unwrap_or_default();
            // The second half of a line break another style starts in.
            let words = match text.ends_with('\n') {
                true => words.strip_prefix('\n').unwrap_or(words),
                false => words,
            };
            let start = text.len();
            text.push_str(&lines(words)?.0);
            if text.len() > MAX_CHARACTERS {
                return None;
            }
            let style = run.table(run::STYLE)?;
            if style.slots().any(|slot| !run::KNOWN.contains(&slot)) {
                unsupported.push("a setting of its characters the reader does not know");
            }
            let font = usize::try_from(style.whole(run::FONT).unwrap_or(0)).ok()?;
            let font = fonts.get(font).copied().unwrap_or_default();
            if font.is_empty() && text.len() > start {
                unsupported.push(NAMELESS);
            }
            let size = style.number(run::SIZE).unwrap_or(SIZE);
            let stroke = stroke(style, run::STROKE);
            let style = CharacterStyle {
                auto_leading: leading == 0.0,
                leading: finite(size * AUTO_LEADING + leading),
                tracking: style.number(run::TRACKING).unwrap_or(0.0),
                caps: Caps::from(i64::from(style.whole(run::CAPS).unwrap_or(0))),
                baseline_option: BaselineOption::Normal,
                fill: style
                    .on(run::FILL[1], true)
                    .then(|| color(style, run::FILL[0])),
                stroke: stroke.map(|stroke| stroke.color),
                stroke_width: stroke.map_or(0.0, |stroke| stroke.width),
                ..CharacterStyle::plain(named(font), size)
            };
            let range = start..text.len();
            match characters.last_mut() {
                Some(last) if last.style == style => last.range.end = range.end,
                _ => characters.push(Run { range, style }),
            }
        }
        if characters.is_empty() {
            characters.push(Run {
                range: 0..0,
                style: CharacterStyle::plain(named(""), SIZE),
            });
        }
        let frame = match (
            document.number(document::WIDTH),
            document.number(document::HEIGHT),
        ) {
            (Some(width), Some(height)) if width > 0.0 && height > 0.0 => {
                if document.whole(document::VERTICAL).unwrap_or(0) != 0 {
                    unsupported
                        .push("lines in the middle or at the bottom of their box (at its top)");
                }
                TextFrame::Box {
                    left: 0.0,
                    top: 0.0,
                    width,
                    height,
                }
            }
            _ => TextFrame::Point,
        };
        unsupported.sort_unstable();
        unsupported.dedup();
        let [paint, on, opacity, size, radius] = document::BACKDROP;
        let number = |slot: usize, rest: f64| document.number(slot).unwrap_or(rest);
        Some(Text {
            more_strokes: Vec::new(),
            shadow: shadow(document, document::SHADOW),
            backdrop: document.on(on, false).then(|| Backdrop {
                color: color(document, paint),
                opacity: number(opacity, 100.0),
                size: number(size, 0.0),
                radius: number(radius, 0.0),
            }),
            mask: mask(document, document::MASK),
            unsupported,
            document: TextDocument {
                paragraphs: vec![Run {
                    range: 0..text.len(),
                    style: ParagraphStyle::plain(Justification::from(i64::from(
                        document.whole(document::JUSTIFICATION).unwrap_or(0),
                    ))),
                }],
                characters,
                frame,
                lines: Vec::new(),
                text,
            },
        })
    }
}

impl ShapeStyle {
    /// The paints newer files keep in tables.
    pub(super) fn packed(blob: &[u8]) -> Option<ShapeStyle> {
        let style = Table::root(blob)?.table(0)?;
        let fill = style
            .on(paints::FILL[1], true)
            .then(|| match style.whole(paints::KIND).unwrap_or(0) {
                0 => Some(Paint::Solid(color_or(style, paints::FILL[0], GREY))),
                kind => faded(style.table(paints::GRADIENT)?, kind == 2),
            })
            .flatten();
        let mut unsupported = Vec::new();
        let stroke = stroke(style, paints::STROKE);
        if stroke.is_some() && style.whole(paints::PLACE).unwrap_or(0) != 0 {
            unsupported
                .push("a stroke inside or outside its shape (drawn on its outline's middle)");
        }
        Some(ShapeStyle {
            fill,
            strokes: stroke.into_iter().collect(),
            join: LineJoin::Miter,
            cap: 0,
            miter: 4.0,
            shadow: shadow(style, paints::SHADOW),
            mask: mask(style, paints::MASK),
            unsupported,
        })
    }
}

/// The gradient in `table`.
fn faded(table: Table<'_>, radial: bool) -> Option<Paint> {
    let number = |table: Table<'_>, slot: usize| table.number(slot).unwrap_or(0.0);
    let point = |[x, y]: [usize; 2]| [number(table, x), number(table, y)];
    let midpoint = |stop: Table<'_>| stop.number(gradient::MIDPOINT).unwrap_or(0.5);
    let colors: Vec<ColorStop> = table
        .tables(gradient::COLORS)
        .into_iter()
        .map(|stop| {
            let color = color(stop, gradient::VALUE);
            ColorStop {
                offset: number(stop, gradient::OFFSET),
                midpoint: midpoint(stop),
                color: [color.r, color.g, color.b, 1.0],
            }
        })
        .collect();
    if colors.is_empty() {
        return None;
    }
    Some(Paint::Gradient {
        radial,
        start: point(gradient::START),
        end: point(gradient::END),
        stops: GradientStops {
            colors,
            alphas: table
                .tables(gradient::ALPHAS)
                .into_iter()
                .map(|stop| AlphaStop {
                    offset: number(stop, gradient::OFFSET),
                    midpoint: midpoint(stop),
                    alpha: stop.number(gradient::VALUE).unwrap_or(1.0),
                })
                .collect(),
        },
    })
}

#[cfg(test)]
#[path = "../../../tests/unit/prproj/graphic/tables.rs"]
mod tests;
