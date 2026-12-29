//! The one-line expressions a composition's inputs may have, such as
//! `Point(0.5 + 0.1*sin(time/12), Title.Center.Y)`, read into a flat list
//! of steps and run ([D362]). It is a calculator, and no more: numbers,
//! texts, points and truth, the operators and functions below, the frame,
//! and what other inputs hold, which a [`Scope`] looks up. There is nothing
//! in it that repeats, stores, or reaches outside of the file, so every run
//! ends after at most as many steps as the expression has.
//!
//! The form is one line of the scripting language the files are written in,
//! so its rules hold: `^` binds tighter than a sign and to the right, `%`
//! takes the sign of what divides, and `a and b or c` gives one of its
//! operands. Functions come from `libm`, so a file gives the same scene on
//! every machine. What is not of this form is a [`Refusal`], which says why.
//!
//! [D362]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D362-one-line-expressions-of-a-composition-of-nodes-are-evaluated.md

use std::f64::consts::PI;
use std::rc::Rc;

/// What the edges of a picture are called: the left, the lowest, the right
/// and the topmost, in px from its lower left corner.
pub(super) const EDGES: &str = "DataWindow";
/// The longest expression read, in bytes; the longest at hand has 819.
const LONGEST: usize = 8192;
/// The most steps one may have.
const MAX_STEPS: usize = 2048;
/// How deep one may nest.
const DEEPEST: usize = 64;
/// The longest text one may give, in bytes.
const LONGEST_TEXT: usize = 4096;

/// Why an expression is not evaluated, as the report says it after "an
/// expression on …": `with the function `noise``.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Refusal(pub(super) Rc<str>);

impl Refusal {
    pub(super) fn new(why: impl Into<String>) -> Refusal {
        Refusal(why.into().into())
    }
}

/// A value on the way.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Val {
    Number(f64),
    Truth(bool),
    Text(Rc<str>),
    /// A point, in fractions of the picture with y up.
    Point([f64; 2]),
}

/// What an expression names: `Tool.Input.X`, or, at another frame,
/// `Tool.Input[time - 5].X`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct Name {
    /// Its parts, as far as the frame.
    pub(super) parts: Vec<String>,
    /// Those after the frame, where one is given.
    pub(super) after: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Binary {
    Add,
    Subtract,
    Multiply,
    Divide,
    Modulo,
    Power,
    Join,
    Equal,
    Unequal,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Function {
    Abs,
    Acos,
    Asin,
    Atan,
    Atan2,
    Ceil,
    Cos,
    Degrees,
    Exp,
    Floor,
    Log,
    Log10,
    Max,
    Min,
    Power,
    Radians,
    /// The remainder with the sign of what is divided.
    Remainder,
    Sine,
    SquareRoot,
    Tan,
    Point,
    Text,
    Number,
    /// `text:len()`, and `#text`.
    Length,
    /// `text:gsub(from, to)`.
    Replace,
}

impl Function {
    /// The function called `name`, and how few and how many values it takes.
    fn named(name: &str) -> Option<(Function, usize, usize)> {
        const ANY: usize = 64;
        Some(match name {
            "abs" => (Function::Abs, 1, 1),
            "acos" => (Function::Acos, 1, 1),
            "asin" => (Function::Asin, 1, 1),
            "atan" => (Function::Atan, 1, 1),
            "atan2" => (Function::Atan2, 2, 2),
            "ceil" => (Function::Ceil, 1, 1),
            "cos" => (Function::Cos, 1, 1),
            "deg" => (Function::Degrees, 1, 1),
            "exp" => (Function::Exp, 1, 1),
            "floor" => (Function::Floor, 1, 1),
            "fmod" => (Function::Remainder, 2, 2),
            "log" => (Function::Log, 1, 1),
            "log10" => (Function::Log10, 1, 1),
            "max" => (Function::Max, 1, ANY),
            "min" => (Function::Min, 1, ANY),
            "pow" => (Function::Power, 2, 2),
            "rad" => (Function::Radians, 1, 1),
            "sin" => (Function::Sine, 1, 1),
            "sqrt" => (Function::SquareRoot, 1, 1),
            "tan" => (Function::Tan, 1, 1),
            "Point" => (Function::Point, 2, 2),
            "Text" => (Function::Text, 1, 1),
            "tonumber" => (Function::Number, 1, 1),
            _ => return None,
        })
    }
}

/// The functions a text has, as `text:name(…)`, which takes the text first.
const OF_TEXTS: [(&str, Function, usize); 2] =
    [("len", Function::Length, 0), ("gsub", Function::Replace, 2)];

/// One step of a run, over a row of values.
#[derive(Debug, Clone, PartialEq)]
enum Step {
    Push(Val),
    /// The frame.
    Time,
    /// What the name at this place holds.
    Read(usize),
    /// What it holds at the frame on top of the row.
    ReadAt(usize),
    Negate,
    Not,
    Binary(Binary),
    Call(Function, usize),
    /// Goes on at another step.
    Jump(usize),
    /// Goes on there unless what is on top, which must be a truth, holds.
    Unless(usize),
    /// `and`: goes on there with what is on top when that is false, else
    /// goes on without it.
    And(usize),
    /// `or`: goes on there with what is on top unless that is false.
    Or(usize),
}

/// An expression, ready to run.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Formula {
    steps: Vec<Step>,
    names: Vec<Name>,
}

