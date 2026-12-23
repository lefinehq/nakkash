//! The text a node composition is written in: one nested table of literals,
//! in the syntax of a scripting language. It is read as data. Nothing in it
//! is run: a table, a named constructor such as `Merge { … }`, `ordered()`,
//! a string, a number, `true`, `false`, `nil` and a bare name are all there
//! is, and anything else is an error with its line.
//!
//! The file is untrusted, so its size, how deep its tables nest and how
//! many values it holds are bounded.

use nakkash_format::{Diagnostic, Kind, Place, Result};

/// The most bytes a file may have.
pub const MAX_BYTES: usize = 256 << 20;
/// The most values, tables among them, a file may hold.
pub const MAX_VALUES: usize = 8_000_000;
/// How deep tables may nest, so a crafted file cannot exhaust the stack.
pub const MAX_DEPTH: usize = 128;

/// One value.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Datum {
    /// `nil`.
    Nil,
    /// `true` or `false`.
    Bool(bool),
    /// A number; a name such as `inf` is a [`Datum::Name`].
    Number(f64),
    /// A string.
    Text(String),
    /// A bare name that stands for nothing the reader knows.
    Name(String),
    /// A table.
    Table(Table),
}

/// A table: its constructor's name, if any, and its entries in file order.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct Table {
    /// `Merge` of `Merge { … }`, `ordered` of `ordered() { … }`.
    pub(super) name: Option<String>,
    /// Its entries.
    pub(super) entries: Vec<(Key, Datum)>,
}

/// What an entry of a table is under.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Key {
    /// Nothing: the next place in the list.
    Next,
    /// A name, as `Center = …` or `["Translate.X"] = …`.
    Name(String),
    /// A number, as `[12.5] = …`.
    Number(f64),
}

impl Datum {
    /// The number it is.
    pub(super) fn number(&self) -> Option<f64> {
        match self {
            Datum::Number(n) => Some(*n),
            _ => None,
        }
    }

    /// Whether it is on: `true`, or a number other than zero.
    pub(super) fn is_on(&self) -> bool {
        match self {
            Datum::Bool(on) => *on,
            Datum::Number(n) => *n != 0.0,
            _ => false,
        }
    }

    /// The string it is.
    pub(super) fn text(&self) -> Option<&str> {
        match self {
            Datum::Text(text) => Some(text),
            _ => None,
        }
    }

    /// The table it is.
    pub(super) fn table(&self) -> Option<&Table> {
        match self {
            Datum::Table(table) => Some(table),
            _ => None,
        }
    }
}

impl Table {
    /// The value under `name`; of several the last, as assigning them in
    /// order would leave it.
    pub(super) fn get(&self, name: &str) -> Option<&Datum> {
        self.entries
            .iter()
            .rev()
            .find_map(|(key, value)| matches!(key, Key::Name(n) if n == name).then_some(value))
    }

    /// The table under `name`.
    pub(super) fn table(&self, name: &str) -> Option<&Table> {
        self.get(name)?.table()
    }

    /// The number under `name`.
    pub(super) fn number(&self, name: &str) -> Option<f64> {
        self.get(name)?.number()
    }

    /// The string under `name`.
    pub(super) fn text(&self, name: &str) -> Option<&str> {
        self.get(name)?.text()
    }

    /// Whether what is under `name` is on; off where there is nothing.
    pub(super) fn is_on(&self, name: &str) -> bool {
        self.get(name).is_some_and(Datum::is_on)
    }

    /// The entries under a name, in order.
    pub(super) fn named(&self) -> impl Iterator<Item = (&str, &Datum)> {
        self.entries.iter().filter_map(|(key, value)| match key {
            Key::Name(name) => Some((name.as_str(), value)),
            Key::Next | Key::Number(_) => None,
        })
    }

    /// The entries of the list, in order.
    pub(super) fn listed(&self) -> impl Iterator<Item = &Datum> {
        self.entries
            .iter()
            .filter_map(|(key, value)| matches!(key, Key::Next).then_some(value))
    }

    /// Whether it is a list of numbers.
    pub(super) fn counts(&self) -> bool {
        !self.entries.is_empty() && self.counted().len() == self.entries.len()
    }

