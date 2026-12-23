//! What sets a parameter from outside: links, controls and the behaviours
//! that have a closed form ([D382]). They are worked out here into the keys
//! a scene has, so that every number the mapping asks for already moves as
//! they make it.
//!
//! Several may set one parameter. The first in the file is applied last, over
//! what the others made: that is how the files at hand read that put a link
//! that adds before one that replaces.
//!
//! [D382]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D382-links-controls-and-behaviours-of-a-motn-become-keys.md

use std::collections::HashMap;
use std::f64::consts::TAU;
use std::fmt::Write as _;

use super::Lowering;
use crate::channel::{Channel, Clock};
use crate::model::{Child, Expression};
use crate::motn::model::{Extra, Kind, Node, Param, Project, Target, Text, WidgetKind};

/// How many parameters may set one another in a row.
pub(super) const DEEPEST: usize = 64;
/// How far a sampled value may be from its keys, as a share of how far it
/// goes, or of 1 where it goes less far.
const CLOSE: f64 = 1e-4;

/// How far a value worked out may be from the stored one, as a share of
/// either, or of 1 where they are smaller.
const SAME: f64 = 1e-3;

/// The object a behaviour changes, where that is not the one it is on.
const AFFECTED: [u64; 1] = [199];

/// What the behaviours with no parameter of their own choosing change.
const OPACITY: [u64; 3] = [1, 200, 202];
pub(super) const POSITION: [u64; 3] = [1, 100, 101];
const TURN: [u64; 4] = [1, 100, 109, 3];

/// The parameters of a control: its state, and the states it keeps values
/// for.
const STATE: [u64; 2] = [2, 100];
const STATES: [u64; 2] = [2, 101];
/// The parameters of a rig behaviour: the control, and the value for each
/// of its states.
const CONTROL: [u64; 1] = [200];
const KEPT: [u64; 1] = [202];

/// The parameters of a link: how its value is applied, where it comes from,
/// what that is multiplied by, how much of it counts, whether it is bounded,
/// and which size it is, if it is one.
pub(super) const APPLIED: [u64; 1] = [200];
pub(super) const SOURCE: [u64; 1] = [201];
pub(super) const FACTOR: [u64; 1] = [204];
pub(super) const MIX: [u64; 1] = [207];
pub(super) const BOUNDED: [u64; 1] = [209];
pub(super) const SIZE_OF: [u64; 1] = [213];
const MORE: [[u64; 1]; 2] = [[214], [215]];
/// The bounds a file states where nobody set any. Of a place they are a
/// hundred frames away; the values stored beside other links go past them.
pub(super) const UNBOUNDED: [f64; 2] = [-100.0, 100.0];
/// How many px of a size, or of a round corner, a link counts as 1.
const SIZE_UNIT: f64 = 1000.0;

/// The first of a number's prefixes that lead into another object: its
/// filters, its behaviours.
const INTO: [u64; 2] = [3, 4];

/// What a parameter follows that is known only once a text is laid out: an
/// expression that measures it.
#[derive(Debug, Clone)]
pub(super) struct Measured {
    /// The expression, a number in the file's own unit.
    pub(super) js: String,
    /// The behaviours it stands for, by their places.
    pub(super) by: Vec<usize>,
}

/// The layer of the object at `place`, in an expression: which it is in its
/// composition is known once all are made.
pub(super) fn layer_of(place: usize) -> String {
    format!("{LAYER}{place}{LAYER}")
}

/// What is around the place of an object in an expression; no name of a
/// file holds it.
pub(super) const LAYER: char = '\u{1}';

/// A parameter of the file: the place of its object, and the numbers that
/// lead to it.
pub(super) type Key = (usize, Vec<u64>);

/// What sets the parameters of each object, by its place.
pub(super) struct Drivers<'p>(HashMap<usize, Vec<Driver<'p>>>);

struct Driver<'p> {
    /// What it sets: a parameter, or several under one.
    path: Vec<u64>,
    behavior: &'p Node,
}

impl<'p> Drivers<'p> {
    pub(super) fn new(
        file: &'p Project,
        by_id: &HashMap<u64, &'p Node>,
        above: &[Option<&'p Node>],
    ) -> Drivers<'p> {
        let mut found: HashMap<usize, Vec<Driver<'p>>> = HashMap::new();
        for on in file.all() {
            for behavior in on.behaviors.iter().filter(|behavior| behavior.enabled) {
                let path = match (&behavior.extra, &behavior.kind) {
                    (Extra::Target(target), _) => target.channel.clone(),
                    (_, Kind::Fade) => OPACITY.to_vec(),
                    (_, Kind::Spin) => TURN.to_vec(),
                    (_, Kind::MotionPath | Kind::AlignTo) => POSITION.to_vec(),
                    _ => continue,
                };
                let stated = behavior
                    .param(&AFFECTED)
                    .and_then(|param| param.value.as_ref()?.fixed())
                    .and_then(|id| by_id.get(&(id as u64)).copied());
                let object = stated.unwrap_or(on);
                let (object, path) = resolved(object, path, by_id, above);
                found
                    .entry(object.place)
                    .or_default()
                    .push(Driver { path, behavior });
            }
        }
        Drivers(found)
    }