/// Where a formula runs: what looks up its names and counts its steps.
pub(super) trait Scope {
    /// What the name at `name` holds at `frame`.
    fn read(&mut self, name: usize, frame: f64) -> Result<Val, Refusal>;
    /// Takes note that the frame is asked for.
    fn timed(&mut self);
    /// Counts a step, while there are any left.
    fn step(&mut self) -> Result<(), Refusal>;
}

impl Formula {
    /// The formula `text` is.
    pub(super) fn read(text: &str) -> Result<Formula, Refusal> {
        Formula::read_as(text, false)
    }

    /// The formula the text of an `Expression` modifier is, a language of its
    /// own: it says `if(…)`, and its angles are in degrees ([D483]).
    ///
    /// [D483]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D483-points-an-input-places-and-an-expression-that-computes-one.md
    pub(super) fn of_modifier(text: &str) -> Result<Formula, Refusal> {
        Formula::read_as(text, true)
    }

    fn read_as(text: &str, of_modifier: bool) -> Result<Formula, Refusal> {
        let text = text.trim();
        if text.starts_with(':') {
            return Err(Refusal::new("that is a script"));
        }
        if text.is_empty() {
            return Err(Refusal::new("that is empty"));
        }
        if text.len() > LONGEST {
            return Err(Refusal::new(format!("longer than {LONGEST} bytes")));
        }
        let mut reader = Reader {
            tokens: tokens(text)?,
            of_modifier,
            at: 0,
            depth: 0,
            formula: Formula {
                steps: Vec::new(),
                names: Vec::new(),
            },
        };
        reader.expression(0)?;
        match reader.next() {
            Token::End => Ok(reader.formula),
            token => Err(token.unexpected()),
        }
    }

    /// The names it reads, by the place [`Scope::read`] is given.
    pub(super) fn names(&self) -> &[Name] {
        &self.names
    }

    /// The name it is, when it is no more than one.
    pub(super) fn only(&self) -> Option<&Name> {
        match self.steps.as_slice() {
            [Step::Read(name)] => self.names.get(*name),
            _ => None,
        }
    }

    /// What it gives at `frame`.
    pub(super) fn run(&self, frame: f64, scope: &mut dyn Scope) -> Result<Val, Refusal> {
        let short = || Refusal::new("that ends early");
        let mut row: Vec<Val> = Vec::new();
        let mut at = 0;
        // Every jump goes on ahead, so each step is taken once at most.
        while let Some(step) = self.steps.get(at) {
            scope.step()?;
            at += 1;
            match step {
                Step::Push(value) => row.push(value.clone()),
                Step::Time => {
                    scope.timed();
                    row.push(Val::Number(frame));
                }
                Step::Read(name) => row.push(scope.read(*name, frame)?),
                Step::ReadAt(name) => {
                    let there = number(row.pop().ok_or_else(short)?)?;
                    if !there.is_finite() {
                        return Err(Refusal::new("that reads a frame that is no number"));
                    }
                    row.push(scope.read(*name, there)?);
                }
                Step::Negate => {
                    let value = match row.pop().ok_or_else(short)? {
                        Val::Point([x, y]) => Val::Point([-x, -y]),
                        value => Val::Number(-number(value)?),
                    };
                    row.push(value);
                }
                Step::Not => {
                    let value = row.pop().ok_or_else(short)?;
                    row.push(Val::Truth(!holds(&value)));
                }
                Step::Binary(operator) => {
                    let right = row.pop().ok_or_else(short)?;
                    let left = row.pop().ok_or_else(short)?;
                    row.push(binary(*operator, left, right)?);
                }
                Step::Call(function, count) => {
                    let from = row.len().checked_sub(*count).ok_or_else(short)?;
                    let values = row.split_off(from);
                    row.push(call(*function, values)?);
                }
                Step::Jump(to) => at = *to,
                Step::Unless(to) => match row.pop().ok_or_else(short)? {
                    Val::Truth(true) => {}
                    Val::Truth(false) => at = *to,
                    // Nothing at hand shows what it does with 0.
                    _ => {
                        return Err(Refusal::new(
                            "with a condition that is neither true nor false",
                        ));
                    }
                },
                Step::And(to) | Step::Or(to) => {
                    let ends = matches!(step, Step::Or(_));
                    if holds(row.last().ok_or_else(short)?) == ends {
                        at = *to;
                    } else {
                        row.pop();
                    }
                }
            }
        }
        row.pop().ok_or_else(short)
    }
}

