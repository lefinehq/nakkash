//! The tables of a file as a [`Composition`]: the only place that knows
//! which name in the text means what. A part it does not know is counted in
//! [`Composition::skipped`], under its name.

use nakkash_format::{Diagnostic, Kind, Result};

use super::model::{
    Body, Clip, Composition, Declared, Frame, Group, Input, Key as SplineKey, Link, Output,
    PathPoint, Polyline, Published, Stop, Styled, Tool, Value,
};
use super::table::{Datum, Key, Table};

/// The constructor of a whole composition.
pub(super) const COMPOSITION: &str = "Composition";
/// The entry that says the tools are packed, and follow the composition.
pub(super) const COMPRESSED: &str = "Compressed";
/// The entry that holds the tools.
pub(super) const TOOLS: &str = "Tools";

/// What a file and a tool say about the application's windows, how a tool
/// looks in them, and the panels of its controls: nothing of the picture.
const NOT_PICTURE: [&str; 38] = [
    "ActiveTool",
    "AudioDevices",
    "AudioFilename",
    "AudioOffset",
    "Colors",
    "CtrlWShown",
    "CtrlWZoom",
    "CurrentID",
    "CurrentSettings",
    "CurrentTime",
    "CustomData",
    "DisabledTools",
    "DrawMode",
    "DrawMode2",
    "ExtentSet",
    "Flows",
    "Frames",
    "HeldTools",
    "HiQ",
    "Locked",
    "LockedTools",
    "Metadata",
    "NameSet",
    "OutputClips",
    "PlaybackUpdateMode",
    "PolyLine2Disabled",
    "Prefs",
    "Proxy",
    "Resumable",
    "SavedOutputs",
    "ShowKeyPoints",
    "SplineColor",
    "StereoMode",
    "Tooltip",
    "UserControls",
    "Version",
    "ViewInfo",
    "Views",
];

/// `file`, a table, as a composition: a whole one, or the tools of a
/// setting.
///
/// # Errors
/// A missing diagnostic when it holds no tools.
pub(super) fn composition(file: &Table) -> Result<Composition> {
    let Some(tools) = file.table(TOOLS) else {
        return Err(
            Diagnostic::new(Kind::Missing, "the file holds no tools").expected(
                "a composition, `Composition { Tools = { … } }`, or a setting, `{ Tools = … }`",
            ),
        );
    };
    let mut made = Composition {
        version: file.text("Version").map(str::to_owned),
        global_range: range(file.table("GlobalRange")),
        render_range: range(file.table("RenderRange")),
        frame: frame(file),
        active: file.text("ActiveTool").map(str::to_owned),
        ..Composition::default()
    };
    for (name, _) in file.named() {
        let read = [TOOLS, "GlobalRange", "RenderRange"].contains(&name);
        if !read {
            made.skip(name);
        }
    }
    made.tools = made.tools(tools);
    Ok(made)
}

/// The control `datum` adds to a tool, called `name`.
fn declared((name, datum): (&str, &Datum)) -> Declared {
    let table = datum.table();
    let number = |entry: &str| table.and_then(|table| table.number(entry));
    let default = match (number("INP_DefaultX"), number("INP_DefaultY")) {
        (Some(x), Some(y)) => Some(Value::Point(vec![x, y])),
        _ => number("INP_Default").map(Value::Number).or_else(|| {
            let text = table?.text("INPS_DefaultText")?;
            Some(Value::Text(text.to_owned()))
        }),
    };
    Declared {
        name: name.to_owned(),
        default,
    }
}

/// The first and last frame a range states.
fn range(table: Option<&Table>) -> Option<[f64; 2]> {
    match table?.numbers().as_slice() {
        [first, last, ..] => Some([*first, *last]),
        _ => None,
    }
}

/// The picture and rate among the composition's preferences.
fn frame(file: &Table) -> Frame {
    let format = file.table("Prefs").and_then(|prefs| {
        let own = prefs.table("Comp").unwrap_or(prefs);
        own.table("FrameFormat")
    });
    let stated = |name: &str| format.and_then(|format| format.number(name));
    Frame {
        width: stated("Width"),
        height: stated("Height"),
        rate: stated("Rate"),
    }
}

