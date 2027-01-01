//! SubRip and WebVTT: blocks of a time line and the words under it, a blank
//! line between blocks.

use super::Cue;
use nakkash_format::{Diagnostic, Kind, Result};

/// What stands between the two times of a cue.
const ARROW: &str = "-->";

/// Blocks of WebVTT that hold no words.
const ASIDE: [&str; 4] = ["WEBVTT", "NOTE", "STYLE", "REGION"];

/// The cues of `text`, in order of their start.
pub(super) fn read(text: &str) -> Result<Vec<Cue>> {
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let mut cues: Vec<Cue> = Vec::new();
    let mut at = 0;
    while at < lines.len() {
        if lines[at].is_empty() {
            at += 1;
            continue;
        }
        let end = (at..lines.len())
            .find(|&i| lines[i].is_empty())
            .unwrap_or(lines.len());
        let block = &lines[at..end];
        if let Some(times) = block.iter().position(|line| line.contains(ARROW)) {
            let (start, stop) = span(block[times], at + times + 1)?;
            let words: Vec<String> = block[times + 1..].iter().map(|line| plain(line)).collect();
            let text = words.join("\n").trim().to_owned();
            if !text.is_empty() {
                cues.push(Cue {
                    start,
                    end: stop,
                    text,
                });
            }
        } else if !ASIDE.iter().any(|aside| block[0].starts_with(aside)) {
            return Err(Diagnostic::new(
                Kind::Syntax,
                format!("line {}: `{}` stands under no time", at + 1, block[0]),
            )
            .expected("a time line above it, e.g. `00:00:01,000 --> 00:00:03,500`"));
        }
        at = end;
    }
    cues.sort_by(|a, b| a.start.total_cmp(&b.start));
    Ok(cues)
}

/// The start and the end a time line gives, the file's line `number`.
fn span(line: &str, number: usize) -> Result<(f64, f64)> {
    let wrong = || {
        Diagnostic::new(
            Kind::Syntax,
            format!("line {number}: cannot read the times `{line}`"),
        )
        .expected("a start and a later end, e.g. `00:00:01,000 --> 00:00:03,500`")
    };
    let (start, rest) = line.split_once(ARROW).ok_or_else(wrong)?;
    // WebVTT may place the cue after its end.
    let end = rest.split_whitespace().next().ok_or_else(wrong)?;
    let (start, end) = (
        time(start.trim()).ok_or_else(wrong)?,
        time(end).ok_or_else(wrong)?,
    );
    match end > start {
        true => Ok((start, end)),
        false => Err(wrong()),
    }
}

/// `hours:minutes:seconds`, the hours left out at will, with a comma or a
/// point before the thousandths, in seconds.
fn time(text: &str) -> Option<f64> {
    let parts: Vec<&str> = text.split(':').collect();
    if !(2..=3).contains(&parts.len()) {
        return None;
    }
    let (seconds, whole) = parts.split_last()?;
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    let seconds = seconds.replace(',', ".");
    if !seconds.split('.').all(digits) || !whole.iter().all(|part| digits(part)) {
        return None;
    }
    whole
        .iter()
        .try_fold(0.0, |sum, part| {
            Some((sum + part.parse::<f64>().ok()?) * 60.0)
        })
        .and_then(|minutes| Some(minutes + seconds.parse::<f64>().ok()?))
}

/// A line of words without its marks: `<i>`, `<v Speaker>`, `{\an8}`, and
/// the names of characters that stand for a mark.
fn plain(line: &str) -> String {
    let mut words = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(next) = rest.chars().next() {
        let after = &rest[next.len_utf8()..];
        let closes = match next {
            '<' if after.starts_with(|c: char| c == '/' || c.is_ascii_alphanumeric()) => '>',
            '{' if after.starts_with('\\') => '}',
            _ => {
                words.push(next);
                rest = after;
                continue;
            }
        };
        match after.split_once(closes) {
            Some((_, after)) => rest = after,
            None => {
                words.push(next);
                rest = after;
            }
        }
    }
    [
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&nbsp;", "\u{a0}"),
        ("&lrm;", "\u{200e}"),
        ("&rlm;", "\u{200f}"),
        ("&amp;", "&"),
    ]
    .iter()
    .fold(words, |words, (name, mark)| words.replace(name, mark))
}