/// Whether `value` counts as true: all but false does, 0 too.
fn holds(value: &Val) -> bool {
    *value != Val::Truth(false)
}

/// The number `value` is.
fn number(value: Val) -> Result<f64, Refusal> {
    match value {
        Val::Number(n) => Ok(n),
        Val::Truth(_) => Err(Refusal::new("that computes with true or false")),
        Val::Text(_) => Err(Refusal::new("that computes with a text")),
        Val::Point(_) => Err(Refusal::new(
            "that computes with a point where a number belongs",
        )),
    }
}

fn binary(operator: Binary, left: Val, right: Val) -> Result<Val, Refusal> {
    use Binary::{
        Add, Divide, Equal, Greater, GreaterOrEqual, Join, Less, LessOrEqual, Modulo, Multiply,
        Power, Subtract, Unequal,
    };
    let each = |a: [f64; 2], b: [f64; 2], make: fn(f64, f64) -> f64| {
        Ok(Val::Point([make(a[0], b[0]), make(a[1], b[1])]))
    };
    match (operator, &left, &right) {
        (Equal | Unequal, _, _) => {
            // Values of two kinds are never equal.
            return match (&left, &right) {
                (Val::Point(_), Val::Point(_)) => Err(Refusal::new("that compares points")),
                _ => Ok(Val::Truth((left == right) == (operator == Equal))),
            };
        }
        (Join, _, _) => {
            let text = format!("{}{}", text(&left)?, text(&right)?);
            return match text.len() > LONGEST_TEXT {
                true => Err(too_long()),
                false => Ok(Val::Text(text.into())),
            };
        }
        (Add, Val::Point(a), Val::Point(b)) => return each(*a, *b, |a, b| a + b),
        (Subtract, Val::Point(a), Val::Point(b)) => return each(*a, *b, |a, b| a - b),
        (Multiply, Val::Point(a), Val::Number(n)) | (Multiply, Val::Number(n), Val::Point(a)) => {
            return each(*a, [*n, *n], |a, n| a * n);
        }
        (Divide, Val::Point(_), Val::Number(0.0)) => return Err(by_zero()),
        (Divide, Val::Point(a), Val::Number(n)) => return each(*a, [*n, *n], |a, n| a / n),
        _ => {}
    }
    let (a, b) = (number(left)?, number(right)?);
    Ok(match operator {
        Add => Val::Number(a + b),
        Subtract => Val::Number(a - b),
        Multiply => Val::Number(a * b),
        Divide | Modulo if b == 0.0 => return Err(by_zero()),
        Divide => Val::Number(a / b),
        Modulo => Val::Number(a - (a / b).floor() * b),
        Power => Val::Number(libm::pow(a, b)),
        Less => Val::Truth(a < b),
        LessOrEqual => Val::Truth(a <= b),
        Greater => Val::Truth(a > b),
        GreaterOrEqual => Val::Truth(a >= b),
        Join | Equal | Unequal => unreachable!("answered above"),
    })
}

fn by_zero() -> Refusal {
    Refusal::new("that divides by zero")
}

