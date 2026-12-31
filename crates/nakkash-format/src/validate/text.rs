//! The rules of text layers: the base style from `font`, `fill` and `style`,
//! runs over character ranges, a style per paragraph, and box text.

use serde_json::Value as Json;

use super::item;
use crate::Curve;
use crate::doc::{
    EasingDoc, KeyDoc, KeyTime, LayerDoc, List, Number, Object, StyleDoc, TrackDoc, ValueDoc,
};
use crate::item::{ANIMATORS, Item, Role};
use crate::parse::key::{ANIM, ANIMATE, BOX, FILL, FIT, FONT, PARAGRAPHS, RUNS, STYLE, TEXT};
use crate::shorthand::Font;
use crate::text::{
    CharacterStyle, Level, ParagraphStyle, STYLE_KEYS, Setter, StyleKey, TextContent, TextFit,
    TextKey, TextRun, WholeStyle, color, style_key,
};
use crate::units::Time;
use crate::{Diagnostic, Kind, Result};

/// The key of a run that says which characters it styles.
const RANGE: &str = "range";
const RANGE_FORM: &str = "`[start, end]`, character indices with start before end, e.g. `[0, 4]`";

/// The text content of a text layer whose words are `text`, with paths
/// relative to the layer.
pub(super) fn text(
    doc: &LayerDoc,
    text: &str,
    default_font: Font,
    default_fill: [f64; 4],
    fps: f64,
) -> Result<TextContent> {
    let font = match &*doc.font {
        Some(written) => written.parse_at(FONT)?,
        None => default_font,
    };
    let fill = match &*doc.fill {
        Some(written) => color(written).map_err(|e| e.under(FILL))?,
        None => default_fill,
    };
    let mut base = CharacterStyle::new(font, fill);
    let mut paragraph = ParagraphStyle::default();
    let mut whole = WholeStyle::default();
    let Object(style) = &doc.style;
    for (name, written) in style {
        let key = known(name, None).map_err(|e| e.at(name.as_str()).under(STYLE))?;
        if key.on_layer {
            return Err(Diagnostic::new(
                Kind::Conflict,
                format!("`{name}` is set on the layer, not in `{STYLE}`"),
            )
            .at(name.as_str())
            .under(STYLE)
            .expected(format!("`{name}` as a layer key")));
        }
        apply(key, written, (&mut base, &mut paragraph, &mut whole))
            .map_err(|e| e.under(name.as_str()).under(STYLE))?;
    }
    let characters = text.chars().count();
    let mut styles = vec![(base.clone(), None); characters];
    if let Some(List(runs)) = &*doc.runs {
        for (i, Object(run)) in runs.iter().enumerate() {
            let place = |e: Diagnostic| e.under(format!("[{i}]")).under(RUNS);
            run_onto(run, i, base.clone(), &mut styles).map_err(place)?;
        }
    }
    let count = text.split('\n').count();
    let mut paragraphs = vec![paragraph; count];
    if let Some(List(written)) = &*doc.paragraphs {
        if written.len() > count {
            return Err(Diagnostic::new(
                Kind::Invalid,
                format!("{} paragraph styles for {count} paragraphs", written.len()),
            )
            .at(PARAGRAPHS)
            .expected("at most one style per paragraph; `\\n` ends a paragraph"));
        }
        for (i, Object(style)) in written.iter().enumerate() {
            let place = |e: Diagnostic| e.under(format!("[{i}]")).under(PARAGRAPHS);
            for (name, value) in style {
                let key =
                    known(name, Some(Level::Paragraph)).map_err(|e| place(e.at(name.as_str())))?;
                let (mut unused, mut whole) = (base.clone(), WholeStyle::default());
                apply(key, value, (&mut unused, &mut paragraphs[i], &mut whole))
                    .map_err(|e| place(e.under(name.as_str())))?;
            }
        }
    }
    let frame = doc
        .frame
        .as_ref()
        .map(frame)
        .transpose()
        .map_err(|e| e.under(BOX))?;
    let fit = match &*doc.fit {
        Some(written) => Some(
            written
                .parse::<TextFit>()
                .and_then(|written| fit(written, frame.is_some()))
                .map_err(|e| e.at(FIT))?,
        ),
        None => None,
    };
    let graded = whole.gradient.is_some();
    Ok(TextContent {
        text: text.to_owned(),
        runs: runs_of(styles, &base),
        base,
        paragraphs,
        whole,
        animators: match &*doc.animate {
            Some(List(docs)) => item::items(docs, &ANIMATORS, fps)
                .and_then(|animators| item::unique_ids(&animators, "").map(|()| animators))
                .and_then(|animators| gradients(&animators, graded).map(|()| animators))
                .map_err(|e| e.under(ANIMATE))?,
            None => Vec::new(),
        },
        frame,
        fit,
        keys: match doc.anim.0.get(TEXT) {
            Some(track) => keys(track, fps).map_err(|e| e.under(TEXT).under(ANIM))?,
            None => Vec::new(),
        },
    })
}

