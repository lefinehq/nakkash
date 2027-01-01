//! A text layer's words as a text of the draft: its characters, their fonts,
//! sizes and colours, and the lines nakkash broke it into.

use nakkash_format::Result;
use nakkash_format::text::{Align, Caps, CharacterStyle, PaintOrder, Script};
use nakkash_raster::kurbo::Rect;
use nakkash_scene::TextNode;
use nakkash_text::{Face, Line};
use serde_json::{Value as Json, json};

use super::blank;
use super::files::Files;
use super::model::Draft;
use super::report::DraftLayer;

/// How many units of size make a line as high as the canvas is wide. A
/// draft measures a text by the height of its font's line, ascent and
/// descent together, and not by its em: measured on frames of the
/// editor, over 13 fonts ([D496]).
///
/// [D496]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D496-a-draft-measures-a-text-by-its-line.md
const LINES_ACROSS: f64 = 172.0;

/// The line of a font that states none, in ems.
const LINE: f64 = 1.2;

/// How much of an outline's width shows, as a share of the size.
const OUTLINE: f64 = 0.75;

/// The weight from which a text is bold.
const BOLD: f32 = 600.0;

/// The flags of a text that is only filled, and of one with an outline.
const FILLED: u32 = 7;
const OUTLINED: u32 = 8;

/// The words of `text`, line by line, with the style run of each character.
fn words(text: &TextNode) -> Vec<(char, usize)> {
    let content = &text.content;
    let whole = content.text.as_str();
    let run_at = |byte: usize| {
        let at = whole[..byte].chars().count();
        content
            .runs
            .iter()
            .position(|run| run.range.contains(&at))
            .unwrap_or(0)
    };
    let mut words: Vec<(char, usize)> = Vec::new();
    for line in &text.layout.lines {
        if let Some(&(_, run)) = words.last() {
            words.push(('\n', run));
        }
        // The space a line was broken at stays behind it.
        let shown = whole[line.range.clone()].trim_end();
        for (byte, letter) in shown.char_indices() {
            let run = run_at(line.range.start + byte);
            let style = &content.runs[run].style;
            match style.caps {
                Caps::Normal => words.push((letter, run)),
                _ => {
                    let capitals = nakkash_text::upper(letter, style.lang.as_deref());
                    words.extend(capitals.map(|c| (c, run)));
                }
            }
        }
    }
    words
}

/// The box a text is centred on, in its layer's own coordinates: as wide as
/// its widest line, from the top of its first line to the bottom of its
/// last. The spacing after the last letter of a line is no part of it: the
/// editor leaves none there. `None` for a text of no lines.
pub(super) fn block(text: &TextNode) -> Option<Rect> {
    let lines = &text.layout.lines;
    let (first, last) = (lines.first()?, lines.last()?);
    let left = lines.iter().map(|l| l.x).fold(f64::INFINITY, f64::min);
    let after = |line: &Line| {
        let whole = text.content.text.as_str();
        let shown = whole[line.range.clone()].trim_end();
        let letters = whole[..line.range.start].chars().count() + shown.chars().count();
        let runs = &text.content.runs;
        let run = runs
            .iter()
            .find(|run| run.range.contains(&letters.saturating_sub(1)));
        run.map_or(0.0, |run| run.style.tracking / 1000.0 * run.style.font.size)
    };
    let right = lines
        .iter()
        .map(|l| l.x + l.width - after(l))
        .fold(f64::NEG_INFINITY, f64::max);
    Some(Rect::new(
        left,
        first.baseline - first.ascent,
        right,
        last.baseline + last.descent,
    ))
}

/// The height of a line of `face`, in ems.
fn line(face: &Face) -> f64 {
    face.line().map_or(LINE, |[above, below]| above + below)
}

/// The size of a text of `style` in `face`, in the draft's units.
fn size(style: &CharacterStyle, face: &Face, across: f64) -> f64 {
    style.font.size * line(face) * LINES_ACROSS / across
}