fn call(function: Function, values: Vec<Val>) -> Result<Val, Refusal> {
    match (function, values.as_slice()) {
        (Function::Text, [value]) => return Ok(Val::Text(text(value)?.into())),
        (Function::Number, [Val::Text(text)]) => {
            let read = text.trim().parse().ok().filter(|n: &f64| n.is_finite());
            return read
                .map(Val::Number)
                .ok_or_else(|| Refusal::new("that takes a number from a text without one"));
        }
        (Function::Length, [Val::Text(text)]) => return Ok(Val::Number(text.len() as f64)),
        (Function::Length, _) => return Err(Refusal::new("that counts the letters of no text")),
        (Function::Replace, [Val::Text(text), Val::Text(from), Val::Text(to)]) => {
            return replaced(text, from, to).map(Val::Text);
        }
        (Function::Replace, _) => {
            return Err(Refusal::new("that replaces a part of what is no text"));
        }
        _ => {}
    }
    let numbers = values
        .into_iter()
        .map(number)
        .collect::<Result<Vec<f64>, Refusal>>()?;
    let a = numbers.first().copied().unwrap_or_default();
    let b = numbers.get(1).copied().unwrap_or_default();
    Ok(Val::Number(match function {
        Function::Abs => a.abs(),
        Function::Acos => libm::acos(a),
        Function::Asin => libm::asin(a),
        Function::Atan => libm::atan(a),
        Function::Atan2 => libm::atan2(a, b),
        Function::Ceil => a.ceil(),
        Function::Cos => libm::cos(a),
        Function::Degrees => a.to_degrees(),
        Function::Exp => libm::exp(a),
        Function::Floor => a.floor(),
        Function::Log => libm::log(a),
        Function::Log10 => libm::log10(a),
        Function::Max => numbers.iter().copied().fold(a, f64::max),
        Function::Min => numbers.iter().copied().fold(a, f64::min),
        Function::Power => libm::pow(a, b),
        Function::Radians => a.to_radians(),
        Function::Remainder if b == 0.0 => return Err(by_zero()),
        Function::Remainder => a % b,
        Function::Sine => libm::sin(a),
        Function::SquareRoot => a.sqrt(),
        Function::Tan => libm::tan(a),
        Function::Number => a,
        Function::Point => return Ok(Val::Point([a, b])),
        Function::Text | Function::Length | Function::Replace => {
            unreachable!("answered above")
        }
    }))
}

/// `text` with `to` wherever `from` is, a pattern of the files' language of
/// which only one that stands for itself is known.
fn replaced(text: &str, from: &str, to: &str) -> Result<Rc<str>, Refusal> {
    let pattern = || Refusal::new("with a pattern for a part of a text");
    let mut plain = String::with_capacity(from.len());
    let mut letters = from.chars();
    while let Some(letter) = letters.next() {
        match letter {
            // It takes its meaning from the sign after it.
            '%' => match letters.next() {
                Some(sign) if sign.is_ascii_punctuation() => plain.push(sign),
                _ => return Err(pattern()),
            },
            '^' | '$' | '(' | ')' | '.' | '[' | ']' | '*' | '+' | '-' | '?' => {
                return Err(pattern());
            }
            _ => plain.push(letter),
        }
    }
    if plain.is_empty() || to.contains('%') {
        return Err(pattern());
    }
    let times = text.matches(&plain).count();
    match text.len() - times * plain.len() + times * to.len() > LONGEST_TEXT {
        true => Err(too_long()),
        false => Ok(text.replace(&plain, to).into()),
    }
}

fn too_long() -> Refusal {
    Refusal::new(format!("with a text longer than {LONGEST_TEXT} bytes"))
}

/// `value` as a text holds it: a number with 14 digits at most, and none
/// after the point where it is whole.
fn text(value: &Val) -> Result<String, Refusal> {
    match value {
        Val::Text(text) => Ok(text.as_ref().to_owned()),
        Val::Number(n) if !n.is_finite() => Err(Refusal::new("that writes out what is no number")),
        Val::Number(n) if *n == 0.0 => Ok("0".to_owned()),
        Val::Number(n) => {
            let rounded = format!("{n:.13e}");
            let (digits, power) = rounded.split_once('e').unwrap_or((&rounded, "0"));
            let power: i32 = power.parse().unwrap_or_default();
            if (-4..14).contains(&power) {
                let places = usize::try_from(13 - power).unwrap_or_default();
                let written = format!("{n:.places$}");
                return Ok(match written.contains('.') {
                    true => written
                        .trim_end_matches('0')
                        .trim_end_matches('.')
                        .to_owned(),
                    false => written,
                });
            }
            let digits = digits.trim_end_matches('0').trim_end_matches('.');
            let sign = if power < 0 { '-' } else { '+' };
            Ok(format!("{digits}e{sign}{:02}", power.abs()))
        }
        Val::Truth(_) => Err(Refusal::new("that writes out true or false")),
        Val::Point(_) => Err(Refusal::new("that writes out a point")),
    }
}