impl Composition {
    /// Counts `name` as passed over, unless it says nothing of the picture.
    fn skip(&mut self, name: &str) {
        if !NOT_PICTURE.contains(&name) {
            *self.skipped.entry(name.to_owned()).or_default() += 1;
        }
    }

    /// The tools `table` holds, each under its name.
    fn tools(&mut self, table: &Table) -> Vec<Tool> {
        table
            .named()
            .filter_map(|(name, value)| match value {
                Datum::Table(tool) if tool.name.is_some() => Some(self.tool(name, tool)),
                _ => {
                    self.skip("a tool without a kind");
                    None
                }
            })
            .collect()
    }

    /// The tool `table`, called `name`.
    fn tool(&mut self, name: &str, table: &Table) -> Tool {
        let mut tool = Tool {
            name: name.to_owned(),
            kind: table.name.clone().unwrap_or_default(),
            off: table.is_on("PassThrough"),
            instance_of: table.text("SourceOp").map(str::to_owned),
            inputs: Vec::new(),
            controls: Vec::new(),
            body: Body::Plain,
        };
        let mut group = Group::default();
        for (entry, value) in table.named() {
            match (entry, value) {
                ("PassThrough" | "SourceOp", _) => {}
                ("Inputs", Datum::Table(inputs)) => {
                    for (id, input) in inputs.named() {
                        match input {
                            Datum::Table(input)
                                if input.name.as_deref() == Some("InstanceInput") =>
                            {
                                group.published.push(self.published(id, input));
                            }
                            Datum::Table(input) => tool.inputs.push(self.input(id, input)),
                            _ => self.skip("an input without a value"),
                        }
                    }
                }
                ("Outputs", Datum::Table(outputs)) => {
                    group
                        .outputs
                        .extend(outputs.named().filter_map(|(id, output)| {
                            let output = output.table()?;
                            Some(Output {
                                id: id.to_owned(),
                                tool: output.text("SourceOp")?.to_owned(),
                                output: output.text("Source").unwrap_or_default().to_owned(),
                            })
                        }));
                }
                (TOOLS, Datum::Table(tools)) => group.tools = self.tools(tools),
                ("KeyFrames", Datum::Table(keys)) => {
                    tool.body = Body::Spline(self.keys(keys));
                }
                // A curve a number is looked up on: that of its first colour.
                ("KeyColorSplines", Datum::Table(colors)) => {
                    let keys = colors.entries.iter().find_map(|(_, keys)| keys.table());
                    if let Some(keys) = keys {
                        tool.body = Body::Spline(self.keys(keys));
                    }
                }
                ("Clips", Datum::Table(clips)) => {
                    tool.body = Body::Clips(
                        clips
                            .entries
                            .iter()
                            .filter_map(|(_, clip)| clip.table())
                            .map(clip)
                            .collect(),
                    );
                }
                (other, _) => self.skip(other),
            }
        }
        if let Some(controls) = table.table("UserControls") {
            tool.controls = controls.named().map(declared).collect();
        }
        let grouped = matches!(tool.kind.as_str(), "GroupOperator" | "MacroOperator");
        if grouped || !group.tools.is_empty() {
            tool.body = Body::Group(group);
        }
        tool
    }

    /// The input `table`, called `name`.
    fn input(&mut self, name: &str, table: &Table) -> Input {
        for (entry, _) in table.named() {
            let known = ["Value", "SourceOp", "Source", "Expression", "Disabled"];
            if !known.contains(&entry) {
                self.skip(entry);
            }
        }
        Input {
            name: name.to_owned(),
            value: table.get("Value").and_then(|value| self.value(value)),
            link: table.text("SourceOp").map(|tool| Link {
                tool: tool.to_owned(),
                output: table.text("Source").unwrap_or_default().to_owned(),
            }),
            expression: table.text("Expression").map(str::to_owned),
            off: table.is_on("Disabled"),
        }
    }