    /// The numbers under no name, in order, those under a number too.
    pub(super) fn counted(&self) -> Vec<f64> {
        let unnamed = |(key, value): &(Key, Datum)| match key {
            Key::Name(_) => None,
            Key::Next | Key::Number(_) => value.number(),
        };
        self.entries.iter().filter_map(unnamed).collect()
    }

    /// The list's numbers, up to the first entry that is none.
    pub(super) fn numbers(&self) -> Vec<f64> {
        self.listed().map_while(Datum::number).collect()
    }
}

/// Reads the one table `file` is.
///
/// # Errors
/// An invalid diagnostic, with the line, when the text is not one table of
/// literals, or passes one of the bounds.
pub(super) fn parse(file: &[u8]) -> Result<Table> {
    parse_within(file, &mut { MAX_VALUES })
}

/// As [`parse`], of at most `left` values, which are counted off.
pub(super) fn parse_within(file: &[u8], left: &mut usize) -> Result<Table> {
    if file.len() > MAX_BYTES {
        return Err(Diagnostic::new(
            Kind::Invalid,
            format!("the file is larger than {} MiB", MAX_BYTES >> 20),
        )
        .expected("a smaller composition"));
    }
    let mut reader = Reader {
        file,
        at: skip_mark(file),
        left: *left,
    };
    reader.space()?;
    if reader.word("return") {
        reader.space()?;
    }
    let value = reader.value(0)?;
    reader.space()?;
    *left = reader.left;
    let Datum::Table(table) = value else {
        return Err(reader.unexpected("a value that is no table"));
    };
    // Files end with a zero byte as often as not.
    match file.get(reader.at..).unwrap_or_default() {
        rest if rest.iter().all(|b| *b == 0 || b.is_ascii_whitespace()) => Ok(table),
        _ => Err(reader.unexpected("text after the table")),
    }
}

/// How many bytes of a byte order mark `file` starts with.
fn skip_mark(file: &[u8]) -> usize {
    match file.starts_with(b"\xEF\xBB\xBF") {
        true => 3,
        false => 0,
    }
}

/// The first words of `file`, without the space and comments between them:
/// enough to tell what it is, from as many bytes as `file` is given of.
pub(super) fn first_words(file: &[u8], count: usize) -> Vec<String> {
    let mut reader = Reader {
        file,
        at: skip_mark(file),
        left: 0,
    };
    let mut words = Vec::new();
    while words.len() < count && reader.space().is_ok() {
        let Some(byte) = reader.peek() else { break };
        if is_name(byte) {
            words.push(reader.name());
        } else {
            words.push(char::from(byte).to_string());
            reader.at += 1;
        }
    }
    words
}

/// Whether `byte` may be in a name. Tools of other makers have dots in
/// theirs, as `Fuse.Duplicate`.
fn is_name(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'.' || byte >= 0x80
}

/// A place in the text.
struct Reader<'a> {
    file: &'a [u8],
    at: usize,
    /// How many more values may be read.
    left: usize,
}

