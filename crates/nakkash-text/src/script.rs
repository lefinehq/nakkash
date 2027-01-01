//! What a script asks of whoever sets or times its words: how fast it is
//! read, how long a line of it may be, how wide its characters are, and
//! where it may be broken ([D538]).
//!
//! The speeds and lengths are those streaming services ask of subtitles for
//! adults. A Chinese character says about as much as half an English word,
//! so twenty of them are not read in the second twenty Latin letters are.
//!
//! [D538]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D538-words-are-timed-and-broken-by-their-script.md

use std::ops::RangeInclusive;

use icu_segmenter::LineSegmenter;
use icu_segmenter::options::LineBreakOptions;

/// One way of writing.
struct Writing {
    /// The characters it is told by.
    of: &'static [RangeInclusive<char>],
    /// Whether its words stand apart by spaces.
    spaces: bool,
    /// Its characters read in a second.
    a_second: f64,
    /// Its characters in a line that is read at a glance.
    a_line: f64,
    /// The width of a character, in ems, in a line of average words.
    wide: f64,
}

/// Every script with letters and spaces, as Latin has: what a character of
/// none of [`OTHERS`] is counted as.
const LETTERS: Writing = Writing {
    of: &[],
    spaces: true,
    a_second: 20.0,
    a_line: 42.0,
    wide: 0.55,
};

/// Chinese characters, when the text has no kana.
const HAN: Writing = Writing {
    of: &[
        '\u{3000}'..='\u{303f}',
        '\u{3100}'..='\u{312f}',
        '\u{31a0}'..='\u{31bf}',
        '\u{3400}'..='\u{4dbf}',
        '\u{4e00}'..='\u{9fff}',
        '\u{f900}'..='\u{faff}',
        '\u{ff01}'..='\u{ff60}',
        '\u{20000}'..='\u{3ffff}',
    ],
    spaces: false,
    a_second: 9.0,
    a_line: 16.0,
    wide: 1.0,
};

/// Japanese: kana, and the Chinese characters of a text that has kana.
const KANA: Writing = Writing {
    of: &[
        '\u{3040}'..='\u{30ff}',
        '\u{31f0}'..='\u{31ff}',
        '\u{ff61}'..='\u{ff9f}',
    ],
    spaces: false,
    a_second: 4.0,
    a_line: 13.0,
    wide: 1.0,
};

/// Korean.
const HANGUL: Writing = Writing {
    of: &[
        '\u{1100}'..='\u{11ff}',
        '\u{3130}'..='\u{318f}',
        '\u{a960}'..='\u{a97f}',
        '\u{ac00}'..='\u{d7ff}',
    ],
    spaces: true,
    a_second: 12.0,
    a_line: 16.0,
    wide: 1.0,
};

/// Thai, and the scripts written as it is, without spaces between words:
/// Lao, Burmese and Khmer, for which no other numbers are known.
const THAI: Writing = Writing {
    of: &[
        '\u{0e00}'..='\u{0eff}',
        '\u{1000}'..='\u{109f}',
        '\u{1780}'..='\u{17ff}',
    ],
    spaces: false,
    a_second: 17.0,
    a_line: 35.0,
    wide: 0.55,
};

/// The marks of those scripts that stand over or under a letter, and are not
/// counted beside it.
const THAI_MARKS: &[RangeInclusive<char>] = &[
    '\u{0e31}'..='\u{0e31}',
    '\u{0e34}'..='\u{0e3a}',
    '\u{0e47}'..='\u{0e4e}',
    '\u{0eb1}'..='\u{0eb1}',
    '\u{0eb4}'..='\u{0ebc}',
    '\u{0ec8}'..='\u{0ece}',
    '\u{102d}'..='\u{1030}',
    '\u{1032}'..='\u{1037}',
    '\u{1039}'..='\u{103a}',
    '\u{17b4}'..='\u{17b5}',
    '\u{17b7}'..='\u{17bd}',
    '\u{17c6}'..='\u{17d3}',
];

