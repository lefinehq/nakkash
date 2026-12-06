//! Decision records: one file per decision in `docs/design/decisions/`,
//! named by its number (`D073-the-project-is-named-nakkash.md`), so two
//! changes that each add a decision touch no common line.
//!
//! `docs/design/decisions.md` keeps the introduction and the open
//! questions; the site lists the records in it where [`MARKER`] sits, and
//! the folder lists them on GitHub. Nothing lists them by hand, so no list
//! can fall behind.
//!
//! The functions here work on text; `main.rs` reads and writes the files.

use std::collections::BTreeMap;

/// The decisions page, from the repository's root.
pub const INDEX: &str = "docs/design/decisions.md";

/// The folder of records, from the repository's root.
pub const DIR: &str = "docs/design/decisions";

/// The line of the index where the site lists the records.
pub const MARKER: &str = "<!-- decision records -->";

/// The longest a file name's slug gets, in bytes.
const SLUG_MAX: usize = 60;

/// A record's heading, `### D12. Title`: its number and title.
pub fn heading(line: &str) -> Option<(u32, &str)> {
    let rest = line.strip_prefix("### D")?;
    let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    if digits == 0 {
        return None;
    }
    let number = rest[..digits].parse().ok()?;
    let title = rest[digits..].strip_prefix(". ")?;
    Some((number, title.trim_end()))
}

/// A title as a file name's slug: lowercase ASCII words joined by `-`,
/// a possessive `'s` and other apostrophes dropped ("the repository's
/// docs" is `the-repository-docs`), at most [`SLUG_MAX`] bytes, cut
/// between words.
pub fn slug(title: &str) -> String {
    let mut out = String::new();
    let mut gap = false;
    let chars: Vec<char> = title.chars().flat_map(char::to_lowercase).collect();
    for (i, &c) in chars.iter().enumerate() {
        let apostrophe = |j: usize| chars.get(j).is_some_and(|c| matches!(c, '\'' | '\u{2019}'));
        let word = |j: usize| chars.get(j).is_some_and(|c| c.is_alphanumeric());
        if c == 's' && apostrophe(i.wrapping_sub(1)) && !word(i + 1) {
            continue;
        }
        if c.is_ascii_alphanumeric() {
            if gap && !out.is_empty() {
                out.push('-');
            }
            gap = false;
            out.push(c);
        } else if !matches!(c, '\'' | '\u{2019}') {
            gap = true;
        }
    }
    if out.len() > SLUG_MAX {
        let cut = out[..=SLUG_MAX].rfind('-').unwrap_or(SLUG_MAX);
        out.truncate(cut);
    }
    out
}

/// The file name of decision `number` titled `title`.
pub fn file_name(number: u32, title: &str) -> String {
    format!("D{number:03}-{}.md", slug(title))
}

/// The number of a record's file name, if the name has the record form:
/// `D`, three or more digits, `-`, a slug of `a-z`, `0-9` and `-`, `.md`.
pub fn file_number(name: &str) -> Option<u32> {
    let rest = name.strip_prefix('D')?.strip_suffix(".md")?;
    let (number, slug) = rest.split_once('-')?;
    let digits = number.len() >= 3 && number.bytes().all(|b| b.is_ascii_digit());
    let slug_ok = !slug.is_empty()
        && slug
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    if digits && slug_ok {
        number.parse().ok()
    } else {
        None
    }
}

/// A record taken out of the index: its number, title and file text.
#[derive(Debug, PartialEq)]
pub struct Moved {
    /// The decision's number.
    pub number: u32,
    /// The heading's title, after `D12. `.
    pub title: String,
    /// The record as its file holds it, its relative links one folder
    /// deeper.
    pub text: String,
}

/// Whether a line starts a section that ends a record: a heading of level
/// one to three.
fn ends_record(line: &str) -> bool {
    line.starts_with("# ") || line.starts_with("## ") || line.starts_with("### ")
}

/// Takes every record out of the index's text: from its heading to the next
/// heading of level three or above. Returns what the index keeps and the
/// records, in the order they were written. The blank lines after a record
/// go with it; the index ends with one line break.
pub fn split(index: &str) -> (String, Vec<Moved>) {
    let lines: Vec<&str> = index.split_inclusive('\n').collect();
    let mut kept = String::new();
    let mut moved = Vec::new();
    let mut fenced = false;
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i].trim_end_matches(['\n', '\r']);
        if line.starts_with("```") {
            fenced = !fenced;
        }
        let record = if fenced { None } else { heading(line) };
        let Some((number, title)) = record else {
            kept.push_str(lines[i]);
            i += 1;
            continue;
        };
        let start = i;
        i += 1;
        let mut inner = false;
        while i < lines.len() {
            let next = lines[i];
            if next.starts_with("```") {
                inner = !inner;
            }
            if !inner && ends_record(next) {
                break;
            }
            i += 1;
        }
        let mut end = i;
        while end > start + 1 && lines[end - 1].trim().is_empty() {
            end -= 1;
        }
        let mut text = rebase(&lines[start..end].concat());
        if !text.ends_with('\n') {
            text.push('\n');
        }
        moved.push(Moved {
            number,
            title: title.to_owned(),
            text,
        });
    }
    let trimmed = kept.trim_end().len();
    kept.truncate(trimmed);
    kept.push('\n');
    (kept, moved)
}