impl Reader<'_> {
    fn peek(&self) -> Option<u8> {
        self.file.get(self.at).copied()
    }

    /// Whether the text here is `token`, which it then passes.
    fn take(&mut self, token: &[u8]) -> bool {
        let here = self.rest().starts_with(token);
        if here {
            self.at += token.len();
        }
        here
    }

    fn rest(&self) -> &[u8] {
        self.file.get(self.at..).unwrap_or_default()
    }

    /// Whether the name here is `word`, which it then passes.
    fn word(&mut self, word: &str) -> bool {
        let ends = self
            .file
            .get(self.at + word.len())
            .is_none_or(|b| !is_name(*b));
        ends && self.take(word.as_bytes())
    }

    /// An error at this place.
    fn error(&self, what: impl Into<String>) -> Diagnostic {
        let before = self.file.get(..self.at).unwrap_or(self.file);
        let line = 1 + before.iter().filter(|b| **b == b'\n').count();
        Diagnostic::new(Kind::Invalid, what).at(Place::other(format!("line {line}")))
    }

    fn unexpected(&self, what: &str) -> Diagnostic {
        self.error(format!("{what} where a table of values goes on"))
            .expected("a table such as `{ Tools = ordered() { … } }`")
    }

    /// Passes blanks and comments.
    fn space(&mut self) -> Result<()> {
        loop {
            while self.peek().is_some_and(|b| b.is_ascii_whitespace()) {
                self.at += 1;
            }
            if !self.take(b"--") {
                return Ok(());
            }
            if self.long_level().is_some() {
                self.long()?;
            } else {
                while self.peek().is_some_and(|b| b != b'\n') {
                    self.at += 1;
                }
            }
        }
    }

    /// How many `=` a long bracket here has, if one starts here.
    fn long_level(&self) -> Option<usize> {
        let rest = self.rest().strip_prefix(b"[")?;
        let level = rest.iter().take_while(|b| **b == b'=').count();
        (rest.get(level) == Some(&b'[')).then_some(level)
    }

    /// The text of the long bracket here.
    fn long(&mut self) -> Result<String> {
        let level = self.long_level().unwrap_or_default();
        let from = self.at + level + 2;
        let end = [&b"]"[..], &vec![b'='; level], b"]"].concat();
        let text = self.file.get(from..).unwrap_or_default();
        let Some(length) = text.windows(end.len()).position(|w| w == end) else {
            return Err(self.error("a long string that does not end"));
        };
        self.at = from + length + end.len();
        // A line break right after the bracket is not part of the text.
        let text = text.get(..length).unwrap_or_default();
        let text = text
            .strip_prefix(b"\r\n")
            .or_else(|| text.strip_prefix(b"\n"))
            .unwrap_or(text);
        Ok(String::from_utf8_lossy(text).into_owned())
    }

    /// The name here, empty when there is none.
    fn name(&mut self) -> String {
        let length = self.rest().iter().take_while(|b| is_name(**b)).count();
        let name = String::from_utf8_lossy(self.rest().get(..length).unwrap_or_default());
        let name = name.into_owned();
        self.at += length;
        name
    }

    /// The string here, which starts with `quote`.
    fn string(&mut self, quote: u8) -> Result<String> {
        let started = self.at;
        self.at += 1;
        let mut bytes = Vec::new();
        loop {
            let Some(byte) = self.peek() else {
                self.at = started;
                return Err(self.error("a string that does not end"));
            };
            self.at += 1;
            match byte {
                _ if byte == quote => return Ok(String::from_utf8_lossy(&bytes).into_owned()),
                b'\\' => self.escape(&mut bytes),
                _ => bytes.push(byte),
            }
        }
    }

    /// What the escape after a backslash stands for, onto `bytes`.
    fn escape(&mut self, bytes: &mut Vec<u8>) {
        let digits = self
            .rest()
            .iter()
            .take(3)
            .take_while(|b| b.is_ascii_digit())
            .count();
        if digits > 0 {
            let code = self
                .rest()
                .iter()
                .take(digits)
                .fold(0_u32, |code, b| code * 10 + u32::from(b - b'0'));
            self.at += digits;
            bytes.push(u8::try_from(code).unwrap_or(b'?'));
            return;
        }
        let Some(byte) = self.peek() else { return };
        self.at += 1;
        bytes.push(match byte {
            b'n' => b'\n',
            b't' => b'\t',
            b'r' => b'\r',
            b'a' => 0x07,
            b'b' => 0x08,
            b'f' => 0x0C,
            b'v' => 0x0B,
            other => other,
        });
    }

    /// The number here, and `None` when the word here is no number.
    fn number(&mut self) -> Option<f64> {
        let rest = self.rest();
        let sign = usize::from(matches!(rest.first(), Some(b'-' | b'+')));
        let mut length = sign;
        while let Some(byte) = rest.get(length) {
            // The sign of an exponent, not of what follows.
            let exponent = matches!(byte, b'-' | b'+')
                && length > sign
                && matches!(rest.get(length - 1), Some(b'e' | b'E'));
            if !(byte.is_ascii_alphanumeric() || *byte == b'.' || exponent) {
                break;
            }
            length += 1;
        }
        let text = std::str::from_utf8(rest.get(..length)?).ok()?;
        let digits = text.get(sign..)?;
        // `inf` and `nan` read as numbers elsewhere; here they are names.
        if !digits.starts_with(|c: char| c.is_ascii_digit() || c == '.') {
            return None;
        }
        let hex = digits.strip_prefix("0x").or(digits.strip_prefix("0X"));
        let number = match hex {
            Some(hex) => {
                let value = u64::from_str_radix(hex, 16).ok()? as f64;
                if text.starts_with('-') { -value } else { value }
            }
            None => text.parse().ok()?,
        };
        self.at += length;
        Some(number)
    }

    /// The value here, inside `depth` tables.
    fn value(&mut self, depth: usize) -> Result<Datum> {
        self.left = self
            .left
            .checked_sub(1)
            .ok_or_else(|| self.error(format!("more than {MAX_VALUES} values")))?;
        let Some(byte) = self.peek() else {
            return Err(self.error("the text ends inside a table"));
        };
        match byte {
            b'{' => self.table(None, depth).map(Datum::Table),
            b'"' | b'\'' => self.string(byte).map(Datum::Text),
            b'[' if self.long_level().is_some() => self.long().map(Datum::Text),
            b'0'..=b'9' | b'.' | b'-' | b'+' => {
                if let Some(number) = self.number() {
                    return Ok(Datum::Number(number));
                }
                // A name with a sign, as `-inf`.
                let sign = usize::from(matches!(byte, b'-' | b'+'));
                self.at += sign;
                match self.name() {
                    name if name.is_empty() || sign == 0 => {
                        Err(self.unexpected("a number that is none"))
                    }
                    name => Ok(Datum::Name(format!("{}{name}", char::from(byte)))),
                }
            }
            byte if is_name(byte) => self.named(depth),
            _ => Err(self.unexpected(&format!("`{}`", char::from(byte).escape_default()))),
        }
    }

    /// The value that starts with a name: a word of the language, a table
    /// with a constructor, or the name itself.
    fn named(&mut self, depth: usize) -> Result<Datum> {
        let name = self.name();
        match name.as_str() {
            "true" => return Ok(Datum::Bool(true)),
            "false" => return Ok(Datum::Bool(false)),
            "nil" => return Ok(Datum::Nil),
            _ => {}
        }
        self.space()?;
        if self.take(b"(") {
            self.space()?;
            if !self.take(b")") {
                return Err(self.unexpected("a call"));
            }
            self.space()?;
        }
        match self.peek() {
            Some(b'{') => self.table(Some(name), depth).map(Datum::Table),
            _ => Ok(Datum::Name(name)),
        }
    }

    /// The table here, called `name`, inside `depth` others.
    fn table(&mut self, name: Option<String>, depth: usize) -> Result<Table> {
        if depth >= MAX_DEPTH {
            return Err(self
                .error(format!("tables nest more than {MAX_DEPTH} deep"))
                .expected("a shallower composition"));
        }
        self.at += 1;
        let mut entries = Vec::new();
        loop {
            self.space()?;
            if self.take(b"}") {
                return Ok(Table { name, entries });
            }
            let key = self.key(depth)?;
            let value = self.value(depth + 1)?;
            entries.push((key, value));
            self.space()?;
            if !(self.take(b",") || self.take(b";") || self.peek() == Some(b'}')) {
                return Err(match self.peek() {
                    None => self.error("the text ends inside a table"),
                    Some(_) => self.unexpected("two values without a comma between them"),
                });
            }
        }
    }

    /// The key of the entry here, up to its value.
    fn key(&mut self, depth: usize) -> Result<Key> {
        let start = self.at;
        if self.peek() == Some(b'[') && self.long_level().is_none() {
            self.at += 1;
            self.space()?;
            let key = match self.value(depth + 1)? {
                Datum::Number(n) => Key::Number(n),
                Datum::Text(name) | Datum::Name(name) => Key::Name(name),
                _ => return Err(self.unexpected("a key that is no number or name")),
            };
            self.space()?;
            let closed = self.take(b"]");
            self.space()?;
            if !(closed && self.take(b"=")) {
                return Err(self.unexpected("a key without its value"));
            }
            self.space()?;
            return Ok(key);
        }
        if self.peek().is_some_and(is_name) {
            let name = self.name();
            self.space()?;
            if self.take(b"=") {
                self.space()?;
                return Ok(Key::Name(name));
            }
        }
        self.at = start;
        Ok(Key::Next)
    }
}

#[cfg(test)]
#[path = "../../tests/unit/nodes/table.rs"]
mod tests;
