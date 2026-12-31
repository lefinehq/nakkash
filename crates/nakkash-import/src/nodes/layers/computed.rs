//! What the expressions of a composition give ([D362]). An input that one
//! computes is run at every frame, and what comes out is fitted into the
//! fewest keys, as an `.aep` file's expressions are. An expression that is
//! no more than the name of another input stands for that input, so a
//! control a macro publishes still sets every value that reads it.
//!
//! An expression reads other inputs, which may have expressions of their
//! own: they are looked up here, each once, and followed only so deep, never
//! in a circle, and for no more steps than one file may take. One that
//! cannot be evaluated keeps the value stored with it, and the report says
//! why.
//!
//! A modifier is a tool that gives a number instead of a picture. The two
//! that compute one of the frame and other numbers are run the same way,
//! wherever an input is wired to one ([D414]).
//!
//! [D362]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D362-one-line-expressions-of-a-composition-of-nodes-are-evaluated.md
//! [D414]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D414-modifiers-that-compute-a-number-are-run.md

use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use super::{CREATORS, DEEPEST, LARGEST, Lowering, pictures};
use crate::bake::Layouts;
use crate::channel::{Channel, Clock};
use crate::map::{ExpressionReport, Outcome};
use crate::nodes::chance::wobble;
use crate::nodes::formula::{EDGES, Formula, Name, Refusal, Scope, Val};
use crate::nodes::graph::{Graph, Id, Source};
use crate::nodes::model::Value;
use crate::nodes::modifier::{EXPRESSION, Operation, Shape, made_by, numbered, point_side, run};

/// How many inputs may read one another in a row.
const MAX_READS: usize = 48;
/// The most steps the expressions of one file may take.
const MAX_STEPS: usize = 50_000_000;
/// The most frames one expression is evaluated at, as for an `.aep`'s.
const MAX_FRAMES: usize = 100_000;
/// The most frames all of a file's are evaluated at.
const MAX_SAMPLED: usize = 2_000_000;
/// The most bytes all texts of one expression may have.
const MAX_LETTERS: usize = 1_000_000;
/// How far, in px, the keys may put something from where an expression has
/// it, as for an `.aep`'s.
pub(super) const CLOSE: f64 = 0.01;
/// How far from an end of a curve its way there is read.
const NEAR: f64 = 1e-4;
/// The tools whose picture has another size than the one they take, which
/// is not followed.
const RESIZING: [&str; 2] = ["Letterbox", "Scale"];
/// The parts of a picture that are its size.
const SIDES: [(&str, usize); 4] = [
    ("Width", 0),
    ("Height", 1),
    ("OriginalWidth", 0),
    ("OriginalHeight", 1),
];

/// What an input that an expression computes holds.
#[derive(Debug, Clone, PartialEq)]
pub(in crate::nodes) enum Computed {
    Number(Channel),
    /// In fractions of the picture with y up.
    Point([Channel; 2]),
    /// Each text with the frame it starts at; never none.
    Text(Vec<(f64, Rc<str>)>),
}

/// What an input holds, as who asks for it takes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Wants {
    Number,
    Point,
    /// A choice, or a text that stays.
    Text,
    /// A text, which may change.
    Words,
    /// A picture, or something else no expression gives.
    Other,
}

/// What of the composition expressions read.
struct Around<'a, 'c> {
    graph: &'a Graph<'c>,
    clock: Clock,
    frame: [f64; 2],
    /// The first and last frame it renders.
    range: [f64; 2],
    sizes: &'a Sizes,
}

/// The sizes of texts that were measured in the scene an import wrote before.
#[derive(Debug, Clone, Default)]
pub(super) struct Sizes {
    /// The composition's number among the file's.
    pub(super) part: u32,
    pub(super) layouts: Rc<Layouts>,
}

/// The inputs that expressions compute or read.
#[derive(Debug)]
pub(super) struct Formulas {
    places: Vec<Place>,
    known: HashMap<(Id, String, bool), usize>,
    left: Work,
    /// How many inputs are being read, each for the one before it.
    depth: usize,
    /// What was read since this was last cleared changes over time.
    moving: bool,
    /// The texts whose sizes were read and are not known: of their letters,
    /// or of the boxes behind them.
    pub(super) unmeasured: BTreeSet<(Id, bool)>,
}

/// How much more the expressions of a file may compute.
#[derive(Debug, Clone, Copy)]
pub(super) struct Work {
    /// How many more steps may be taken.
    steps: usize,
    /// At how many more frames expressions may be evaluated.
    frames: usize,
}

impl Default for Work {
    fn default() -> Work {
        Work {
            steps: MAX_STEPS,
            frames: MAX_SAMPLED,
        }
    }
}

/// One input.
#[derive(Debug)]
struct Place {
    id: Id,
    name: String,
    /// It is an input of a modifier that gives a number of the same name.
    own: bool,
    /// Where its value comes from, once looked up.
    from: Option<Rc<Spring>>,
    /// It is being computed.
    open: bool,
    /// The last frame it was computed at, what it was, and whether that
    /// changes over time.
    last: Option<(f64, Val, bool)>,
    /// What its expression gives, once computed.
    computed: Option<Result<Computed, Refusal>>,
}