/// A record's Markdown links rewritten for its file one folder below the
/// index: a relative path gains `../`, an anchor on the index page becomes
/// `../decisions.md#…`. Links to decisions (`#d12-…`) are left to [`fix`],
/// which points them at their files.
pub fn rebase(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("](") {
        let (head, tail) = rest.split_at(at + 2);
        out.push_str(head);
        rest = tail;
        if rest.starts_with("#d") && rest[2..].starts_with(|c: char| c.is_ascii_digit()) {
            continue;
        }
        if rest.starts_with('#') {
            out.push_str("../decisions.md");
        } else if !rest.starts_with('/') && !has_scheme(rest) {
            out.push_str("../");
        }
    }
    out.push_str(rest);
    out
}

/// Whether a link target starts with a scheme (`https:`, `mailto:`).
fn has_scheme(target: &str) -> bool {
    let end = target.find([':', '/', ')', '#']).unwrap_or(target.len());
    target[end..].starts_with(':')
        && end > 0
        && target[..end]
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
}

/// Where a file sits, for the links it may hold.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    /// The index, `docs/design/decisions.md`.
    Index,
    /// A record in `docs/design/decisions/`.
    Record,
    /// Any other Markdown file.
    Markdown,
    /// Anything else: code, TOML, YAML.
    Other,
}

impl Place {
    /// The place of a path from the repository's root.
    pub fn of(path: &str) -> Self {
        if path == INDEX {
            Self::Index
        } else if path
            .strip_prefix(DIR)
            .is_some_and(|r| r.starts_with('/') && !r[1..].contains('/'))
        {
            Self::Record
        } else if path.ends_with(".md") {
            Self::Markdown
        } else {
            Self::Other
        }
    }
}

/// A link [`fix`] changed or could not resolve.
#[derive(Debug, PartialEq)]
pub struct Finding {
    /// The 1-based line it is on.
    pub line: usize,
    /// The link as written.
    pub found: String,
    /// What it becomes, or `None` when it names no decision.
    pub becomes: Option<String>,
}

/// The decision a link names, and how many bytes from `at` the link takes,
/// for the three forms a link to a decision may have.
fn link_at(text: &str, at: usize, place: Place) -> Option<(u32, usize, Form)> {
    let s = &text[at..];
    let (form, start) = if place == Place::Record && s.starts_with("../decisions.md#d") {
        (Form::Sibling, "../decisions.md#d".len())
    } else if s.starts_with("decisions.md#d") {
        (Form::Index, "decisions.md#d".len())
    } else if matches!(place, Place::Index | Place::Record) && s.starts_with("](#d") {
        (Form::Anchor, "](#d".len())
    } else if s.starts_with("decisions/D") || (place == Place::Record && s.starts_with("](D")) {
        let skip = if s.starts_with("](") {
            2
        } else {
            "decisions/".len()
        };
        let name_len = s[skip..]
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '.'))
            .unwrap_or(s.len() - skip);
        let name = s[skip..skip + name_len]
            .strip_suffix('.')
            .unwrap_or(&s[skip..skip + name_len]);
        let number = file_number(name)?;
        let form = if skip == 2 { Form::OwnFile } else { Form::File };
        return Some((number, skip + name.len(), form));
    } else {
        return None;
    };
    let digits = s[start..]
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(s.len() - start);
    if digits == 0 {
        return None;
    }
    let number = s[start..start + digits].parse().ok()?;
    let slug = s[start + digits..]
        .find(|c: char| !(c.is_alphanumeric() || c == '-' || c == '_'))
        .unwrap_or(s.len() - start - digits);
    Some((number, start + digits + slug, form))
}

/// The form a link to a decision is written in.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Form {
    /// `decisions.md#d12-…`, the form before the records had files.
    Index,
    /// `../decisions.md#d12-…` in a record.
    Sibling,
    /// `](#d12-…)` in the index or a record.
    Anchor,
    /// `decisions/D012-….md`.
    File,
    /// `](D012-….md)` in a record.
    OwnFile,
}