    /// Those that set the parameter of the object at `place` that `path`
    /// leads to, in the file's order, each with the part of what it sets
    /// that this is.
    pub(super) fn of(&self, place: usize, path: &[u64]) -> Vec<(&'p Node, Vec<u64>)> {
        let drivers = self.0.get(&place).into_iter().flatten();
        drivers
            .filter_map(|driver| {
                let part = path.strip_prefix(driver.path.as_slice())?;
                Some((driver.behavior, part.to_vec()))
            })
            .collect()
    }
}

/// The control of a rig behaviour.
struct Rigged {
    kind: WidgetKind,
    state: Channel,
    /// The states it keeps values for, in order, each with the number that
    /// is kept under.
    states: Vec<(f64, u64)>,
}

/// What a link counts a parameter in.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Unit {
    /// Parts of so many px.
    Parts(f64),
    /// The number the file has.
    Own,
    /// A length no file at hand tells the unit of.
    Unknown,
}

/// The object and the parameter of it that `path`, from `object`, leads to:
/// a filter or a behaviour is reached through the object it is on.
pub(super) fn resolved<'p>(
    object: &'p Node,
    path: Vec<u64>,
    by_id: &HashMap<u64, &'p Node>,
    above: &[Option<&'p Node>],
) -> (&'p Node, Vec<u64>) {
    if let [into, id, rest @ ..] = path.as_slice()
        && INTO.contains(into)
        && let Some(inner) = by_id.get(id)
        && above[inner.place].is_some_and(|on| on.place == object.place)
    {
        return (inner, rest.to_vec());
    }
    (object, path)
}

/// What a parameter is where its object does not state it.
fn unstated(path: &[u64]) -> Option<f64> {
    match path {
        [1, 100, 101 | 107 | 109, _] => Some(0.0),
        [1, 100, 105, _] | [1, 200, 202] => Some(1.0),
        [2, 100] => Some(0.0),
        _ => None,
    }
}

/// `a` and `b` added.
fn sum(lowering: &mut Lowering<'_>, a: &Channel, b: &Channel) -> Channel {
    match (a.still(), b.still()) {
        (Some(a), _) => b.scaled(1.0, a),
        (_, Some(b)) => a.scaled(1.0, b),
        _ => lowering.mapped(&[a, b], |_, v| v[0] + v[1]),
    }
}

/// `a` times `b`.
fn product(lowering: &mut Lowering<'_>, a: &Channel, b: &Channel) -> Channel {
    match (a.still(), b.still()) {
        (Some(a), _) => b.scaled(a, 0.0),
        (_, Some(b)) => a.scaled(b, 0.0),
        _ => lowering.mapped(&[a, b], |_, v| v[0] * v[1]),
    }
}

impl<'p> Lowering<'p> {
    /// What `make` makes of `channels` at every frame.
    fn mapped(&mut self, channels: &[&Channel], make: impl Fn(f64, &[f64]) -> f64) -> Channel {
        let at = |frame: f64| {
            let values: Vec<f64> = channels.iter().map(|channel| channel.at(frame)).collect();
            Some(make(frame, &values)).filter(|value| value.is_finite())
        };
        let count = self.clock.end.ceil() as usize + 1;
        if count > self.budget.0 {
            self.note_file("behaviours past what one file may take to work out (as at its start)");
            return Channel::Still(at(0.0).unwrap_or(0.0));
        }
        self.budget.0 -= count;
        let mut last = 0.0;
        let values: Vec<f64> = (0..count)
            .map(|frame| {
                last = at(frame as f64).unwrap_or(last);
                last
            })
            .collect();
        Channel::sampled(0.0, &values, CLOSE).0
    }