/// Where the value of an input comes from.
#[derive(Debug)]
enum Spring {
    Value(Val),
    Keys(Channel),
    /// Another input.
    Same(usize),
    /// The two sides of a point, each an input.
    Sides([usize; 2]),
    /// An expression, and what each of its names means.
    Formula(Formula, Vec<Target>),
    /// What a modifier of this kind makes of its own inputs.
    Modifier(Id, &'static str),
    Refused(Refusal),
}

/// What a name in an expression means.
#[derive(Debug)]
enum Target {
    Value(Val),
    /// An input, whole or in part.
    Input(usize, Part),
    /// The width or height, by its axis, of the picture a tool gives.
    Size(Id, usize),
    /// An edge, by its number less one, of the letters a text draws.
    Edge(Id, usize),
    Refused(Refusal),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Whole,
    /// One side of a point.
    Side(usize),
    /// The characters of a text.
    Characters,
}

/// One run of a formula.
struct Run<'r, 'a, 'c> {
    formulas: &'r mut Formulas,
    around: &'r Around<'a, 'c>,
    targets: &'r [Target],
}

impl Scope for Run<'_, '_, '_> {
    fn read(&mut self, name: usize, frame: f64) -> Result<Val, Refusal> {
        match self.targets.get(name) {
            Some(Target::Value(value)) => Ok(value.clone()),
            Some(Target::Refused(why)) => Err(why.clone()),
            Some(Target::Size(id, axis)) => {
                let side = self.formulas.side(self.around, *id, *axis, frame)?;
                Ok(Val::Number(side))
            }
            Some(Target::Edge(id, edge)) => self.formulas.edge(self.around, *id, *edge),
            Some(Target::Input(at, part)) => {
                let value = self.formulas.value(self.around, *at, frame)?;
                match (part, value) {
                    (Part::Whole, value) => Ok(value),
                    (Part::Side(side), Val::Point(point)) => Ok(Val::Number(point[*side])),
                    (Part::Characters, Val::Text(text)) => Ok(Val::Text(text)),
                    (Part::Side(_), _) => {
                        Err(Refusal::new("that reads a side of what is no point"))
                    }
                    (Part::Characters, _) => {
                        Err(Refusal::new("that reads the characters of what is no text"))
                    }
                }
            }
            None => Err(Refusal::new("that reads nothing")),
        }
    }

    fn timed(&mut self) {
        self.formulas.moving = true;
    }

    fn step(&mut self) -> Result<(), Refusal> {
        self.formulas.step()
    }
}

impl Formulas {
    /// None yet, which may compute what is `left`.
    pub(super) fn within(left: Work) -> Formulas {
        Formulas {
            places: Vec::new(),
            known: HashMap::new(),
            left,
            depth: 0,
            moving: false,
            unmeasured: BTreeSet::new(),
        }
    }

    /// The edge `edge` of the letters of `id`: the outermost px they touch
    /// and one more, up from the foot of the picture.
    fn edge(&mut self, around: &Around<'_, '_>, id: Id, edge: usize) -> Result<Val, Refusal> {
        let sizes = around.sizes;
        let [left, top, right, foot] = match sizes.layouts.text((sizes.part, id.number()), false) {
            Some(Ok(edges)) => edges,
            Some(Err(why)) => {
                let why = format!("that reads the size of a text, which has none ({why})");
                return Err(Refusal::new(why));
            }
            None => {
                self.unmeasured.insert((id, false));
                return Err(Refusal::new(
                    "that reads the size of a text, which was not measured",
                ));
            }
        };
        let high = self.side(around, id, 1, around.clock.start)?;
        Ok(Val::Number(match edge {
            0 => left.floor() - 1.0,
            1 => high - foot.ceil() - 1.0,
            2 => right.ceil() + 1.0,
            _ => high - top.floor() + 1.0,
        }))
    }

    /// How much more may be computed.
    pub(super) fn left(&self) -> Work {
        self.left
    }

    fn step(&mut self) -> Result<(), Refusal> {
        self.left.steps = self.left.steps.checked_sub(1).ok_or_else(spent)?;
        Ok(())
    }

    /// The place of the input `name` of `id`.
    fn place(&mut self, id: Id, name: &str) -> usize {
        self.place_of(id, name, false)
    }

    /// The place of the input `name` of `id`: of a modifier that gives a
    /// number of the same name, that, unless its `own` input is meant.
    fn place_of(&mut self, id: Id, name: &str, own: bool) -> usize {
        if let Some(at) = self.known.get(&(id, name.to_owned(), own)) {
            return *at;
        }
        self.places.push(Place {
            id,
            name: name.to_owned(),
            own,
            from: None,
            open: false,
            last: None,
            computed: None,
        });
        let at = self.places.len() - 1;
        self.known.insert((id, name.to_owned(), own), at);
        at
    }

