//! The readable tree of a [`Composition`] that `nakkash inspect` prints: its
//! tools with the inputs they state, a group's tools inside it, and each
//! spline's keys in short; `--json` prints everything.

use std::fmt;

use nakkash_format::fmt_num;

use super::model::{Body, Clip, Composition, Group, Input, Key, Tool, Value};

/// The width of one level of indentation.
const INDENT: usize = 2;
/// The longest text printed whole, in characters.
const LONGEST: usize = 60;

impl fmt::Display for Composition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "composition")?;
        if let (Some(width), Some(height)) = (self.frame.width, self.frame.height) {
            write!(f, " {}x{}", fmt_num(width), fmt_num(height))?;
        }
        if let Some(rate) = self.frame.rate {
            write!(f, ", {} fps", fmt_num(rate))?;
        }
        if let Some([first, last]) = self.global_range {
            write!(f, ", frames {}-{}", fmt_num(first), fmt_num(last))?;
        }
        if let Some(version) = &self.version {
            write!(f, ", saved by {version:?}")?;
        }
        writeln!(f)?;
        write_tools(f, &self.tools, 1)
    }
}

/// `tools`, and what is in them, at `level`.
fn write_tools(f: &mut fmt::Formatter<'_>, tools: &[Tool], level: usize) -> fmt::Result {
    let pad = level * INDENT;
    let inner = pad + INDENT;
    tools.iter().try_for_each(|tool| {
        write!(f, "{:pad$}{} {:?}", "", tool.kind, tool.name)?;
        if let Some(of) = &tool.instance_of {
            write!(f, ", an instance of {of:?}")?;
        }
        if tool.off {
            write!(f, ", off")?;
        }
        writeln!(f)?;
        for input in &tool.inputs {
            writeln!(f, "{:inner$}{input}", "")?;
        }
        match &tool.body {
            Body::Plain => Ok(()),
            Body::Spline(keys) => writeln!(f, "{:inner$}{}", "", Keys(keys)),
            Body::Clips(clips) => clips
                .iter()
                .try_for_each(|clip| writeln!(f, "{:inner$}{clip}", "")),
            Body::Group(group) => {
                write_panel(f, group, inner)?;
                write_tools(f, &group.tools, level + 1)
            }
        }
    })
}

/// What `group` publishes, indented by `pad`.
fn write_panel(f: &mut fmt::Formatter<'_>, group: &Group, pad: usize) -> fmt::Result {
    for published in &group.published {
        write!(
            f,
            "{:pad$}{} -> {}.{}",
            "", published.id, published.tool, published.input
        )?;
        if let Some(name) = &published.name {
            write!(f, " {name:?}")?;
        }
        if let Some(default) = &published.default {
            write!(f, ", {default} by default")?;
        }
        writeln!(f)?;
    }
    group.outputs.iter().try_for_each(|output| {
        writeln!(
            f,
            "{:pad$}{} <- {}.{}",
            "", output.id, output.tool, output.output
        )
    })
}

/// `Center = [0.5, 0.5]`, or what it is wired to or computed by.
impl fmt::Display for Input {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.name)?;
        if let Some(link) = &self.link {
            write!(f, " <- {}.{}", link.tool, link.output)?;
        } else if let Some(value) = &self.value {
            write!(f, " = {value}")?;
        }
        if let Some(expression) = &self.expression {
            write!(f, ", expression {}", Short(expression))?;
        }
        if self.off {
            write!(f, ", off")?;
        }
        Ok(())
    }
}

/// A value in a few words.
impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Number(n) => f.write_str(&fmt_num(*n)),
            Value::Text(text) => write!(f, "{}", Short(text)),
            Value::Choice(id) => write!(f, "choice {id:?}"),
            Value::Point(numbers) => {
                let numbers: Vec<String> = numbers.iter().map(|n| fmt_num(*n)).collect();
                write!(f, "[{}]", numbers.join(", "))
            }
            Value::Gradient(stops) => write!(f, "gradient of {} colours", stops.len()),
            Value::Polyline(line) => {
                let shape = if line.closed { "outline" } else { "path" };
                write!(f, "{shape} of {} points", line.points.len())
            }
            Value::Styled(styled) => {
                if let Some(text) = &styled.text {
                    write!(f, "{}, ", Short(text))?;
                }
                write!(f, "{} styles on characters", styled.styles)
            }
            Value::Other(name) => write!(f, "{name} (not read)"),
        }
    }
}

/// `"title.mov", 48 frames`.
impl fmt::Display for Clip {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "file {:?}", self.path)?;
        match self.length {
            Some(length) if length > 0.0 => write!(f, ", {} frames", fmt_num(length)),
            _ => Ok(()),
        }
    }
}

/// The keys of a spline, as how many there are and where they start and end.
struct Keys<'a>(&'a [Key]);

impl fmt::Display for Keys<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (Some(first), Some(last)) = (self.0.first(), self.0.last()) else {
            return f.write_str("no keys");
        };
        write!(
            f,
            "{} key{}, frames {}-{}, {} to {}",
            self.0.len(),
            if self.0.len() == 1 { "" } else { "s" },
            fmt_num(first.frame),
            fmt_num(last.frame),
            KeyValue(first),
            KeyValue(last)
        )
    }
}

/// What a key holds.
struct KeyValue<'a>(&'a Key);

impl fmt::Display for KeyValue<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0.value {
            Some(value) => value.fmt(f),
            None => f.write_str(&fmt_num(self.0.number)),
        }
    }
}

/// A text in quotes, cut where it is long.
struct Short<'a>(&'a str);

impl fmt::Display for Short<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0.char_indices().nth(LONGEST) {
            Some((end, _)) => write!(f, "{:?}…", &self.0[..end]),
            None => write!(f, "{:?}", self.0),
        }
    }
}