    /// The parameter of `node` that `path` leads to as what sets it makes
    /// it, from `base`, the value it has by itself.
    pub(super) fn driven(&mut self, node: &'p Node, path: &[u64], base: Channel) -> Channel {
        let drivers = self.drivers.of(node.place, path);
        if drivers.is_empty() {
            return base;
        }
        let key: Key = (node.place, path.to_vec());
        if let Some(known) = self.known.get(&key) {
            return known.clone();
        }
        if self.following.len() >= DEEPEST || !self.following.insert(key.clone()) {
            self.note(
                node,
                "a parameter that sets itself, through others (its own value)",
            );
            return base;
        }
        let mut value = base;
        let mut measured = None;
        let alone = drivers.len() == 1;
        for (behavior, part) in drivers.into_iter().rev() {
            if behavior.kind == Kind::Link
                && let Some(found) = self.measured_by(behavior, &part, path, &value)
            {
                measured = Some(found);
                self.follows_link(behavior, node, path);
                continue;
            }
            let made = match behavior.kind {
                Kind::RigBehavior => self.rigged(behavior, &part),
                Kind::Link => self.linked(behavior, &part, path, &value),
                _ => self.moved(behavior, &part, &value),
            };
            if let Some(made) = made {
                self.used.insert(behavior.place);
                if let Some(why) = self.doubted(node, behavior, &part, path, alone)
                    && !self.agree(behavior, &value, &made)
                {
                    self.note(node, why);
                    continue;
                }
                if behavior.kind == Kind::Link {
                    self.follows_link(behavior, node, path);
                }
                value = self.while_on(node, behavior, &value, made);
                measured = None;
            }
        }
        self.following.remove(&key);
        if let Some(measured) = measured {
            self.measured.insert(key.clone(), measured);
        }
        self.known.insert(key, value.clone());
        value
    }

    /// What the report says where the value of the parameter `path` of `node`
    /// is kept because `behavior` makes another of it; none where what that
    /// makes is taken, whatever the file stores.
    ///
    /// Sliders and links between units are read from few files, not all of
    /// which agree with the reading.
    fn doubted(
        &mut self,
        node: &'p Node,
        behavior: &'p Node,
        part: &[u64],
        path: &[u64],
        alone: bool,
    ) -> Option<String> {
        let stored = match &node.extra {
            Extra::Text(text) => style_param(text, path)
                .and_then(|(style, inner)| crate::motn::model::find(&style.params, inner)),
            _ => None,
        };
        stored.or_else(|| node.param(path))?.value.as_ref()?;
        if behavior.kind == Kind::RigBehavior {
            let id = self.fixed(behavior, &CONTROL, 0.0);
            let control = self.by_id.get(&(id as u64)).copied()?;
            let slides = matches!(&control.extra, Extra::Widget(widget)
                if widget.kind == WidgetKind::Slider);
            return slides.then(|| {
                format!(
                    "what the slider `{}` sets, whose states give another value than the file \
                     stores (the stored one)",
                    control.name
                )
            });
        }
        // Only a link that alone replaces the value stores what it made.
        if behavior.kind != Kind::Link
            || !alone
            || self.fixed(behavior, &SIZE_OF, 0.0) != 0.0
            || self.fixed(behavior, &APPLIED, 2.0) != 2.0
            || self.number(behavior, &MIX, 1.0).still() != Some(1.0)
        {
            return None;
        }
        let Extra::Target(link) = &behavior.extra else {
            return None;
        };
        let id = self.fixed(behavior, &SOURCE, 0.0);
        let source = self.by_id.get(&(id as u64)).copied()?;
        let [from, to] = self.units(link, source, part, path)?;
        (from != to).then(|| {
            format!(
                "what the link `{}` sets, which gives another value than the file stores (the \
                 stored one)",
                behavior.name
            )
        })
    }

    /// Whether what `behavior` made is `stored` at every frame. A link that
    /// moves cannot be told from the one value the file stores, and is taken.
    fn agree(&self, behavior: &Node, stored: &Channel, made: &Channel) -> bool {
        let near = |frame: f64| {
            let [stored, made] = [stored.at(frame), made.at(frame)];
            (stored - made).abs() <= SAME * stored.abs().max(made.abs()).max(1.0)
        };
        match (stored.still(), made.still()) {
            (Some(_), Some(_)) => near(0.0),
            _ if behavior.kind == Kind::Link => true,
            _ => (0..=self.clock.end.ceil() as usize).all(|frame| near(frame as f64)),
        }
    }

    /// `made` while `behavior`, which sets a parameter of `node`, is on, and
    /// `base` before and after. What goes on from it stays as it ended.
    fn while_on(
        &mut self,
        node: &'p Node,
        behavior: &'p Node,
        base: &Channel,
        made: Channel,
    ) -> Channel {
        if !matches!(
            behavior.kind,
            Kind::RigBehavior | Kind::Link | Kind::Oscillate
        ) {
            return made;
        }
        let Some([first, last]) = self.on(behavior) else {
            return made;
        };
        let shown = self.on(node).unwrap_or([0.0, self.clock.end - 1.0]);
        let half = 0.5;
        if first <= shown[0].max(0.0) + half && last >= shown[1].min(self.clock.end - 1.0) - half {
            return made;
        }
        self.mapped(&[base, &made], move |frame, v| {
            v[usize::from(frame >= first - half && frame <= last + half)]
        })
    }