    /// Where the value of the input at `at` comes from.
    fn from(&mut self, around: &Around<'_, '_>, at: usize) -> Rc<Spring> {
        if let Some(from) = &self.places[at].from {
            return Rc::clone(from);
        }
        let Place { id, own, .. } = self.places[at];
        let name = self.places[at].name.clone();
        let from = Rc::new(self.look_up(around, id, &name, own));
        self.places[at].from = Some(Rc::clone(&from));
        from
    }

    fn look_up(&mut self, around: &Around<'_, '_>, id: Id, name: &str, own: bool) -> Spring {
        let graph = around.graph;
        let refused = |why: String| Spring::Refused(Refusal::new(why));
        let mut text = graph.input(id, name).and_then(|i| i.expression.as_deref());
        if let Some(kind) = run(&graph.tool(id).kind, name)
            && !own
        {
            if kind != EXPRESSION {
                return Spring::Modifier(id, kind);
            }
            return match made_by(name) {
                Some([x, y]) => Spring::Sides([x, y].map(|side| self.place(id, side))),
                Some([only]) => Spring::Same(self.place(id, only)),
                _ => refused(format!("that reads what it gives as `{name}`")),
            };
        }
        // What an expression of its own gives, not the letters of it.
        if graph.tool(id).kind == EXPRESSION && name.contains(EXPRESSION) {
            text = match (text, graph.source(id, name)) {
                (None, Source::Value(Value::Text(text))) => Some(text.as_str()),
                (None, Source::Nothing) if name != "TextExpression" => {
                    return Spring::Value(Val::Number(0.0));
                }
                _ => return refused(format!("whose `{name}` changes or is not stated")),
            };
        }
        if let Some(text) = text {
            let read = match graph.tool(id).kind == EXPRESSION {
                true => Formula::of_modifier,
                false => Formula::read,
            };
            return match read(text) {
                Ok(formula) => {
                    // How high a text stands is not known until it is set in
                    // its font, but how high it is.
                    let reads = |edge: &str| {
                        let mut names = formula.names().iter();
                        names.any(|name| name.after == [EDGES, edge])
                    };
                    if reads("2") != reads("4") {
                        return refused("that reads how high a text stands".to_owned());
                    }
                    let targets = formula
                        .names()
                        .iter()
                        .map(|name| self.target(around, id, name))
                        .collect();
                    Spring::Formula(formula, targets)
                }
                Err(why) => Spring::Refused(why),
            };
        }
        match graph.source(id, name) {
            Source::Value(value) => held(value).map_or_else(
                || {
                    refused(format!(
                        "that reads `{name}`, which is no number, point or text"
                    ))
                },
                Spring::Value,
            ),
            Source::Keys(keys) if keys.iter().any(|key| key.value.is_some()) => {
                refused("that reads keys of what is no number".to_owned())
            }
            Source::Keys(keys) => match Channel::of(keys, around.clock) {
                Some((channel, _)) => Spring::Keys(channel),
                None => refused("that reads a spline without keys".to_owned()),
            },
            Source::Tool(port) => match graph.tool(port.tool).kind.as_str() {
                "PublishNumber" | "PublishPoint" => Spring::Same(self.place(port.tool, "Value")),
                "XYPath" => Spring::Sides(["X", "Y"].map(|side| self.place(port.tool, side))),
                kind if run(kind, &port.output).is_some() => {
                    Spring::Same(self.place(port.tool, &port.output))
                }
                kind => refused(format!("that reads what a `{kind}` gives")),
            },
            Source::Missing(_) => refused("that reads a tool the file does not hold".to_owned()),
            Source::Nothing | Source::Computed(_) => usual(around, id, name).map_or_else(
                || {
                    refused(format!(
                        "that reads `{name}`, which the file does not state"
                    ))
                },
                Spring::Value,
            ),
        }
    }

