//! What a node composition holds, as its file has it: tools with their
//! inputs, what each input is wired to, the splines and paths that animate
//! them, and the groups and macros with the inputs they publish. Nothing is
//! computed here: an input the file leaves out is left out, and an
//! expression is its text.
//!
//! Units are the file's: times in frames, positions in fractions of the
//! picture with y up, sizes in fractions of its width, angles in degrees,
//! counter-clockwise.

use std::collections::BTreeMap;

use serde::Serialize;

/// A whole file.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Composition {
    /// The version that saved it, as it names itself.
    pub version: Option<String>,
    /// The first and last frame of its timeline.
    pub global_range: Option<[f64; 2]>,
    /// The first and last frame it renders.
    pub render_range: Option<[f64; 2]>,
    /// The picture its tools draw when they state no size of their own.
    pub frame: Frame,
    /// The tool that was selected.
    pub active: Option<String>,
    /// The tools on its top level, in file order; a group holds its own.
    pub tools: Vec<Tool>,
    /// What the reader passed over, by name, with how often.
    pub skipped: BTreeMap<String, usize>,
}

/// The composition's own picture and rate, each where the file states it: it
/// leaves out what is as its application's defaults.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
pub struct Frame {
    /// Width in pixels.
    pub width: Option<f64>,
    /// Height in pixels.
    pub height: Option<f64>,
    /// Frames per second.
    pub rate: Option<f64>,
}

/// One tool: a node that draws, filters or computes.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Tool {
    /// Its name, which links and expressions refer to.
    pub name: String,
    /// What it is, such as `Merge`.
    pub kind: String,
    /// It is switched off, and lets its first input through.
    pub off: bool,
    /// The tool it is an instance of: what it does not state, that one does.
    pub instance_of: Option<String>,
    /// The inputs the file states, in its order.
    pub inputs: Vec<Input>,
    /// The controls someone added to it, mostly for expressions to read.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub controls: Vec<Declared>,
    /// What it holds besides.
    pub body: Body,
}

/// A control added to a tool: an input the application does not know.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Declared {
    /// Its name, as an input's.
    pub name: String,
    /// The value it has where the tool states none.
    pub default: Option<Value>,
}

/// What a tool holds beside its inputs.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Body {
    /// Nothing more.
    Plain,
    /// The tools of a group or a macro, and what it shows outside.
    Group(Group),
    /// The keys of a spline.
    Spline(Vec<Key>),
    /// The files a loader reads.
    Clips(Vec<Clip>),
}

/// The inside of a group or a macro.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Group {
    /// The inputs it publishes, in the order of its panel.
    pub published: Vec<Published>,
    /// The outputs it publishes.
    pub outputs: Vec<Output>,
    /// Its tools.
    pub tools: Vec<Tool>,
}

/// An input of an inner tool that a group or macro shows as its own.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Published {
    /// Its id, such as `Input1` or `MainInput1`.
    pub id: String,
    /// The tool it belongs to.
    pub tool: String,
    /// That tool's input.
    pub input: String,
    /// The name the panel shows, where the author gave one.
    pub name: Option<String>,
    /// The page of the panel it is on.
    pub page: Option<String>,
    /// The value it goes back to, a point's as two numbers.
    pub default: Option<Value>,
    /// The smallest value its slider shows.
    pub min: Option<f64>,
    /// The largest value its slider shows.
    pub max: Option<f64>,
}

/// An output of an inner tool that a group or macro shows as its own.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Output {
    /// Its id, such as `MainOutput1`.
    pub id: String,
    /// The tool it belongs to.
    pub tool: String,
    /// That tool's output.
    pub output: String,
}

/// One input of a tool.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Input {
    /// Its name, such as `Center`.
    pub name: String,
    /// The value it holds.
    pub value: Option<Value>,
    /// What it is wired to, which wins over its value.
    pub link: Option<Link>,
    /// The expression that computes it, as typed. It wins over both.
    pub expression: Option<String>,
    /// It is switched off.
    pub off: bool,
}