// --- reading -------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Number(f64),
    Text(Rc<str>),
    Name(String),
    Sign(&'static str),
    End,
}

impl Token {
    /// Why an expression with this token where it is is not read.
    fn unexpected(&self) -> Refusal {
        Refusal::new(match self {
            Token::Number(_) => "with a number where none belongs".to_owned(),
            Token::Text(_) => "with a text where none belongs".to_owned(),
            Token::Name(name) if KEYWORDS.contains(&name.as_str()) => "that is a script".to_owned(),
            Token::Name(_) => "with a name where none belongs".to_owned(),
            Token::Sign("=" | ";" | "{" | "}") => "that is a script".to_owned(),
            Token::Sign(sign) => format!("with `{sign}` where none belongs"),
            Token::End => "that ends early".to_owned(),
        })
    }
}

/// Every sign of the form, the longer ones first, and those of scripts.
const SIGNS: [&str; 25] = [
    "==", "~=", "<=", ">=", "..", "+", "-", "*", "/", "%", "^", "<", ">", "(", ")", "[", "]", ",",
    ".", ":", "=", ";", "{", "}", "#",
];
/// The words only a script has.
const KEYWORDS: [&str; 15] = [
    "break", "do", "else", "elseif", "end", "for", "function", "goto", "if", "in", "local",
    "repeat", "return", "then", "while",
];

/// The tokens of `text`.
fn tokens(text: &str) -> Result<Vec<Token>, Refusal> {
    let mut tokens = Vec::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        if first.is_whitespace() {
            rest = &rest[first.len_utf8()..];
            continue;
        }
        let digit = |text: &str| text.starts_with(|c: char| c.is_ascii_digit());
        if digit(rest) || rest.strip_prefix('.').is_some_and(digit) {
            let length = number_length(rest);
            let (number, after) = rest.split_at(length);
            // A name right after it would be another way to write a number.
            let number = match after.starts_with(is_named) {
                true => None,
                false => number.parse().ok().filter(|n: &f64| n.is_finite()),
            };
            let number = number.ok_or_else(|| Refusal::new("with a number written another way"))?;
            tokens.push(Token::Number(number));
            rest = after;
        } else if first == '"' || first == '\'' {
            let (inside, after) = quoted(&rest[1..], first)?;
            tokens.push(Token::Text(inside.into()));
            rest = after;
        } else if is_named(first) {
            let end = rest.find(|c: char| !is_named(c)).unwrap_or(rest.len());
            let (name, after) = rest.split_at(end);
            tokens.push(Token::Name(name.to_owned()));
            rest = after;
        } else {
            let sign = SIGNS
                .into_iter()
                .find(|sign| rest.starts_with(sign))
                .ok_or_else(|| Refusal::new(format!("with `{first}`")))?;
            tokens.push(Token::Sign(sign));
            rest = &rest[sign.len()..];
        }
    }
    Ok(tokens)
}

/// The text `rest` starts with, up to the quote `end`, and what comes after.
fn quoted(rest: &str, end: char) -> Result<(String, &str), Refusal> {
    let mut inside = String::new();
    let mut letters = rest.char_indices();
    while let Some((at, letter)) = letters.next() {
        match letter {
            _ if letter == end => return Ok((inside, &rest[at + 1..])),
            '\n' => break,
            '\\' => inside.push(match letters.next().map(|(_, letter)| letter) {
                Some('n') => '\n',
                Some('r') => '\r',
                Some('t') => '\t',
                Some(sign @ ('\\' | '"' | '\'')) => sign,
                _ => return Err(Refusal::new("with a text written with `\\`")),
            }),
            _ => inside.push(letter),
        }
    }
    Err(Refusal::new("with a text that does not end"))
}