    /// What `name` means in an expression of the tool `id`.
    fn target(&mut self, around: &Around<'_, '_>, id: Id, name: &Name) -> Target {
        let parts = name.parts.as_slice();
        let (Some(first), graph) = (parts.first(), around.graph) else {
            return Target::Refused(Refusal::new("that reads nothing"));
        };
        if first == "comp" {
            return match setting(around, &parts[1..]) {
                Some(value) => Target::Value(Val::Number(value)),
                None => Target::Refused(Refusal::new(format!("that reads `{}`", parts.join(".")))),
            };
        }
        if graph.tool(id).kind == EXPRESSION
            && let [name] = parts
            && let Some((point, side)) = point_side(name)
        {
            return Target::Input(self.place(id, point), Part::Side(side));
        }
        // A name alone is an input of the same tool; one with more parts
        // mostly starts with a tool.
        let own = (1..=parts.len()).any(|n| states(around, id, &parts[..n].join(".")).is_some());
        let (tool, rest) = match (first.as_str(), own) {
            ("self", _) => (id, &parts[1..]),
            (_, true) => (id, parts),
            (_, false) => match graph.beside(id, first) {
                Some(tool) if parts.len() > 1 => (tool, &parts[1..]),
                _ => (id, parts),
            },
        };
        let after = |from: usize| -> Vec<&str> {
            let rest = rest[from..].iter().chain(&name.after);
            rest.map(String::as_str).collect()
        };
        // Names of inputs have points in them too: the longest counts.
        for length in (1..=rest.len()).rev() {
            let Some((tool, input)) = states(around, tool, &rest[..length].join(".")) else {
                continue;
            };
            let part = match after(length).as_slice() {
                [] => Part::Whole,
                ["X"] => Part::Side(0),
                ["Y"] => Part::Side(1),
                ["Value"] => Part::Characters,
                [side] => {
                    let axis = SIDES.iter().find(|(name, _)| name == side);
                    return match (axis, graph.source(tool, &input)) {
                        (Some((_, axis)), Source::Tool(port)) => Target::Size(port.tool, *axis),
                        _ => Target::Refused(Refusal::new(format!("that reads `{side}`"))),
                    };
                }
                more => {
                    return Target::Refused(Refusal::new(format!(
                        "that reads `{}`",
                        more.join(".")
                    )));
                }
            };
            return Target::Input(self.place(tool, &input), part);
        }
        if rest.first().is_some_and(|output| output == "Output") {
            let after = after(1);
            if let [EDGES, edge] = after.as_slice()
                && let Ok(edge @ 1..=4) = edge.parse::<usize>()
                && graph.tool(tool).kind == "TextPlus"
            {
                return Target::Edge(tool, edge - 1);
            }
            let side = SIDES.iter().find(|(name, _)| after == [*name]);
            return match side {
                Some((_, axis)) => Target::Size(tool, *axis),
                None => Target::Refused(Refusal::new(format!(
                    "that reads `{}` of a picture",
                    after.join(".")
                ))),
            };
        }
        Target::Refused(Refusal::new(format!(
            "that reads `{}`, which the file does not state",
            parts.join(".")
        )))
    }

    /// What the input at `at` holds at `frame`.
    fn value(&mut self, around: &Around<'_, '_>, at: usize, frame: f64) -> Result<Val, Refusal> {
        self.step()?;
        let place = &self.places[at];
        if place.open {
            return Err(Refusal::new("that reads itself, through others or not"));
        }
        if let Some((last, value, moving)) = &place.last
            && *last == frame
        {
            self.moving |= moving;
            return Ok(value.clone());
        }
        if self.depth >= MAX_READS {
            return Err(Refusal::new(format!(
                "that reads other expressions more than {MAX_READS} deep"
            )));
        }
        let from = self.from(around, at);
        let before = std::mem::take(&mut self.moving);
        self.places[at].open = true;
        self.depth += 1;
        let value = self.follow(around, &from, frame);
        self.depth -= 1;
        self.places[at].open = false;
        if let Ok(value) = &value {
            self.places[at].last = Some((frame, value.clone(), self.moving));
        }
        self.moving |= before;
        value
    }

    fn follow(
        &mut self,
        around: &Around<'_, '_>,
        from: &Spring,
        frame: f64,
    ) -> Result<Val, Refusal> {
        match from {
            Spring::Value(value) => Ok(value.clone()),
            Spring::Keys(channel) => {
                self.moving |= channel.still().is_none();
                Ok(Val::Number(channel.at(frame)))
            }
            Spring::Same(at) => self.value(around, *at, frame),
            Spring::Sides([x, y]) => {
                match (
                    self.value(around, *x, frame)?,
                    self.value(around, *y, frame)?,
                ) {
                    (Val::Number(x), Val::Number(y)) => Ok(Val::Point([x, y])),
                    _ => Err(Refusal::new(
                        "that reads a point whose sides are no numbers",
                    )),
                }
            }
            Spring::Formula(formula, targets) => formula.run(
                frame,
                &mut Run {
                    formulas: self,
                    around,
                    targets,
                },
            ),
            Spring::Modifier(id, "Calculation") => self.calculated(around, *id, frame),
            Spring::Modifier(id, "PerturbNumber") => self.wobbled(around, *id, frame),
            Spring::Modifier(id, _) => self.eased(around, *id, frame),
            Spring::Refused(why) => Err(why.clone()),
        }
    }

    /// The number the input `name` of the modifier `id` is at `frame`.
    fn operand(
        &mut self,
        around: &Around<'_, '_>,
        id: Id,
        name: &str,
        frame: f64,
    ) -> Result<f64, Refusal> {
        let at = self.place_of(id, name, true);
        match self.value(around, at, frame)? {
            Val::Number(n) => Ok(n),
            _ => Err(Refusal::new(format!("whose `{name}` is no number"))),
        }
    }

    /// The choice the input `name` of the modifier `id` is at `frame`.
    fn chosen(
        &mut self,
        around: &Around<'_, '_>,
        id: Id,
        name: &str,
        frame: f64,
    ) -> Result<Rc<str>, Refusal> {
        let at = self.place(id, name);
        match self.value(around, at, frame)? {
            Val::Text(choice) => Ok(choice),
            _ => Err(Refusal::new(format!("whose `{name}` is no choice"))),
        }
    }