    /// The first and the last frame of `node`, where it has a time of its
    /// own.
    fn on(&self, node: &Node) -> Option<[f64; 2]> {
        let timing = node.timing.filter(|timing| timing.last >= timing.start)?;
        Some([timing.start, timing.last].map(|time| time * self.clock.rate))
    }

    // --- controls --------------------------------------------------------

    /// The control of `behavior` and the states that keeps values for.
    fn states(&mut self, behavior: &'p Node) -> Option<Rigged> {
        let id = self.fixed(behavior, &CONTROL, 0.0);
        let control = self.by_id.get(&(id as u64)).copied()?;
        let Extra::Widget(widget) = &control.extra else {
            return None;
        };
        let state = self.number(control, &STATE, 0.0);
        let kept = behavior.param(&KEPT)?;
        let states = control.param(&STATES)?;
        let mut found: Vec<(f64, u64)> = states
            .params
            .iter()
            .filter(|state| kept.at(&[state.id]).is_some())
            .map(|state| {
                let at = state.at(&[1]).and_then(|param| param.value.as_ref());
                (at.and_then(|track| track.fixed()).unwrap_or(0.0), state.id)
            })
            .collect();
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        (!found.is_empty()).then_some(Rigged {
            kind: widget.kind,
            state,
            states: found,
        })
    }

    /// The value of `part` of what `behavior` sets, as its control is.
    fn rigged(&mut self, behavior: &'p Node, part: &[u64]) -> Option<Channel> {
        let Rigged {
            kind,
            state,
            states,
        } = self.states(behavior)?;
        let mut kept = Vec::with_capacity(states.len());
        for (at, id) in &states {
            let path: Vec<u64> = KEPT.iter().chain([id]).chain(part).copied().collect();
            behavior.param(&path)?;
            kept.push((*at, self.number(behavior, &path, 0.0)));
        }
        // A slider goes from one state to the next, the others change at
        // once.
        let slides = !matches!(kind, WidgetKind::Checkbox | WidgetKind::Menu);
        let between = move |places: &[f64], state: f64| -> (usize, usize, f64) {
            let after = places.partition_point(|at| *at <= state);
            let from = after.saturating_sub(1);
            let to = after.min(places.len() - 1);
            let share = match places[to] > places[from] {
                true => ((state - places[from]) / (places[to] - places[from])).clamp(0.0, 1.0),
                false => 0.0,
            };
            match slides {
                true => (from, to, share),
                false => (from, from, 0.0),
            }
        };
        let places: Vec<f64> = kept.iter().map(|(at, _)| *at).collect();
        if let Some(state) = state.still() {
            let (from, to, share) = between(&places, state);
            let (from, to) = (&kept[from].1, &kept[to].1);
            if share == 0.0 {
                return Some(from.clone());
            }
            let (from, to) = (from.scaled(1.0 - share, 0.0), to.scaled(share, 0.0));
            return Some(sum(self, &from, &to));
        }
        let channels: Vec<&Channel> = std::iter::once(&state)
            .chain(kept.iter().map(|(_, value)| value))
            .collect();
        Some(self.mapped(&channels, |_, v| {
            let (from, to, share) = between(&places, v[0]);
            v[1 + from] + (v[1 + to] - v[1 + from]) * share
        }))
    }