/// Whether a name may hold `c`; those of the files may be in any script.
fn is_named(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// How many bytes of `text` are the number it starts with.
fn number_length(text: &str) -> usize {
    let digits = |from: usize| {
        let rest = text.as_bytes().get(from..).unwrap_or_default();
        from + rest.iter().take_while(|b| b.is_ascii_digit()).count()
    };
    let mut end = digits(0);
    // Two points join texts.
    if text[end..].starts_with('.') && !text[end..].starts_with("..") {
        end = digits(end + 1);
    }
    if text[end..].starts_with(['e', 'E']) {
        let signed = usize::from(text[end + 1..].starts_with(['+', '-']));
        let power = digits(end + 1 + signed);
        if power > end + 1 + signed {
            end = power;
        }
    }
    end
}

/// How tightly a sign before a value binds.
const SIGNED: u8 = 8;

/// The operator `token` is, with how tightly it binds to its left and to
/// its right.
fn operator(token: &Token) -> Option<(Option<Binary>, u8, u8)> {
    let (operator, left, right) = match token {
        Token::Name(name) => match name.as_str() {
            "or" => return Some((None, 1, 1)),
            "and" => return Some((None, 2, 2)),
            _ => return None,
        },
        Token::Sign(sign) => match *sign {
            "==" => (Binary::Equal, 3, 3),
            "~=" => (Binary::Unequal, 3, 3),
            "<" => (Binary::Less, 3, 3),
            "<=" => (Binary::LessOrEqual, 3, 3),
            ">" => (Binary::Greater, 3, 3),
            ">=" => (Binary::GreaterOrEqual, 3, 3),
            ".." => (Binary::Join, 5, 4),
            "+" => (Binary::Add, 6, 6),
            "-" => (Binary::Subtract, 6, 6),
            "*" => (Binary::Multiply, 7, 7),
            "/" => (Binary::Divide, 7, 7),
            "%" => (Binary::Modulo, 7, 7),
            "^" => (Binary::Power, 10, 9),
            _ => return None,
        },
        _ => return None,
    };
    Some((Some(operator), left, right))
}

struct Reader {
    tokens: Vec<Token>,
    /// It is the language of a modifier's.
    of_modifier: bool,
    at: usize,
    depth: usize,
    formula: Formula,
}

impl Reader {
    fn peek(&self) -> &Token {
        self.tokens.get(self.at).unwrap_or(&Token::End)
    }

    fn next(&mut self) -> Token {
        let token = self.peek().clone();
        self.at += 1;
        token
    }

    /// Takes `sign` when it is next.
    fn takes(&mut self, sign: &str) -> bool {
        let here = matches!(self.peek(), Token::Sign(next) if *next == sign);
        self.at += usize::from(here);
        here
    }

    fn expects(&mut self, sign: &str) -> Result<(), Refusal> {
        match self.takes(sign) {
            true => Ok(()),
            false => Err(self.peek().unexpected()),
        }
    }

    fn name(&mut self) -> Result<String, Refusal> {
        match self.next() {
            Token::Name(name) if !KEYWORDS.contains(&name.as_str()) => Ok(name),
            token => Err(token.unexpected()),
        }
    }

    /// Adds `step`, and gives its place.
    fn push(&mut self, step: Step) -> Result<usize, Refusal> {
        let steps = &mut self.formula.steps;
        if steps.len() >= MAX_STEPS {
            return Err(Refusal::new(format!("of more than {MAX_STEPS} steps")));
        }
        steps.push(step);
        Ok(steps.len() - 1)
    }

    /// Lets the jump at `at` go on at the step that comes next.
    fn land(&mut self, at: usize) {
        let next = self.formula.steps.len();
        if let Some(Step::Jump(to) | Step::Unless(to) | Step::And(to) | Step::Or(to)) =
            self.formula.steps.get_mut(at)
        {
            *to = next;
        }
    }

    /// Reads operators that bind tighter than `limit`, and their operands.
    fn expression(&mut self, limit: u8) -> Result<(), Refusal> {
        self.depth += 1;
        if self.depth > DEEPEST {
            return Err(Refusal::new(format!("nested more than {DEEPEST} deep")));
        }
        if self.takes("-") {
            self.expression(SIGNED)?;
            self.push(Step::Negate)?;
        } else if matches!(self.peek(), Token::Name(name) if name == "not") {
            self.at += 1;
            self.expression(SIGNED)?;
            self.push(Step::Not)?;
        } else if self.takes("#") {
            self.expression(SIGNED)?;
            self.push(Step::Call(Function::Length, 1))?;
        } else {
            self.operand()?;
            while self.takes(":") {
                let method = self.name()?;
                self.expects("(")?;
                self.of_text(&method)?;
            }
        }
        while let Some((operator, left, right)) = operator(self.peek()) {
            if left <= limit {
                break;
            }
            self.at += 1;
            match operator {
                Some(operator) => {
                    self.expression(right)?;
                    self.push(Step::Binary(operator))?;
                }
                None => {
                    let jump = match right == 1 {
                        true => Step::Or(0),
                        false => Step::And(0),
                    };
                    let jump = self.push(jump)?;
                    self.expression(right)?;
                    self.land(jump);
                }
            }
        }
        self.depth -= 1;
        Ok(())
    }

    /// Reads one operand: a value, something in brackets, a call or a name.
    fn operand(&mut self) -> Result<(), Refusal> {
        let name = match self.next() {
            Token::Number(n) => return self.push(Step::Push(Val::Number(n))).map(drop),
            Token::Text(text) => return self.push(Step::Push(Val::Text(text))).map(drop),
            Token::Sign("(") => {
                self.expression(0)?;
                return self.expects(")");
            }
            Token::Name(name) if self.of_modifier && name == "if" => name,
            Token::Name(name) if !KEYWORDS.contains(&name.as_str()) => name,
            token => return Err(token.unexpected()),
        };
        if self.takes("(") {
            return match (name.as_str(), self.of_modifier) {
                ("if", true) | ("iif", false) => self.choice(),
                (_, true) => self.call_of_modifier(&name),
                _ => self.call(&name),
            };
        }
        let mut name = Name {
            parts: vec![name],
            after: Vec::new(),
        };
        while self.takes(".") {
            name.parts.push(self.name()?);
        }
        if let [library, function] = name.parts.as_slice()
            && library == "math"
        {
            let function = function.clone();
            return match function.as_str() {
                "pi" => self.push(Step::Push(Val::Number(PI))).map(drop),
                _ => {
                    self.expects("(")?;
                    self.call(&function)
                }
            };
        }
        if let [word] = name.parts.as_slice() {
            let step = match word.as_str() {
                "time" => Some(Step::Time),
                "pi" => Some(Step::Push(Val::Number(PI))),
                "true" => Some(Step::Push(Val::Truth(true))),
                "false" => Some(Step::Push(Val::Truth(false))),
                _ => None,
            };
            if let Some(step) = step {
                return self.push(step).map(drop);
            }
        }
        if matches!(self.peek(), Token::Sign("(")) {
            return Err(calling(name.parts.last().map_or("", String::as_str)));
        }
        if self.takes(":") {
            return self.method(name);
        }
        // The edges of a picture are a list, read by their numbers.
        if name.parts.len() > 1
            && name.parts.last().is_some_and(|last| last == EDGES)
            && let Some(edge) = self.edge()
        {
            name.parts.pop();
            name.after.extend([EDGES.to_owned(), edge]);
            let name = self.named(name);
            return self.push(Step::Read(name)).map(drop);
        }
        if self.takes("[") {
            self.expression(0)?;
            self.expects("]")?;
            while self.takes(".") {
                name.after.push(self.name()?);
            }
            if name.after.last().is_some_and(|last| last == EDGES)
                && let Some(edge) = self.edge()
            {
                name.after.push(edge);
                let name = self.named(name);
                return self.push(Step::ReadAt(name)).map(drop);
            }
            if matches!(self.peek(), Token::Sign("[")) {
                // Only the edges of a picture are read this way.
                return Err(Refusal::new(match name.after.last() {
                    Some(last) => format!("that reads `{last}`"),
                    None => "with `[` where none belongs".to_owned(),
                }));
            }
            let name = self.named(name);
            return self.push(Step::ReadAt(name)).map(drop);
        }
        let name = self.named(name);
        self.push(Step::Read(name)).map(drop)
    }

    /// The number of an edge, 1 to 4, in brackets, where that comes next.
    fn edge(&mut self) -> Option<String> {
        let at = self.at;
        if self.takes("[")
            && let Token::Number(edge) = self.next()
            && (1..=4).any(|k| f64::from(k) == edge)
            && self.takes("]")
        {
            return Some(edge.to_string());
        }
        self.at = at;
        None
    }

    /// The place of `name` among the names read.
    fn named(&mut self, name: Name) -> usize {
        let names = &mut self.formula.names;
        names.iter().position(|n| *n == name).unwrap_or_else(|| {
            names.push(name);
            names.len() - 1
        })
    }

    /// Reads the values the function `method` of the text before it is
    /// called with.
    fn of_text(&mut self, method: &str) -> Result<(), Refusal> {
        let (_, function, more) = OF_TEXTS
            .into_iter()
            .find(|(name, _, _)| *name == method)
            .ok_or_else(|| calling(method))?;
        let count = self.values()?;
        if count != more {
            return Err(Refusal::new(format!(
                "that gives `{method}` {count} values"
            )));
        }
        self.push(Step::Call(function, more + 1)).map(drop)
    }

    /// Reads the two calls an object has that only look something up: the
    /// settings of the composition, and an input at another frame; or the
    /// first of those a text has.
    fn method(&mut self, mut name: Name) -> Result<(), Refusal> {
        let method = self.name()?;
        self.expects("(")?;
        match (name.parts.as_slice(), method.as_str()) {
            ([comp], "GetPrefs") if comp == "comp" => {
                name.parts.push(method);
                if let Token::Text(path) = self.peek().clone() {
                    self.at += 1;
                    name.parts.extend(path.split('.').map(str::to_owned));
                }
                self.expects(")")?;
                while self.takes(".") {
                    name.parts.push(self.name()?);
                }
                let name = self.named(name);
                self.push(Step::Read(name)).map(drop)
            }
            (_, "GetValue") => {
                let Token::Text(input) = self.next() else {
                    return Err(calling(&method));
                };
                name.parts.extend(input.split('.').map(str::to_owned));
                let timed = self.takes(",");
                if timed {
                    self.expression(0)?;
                }
                self.expects(")")?;
                while self.takes(".") {
                    name.after.push(self.name()?);
                }
                let name = self.named(name);
                self.push(match timed {
                    true => Step::ReadAt(name),
                    false => Step::Read(name),
                })
                .map(drop)
            }
            _ => {
                let name = self.named(name);
                self.push(Step::Read(name))?;
                self.of_text(&method)
            }
        }
    }

    /// Reads the rest of `iif(condition, one, other)`. Only the one it
    /// comes to is computed.
    fn choice(&mut self) -> Result<(), Refusal> {
        self.expression(0)?;
        let unless = self.push(Step::Unless(0))?;
        self.expects(",")?;
        self.expression(0)?;
        let past = self.push(Step::Jump(0))?;
        self.land(unless);
        self.expects(",")?;
        self.expression(0)?;
        self.land(past);
        self.expects(")")
    }

    /// Reads the values a function of a modifier's is called with: one of
    /// those the original was seen to have.
    fn call_of_modifier(&mut self, name: &str) -> Result<(), Refusal> {
        match name {
            "sin" | "cos" | "tan" => {
                let (function, _, _) = Function::named(name).ok_or_else(|| calling(name))?;
                if self.values()? != 1 {
                    return Err(Refusal::new(format!("that gives `{name}` several values")));
                }
                self.push(Step::Call(Function::Radians, 1))?;
                self.push(Step::Call(function, 1)).map(drop)
            }
            "max" | "min" => self.call(name),
            _ => Err(calling(name)),
        }
    }

    /// Reads the values the function `name` is called with.
    fn call(&mut self, name: &str) -> Result<(), Refusal> {
        let (function, fewest, most) = Function::named(name).ok_or_else(|| calling(name))?;
        let count = self.values()?;
        if !(fewest..=most).contains(&count) {
            return Err(Refusal::new(format!("that gives `{name}` {count} values")));
        }
        if function == Function::Number
            && matches!(
                self.formula.steps.last(),
                Some(Step::Call(Function::Replace, _))
            )
        {
            // It gives how often it replaced as well, which this takes for
            // the base of the number.
            return Err(Refusal::new("that gives `tonumber` what `gsub` gives"));
        }
        self.push(Step::Call(function, count)).map(drop)
    }

    /// Reads values up to the bracket that closes them, and counts them.
    fn values(&mut self) -> Result<usize, Refusal> {
        let mut count = 0;
        if !self.takes(")") {
            loop {
                self.expression(0)?;
                count += 1;
                if !self.takes(",") {
                    break;
                }
            }
            self.expects(")")?;
        }
        Ok(count)
    }
}

fn calling(name: &str) -> Refusal {
    Refusal::new(format!("with the function `{name}`"))
}

#[cfg(test)]
#[path = "../../tests/unit/nodes/formula.rs"]
mod tests;