    /// What the modifier `id` gives at `frame`, which leads a number that
    /// goes from 0 to 1 along a curve.
    fn eased(&mut self, around: &Around<'_, '_>, id: Id, frame: f64) -> Result<Val, Refusal> {
        let (along, whole) = match &*self.chosen(around, id, "Source", frame)? {
            // The part of the composition's frames that has passed: the last
            // is at 1 ([D455]). What it waits for is a part of all of them
            // ([D456]), one more than there are steps.
            "Duration" => {
                self.moving = true;
                let [first, last] = around.range;
                let steps = (last - first).max(1.0);
                ((frame - first) / steps, (steps + 1.0) / steps)
            }
            "Custom" => (self.operand(around, id, "Input", frame)?, 1.0),
            other => {
                return Err(Refusal::new(format!("that follows its `{other}`")));
            }
        };
        let curve = self.chosen(around, id, "Curve", frame)?;
        let [enters, leaves] = match &*curve {
            "Easing" => [
                self.chosen(around, id, "EaseIn", frame)?,
                self.chosen(around, id, "EaseOut", frame)?,
            ],
            _ => ["Linear"; 2].map(Rc::from),
        };
        let mut number = |name: &str| self.operand(around, id, name, frame);
        let passed = (along - number("TimeOffset")? * whole) * number("TimeScale")?;
        // Only an ease ends where it does; the others go on as they are
        // there ([D487]).
        //
        // [D487]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D487-only-an-ease-stops-at-its-ends.md
        let passed = match &*curve {
            "Easing" => passed.clamp(0.0, 1.0),
            _ => passed,
        };
        let eased = match &*curve {
            // A curve of its own, whose keys lie from 0 to 1.
            "Custom" => {
                let on = passed.clamp(0.0, 1.0);
                let end = self.operand(around, id, "Lookup", on)?;
                if on == passed {
                    end
                } else {
                    let near = on + if passed > 1.0 { -NEAR } else { NEAR };
                    let before = self.operand(around, id, "Lookup", near)?;
                    end + (end - before) / (on - near) * (passed - on)
                }
            }
            _ => Shape::named(&curve, &enters, &leaves)?.at(passed),
        };
        let mut number = |name: &str| self.operand(around, id, name, frame);
        let eased = match number("Invert")? {
            0.0 => eased,
            _ => 1.0 - eased,
        };
        Ok(Val::Number(eased * number("Scale")? + number("Offset")?))
    }

    /// What the modifier `id` gives at `frame`, which wobbles a number: by
    /// a noise that a speed of 1 goes through in a hundred frames, and that
    /// each seed starts a hundred frames further on ([D467]).
    ///
    /// [D467]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D467-what-a-composition-draws-by-chance-is-known.md
    fn wobbled(&mut self, around: &Around<'_, '_>, id: Id, frame: f64) -> Result<Val, Refusal> {
        const LONG: f64 = 100.0;
        self.moving = true;
        let mut number = |name: &str| self.operand(around, id, name, frame);
        let along = number("Speed")? * frame / LONG + number("RandomSeed")?;
        let far = number("Strength")? * wobble(along, number("Wobble")?);
        Ok(Val::Number(number("Value")? + far))
    }

    /// What the modifier `id` gives at `frame`, which does a sum with two
    /// numbers, each at a frame of its own.
    fn calculated(&mut self, around: &Around<'_, '_>, id: Id, frame: f64) -> Result<Val, Refusal> {
        let operation = Operation::numbered(self.operand(around, id, "Operator", frame)?)?;
        let mut sides = [0.0; 2];
        for (side, name) in sides.iter_mut().zip(["FirstOperand", "SecondOperand"]) {
            let scale = self.operand(around, id, &format!("{name}TimeScale"), frame)?;
            let offset = self.operand(around, id, &format!("{name}TimeOffset"), frame)?;
            *side = self.operand(around, id, name, frame * scale + offset)?;
        }
        Ok(Val::Number(operation.of(sides)))
    }