/// The ways of writing counted otherwise than letters with spaces.
const OTHERS: [&Writing; 4] = [&HAN, &KANA, &HANGUL, &THAI];

fn within(ranges: &[RangeInclusive<char>], c: char) -> bool {
    ranges.iter().any(|range| range.contains(&c))
}

fn writing(c: char) -> &'static Writing {
    // Every script of `OTHERS` comes after the Latin letters.
    match c < '\u{0e00}' {
        true => &LETTERS,
        false => OTHERS
            .into_iter()
            .find(|writing| within(writing.of, c))
            .unwrap_or(&LETTERS),
    }
}

/// How many characters of each way of writing `text` has: of letters, then
/// of each of [`OTHERS`]. Control characters and marks on a letter count as
/// none.
fn counted(text: &str) -> [(&'static Writing, usize); 5] {
    let mut counts = [
        (&LETTERS, 0),
        (&HAN, 0),
        (&KANA, 0),
        (&HANGUL, 0),
        (&THAI, 0),
    ];
    for c in text.chars() {
        if c.is_control() || within(THAI_MARKS, c) {
            continue;
        }
        let writing = writing(c);
        let of = counts.iter_mut().find(|(of, _)| std::ptr::eq(*of, writing));
        if let Some((_, count)) = of {
            *count += 1;
        }
    }
    // Chinese characters beside kana are Japanese.
    if counts[2].1 > 0 {
        counts[2].1 += std::mem::take(&mut counts[1].1);
    }
    counts
}

/// Whether `text` has Korean letters.
pub fn is_korean(text: &str) -> bool {
    text.chars().any(|c| within(HANGUL.of, c))
}

/// How long `text` takes to read, in seconds.
pub fn reading_time(text: &str) -> f64 {
    let counts = counted(text).into_iter();
    counts.map(|(of, n)| n as f64 / of.a_second).sum()
}

/// How many characters a second a text written as `text` is read at; Latin
/// letters' for a text with no characters.
pub fn reading_speed(text: &str) -> f64 {
    let all: usize = counted(text).iter().map(|(_, n)| n).sum();
    match all {
        0 => LETTERS.a_second,
        all => all as f64 / reading_time(text),
    }
}

/// About how wide `text` is on one line, in ems of an average font.
pub fn rough_width(text: &str) -> f64 {
    let counts = counted(text).into_iter();
    counts.map(|(of, n)| n as f64 * of.wide).sum()
}

/// How wide a line that is read at a glance is, in ems, for a text written
/// as `text`.
pub fn glance_width(text: &str) -> f64 {
    let lines: f64 = (counted(text).iter())
        .map(|(of, n)| *n as f64 / of.a_line)
        .sum();
    match lines > 0.0 {
        true => rough_width(text) / lines,
        false => LETTERS.a_line * LETTERS.wide,
    }
}

/// Whether a space stands between words that end in `before` and begin with
/// `after`: not beside a script that is written without.
pub fn spaced(before: &str, after: &str) -> bool {
    let spaces = |c: Option<char>| c.is_none_or(|c| writing(c).spaces);
    spaces(before.chars().next_back()) && spaces(after.chars().next())
}

/// `text` cut wherever a line of it may end: after a space, and in a script
/// written without them between its words, or between its characters where
/// they may part. Each piece keeps the spaces behind it, so the pieces
/// together are `text`.
pub fn pieces(text: &str) -> Vec<&str> {
    let breaker = LineSegmenter::new_dictionary(LineBreakOptions::default());
    let mut pieces = Vec::new();
    let mut from = 0;
    for at in breaker.segment_str(text) {
        let piece = &text[from..at];
        let ends = piece.ends_with(char::is_whitespace) || !spaced(piece, &text[at..]);
        if !piece.is_empty() && (ends || at == text.len()) {
            pieces.push(piece);
            from = at;
        }
    }
    pieces
}

#[cfg(test)]
#[path = "../tests/unit/script.rs"]
mod tests;