/// Adds the material of `text` to `draft`, its fonts to `files`, and what it
/// loses to `report`; returns its id. `faces` are the scene's fonts, and
/// `opacity` is what it rests at.
///
/// # Errors
/// An I/O diagnostic when a font cannot be written.
pub(super) fn material(
    text: &TextNode,
    faces: &[Face],
    opacity: f64,
    draft: &mut Draft,
    files: &mut Files,
    report: &mut DraftLayer,
) -> Result<String> {
    let (across, _) = draft.size();
    let words = words(text);
    let mut styles = Vec::new();
    let (mut start, mut from) = (0, 0);
    while from < words.len() {
        let run = words[from].1;
        let to = from + words[from..].iter().take_while(|w| w.1 == run).count();
        let units: usize = words[from..to].iter().map(|w| w.0.len_utf16()).sum();
        let style = &text.content.runs[run].style;
        let face = text
            .layout
            .runs
            .iter()
            .find(|glyphs| glyphs.style_run == run)
            .map(|glyphs| &faces[glyphs.face]);
        styles.push(self::style(
            style,
            face,
            across,
            [start, start + units],
            files,
            report,
        )?);
        start += units;
        from = to;
    }
    let several = styles.len() > 1;
    if several && words.iter().any(|w| w.0.len_utf16() > 1) {
        report.check("where its colours and fonts change, after an emoji");
    }
    let first = text.content.first_style();
    let face = text.layout.runs.first().map(|glyphs| &faces[glyphs.face]);
    let units = face.map_or(0.0, |face| size(first, face, across));
    let lines = &text.layout.lines;
    let spacing = match lines.as_slice() {
        [one, .., last] => {
            let pitch = (last.baseline - one.baseline) / (lines.len() - 1) as f64;
            pitch / (units * across / LINES_ACROSS).max(f64::MIN_POSITIVE) - 1.0
        }
        _ => 0.0,
    };
    let align = match text.content.paragraphs.first().map(|p| p.align) {
        Some(Align::Center | Align::JustifyCenter) => 1,
        Some(Align::Right | Align::JustifyRight) => 2,
        _ => 0,
    };
    let outlined = first.stroke[3] > 0.0 && first.stroke_width > 0.0;
    let shown: String = words.iter().map(|w| w.0).collect();
    let content = json!({"styles": styles, "text": shown}).to_string();
    Ok(draft.add(
        "texts",
        blank::over(
            "text",
            json!({
            "content": content,
            // A share of the size the editor measures by: the line's.
            "letter_spacing": first.tracking / 1000.0 / face.map_or(LINE, line),
            "global_alpha": opacity,
            "line_spacing": spacing,
            "border_width": outline(first, face),
            "border_color": if outlined { hex(first.stroke) } else { String::new() },
            "text_color": hex(first.fill),
            "font_size": units,
            "alignment": align,
            "is_rich_text": several,
            "check_flag": FILLED | if outlined { OUTLINED } else { 0 },
            }),
        ),
    ))
}

/// The outline a style's stroke shows, as a share of the size.
fn outline(style: &CharacterStyle, face: Option<&Face>) -> f64 {
    let Some(face) = face.filter(|_| style.stroke[3] > 0.0) else {
        return 0.0;
    };
    let tall = style.font.size * line(face);
    // Half of the stroke lies under the fill.
    style.stroke_width / 2.0 / (OUTLINE * tall)
}

/// One style of the text, over the UTF-16 units `range`.
fn style(
    style: &CharacterStyle,
    face: Option<&Face>,
    across: f64,
    range: [usize; 2],
    files: &mut Files,
    report: &mut DraftLayer,
) -> Result<Json> {
    let solid = |c: [f64; 4]| json!({"render_type": "solid", "solid": {"alpha": 1.0, "color": [c[0], c[1], c[2]]}});
    let mut json = json!({
        "fill": {"alpha": style.fill[3], "content": solid(style.fill)},
        "range": range, "useLetterColor": true,
    });
    if let Some(face) = face {
        let extension = match face.data.data.data().starts_with(b"OTTO") {
            true => "otf",
            false => "ttf",
        };
        let path = files.font(
            face.data.data.data(),
            &format!("{}.{extension}", font_file(face)),
        )?;
        json["font"] = json!({"id": "", "path": path});
        json["size"] = json!(size(style, face, across));
        // The draft names a file, and a file shows its default weight.
        let variable = !face.variations.is_empty() && face.weight != REGULAR;
        if variable || style.faux_bold {
            json["bold"] = json!(face.weight >= BOLD || style.faux_bold);
        }
        if variable {
            report.lose(format!(
                "the weight {} of {}, a variable font: a draft shows its regular weight, thickened when bold",
                face.weight, face.family
            ));
        }
    }
    if style.stroke[3] > 0.0 && style.stroke_width > 0.0 {
        json["strokes"] = json!([{
            "alpha": style.stroke[3], "content": solid(style.stroke), "width": outline(style, face),
        }]);
        if style.paint != PaintOrder::FillOver {
            report.lose("a stroke drawn over the fill: it is drawn round it");
        }
    }
    if style.faux_italic != 0.0 {
        json["italic"] = json!(true);
    }
    if matches!(style.caps, Caps::Small | Caps::AllSmall) {
        report.lose("small capitals: they are capitals");
    }
    if style.script != Script::Normal || style.baseline != 0.0 {
        report.lose("raised or lowered characters");
    }
    if style.scale_x != 1.0 || style.scale_y != 1.0 {
        report.lose("characters set wider or taller than their font");
    }
    Ok(json)
}

/// The weight a variable font's file shows.
const REGULAR: f32 = 400.0;

/// The name of the file of `face`: a variable font's faces share one.
fn font_file(face: &Face) -> String {
    let name = match face.variations.is_empty() {
        true => &face.postscript_name,
        false => &face.family,
    };
    let plain = |c: char| {
        if c.is_alphanumeric() || c == '-' {
            c
        } else {
            '_'
        }
    };
    name.chars().map(plain).collect()
}

/// `color` as `#rrggbb`.
fn hex(color: [f64; 4]) -> String {
    let [r, g, b, _] = color.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
    format!("#{r:02x}{g:02x}{b:02x}")
}