    /// The parameter that is a text, such as the name of a font, at `path`
    /// of `node`: the one a control chose, where one does.
    pub(super) fn chosen(&mut self, node: &'p Node, path: &[u64]) -> Option<&'p Param> {
        let (behavior, part) = self.drivers.of(node.place, path).into_iter().next()?;
        if behavior.kind != Kind::RigBehavior || !part.is_empty() {
            return None;
        }
        let Rigged { state, states, .. } = self.states(behavior)?;
        let state = state.at(0.0);
        let after = states.partition_point(|(at, _)| *at <= state);
        let (_, id) = states.get(after.saturating_sub(1))?;
        let found = behavior.param(&[KEPT[0], *id])?;
        found.text.as_ref()?;
        self.used.insert(behavior.place);
        Some(found)
    }

    // --- links -----------------------------------------------------------

    /// What `behavior`, a link, makes of `base`, the value of the parameter
    /// `path` of its object, which is the `part` of what the link sets.
    fn linked(
        &mut self,
        behavior: &'p Node,
        part: &[u64],
        path: &[u64],
        base: &Channel,
    ) -> Option<Channel> {
        let Extra::Target(link) = &behavior.extra else {
            return None;
        };
        let id = self.fixed(behavior, &SOURCE, 0.0);
        let source = self.by_id.get(&(id as u64)).copied()?;
        let factor = self.number(behavior, &FACTOR, 1.0);
        let mode = self.fixed(behavior, &APPLIED, 2.0);
        let mix = self.number(behavior, &MIX, 1.0);
        if mix.still() == Some(0.0) {
            return Some(base.clone());
        }
        let size = self.fixed(behavior, &SIZE_OF, 0.0);
        let [from, to] = match size == 0.0 {
            true => self.units(link, source, part, path)?,
            false if self.unit(path) == Unit::Own || mode == 1.0 => return None,
            false => [1.0; 2],
        };
        let share = to / from;
        let value = match size == 0.0 {
            true => self.linked_value(behavior, link, source, part, path)?,
            false => {
                // Of a size, the first side of what it sets is its width.
                let up = match size {
                    1.0 => part.first().is_some_and(|side| *side == 2),
                    2.0 => false,
                    3.0 => true,
                    _ => return None,
                };
                let more = self.number(behavior, &MORE[usize::from(up)], 0.0);
                let size = self.size_of(source, up)?;
                sum(self, &size, &more)
            }
        };
        let value = product(self, &value, &factor);
        let value = match share == 1.0 {
            true => value,
            false => value.scaled(share, 0.0),
        };
        let made = match mode {
            0.0 => sum(self, base, &value),
            1.0 => product(self, base, &value),
            2.0 => value,
            _ => return None,
        };
        if mix.still() == Some(1.0) {
            return Some(made);
        }
        Some(self.mapped(&[base, &made, &mix], |_, v| v[0] + (v[1] - v[0]) * v[2]))
    }

    /// What a link counts the parameter at `path` in: places in the frame's
    /// width and height, sizes in thousands of px. The values files store
    /// beside such links agree to the last digit, and links that multiply a
    /// place by an opacity of 1 have the factor 1/3840 in a frame that wide,
    /// those of a size 1/1000.
    fn unit(&self, path: &[u64]) -> Unit {
        match path {
            [1, 100, 101 | 107, 1] => Unit::Parts(self.frame[0]),
            [1, 100, 101 | 107, 2] => Unit::Parts(self.frame[1]),
            [2, 353, 160, 1 | 2] | [2, 353, 144] => Unit::Parts(SIZE_UNIT),
            // A place in depth; softness, how wide a line is; the
            // sides of a box or a picture; what letters measure.
            [1, 100, 101 | 107, 3]
            | [2, 353, 102]
            | [2, 353, 108, 105]
            | [2, 302 | 303 | 313 | 314 | 323..=326]
            | [5, _, 3 | 6]
            | [5, _, 30, 36]
            | [5, _, 21, 27 | 75, ..] => Unit::Unknown,
            _ => Unit::Own,
        }
    }

    /// How many px what `link` takes from `source` for `part` of the
    /// parameter `path` is counted in, and how many `path` is; 1 where they
    /// are counted alike, none where that is not known.
    fn units(
        &self,
        link: &'p Target,
        source: &'p Node,
        part: &[u64],
        path: &[u64],
    ) -> Option<[f64; 2]> {
        let side = part.first().or(path.last())?;
        let taken = link.parts.iter().find(|taken| taken.to == *side)?;
        let (_, from) = resolved(source, taken.source.clone(), &self.by_id, &self.above);
        let inner = |path: &[u64]| match path {
            [5, _, rest @ ..] => rest.to_vec(),
            _ => path.to_vec(),
        };
        match (self.unit(&from), self.unit(path)) {
            (Unit::Unknown, Unit::Unknown) if inner(&from) == inner(path) => Some([1.0; 2]),
            (Unit::Unknown, _) | (_, Unit::Unknown) => None,
            (from, to) => Some([from, to].map(|unit| match unit {
                Unit::Parts(px) => px,
                _ => 1.0,
            })),
        }
    }

    /// The parameter of `source` that `link`, of `behavior`, takes for
    /// `part` of what it sets, within its bounds and shifted.
    fn linked_value(
        &mut self,
        behavior: &'p Node,
        link: &'p Target,
        source: &'p Node,
        part: &[u64],
        path: &[u64],
    ) -> Option<Channel> {
        let side = part.first().or(path.last())?;
        let taken = link.parts.iter().find(|taken| taken.to == *side)?;
        let (from, path) = resolved(source, taken.source.clone(), &self.by_id, &self.above);
        let usual = unstated(&path);
        let stated = match &from.extra {
            Extra::Text(text) => style_param(text, &path).is_some(),
            _ => false,
        };
        if usual.is_none() && !stated && from.param(&path).is_none() {
            return None;
        }
        let mut value = match &from.extra {
            Extra::Text(text) if stated => self.styled(from, text, &path)?,
            _ => self.number(from, &path, usual.unwrap_or(0.0)),
        };
        if self.fixed(behavior, &BOUNDED, 1.0) != 0.0 {
            let bounds = [0, 1].map(|end| {
                let id = taken.bounds[end]?;
                Some(self.fixed(behavior, &[id], UNBOUNDED[end]))
            });
            if let [Some(low), Some(high)] = bounds
                && [low, high] != UNBOUNDED
                && low <= high
            {
                let [low, high] = match self.unit(&path) {
                    Unit::Parts(px) => [low * px, high * px],
                    _ => [low, high],
                };
                value = match value.still() {
                    Some(value) => Channel::Still(value.clamp(low, high)),
                    None if value.keys().all(|(_, value)| (low..=high).contains(&value)) => value,
                    None => self.mapped(&[&value], |_, v| v[0].clamp(low, high)),
                };
            }
        }
        if let Some(shift) = taken.shift {
            let shift = self.number(behavior, &[shift], 0.0);
            value = sum(self, &value, &shift);
        }
        Some(value)
    }

    /// What `behavior`, a link, makes of its `part`, the parameter `path`,
    /// whose own value is `base`, when that follows how wide a text is, or
    /// another parameter that does.
    fn measured_by(
        &mut self,
        behavior: &'p Node,
        part: &[u64],
        path: &[u64],
        base: &Channel,
    ) -> Option<Measured> {
        let Extra::Target(link) = &behavior.extra else {
            return None;
        };
        let id = self.fixed(behavior, &SOURCE, 0.0);
        let source = self.by_id.get(&(id as u64)).copied()?;
        let size = self.fixed(behavior, &SIZE_OF, 0.0);
        let units = self.units(link, source, part, path);
        let [mut counted, mut put] = [1.0; 2];
        let mut found = if size == 0.0 {
            let side = part.first().or(path.last())?;
            let taken = link.parts.iter().find(|taken| taken.to == *side)?;
            let (from, path) = resolved(source, taken.source.clone(), &self.by_id, &self.above);
            // Working it out is what tells whether it is measured.
            self.number(from, &path, 0.0);
            let mut found = self.measured.get(&(from.place, path))?.clone();
            [counted, put] = units?;
            if let Some(shift) = taken.shift {
                let shift = self.fixed(behavior, &[shift], 0.0);
                found.js = format!("({} + ({shift:?}))", found.js);
            }
            found
        } else {
            let up = size == 3.0 || size == 1.0 && part.first() == Some(&2);
            if source.kind != Kind::Text
                || self.unit(path) == Unit::Own
                || self.size_of(source, up).is_some()
            {
                return None;
            }
            let side = if up { "height" } else { "width" };
            let more = self.fixed(behavior, &MORE[usize::from(up)], 0.0);
            Measured {
                js: format!(
                    "({}.sourceRectAtTime(time, false).{side} + ({more:?}))",
                    layer_of(source.place)
                ),
                by: Vec::new(),
            }
        };
        let factor = self.fixed(behavior, &FACTOR, 1.0) * (put / counted);
        let mode = self.fixed(behavior, &APPLIED, 2.0);
        if self.number(behavior, &MIX, 1.0).still() != Some(1.0) {
            return None;
        }
        found.js = format!("{} * ({factor:?})", found.js);
        found.js = match (mode, base.still()) {
            (2.0, _) => found.js,
            (0.0, Some(base)) => format!("({base:?} + {})", found.js),
            _ => return None,
        };
        found.by.push(behavior.place);
        Some(found)
    }

    /// Has `child`, a property made of the parameters `parts` of `node`,
    /// each times a factor and plus a number, measure those that follow a
    /// text.
    pub(super) fn measure(
        &mut self,
        node: &'p Node,
        parts: &[(Vec<u64>, [f64; 2])],
        child: &mut Child,
    ) -> bool {
        let Child::Property(property) = child else {
            return false;
        };
        let mut js = String::new();
        let mut used: Vec<usize> = Vec::new();
        for (i, (path, [factor, more])) in parts.iter().enumerate() {
            if let Some(found) = self.measured.get(&(node.place, path.clone())) {
                let _ = write!(js, "v[{i}] = {} * ({factor:?}) + ({more:?}); ", found.js);
                used.extend(&found.by);
            }
        }
        if js.is_empty() {
            return false;
        }
        self.used.extend(used);
        property.expression = Some(Expression {
            text: format!("var v = value.slice(); {js}v"),
            enabled: true,
        });
        true
    }

    /// The expression that puts `node`, where a behaviour keeps it beside
    /// another object, on that one's side.
    pub(super) fn aligned(&mut self, node: &'p Node) -> Option<Expression> {
        let on = |behavior: &&&Node| behavior.enabled && behavior.kind == Kind::AlignTo;
        let behavior = node.behaviors.iter().find(|behavior| on(&behavior))?;
        let id = self.fixed(behavior, &[200], 0.0);
        let beside = self.by_id.get(&(id as u64)).copied()?;
        let own = self.fixed(behavior, &[201], 0.0);
        // The point of that object's picture, as shares of its sides.
        let [x, y] = match self.fixed(behavior, &[202], 0.0) {
            0.0 => [0.5, 0.5],
            2.0 => [0.0, 0.5],
            3.0 => [1.0, 0.5],
            4.0 => [0.5, 0.0],
            5.0 => [0.5, 1.0],
            _ => return None,
        };
        if own != 0.0 || !matches!(beside.kind, Kind::Text | Kind::Shape) {
            return None;
        }
        let [across, up] = [1, 2].map(|side| self.fixed(behavior, &[203, side], 0.0));
        self.used.insert(behavior.place);
        self.follows(beside, &super::slots::WORDS, node, &POSITION);
        self.note_file(
            "which point of an object is put beside another, which the file does not state (its \
             own place, on the middle of that side)",
        );
        // Through the composition and back would end at a group that grows
        // from nothing, whose scale has no inverse. Two objects of one group
        // are in the same space already.
        let around = |node: &Node| self.above[node.place].map(|above| above.place);
        let place = if around(node) == around(beside) {
            "var t = s.transform, k = t.scale, q = t.rotation * Math.PI / 180; \
             var x = (p[0] - t.anchorPoint[0]) * k[0] / 100, \
             y = (p[1] - t.anchorPoint[1]) * k[1] / 100; \
             p = [t.position[0] + x * Math.cos(q) - y * Math.sin(q), \
             t.position[1] + x * Math.sin(q) + y * Math.cos(q)];"
        } else {
            "p = s.toComp(p); if (hasParent) p = parent.fromComp(p);"
        };
        Some(Expression {
            text: format!(
                "var s = {}, r = s.sourceRectAtTime(time, false); \
                 var p = [r.left + r.width * {x:?}, r.top + r.height * {y:?}]; {place} \
                 var v = value.slice(); v[0] = p[0] + ({across:?}); v[1] = p[1] - ({up:?}); v",
                layer_of(beside.place)
            ),
            enabled: true,
        })
    }

    /// The parameter of a style of `text`, the words of `node`, that `path`
    /// leads to.
    fn styled(&mut self, node: &'p Node, text: &'p Text, path: &[u64]) -> Option<Channel> {
        let (style, inner) = style_param(text, path)?;
        let base = self.number_in(node, &style.params, inner, style.offset, 0.0);
        Some(self.driven(node, path, base))
    }

    /// How wide, or how high where `up` says so, the picture of `node` is
    /// before its own transform, where the file itself says.
    fn size_of(&mut self, node: &'p Node, up: bool) -> Option<Channel> {
        let side = 1 + u64::from(up);
        match node.kind {
            Kind::Shape => {
                let sort = self.fixed(node, &[2, 353, 100], 1.0);
                node.param(&[2, 353, 160, side])?;
                let size = self.number(node, &[2, 353, 160, side], 0.0);
                match sort {
                    4.0 => Some(size.scaled(2.0, 0.0)),
                    5.0 => Some(size),
                    _ => None,
                }
            }
            Kind::Text if up => self.lines_high(node),
            Kind::Image => {
                let path = [2, 312 + side];
                node.param(&path)?;
                Some(self.number(node, &path, 0.0))
            }
            _ => None,
        }
    }

    // --- what moves by itself --------------------------------------------

    /// What `behavior` makes of `part` of what it changes, from `base`; none
    /// where nobody has said how it goes.
    fn moved(&mut self, behavior: &'p Node, part: &[u64], base: &Channel) -> Option<Channel> {
        let [first, last] = self.on(behavior).unwrap_or([0.0, self.clock.end - 1.0]);
        let rate = self.clock.rate;
        let seconds = move |frame: f64| (frame.clamp(first, last) - first) / rate;
        let share = move |frame: f64| match last > first {
            true => (frame.clamp(first, last) - first) / (last - first),
            false => 1.0,
        };
        match behavior.kind {
            Kind::Fade => {
                let into = self.fixed(behavior, &[200], 20.0).max(0.0);
                let out = self.fixed(behavior, &[201], 20.0).max(0.0);
                let points = [
                    (into > 0.0).then_some([(first, 0.0), (first + into, 1.0)]),
                    (out > 0.0).then_some([(last - out, 1.0), (last, 0.0)]),
                ];
                let crosses = into > 0.0 && out > 0.0 && first + into > last - out;
                let shown = match crosses {
                    false => straight(points.into_iter().flatten().flatten(), self.clock),
                    true => self.mapped(&[], move |frame, _| {
                        let comes = ((frame - first) / into).clamp(0.0, 1.0);
                        comes.min(((last - frame) / out).clamp(0.0, 1.0))
                    }),
                };
                Some(product(self, base, &shown))
            }
            Kind::Ramp => {
                let from = self.number(behavior, &[202], 0.0);
                let to = self.number(behavior, &[203], 0.0);
                let bend = self.fixed(behavior, &[204], 0.0);
                if bend != 0.0 {
                    self.note(behavior, format!("a ramp that bends by {bend} (even)"));
                }
                if let (Some(from), Some(to), Some(base)) = (from.still(), to.still(), base.still())
                {
                    let points = [(first, base + from), (last, base + to)];
                    return Some(straight(points.into_iter(), self.clock));
                }
                Some(self.mapped(&[base, &from, &to], move |frame, v| {
                    v[0] + v[1] + (v[2] - v[1]) * share(frame)
                }))
            }
            Kind::Rate | Kind::Spin => {
                let id = if behavior.kind == Kind::Rate {
                    200
                } else {
                    400
                };
                let speed = self.fixed(behavior, &[id], 0.0);
                let points = [(first, 0.0), (last, speed * seconds(last))];
                let gone = straight(points.into_iter(), self.clock);
                Some(sum(self, base, &gone))
            }
            Kind::Oscillate => {
                let shape = self.fixed(behavior, &[205], 0.0);
                if shape != 0.0 {
                    self.note(behavior, format!("a wave of the sort {shape} (a sine)"));
                }
                let phase = self.number(behavior, &[200], 0.0);
                let far = self.number(behavior, &[201], 100.0);
                let speed = self.number(behavior, &[202], 10.0);
                self.note_file(
                    "where in its wave a swing starts, whose phase has no stated unit (radians)",
                );
                Some(self.mapped(&[base, &far, &speed, &phase], move |frame, v| {
                    v[0] + v[1] * (TAU * v[2] / 60.0 * seconds(frame) + v[3]).sin()
                }))
            }
            Kind::Stop => {
                if base.still().is_some() {
                    return Some(base.clone());
                }
                let held = base.at(first);
                Some(self.mapped(&[base], move |frame, v| match frame < first {
                    true => v[0],
                    false => held,
                }))
            }
            Kind::Wriggle => {
                let still = self.number(behavior, &[200], 1.0).still() == Some(0.0);
                still.then(|| base.clone())
            }
            Kind::MotionPath => {
                let side = *part.first()?;
                let line = self.fixed(behavior, &[210], 0.0) == 0.0
                    && behavior
                        .param(&[207])
                        .is_none_or(|shape| shape.off || shape.value.is_none());
                if !line {
                    return None;
                }
                let from = self.number(behavior, &[200, side], 0.0);
                let to = self.number(behavior, &[206, side], 0.0);
                let pace = self.fixed(behavior, &[202], 0.0);
                self.note(
                    behavior,
                    format!("the pace of a path, by the code {pace} (slow at both ends)"),
                );
                Some(self.mapped(&[base, &from, &to], move |frame, v| {
                    let share = share(frame);
                    let eased = share * share * (3.0 - 2.0 * share);
                    v[0] + v[1] + (v[2] - v[1]) * eased
                }))
            }
            _ => None,
        }
    }
}

/// The channel that goes straight through `points`, in order of time.
fn straight(points: impl Iterator<Item = (f64, f64)>, clock: Clock) -> Channel {
    let keys: Vec<crate::nodes::Key> = points
        .map(|(frame, number)| crate::nodes::Key {
            frame,
            number,
            value: None,
            left: None,
            right: None,
            linear: true,
            steps_in: false,
            flags: Vec::new(),
        })
        .collect();
    Channel::of(&keys, clock).map_or(Channel::Still(1.0), |(channel, _)| channel)
}

/// The style of `text`, and the parameter of it, that `path` leads to from
/// the text's object.
fn style_param<'p, 'a>(
    text: &'p Text,
    path: &'a [u64],
) -> Option<(&'p crate::motn::model::Style, &'a [u64])> {
    let [5, id, rest @ ..] = path else {
        return None;
    };
    let style = text.styles.iter().find(|style| style.id == *id)?;
    crate::motn::model::find(&style.params, rest)?;
    Some((style, rest))
}

#[cfg(test)]
#[path = "../../../tests/unit/motn/drive.rs"]
mod tests;