/// Checks the items among `animators` that move the colours of the text's
/// gradient: one at the most, of two colours or more, on a text that is
/// `graded`.
fn gradients(animators: &[Item], graded: bool) -> Result<()> {
    let moving = animators.iter().enumerate();
    let moving = moving.filter(|(_, item)| item.kind.role == Role::Gradient);
    for (count, (at, item)) in moving.enumerate() {
        let wrong = |what: &'static str, form: &'static str| {
            Err(Diagnostic::new(Kind::Invalid, what)
                .expected(form)
                .at(format!("[{at}]")))
        };
        if count > 0 {
            return wrong(
                "a text has one gradient, and two items move it",
                "one `gradient`",
            );
        }
        if !graded {
            return wrong(
                "`gradient` moves the colours of a text's gradient, and this text has none",
                r##"a `gradient` in the text's `style`, e.g. {"stops":["#FF5A36","#7A2BFF"]}"##,
            );
        }
        if item.items.len() < 2 {
            return wrong("a gradient has fewer than two `stop` items", "two or more");
        }
    }
    Ok(())
}

/// The accepted form of keyed words.
const KEYS_FORM: &str = r#"a list of keys, each [time, words] or {"t":time,"v":words}, e.g. [[0, "3"], ["1s", "2"], ["2s", "1"]]"#;

/// The keys of a text layer's words, `anim.text` ([D92]): a key list in
/// time order, each value a string, held to the next key.
///
/// [D92]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D092-a-text-layer-words-may-be-keyed.md
fn keys(track: &TrackDoc, fps: f64) -> Result<Vec<TextKey>> {
    let TrackDoc::Keys(docs) = track else {
        return Err(Diagnostic::new(
            Kind::Invalid,
            "words are keyed with a key list: they are held from one key to the next, not moved between",
        )
        .expected(KEYS_FORM));
    };
    if docs.is_empty() {
        return Err(Diagnostic::new(Kind::Missing, "needs at least one key").expected(KEYS_FORM));
    }
    let keys = docs
        .iter()
        .enumerate()
        .map(|(i, doc)| key(doc).map_err(|e| e.under(format!("[{i}]"))))
        .collect::<Result<Vec<TextKey>>>()?;
    if let Some(i) = keys
        .windows(2)
        .position(|pair| pair[1].time.to_frames(fps) < pair[0].time.to_frames(fps))
    {
        return Err(
            Diagnostic::new(Kind::Invalid, "key is earlier than the one before it")
                .at(format!("[{}]", i + 1))
                .expected("keys in time order, earliest first"),
        );
    }
    Ok(keys)
}