    /// The width or height, by its `axis`, of the picture `id` gives at
    /// `frame`, as the lowering takes it.
    fn side(
        &mut self,
        around: &Around<'_, '_>,
        id: Id,
        axis: usize,
        frame: f64,
    ) -> Result<f64, Refusal> {
        let graph = around.graph;
        let mut id = id;
        for _ in 0..DEEPEST {
            self.step()?;
            let tool = graph.tool(id);
            let kind = tool.kind.as_str();
            let unknown = || Refusal::new(format!("that reads the size of a `{kind}`"));
            if graph.group(id).is_some() {
                id = graph.shown_by(id).ok_or_else(unknown)?.tool;
                continue;
            }
            let stated = match kind {
                "Loader" | "MediaIn" => return Ok(around.frame[axis]),
                _ if tool.off => None,
                "BetterResize" => Some(["Width", "Height"]),
                "Crop" => Some(["XSize", "YSize"]),
                _ if CREATORS.contains(&kind) || kind == "Renderer3D" => {
                    let frames = states(around, id, "UseFrameFormatSettings").is_some() && {
                        let own = self.place(id, "UseFrameFormatSettings");
                        self.value(around, own, frame)? != Val::Number(0.0)
                    };
                    if frames {
                        return Ok(around.frame[axis]);
                    }
                    Some(["Width", "Height"])
                }
                _ if RESIZING.contains(&kind) => return Err(unknown()),
                _ => None,
            };
            if let Some(name) = stated.map(|sides| sides[axis])
                && states(around, id, name).is_some()
            {
                let at = self.place(id, name);
                return match self.value(around, at, frame)? {
                    Val::Number(side) if side.is_finite() => Ok(side.round().max(1.0)),
                    _ => Err(unknown()),
                };
            }
            // Every other tool gives a picture of the size it takes.
            let linked = pictures(kind).find_map(|name| match graph.source(id, name) {
                Source::Tool(port) => Some(port.tool),
                _ => None,
            });
            match linked {
                Some(next) => id = next,
                None if pictures(kind).any(|name| graph.publishes(id, name)) => {
                    return Ok(around.frame[axis]);
                }
                None => return Err(unknown()),
            }
        }
        Err(Refusal::new(
            "that reads the size of tools wired in a circle",
        ))
    }

    /// What the expression at `at` gives over all frames, as `wants` takes
    /// it, and how far its keys are from that at most.
    fn compute(
        &mut self,
        around: &Around<'_, '_>,
        at: usize,
        wants: Wants,
    ) -> Result<(Computed, Vec<f64>), Refusal> {
        let clock = around.clock;
        if wants == Wants::Other {
            return Err(Refusal::new("for what is no number, point or text"));
        }
        self.moving = false;
        self.value(around, at, clock.start)?;
        // A text is that of its frame.
        let looks = match wants {
            Wants::Text | Wants::Words => 1,
            _ => clock.looks,
        };
        let looks = f64::from(looks);
        let count = match self.moving {
            true => (clock.end - clock.start).ceil().max(1.0) * looks,
            false => 1.0,
        };
        if count > MAX_FRAMES as f64 {
            return Err(Refusal::new(format!("over more than {MAX_FRAMES} frames")));
        }
        self.left.frames = self
            .left
            .frames
            .checked_sub(count as usize)
            .ok_or_else(spent)?;
        let mut sides: [Vec<f64>; 2] = [Vec::new(), Vec::new()];
        let mut texts: Vec<(f64, Rc<str>)> = Vec::new();
        let mut letters = 0;
        for i in 0..count as usize {
            let frame = clock.start + i as f64 / looks;
            let numbers = match (wants, self.value(around, at, frame)?) {
                (Wants::Number, Val::Number(n)) => [n, 0.0],
                (Wants::Point, Val::Point(point)) => point,
                (Wants::Text | Wants::Words, Val::Text(text)) => {
                    if texts.last().is_some_and(|(_, last)| *last == text) {
                        continue;
                    }
                    letters += text.len();
                    if letters > MAX_LETTERS {
                        return Err(Refusal::new(format!(
                            "that gives more than {MAX_LETTERS} bytes of texts"
                        )));
                    }
                    if wants == Wants::Text && !texts.is_empty() {
                        return Err(Refusal::new("that gives a text that changes"));
                    }
                    texts.push((frame, text));
                    continue;
                }
                (_, value) => {
                    return Err(Refusal::new(match value {
                        Val::Number(_) => "that gives a number where none belongs",
                        Val::Truth(_) => "that gives true or false",
                        Val::Text(_) => "that gives a text where none belongs",
                        Val::Point(_) => "that gives a point where none belongs",
                    }));
                }
            };
            for (side, n) in sides.iter_mut().zip(numbers) {
                if !n.is_finite() {
                    return Err(Refusal::new("that gives what is no number"));
                }
                side.push(n);
            }
        }
        if !texts.is_empty() {
            return Ok((Computed::Text(texts), Vec::new()));
        }
        let close = CLOSE / around.frame[0].max(around.frame[1]);
        let [x, y] = sides.map(|side| Channel::looked_at(clock.start, clock.looks, &side, close));
        Ok(match wants {
            Wants::Point => (Computed::Point([x.0, y.0]), vec![x.1, y.1]),
            _ => (Computed::Number(x.0), vec![x.1]),
        })
    }
}

fn spent() -> Refusal {
    Refusal::new("past what one file may compute")
}

/// The value `value` is to an expression.
fn held(value: &Value) -> Option<Val> {
    Some(match value {
        Value::Number(n) => Val::Number(*n),
        Value::Text(text) | Value::Choice(text) => Val::Text(text.as_str().into()),
        Value::Styled(styled) => Val::Text(styled.text.as_deref()?.into()),
        Value::Point(point) => match point.as_slice() {
            [x, y, ..] => Val::Point([*x, *y]),
            _ => return None,
        },
        Value::Gradient(_) | Value::Polyline(_) | Value::Other(_) => return None,
    })
}