    /// The published input `table`, called `id`.
    fn published(&mut self, id: &str, table: &Table) -> Published {
        let default = match (table.number("DefaultX"), table.number("DefaultY")) {
            (Some(x), Some(y)) => Some(Value::Point(vec![x, y])),
            _ => table
                .get("Default")
                .or(table.get("DefaultText"))
                .and_then(|value| self.value(value)),
        };
        Published {
            id: id.to_owned(),
            tool: table.text("SourceOp").unwrap_or_default().to_owned(),
            input: table.text("Source").unwrap_or_default().to_owned(),
            name: table.text("Name").map(str::to_owned),
            page: table.text("Page").map(str::to_owned),
            default,
            min: table.number("MinScale").or(table.number("MinAllowed")),
            max: table.number("MaxScale").or(table.number("MaxAllowed")),
        }
    }

    /// The value `datum` is; `None` for nothing.
    fn value(&mut self, datum: &Datum) -> Option<Value> {
        let table = match datum {
            Datum::Nil => return None,
            Datum::Bool(on) => return Some(Value::Number(f64::from(u8::from(*on)))),
            Datum::Number(n) => return Some(Value::Number(*n)),
            Datum::Text(text) => return Some(Value::Text(text.clone())),
            Datum::Name(name) => return Some(Value::Other(name.clone())),
            Datum::Table(table) => table,
        };
        let first = table.listed().next();
        Some(match table.name.as_deref() {
            Some("FuID") => Value::Choice(first.and_then(Datum::text)?.to_owned()),
            Some("Number") => Value::Number(table.number("Value")?),
            Some("Text") => Value::Text(table.text("Value").unwrap_or_default().to_owned()),
            Some("StyledText") => Value::Styled(styled(table)),
            Some("Polyline") => Value::Polyline(polyline(table)),
            Some("BSplinePolyline") if through(table) => Value::Polyline(smoothed(polyline(table))),
            Some("Gradient") => Value::Gradient(gradient(table)),
            // A value of the scripting language; only a list of numbers,
            // such as `{ [0] = 1, 2, 3 }`, says something here.
            Some("ScriptVal") if first.and_then(Datum::table).is_some_and(Table::counts) => {
                Value::Point(first.and_then(Datum::table)?.counted())
            }
            None if first.is_none_or(|first| first.number().is_some()) => {
                Value::Point(table.numbers())
            }
            name => {
                let name = name.unwrap_or("a table");
                self.skip(name);
                Value::Other(name.to_owned())
            }
        })
    }

    /// The keys of a spline, in the order of their frames.
    fn keys(&mut self, table: &Table) -> Vec<SplineKey> {
        let mut keys: Vec<SplineKey> = table
            .entries
            .iter()
            .filter_map(|(key, value)| match (key, value) {
                (Key::Number(frame), value) if frame.is_finite() => self.key(*frame, value),
                _ => {
                    self.skip("a key without a frame");
                    None
                }
            })
            .collect();
        keys.sort_by(|a, b| a.frame.total_cmp(&b.frame));
        // Of several at one frame the last counts, as in the file's tables.
        keys.reverse();
        keys.dedup_by(|a, b| a.frame == b.frame);
        keys.reverse();
        keys
    }

    /// The key at `frame`, a table or a bare number.
    fn key(&mut self, frame: f64, datum: &Datum) -> Option<SplineKey> {
        let none = Table::default();
        let table = match datum {
            Datum::Table(table) => table,
            Datum::Number(_) => &none,
            _ => {
                self.skip("a key without a value");
                return None;
            }
        };
        let handle = |side: &str| match table.table(side)?.numbers().as_slice() {
            [frame, value, ..] => Some([*frame, *value]),
            _ => None,
        };
        let on: Vec<&str> = table
            .table("Flags")
            .into_iter()
            .flat_map(Table::named)
            .filter_map(|(flag, on)| on.is_on().then_some(flag))
            .collect();
        Some(SplineKey {
            frame,
            number: datum
                .number()
                .or(table.listed().next().and_then(Datum::number))
                .unwrap_or_default(),
            value: table.get("Value").and_then(|value| self.value(value)),
            left: handle("LH"),
            right: handle("RH"),
            linear: on.contains(&"Linear"),
            steps_in: on.contains(&"StepIn"),
            flags: on
                .into_iter()
                // Locking a key's value only keeps a hand off it.
                .filter(|flag| !["Linear", "StepIn", "LockedY"].contains(flag))
                .map(str::to_owned)
                .collect(),
        })
    }
}