/// Points every link to a decision in `text`, a file at `place`, at the
/// decision's file, named as `names` (number to file name) has it. The old
/// form `decisions.md#d12-…` becomes `decisions/D012-….md`; in the index
/// and the records an anchor `#d12-…` becomes the file; a file name that
/// is out of date becomes the current one. Returns the new text and every
/// link it changed, or could not resolve because no record has its number.
pub fn fix(text: &str, place: Place, names: &BTreeMap<u32, String>) -> (String, Vec<Finding>) {
    let mut out = String::with_capacity(text.len());
    let mut findings = Vec::new();
    let mut line = 1;
    let mut copied = 0;
    let mut at = 0;
    let bytes = text.as_bytes();
    while at < text.len() {
        if !matches!(bytes[at], b'd' | b'.' | b']') {
            if bytes[at] == b'\n' {
                line += 1;
            }
            at += 1;
            continue;
        }
        let Some((number, len, form)) = link_at(text, at, place) else {
            at += 1;
            continue;
        };
        let found = &text[at..at + len];
        let Some(name) = names.get(&number) else {
            findings.push(Finding {
                line,
                found: found.to_owned(),
                becomes: None,
            });
            at += len;
            continue;
        };
        let becomes = match (form, place) {
            (Form::Anchor, Place::Index) => format!("](decisions/{name}"),
            (Form::Anchor | Form::OwnFile, _) => format!("]({name}"),
            (Form::Sibling, _) => name.clone(),
            (Form::Index | Form::File, _) => format!("decisions/{name}"),
        };
        if becomes != found {
            out.push_str(&text[copied..at]);
            out.push_str(&becomes);
            copied = at + len;
            findings.push(Finding {
                line,
                found: found.to_owned(),
                becomes: Some(becomes),
            });
        }
        at += len;
    }
    out.push_str(&text[copied..]);
    (out, findings)
}

/// A problem with the records themselves.
#[derive(Debug, PartialEq)]
pub struct Problem {
    /// The file, from the repository's root.
    pub path: String,
    /// What is wrong, and what to do.
    pub message: String,
}

/// Checks the records (file name and text) and the index's text: names
/// have the record form, each file holds one record whose number is its
/// name's, no two files share a number, and the index holds no record and
/// keeps its [`MARKER`]. Returns the number-to-name table [`fix`] uses.
pub fn check_records(
    files: &[(String, String)],
    index: &str,
) -> (BTreeMap<u32, String>, Vec<Problem>) {
    let mut names: BTreeMap<u32, String> = BTreeMap::new();
    let mut problems = Vec::new();
    let mut problem = |path: &str, message: String| {
        problems.push(Problem {
            path: path.to_owned(),
            message,
        })
    };
    for (name, text) in files {
        let path = format!("{DIR}/{name}");
        let Some(number) = file_number(name) else {
            problem(&path, "not a record's name: `D<three or more digits>-<slug>.md`, the slug in a-z, 0-9 and -".to_owned());
            continue;
        };
        let headings: Vec<_> = text.lines().filter_map(heading).collect();
        match text.lines().next().and_then(heading) {
            Some((n, _)) if n != number => problem(
                &path,
                format!("its heading is D{n}, its name D{number}: rename one"),
            ),
            None => problem(
                &path,
                format!("the first line must be the record's heading, `### D{number}. Title`"),
            ),
            Some(_) if headings.len() > 1 => problem(
                &path,
                "holds more than one record; give each its own file".to_owned(),
            ),
            Some(_) => {}
        }
        if let Some(first) = names.get(&number) {
            problem(
                &path,
                format!(
                    "D{number} is taken by {DIR}/{first} too; take the next free number (`cargo xtask decisions next`) and rename yours"
                ),
            );
        } else {
            names.insert(number, name.clone());
        }
    }
    for (n, line) in index.lines().enumerate() {
        if let Some((number, _)) = heading(line) {
            problem(
                INDEX,
                format!(
                    "line {}: D{number} is written in the index; move it to its own file (`cargo xtask decisions split`)",
                    n + 1
                ),
            );
        }
    }
    if !index.lines().any(|l| l.trim() == MARKER) {
        problem(
            INDEX,
            format!("the line `{MARKER}`, where the site lists the records, is missing"),
        );
    }
    (names, problems)
}

/// The number the next decision takes: one past the highest. A gap below it
/// is a number an open pull request has claimed, so it is never filled.
pub fn next(names: &BTreeMap<u32, String>) -> u32 {
    names.keys().next_back().map_or(1, |n| n + 1)
}

#[cfg(test)]
#[path = "../tests/unit/decisions.rs"]
mod tests;