/// The input called `name` that `id` has a value for: its own, one added to
/// it, one it publishes of a tool in it, or one known as by default.
fn states(around: &Around<'_, '_>, id: Id, name: &str) -> Option<(Id, String)> {
    let graph = around.graph;
    if let Some(group) = graph.group(id)
        && let Some(published) = group.published.iter().find(|p| p.id == name)
    {
        return graph.behind(id, &published.tool, &published.input);
    }
    let given = run(&graph.tool(id).kind, name).is_some();
    let own = given || graph.input(id, name).is_some() || usual(around, id, name).is_some();
    own.then(|| (id, name.to_owned()))
}

/// What the input `name` of `id` is when the file does not state it: what
/// the control added to the tool says, else what the lowering takes.
fn usual(around: &Around<'_, '_>, id: Id, name: &str) -> Option<Val> {
    let tool = around.graph.tool(id);
    if let Some(control) = tool.controls.iter().find(|control| control.name == name) {
        return control.default.as_ref().and_then(held);
    }
    let middle = Val::Point([0.5, 0.5]);
    if tool.kind == EXPRESSION {
        return Some(match numbered(name)? {
            'p' => Val::Point([0.0, 0.0]),
            's' => Val::Text("".into()),
            _ => Val::Number(0.0),
        });
    }
    Some(match (tool.kind.as_str(), name) {
        ("Transform" | "Merge" | "TextPlus", "Center") | ("Transform", "Pivot") => middle,
        // A shape's place is from the middle of the picture.
        ("sText", "Center") => Val::Point([0.0, 0.0]),
        ("RectangleMask" | "EllipseMask" | "PolylineMask", "Center") => middle,
        ("RectangleMask" | "EllipseMask", "Width" | "Height") => Val::Number(0.5),
        ("RectangleMask" | "EllipseMask", "Angle") => Val::Number(0.0),
        ("BrightnessContrast", "Gain") => Val::Number(1.0),
        ("Transform" | "Merge", "Size") => Val::Number(1.0),
        ("Transform" | "Merge", "Angle") => Val::Number(0.0),
        ("Transform", "XSize" | "YSize" | "Aspect") => Val::Number(1.0),
        ("Merge", "Blend") => Val::Number(1.0),
        ("TextPlus" | "sText", "LineSpacing" | "CharacterSpacing") => Val::Number(1.0),
        ("XYPath", "X" | "Y") => Val::Number(0.5),
        ("sTransform" | "sDuplicate", "XSize" | "YSize") => Val::Number(1.0),
        (
            "sTransform" | "sDuplicate",
            "XOffset" | "YOffset" | "ZRotation" | "XPivot" | "YPivot" | "TimeOffset",
        ) => Val::Number(0.0),
        ("LUTLookup", "Source") => Val::Text("Duration".into()),
        ("LUTLookup", "Curve" | "EaseIn" | "EaseOut") => Val::Text("Linear".into()),
        ("LUTLookup", "Scale" | "TimeScale")
        | ("Calculation", "FirstOperandTimeScale" | "SecondOperandTimeScale") => Val::Number(1.0),
        ("PerturbNumber", "Strength" | "Speed" | "Wobble") => Val::Number(1.0),
        ("LUTLookup", "Input" | "Offset" | "TimeOffset" | "Invert")
        | ("PerturbNumber", "Value" | "RandomSeed")
        | (
            "Calculation",
            "FirstOperand"
            | "SecondOperand"
            | "Operator"
            | "FirstOperandTimeOffset"
            | "SecondOperandTimeOffset",
        ) => Val::Number(0.0),
        ("Background" | "TextPlus" | "sText" | "sRender" | "Renderer3D", "Width") => {
            Val::Number(around.frame[0])
        }
        ("Background" | "TextPlus" | "sText" | "sRender" | "Renderer3D", "Height") => {
            Val::Number(around.frame[1])
        }
        ("Background", "TopLeftRed" | "TopLeftGreen" | "TopLeftBlue") => Val::Number(0.0),
        ("Background", "TopLeftAlpha") => Val::Number(1.0),
        ("sEllipse" | "sRectangle", "Width" | "Height") => Val::Number(0.5),
        ("sEllipse" | "sRectangle" | "sNGon" | "sStar", part) => match part {
            "Red" | "Green" | "Blue" | "Alpha" => Val::Number(1.0),
            "Translate.X" | "Translate.Y" | "Angle" => Val::Number(0.0),
            _ => return None,
        },
        _ => return None,
    })
}

/// The number the composition's setting at `path` is.
fn setting(around: &Around<'_, '_>, path: &[String]) -> Option<f64> {
    let path: Vec<&str> = path.iter().map(String::as_str).collect();
    let [start, end] = [around.clock.start, around.clock.end - 1.0];
    Some(match path.as_slice() {
        ["GlobalStart"] => start,
        ["GlobalEnd"] => end,
        ["RenderStart"] => around.range[0],
        ["RenderEnd"] => around.range[1],
        ["GetPrefs", "Comp", "FrameFormat", "Rate"] => around.clock.rate,
        ["GetPrefs", "Comp", "FrameFormat", "Width"] => around.frame[0],
        ["GetPrefs", "Comp", "FrameFormat", "Height"] => around.frame[1],
        _ => return None,
    })
}