/// One key of a text layer's words: a time, a string, and no curve but
/// `hold` and no path.
fn key(doc: &KeyDoc) -> Result<TextKey> {
    let time = match &doc.time {
        KeyTime::Written(text) => text.parse()?.0,
        KeyTime::Frames(frames) => Time::Frames(*frames),
    };
    let ValueDoc::Text(text) = &doc.value else {
        return Err(Diagnostic::new(Kind::Invalid, "a key's words are a string")
            .at(doc.value_path())
            .expected(r#"words in quotes, e.g. "10""#));
    };
    let held = match &doc.curve {
        None => true,
        Some(EasingDoc::One(curve)) => curve.parse()? == Curve::Hold,
        Some(EasingDoc::Each(_)) => false,
    };
    if !held {
        return Err(Diagnostic::new(
            Kind::Invalid,
            "words are held from one key to the next; no curve moves between them",
        )
        .at(doc.curve_path())
        .expected(r#"no curve, or "hold""#));
    }
    if doc.path.is_some() {
        return Err(
            Diagnostic::new(Kind::Invalid, "words do not move along a path")
                .at("path")
                .expected("no `path` on a key of words"),
        );
    }
    Ok(TextKey {
        time,
        text: text.clone(),
    })
}

/// `written`, checked against the text it fits: a size for point text,
/// which has none of its own, and none for box text, which fits its box.
fn fit(written: TextFit, boxed: bool) -> Result<TextFit> {
    match (written, boxed) {
        (TextFit::Shrink { .. } | TextFit::Wrap { .. }, false) | (TextFit::ShrinkToBox, true) => {
            Ok(written)
        }
        (TextFit::ShrinkToBox, false) => Err(Diagnostic::new(
            Kind::Missing,
            "point text has no box, so `shrink` needs the size to fit",
        )
        .expected("`shrink <width>x<height>` or `wrap <width>x<height>`, e.g. `shrink 600x300`")),
        (TextFit::Shrink { .. } | TextFit::Wrap { .. }, true) => Err(Diagnostic::new(
            Kind::Conflict,
            format!(
                "box text wraps and fits inside its `{BOX}`; `{}` is for point text",
                written.written()
            ),
        )
        .expected("`shrink`, which shrinks box text until its lines fit its box")),
    }
}

/// The style key called `name`, which must be of `level` when one is given.
fn known(name: &str, level: Option<Level>) -> Result<&'static StyleKey> {
    let allowed = || {
        STYLE_KEYS
            .iter()
            .filter(move |k| level.is_none_or(|l| k.level() == l))
            .map(|k| k.name)
    };
    let key = style_key(name).ok_or_else(|| {
        let what = match level {
            Some(Level::Character) => "run key",
            Some(Level::Paragraph) => "paragraph key",
            Some(Level::Text) | None => "style key",
        };
        let mut names: Vec<&str> = allowed().collect();
        if level == Some(Level::Character) {
            names.insert(0, RANGE);
        }
        Diagnostic::unknown(what, name, names)
    })?;
    match level {
        Some(level) if key.level() != level => {
            let (here, there) = match level {
                Level::Character => ("a run", "`style` or `paragraphs`"),
                Level::Paragraph => ("a paragraph", "`style` or `runs`"),
                Level::Text => ("the whole text only", "`style`"),
            };
            Err(
                Diagnostic::new(Kind::Invalid, format!("`{name}` cannot be set on {here}"))
                    .expected(format!("`{name}` in {there}")),
            )
        }
        _ => Ok(key),
    }
}

/// Sets `key` from `written` on the character, paragraph or whole text's style.
fn apply(
    key: &StyleKey,
    written: &Json,
    (character, paragraph, whole): (&mut CharacterStyle, &mut ParagraphStyle, &mut WholeStyle),
) -> Result<()> {
    let result = match key.set {
        Setter::Character(set) => set(character, written),
        Setter::Paragraph(set) => set(paragraph, written),
        Setter::Text(set) => set(whole, written),
    };
    result.map_err(|e| match e.expected {
        Some(_) => e,
        None => e.expected(key.form),
    })
}

/// One run: its range, then character keys over the base style, laid onto
/// the characters it covers. A later run wins where runs overlap.
fn run_onto(
    run: &StyleDoc,
    index: usize,
    base: CharacterStyle,
    styles: &mut [(CharacterStyle, Option<usize>)],
) -> Result<()> {
    let written = run.get(RANGE).ok_or_else(|| {
        Diagnostic::new(Kind::Missing, format!("missing `{RANGE}`")).expected(RANGE_FORM)
    })?;
    let range = range(written, styles.len()).map_err(|e| e.at(RANGE))?;
    let mut style = base;
    let (mut unused, mut whole) = (ParagraphStyle::default(), WholeStyle::default());
    for (name, value) in run.iter().filter(|(name, _)| *name != RANGE) {
        let key = known(name, Some(Level::Character)).map_err(|e| e.at(name.as_str()))?;
        apply(key, value, (&mut style, &mut unused, &mut whole))
            .map_err(|e| e.under(name.as_str()))?;
    }
    for at in range {
        styles[at] = (style.clone(), Some(index));
    }
    Ok(())
}

/// A run's range: `[start, end]` with `start < end <= characters`.
fn range(written: &Json, characters: usize) -> Result<std::ops::Range<usize>> {
    let bounds: [Number; 2] = crate::de::from_value(written).map_err(|e| e.expected(RANGE_FORM))?;
    let [start, end] = bounds.map(|Number(n)| n);
    let whole = |n: f64| n.fract() == 0.0 && n >= 0.0;
    if !(whole(start) && whole(end) && start < end) {
        return Err(Diagnostic::new(
            Kind::Invalid,
            "the range must run forward over whole indices",
        )
        .expected(RANGE_FORM));
    }
    // Both are whole and not negative, and the text is far shorter than 2^53.
    let (start, end) = (start as usize, end as usize);
    if end > characters {
        return Err(Diagnostic::new(
            Kind::OutOfRange,
            format!("the range ends at {end}, past the text's {characters} characters"),
        )
        .expected(RANGE_FORM));
    }
    Ok(start..end)
}

/// Neighbouring characters of the same style from the same run, as runs;
/// one base run for empty text.
fn runs_of(styles: Vec<(CharacterStyle, Option<usize>)>, base: &CharacterStyle) -> Vec<TextRun> {
    let mut runs: Vec<TextRun> = Vec::new();
    for (at, (style, source)) in styles.into_iter().enumerate() {
        match runs.last_mut() {
            Some(run) if run.style == style && run.source == source => run.range.end = at + 1,
            _ => runs.push(TextRun {
                range: at..at + 1,
                style,
                source,
            }),
        }
    }
    if runs.is_empty() {
        runs.push(TextRun {
            range: 0..0,
            style: base.clone(),
            source: None,
        });
    }
    runs
}

/// A layer's box, which text wraps in and a picture fills: `[width,
/// height]` from the layer's origin, or `[x, y, width, height]` from its
/// top-left corner, the sizes above zero.
pub(super) fn frame(written: &ValueDoc) -> Result<kurbo::Rect> {
    const FORM: &str = "`[width, height]` from the layer's origin, or `[x, y, width, height]` \
                        from the box's top-left corner, in px, the sizes above zero, \
                        e.g. `[600, 300]` or `[-300, -150, 600, 300]`";
    let rect = |x: f64, y: f64, w: f64, h: f64| kurbo::Rect::new(x, y, x + w, y + h);
    match written {
        ValueDoc::Numbers(n) if n.iter().all(|v| v.is_finite()) => match n.as_slice() {
            [w, h] if *w > 0.0 && *h > 0.0 => Ok(rect(0.0, 0.0, *w, *h)),
            [x, y, w, h] if *w > 0.0 && *h > 0.0 => Ok(rect(*x, *y, *w, *h)),
            _ => Err(
                Diagnostic::new(Kind::Invalid, "a box's width and height are above zero")
                    .expected(FORM),
            ),
        },
        _ => Err(Diagnostic::new(Kind::Invalid, "a box is two or four numbers").expected(FORM)),
    }
}

#[cfg(test)]
#[path = "../../tests/unit/validate/text.rs"]
mod tests;