/// The output an input is wired to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Link {
    /// The tool.
    pub tool: String,
    /// Its output.
    pub output: String,
}

/// A value of an input or a key.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Value {
    /// A number; a checkbox is 0 or 1.
    Number(f64),
    /// A string.
    Text(String),
    /// A choice from a list, by its id.
    Choice(String),
    /// A point, in fractions, or another list of numbers.
    Point(Vec<f64>),
    /// The colours of a gradient.
    Gradient(Vec<Stop>),
    /// An outline or a path.
    Polyline(Polyline),
    /// Text with styles of its own on ranges of characters.
    Styled(Styled),
    /// Something else, by what the file calls it.
    Other(String),
}

/// One colour of a gradient.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Stop {
    /// Where it lies, 0 at the start to 1 at the end.
    pub offset: f64,
    /// Red, green, blue and alpha, each a fraction of 1.
    pub color: [f64; 4],
}

/// Points joined by straight or curved segments.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Polyline {
    /// The last point joins the first.
    pub closed: bool,
    /// The points, in order.
    pub points: Vec<PathPoint>,
    /// The points that inputs of the tool say the place of: which, and the
    /// name of the input.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub published: Vec<(usize, String)>,
}

/// One point of a [`Polyline`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct PathPoint {
    /// Where it is, from the middle of the picture.
    pub at: [f64; 2],
    /// The handle towards the point before, from this one.
    pub left: [f64; 2],
    /// The handle towards the point after, from this one.
    pub right: [f64; 2],
}

/// Text with styles on ranges of its characters.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Styled {
    /// The text, where the value holds it.
    pub text: Option<String>,
    /// How many styles are set on ranges of characters.
    pub styles: usize,
}

/// One key of a spline.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Key {
    /// Its frame.
    pub frame: f64,
    /// Its value. For a key of something that is no number, its place in
    /// the row of what the keys hold.
    pub number: f64,
    /// What it holds that is no number.
    pub value: Option<Value>,
    /// The handle towards the key before: its frame and value.
    pub left: Option<[f64; 2]>,
    /// The handle towards the key after: its frame and value.
    pub right: Option<[f64; 2]>,
    /// The segment to the next key is straight.
    pub linear: bool,
    /// The segment that ends at this key holds the value before it.
    pub steps_in: bool,
    /// The other flags set on it, such as `Loop`.
    pub flags: Vec<String>,
}

/// One file a loader reads.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Clip {
    /// Its path as stored: of a run of numbered pictures, the first.
    pub path: String,
    /// The format it is in, as `PNGFormat`.
    pub format: Option<String>,
    /// How many frames it has, where stated.
    pub length: Option<f64>,
    /// How many frames are cut from its start.
    pub trim_in: f64,
    /// The last frame shown of it, where stated.
    pub trim_out: Option<f64>,
    /// The frame it starts at on the timeline.
    pub start: Option<f64>,
    /// The last frame it shows at.
    pub end: Option<f64>,
}

impl Tool {
    /// The input called `name`, where the file states it.
    pub fn input(&self, name: &str) -> Option<&Input> {
        self.inputs.iter().rev().find(|input| input.name == name)
    }

    /// The tools in it, when it is a group or a macro.
    pub fn tools(&self) -> &[Tool] {
        match &self.body {
            Body::Group(group) => &group.tools,
            Body::Plain | Body::Spline(_) | Body::Clips(_) => &[],
        }
    }
}

impl Composition {
    /// Every tool, a group before the tools in it.
    pub fn all_tools(&self) -> impl Iterator<Item = &Tool> {
        let mut open: Vec<std::slice::Iter<'_, Tool>> = vec![self.tools.iter()];
        std::iter::from_fn(move || {
            loop {
                match open.last_mut()?.next() {
                    Some(tool) => {
                        open.push(tool.tools().iter());
                        return Some(tool);
                    }
                    None => {
                        open.pop();
                    }
                }
            }
        })
    }
}