impl Lowering<'_> {
    /// The kind of the modifier that computes the input `name` of `id`,
    /// where it is wired to one that is run and has no expression.
    pub(super) fn modified(&self, id: Id, name: &str) -> Option<&'static str> {
        if self.graph.input(id, name)?.expression.is_some() {
            return None;
        }
        let Source::Tool(port) = self.graph.source(id, name) else {
            return None;
        };
        run(&self.graph.tool(port.tool).kind, &port.output)
    }

    /// What the expression on the input `name` of `id`, or the modifier it is
    /// wired to, gives, as `wants` takes it. `None` where it has neither; the
    /// refusal of one that is not evaluated.
    pub(super) fn computed(
        &mut self,
        id: Id,
        name: &str,
        wants: Wants,
    ) -> Option<Result<Computed, Refusal>> {
        let source = self.graph.input(id, name)?.expression.clone();
        if source.is_none() {
            self.modified(id, name)?;
        }
        let at = self.formulas.place(id, name);
        if let Some(computed) = &self.formulas.places[at].computed {
            return Some(computed.clone());
        }
        let around = Around {
            graph: &self.graph,
            clock: self.clock,
            frame: self.frame,
            range: self.range,
            sizes: &self.sizes,
        };
        let made = self.formulas.compute(&around, at, wants);
        if let Some(source) = source {
            self.evaluated_at(id, name, source, &made);
        }
        let made = made.map(|(computed, _)| computed);
        self.formulas.places[at].computed = Some(made.clone());
        Some(made)
    }

    /// Reports what the expression `source` on the input `name` of `id`
    /// became: `made`.
    fn evaluated_at(
        &mut self,
        id: Id,
        name: &str,
        source: String,
        made: &Result<(Computed, Vec<f64>), Refusal>,
    ) {
        let frames = (self.clock.end - self.clock.start).ceil() as usize;
        let (frames, outcome) = match made {
            Ok((computed, max_error)) => {
                let keys = match computed {
                    Computed::Number(channel) => channel.keys().count(),
                    Computed::Point(sides) => sides.iter().map(|side| side.keys().count()).sum(),
                    Computed::Text(texts) if texts.len() > 1 => texts.len(),
                    Computed::Text(_) => 0,
                };
                let baked = Outcome::Baked {
                    approximate: false,
                    keys_before: 0,
                    keys,
                    max_error: max_error.clone(),
                };
                (if keys > 0 { frames } else { 1 }, baked)
            }
            Err(Refusal(why)) => {
                let why = why.as_ref().to_owned();
                (0, Outcome::NotBaked { why })
            }
        };
        let report = ExpressionReport {
            at: format!("{}/{name}", self.path(id)),
            source,
            engine: ENGINE.to_owned(),
            frames,
            outcome,
        };
        self.evaluated.push((id, report));
    }

    /// The size of the picture `id` gives, without making it; the frame's
    /// where that is not known.
    pub(super) fn size_of(&mut self, id: Id) -> [f64; 2] {
        let around = Around {
            graph: &self.graph,
            clock: self.clock,
            frame: self.frame,
            range: self.range,
            sizes: &self.sizes,
        };
        let start = self.clock.start;
        let mut size = self.frame;
        for (axis, side) in size.iter_mut().enumerate() {
            if let Ok(known) = self.formulas.side(&around, id, axis, start) {
                *side = known.clamp(1.0, LARGEST);
            }
        }
        size
    }

    /// The input that alone sets the input `name` of `id`: itself, or the
    /// one its expression or its wire names, however far that goes. `None`
    /// where an expression computes it in some other way.
    pub(super) fn set_by(&mut self, id: Id, name: &str) -> Option<(Id, String)> {
        let around = Around {
            graph: &self.graph,
            clock: self.clock,
            frame: self.frame,
            range: self.range,
            sizes: &self.sizes,
        };
        let first = self.formulas.place(id, name);
        let evaluated = !matches!(self.formulas.places[first].computed, Some(Err(_)));
        let mut at = first;
        for _ in 0..MAX_READS {
            let spring = self.formulas.from(&around, at);
            let place = &self.formulas.places[at];
            let next = match &*spring {
                Spring::Formula(formula, targets) if evaluated => {
                    match (formula.only(), targets.as_slice()) {
                        (Some(_), [Target::Input(next, Part::Whole)]) => *next,
                        _ => return None,
                    }
                }
                // A published input that is wired sets what it is wired to.
                Spring::Same(next) if !self.slots.sets(&(place.id, place.name.clone())) => *next,
                _ => break,
            };
            at = next;
        }
        let place = &self.formulas.places[at];
        Some((place.id, place.name.clone()))
    }
}

/// What the report calls what evaluates these expressions, where an `.aep`
/// file's name their engine.
const ENGINE: &str = "one-line";

#[cfg(test)]
#[path = "../../../tests/unit/nodes/layers/computed.rs"]
mod tests;