/// The text of `table`, and how many ranges of it have a style.
fn styled(table: &Table) -> Styled {
    Styled {
        text: table.text("Value").map(str::to_owned),
        styles: table
            .table("Array")
            .map_or(0, |styles| styles.listed().count()),
    }
}

/// Whether `table` is a spline that is read: a closed one whose pieces are of
/// the third degree.
fn through(table: &Table) -> bool {
    let order = table.get("Order").and_then(Datum::number).unwrap_or(4.0);
    order == 4.0 && polyline(table).closed
}

/// The outline a closed uniform cubic spline draws from `line`, the points
/// that pull it ([D471]): it goes by each, a sixth of the way to the two
/// beside it.
///
/// [D471]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D471-a-smooth-outline-goes-by-its-points.md
fn smoothed(line: Polyline) -> Polyline {
    let count = line.points.len();
    let at = |i: usize| line.points[i % count].at;
    let points = (0..count)
        .map(|i| {
            let (before, own, after) = (at(i + count - 1), at(i), at(i + 1));
            let on = |axis: usize| (before[axis] + 4.0 * own[axis] + after[axis]) / 6.0;
            let toward = |other: [f64; 2]| {
                [0, 1].map(|axis| (2.0 * own[axis] + other[axis]) / 3.0 - on(axis))
            };
            PathPoint {
                at: [on(0), on(1)],
                left: toward(before),
                right: toward(after),
            }
        })
        .collect();
    Polyline {
        closed: line.closed,
        points,
        // Where it goes by, not what pulls it, is what a line holds.
        published: Vec::new(),
    }
}

/// The points of `table`.
fn polyline(table: &Table) -> Polyline {
    let points = || {
        let points = table.table("Points").into_iter().flat_map(Table::listed);
        points.filter_map(Datum::table)
    };
    Polyline {
        closed: table.is_on("Closed"),
        published: points()
            .enumerate()
            .filter_map(|(at, point)| Some((at, point.text("PublishID")?.to_owned())))
            .collect(),
        points: points()
            .map(|point| {
                let pair = |x, y| [x, y].map(|side| point.number(side).unwrap_or_default());
                PathPoint {
                    at: pair("X", "Y"),
                    left: pair("LX", "LY"),
                    right: pair("RX", "RY"),
                }
            })
            .collect(),
    }
}

/// The colours of `table`, in the order of their places.
fn gradient(table: &Table) -> Vec<Stop> {
    let colors = table.table("Colors").map(|c| c.entries.as_slice());
    let mut stops: Vec<Stop> = colors
        .unwrap_or_default()
        .iter()
        .filter_map(|(at, color)| match at {
            Key::Number(offset) => {
                let part = color.table()?.numbers();
                let channel = |i: usize, rest: f64| part.get(i).copied().unwrap_or(rest);
                Some(Stop {
                    offset: *offset,
                    color: [
                        channel(0, 0.0),
                        channel(1, 0.0),
                        channel(2, 0.0),
                        channel(3, 1.0),
                    ],
                })
            }
            _ => None,
        })
        .collect();
    stops.sort_by(|a, b| a.offset.total_cmp(&b.offset));
    stops
}

/// The file `table` names.
fn clip(table: &Table) -> Clip {
    Clip {
        path: table.text("Filename").unwrap_or_default().to_owned(),
        format: table.text("FormatID").map(str::to_owned),
        length: table.number("Length"),
        trim_in: table.number("TrimIn").unwrap_or_default(),
        trim_out: table.number("TrimOut"),
        start: table.number("GlobalStart"),
        end: table.number("GlobalEnd"),
    }
}

#[cfg(test)]
#[path = "../../tests/unit/nodes/decode.rs"]
mod tests;
