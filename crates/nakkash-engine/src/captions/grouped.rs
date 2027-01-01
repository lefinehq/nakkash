//! Words with a time each, as speech recognition writes them, and the cues
//! they are grouped into.

use super::{Captions, Cue};
use nakkash_format::{Diagnostic, Kind, Result};
use serde_json::Value;

/// A pause this long, in seconds, ends a cue; over a shorter one the words
/// stay until the next come, so they do not blink.
const PAUSE: f64 = 0.6;

/// What ends a sentence.
const STOPS: [char; 8] = ['.', '?', '!', '…', '。', '？', '！', '؟'];

/// How single words are put together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Grouping {
    /// As many as two lines take, never over a pause or the end of a
    /// sentence.
    #[default]
    Lines,
    /// The same, but at most this many.
    Words(usize),
}

/// The captions of JSON `text`: a list, or an object with one as its
/// `words` or its `segments`, of objects with a `start`, an `end` and the
/// words as `text` or `word`. Segments that time their own `words` give
/// those.
pub(super) fn read(text: &str) -> Result<Captions> {
    let json: Value =
        serde_json::from_str(text).map_err(|e| Diagnostic::syntax(format!("invalid JSON: {e}")))?;
    let list = |value: &Value, key: &str| value.get(key).and_then(Value::as_array).cloned();
    if let Some(words) = list(&json, "words").filter(|words| !words.is_empty()) {
        return cues_of(&words).map(Captions::Words);
    }
    let Some(segments) = list(&json, "segments") else {
        let words = json.as_array().ok_or_else(wrong)?;
        // A list with spaces within its texts is of sentences.
        let cues = cues_of(words)?;
        let single = cues
            .iter()
            .all(|cue| !cue.text.contains(char::is_whitespace));
        return Ok(match single {
            true => Captions::Words(cues),
            false => Captions::Cues(cues),
        });
    };
    let words: Vec<Option<Vec<Value>>> = segments
        .iter()
        .map(|segment| list(segment, "words").filter(|words| !words.is_empty()))
        .collect();
    match words.into_iter().collect::<Option<Vec<_>>>() {
        Some(words) => cues_of(&words.concat()).map(Captions::Words),
        None => cues_of(&segments).map(Captions::Cues),
    }
}

fn wrong() -> Diagnostic {
    Diagnostic::new(Kind::Syntax, "the JSON is no list of timed words").expected(
        r#"e.g. [{"text":"Hello","start":0.2,"end":0.6}], or an object with it as `words`"#,
    )
}

/// Each of `list` as a cue, in order of their start; those without words
/// are left out.
fn cues_of(list: &[Value]) -> Result<Vec<Cue>> {
    let mut cues = Vec::with_capacity(list.len());
    for (i, item) in list.iter().enumerate() {
        let time = |key: &str| item.get(key).and_then(Value::as_f64);
        let words = ["text", "word"]
            .iter()
            .find_map(|key| item.get(key).and_then(Value::as_str));
        let (Some(words), Some(start), Some(end)) = (words, time("start"), time("end")) else {
            return Err(Diagnostic::new(
                Kind::Syntax,
                format!("item {i} of the list has no words with a `start` and an `end`"),
            )
            .expected(r#"{"text":"Hello","start":0.2,"end":0.6}, the times in seconds"#));
        };
        if start < 0.0 || end < start {
            return Err(Diagnostic::new(
                Kind::OutOfRange,
                format!("item {i} of the list, `{words}`, ends before it starts"),
            )
            .expected("a `start` of 0 or more and an `end` after it, in seconds"));
        }
        let text = words.trim();
        if !text.is_empty() {
            cues.push(Cue {
                start,
                end,
                text: text.to_owned(),
            });
        }
    }
    cues.sort_by(|a, b| a.start.total_cmp(&b.start));
    Ok(cues)
}

/// Whether a space stands between `before` and `after`: not beside a letter
/// of a script that is written without them (Han, kana, Thai, Lao, Khmer
/// and Myanmar).
fn spaced(before: &str, after: &str) -> bool {
    let without = |c: char| {
        matches!(c,
            '\u{0e00}'..='\u{0eff}'
            | '\u{1000}'..='\u{109f}'
            | '\u{1780}'..='\u{17ff}'
            | '\u{3000}'..='\u{30ff}'
            | '\u{3400}'..='\u{9fff}'
            | '\u{f900}'..='\u{faff}'
            | '\u{ff00}'..='\u{ffef}'
            | '\u{20000}'..='\u{3ffff}')
    };
    !(before.chars().next_back().is_some_and(without) || after.chars().next().is_some_and(without))
}

/// `words` put together into cues of at most `letters` letters, as
/// `grouping` says.
pub(super) fn cues(words: &[Cue], grouping: Grouping, letters: usize) -> Vec<Cue> {
    let most = match grouping {
        Grouping::Lines => usize::MAX,
        Grouping::Words(most) => most.max(1),
    };
    let mut cues: Vec<Cue> = Vec::new();
    let mut count = 0;
    for word in words {
        let joins = cues.last().is_some_and(|cue| {
            count < most
                && word.start - cue.end <= PAUSE
                && !cue.text.ends_with(STOPS)
                && cue.text.chars().count() + 1 + word.text.chars().count() <= letters
        });
        match cues.last_mut().filter(|_| joins) {
            Some(cue) => {
                if spaced(&cue.text, &word.text) {
                    cue.text.push(' ');
                }
                cue.text.push_str(&word.text);
                cue.end = cue.end.max(word.end);
                count += 1;
            }
            None => {
                if let Some(cue) = cues.last_mut()
                    && word.start - cue.end <= PAUSE
                {
                    cue.end = word.start;
                }
                cues.push(word.clone());
                count = 1;
            }
        }
    }
    // A word recognised as lasting no time is still shown.
    cues.retain(|cue| !cue.text.is_empty());
    for cue in &mut cues {
        cue.end = cue.end.max(cue.start + 0.1);
    }
    cues
}
