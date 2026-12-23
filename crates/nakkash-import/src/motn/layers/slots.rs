//! What a file publishes, as slots: each parameter, or control, that one
//! property of the scene follows ([D383]).
//!
//! [D383]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D383-what-a-motn-publishes-becomes-slots.md

use std::collections::HashMap;

use serde_json::Value as Json;

use super::drive::{
    APPLIED, BOUNDED, DEEPEST, FACTOR, Key, MIX, POSITION, SIZE_OF, SOURCE, UNBOUNDED, resolved,
};
use crate::marks::Marks;
use crate::model::{Child, ControlKind};
use crate::motn::model::{Extra, Kind, Node, Project, WidgetKind};
use crate::template::Control;

/// The parameters of a rig behaviour and of a control.
const CONTROL: [u64; 1] = [200];
const KEPT: [u64; 1] = [202];
const STATE: [u64; 2] = [2, 100];
const STATES: [u64; 2] = [2, 101];

/// The words of a text.
pub(super) const WORDS: [u64; 2] = [2, 369];

/// A parameter: its object, and the numbers that lead to it.
type Found<'p> = (&'p Node, Vec<u64>);

/// The published parameters of `file`, in its order, by the parameter each
/// sets.
pub(super) fn published<'p>(
    file: &'p Project,
    by_id: &HashMap<u64, &'p Node>,
    above: &[Option<&'p Node>],
) -> Marks<Key> {
    // Letters are reached by the number of their style.
    let mut styles: HashMap<u64, &Node> = HashMap::new();
    let mut rigged: HashMap<u64, Vec<&Node>> = HashMap::new();
    for node in file.all() {
        if let Extra::Text(text) = &node.extra {
            styles.extend(text.styles.iter().map(|style| (style.id, node)));
        }
        if node.kind == Kind::RigBehavior
            && node.enabled
            && let Some(control) = fixed(node, &CONTROL)
        {
            rigged.entry(control as u64).or_default().push(node);
        }
    }
    let mut slots = Marks::default();
    for (i, published) in file.published.iter().enumerate() {
        let id = published.object;
        let (node, path) = match (by_id.get(&id), styles.get(&id)) {
            (Some(node), _) => resolved(node, published.channel.clone(), by_id, above),
            (None, Some(text)) => {
                let path = [5, id].into_iter().chain(published.channel.iter().copied());
                (*text, path.collect())
            }
            (None, None) => continue,
        };
        let through = match rigged.get(&id).map(Vec::as_slice) {
            Some([one]) if path == STATE => through(node, one, by_id, above),
            _ => None,
        };
        let ((node, path), bounds) = match through {
            Some((what, bounds)) => (what, Some(bounds)),
            None => ((node, path), None),
        };
        let control = Control {
            id: format!("{}-{}", i + 1, published.name),
            kind: kind(&path),
            name: published.name.clone(),
            value: Json::Null,
            min: bounds.map(|[low, _]| low),
            max: bounds.map(|[_, high]| high),
        };
        slots.offer((node.place, path), control);
    }
    slots
}

/// The one parameter the slider `control` sets, through `behavior`, evenly
/// between two values, and those.
fn through<'p>(
    control: &'p Node,
    behavior: &'p Node,
    by_id: &HashMap<u64, &'p Node>,
    above: &[Option<&'p Node>],
) -> Option<(Found<'p>, [f64; 2])> {
    let (Extra::Widget(widget), Extra::Target(target)) = (&control.extra, &behavior.extra) else {
        return None;
    };
    let states = control.param(&STATES)?;
    if widget.kind != WidgetKind::Slider || states.params.len() != 2 {
        return None;
    }
    let mut ends = [0.0; 2];
    for (end, state) in ends.iter_mut().zip(&states.params) {
        let kept = behavior.param(&KEPT)?.at(&[state.id])?;
        *end = kept.value.as_ref()?.fixed()?;
    }
    let object = by_id.get(&(fixed(behavior, &[199])? as u64))?;
    let what = resolved(object, target.channel.clone(), by_id, above);
    Some((what, [ends[0].min(ends[1]), ends[0].max(ends[1])]))
}

/// The one value of the parameter of `node` that `path` leads to.
fn fixed(node: &Node, path: &[u64]) -> Option<f64> {
    node.param(path)?.value.as_ref()?.fixed()
}

/// The kind of control that sets the parameter `path`.
fn kind(path: &[u64]) -> ControlKind {
    match path {
        path if path == WORDS => ControlKind::Text,
        [2, 353, 113, 111] | [2, 353, 108, 107] | [2, 1, 1] => ControlKind::Color,
        [1, 100, 101 | 107] => ControlKind::Point,
        [1, 100, 105] => ControlKind::Scale,
        [1, 100, 109, _] => ControlKind::Angle,
        _ => ControlKind::Slider,
    }
}

/// The parameter that `behavior`, a link, repeats as it is; none where it
/// does more, or less, than that.
fn repeated<'p>(
    behavior: &'p Node,
    part: &[u64],
    path: &[u64],
    by_id: &HashMap<u64, &'p Node>,
    above: &[Option<&'p Node>],
) -> Option<Found<'p>> {
    let is = |path: &[u64], value: f64| match behavior.param(path) {
        Some(_) => fixed(behavior, path) == Some(value),
        None => true,
    };
    let Extra::Target(link) = &behavior.extra else {
        return None;
    };
    if behavior.kind != Kind::Link
        || !part.is_empty()
        || !is(&APPLIED, 2.0)
        || !is(&FACTOR, 1.0)
        || !is(&MIX, 1.0)
        || !is(&SIZE_OF, 0.0)
    {
        return None;
    }
    let bounded = !is(&BOUNDED, 0.0);
    let mut whole: Option<&[u64]> = None;
    for taken in &link.parts {
        let [around @ .., last] = taken.source.as_slice() else {
            return None;
        };
        // One number, or each part of a value from the same part of another.
        let one = link.parts.len() == 1 && path.last() == Some(&taken.to);
        let from = if one { &taken.source[..] } else { around };
        let shifted = taken.shift.is_some_and(|shift| !is(&[shift], 0.0));
        let held = bounded
            && (0..2).any(|end| taken.bounds[end].is_some_and(|id| !is(&[id], UNBOUNDED[end])));
        let same = one || *last == taken.to;
        if shifted || held || !same || whole.is_some_and(|whole| whole != from) {
            return None;
        }
        whole = Some(from);
    }
    // A colour has three parts.
    if matches!(kind(path), ControlKind::Color) && link.parts.len() < 3 {
        return None;
    }
    let source = by_id.get(&(fixed(behavior, &SOURCE)? as u64))?;
    let found = resolved(source, whole?.to_vec(), by_id, above);
    // Another parameter may be counted in another unit.
    (kind(&found.1) == kind(path) && (kind(path) != ControlKind::Slider || found.1 == path))
        .then_some(found)
}

impl<'p> super::Lowering<'p> {
    /// `child`, a property that the parameter of `node` that `path` leads to
    /// alone gives, marked for the control that sets it, or that sets what it
    /// repeats, if one does.
    pub(super) fn marked(
        &mut self,
        node: &'p Node,
        path: &[u64],
        child: impl Into<Child>,
    ) -> Child {
        let mut child = child.into();
        if let Child::Property(property) = &mut child {
            let way = self.origin(node, path);
            property.name = way.last().and_then(|what| self.slots.mark(what));
            if property.name.is_some() {
                self.live.extend(way);
            }
        }
        child
    }

    /// The parameter of `node` at `path` and those it repeats through links,
    /// one after the other, up to a published one.
    fn origin(&self, node: &'p Node, path: &[u64]) -> Vec<Key> {
        let (mut node, mut path) = (node, path.to_vec());
        let mut way = Vec::new();
        for _ in 0..DEEPEST {
            let key = (node.place, path.clone());
            let ends = self.slots.sets(&key);
            way.push(key);
            // Two places are the same px only in the same group.
            if ends || path == POSITION {
                break;
            }
            let drivers = self.drivers.of(node.place, &path);
            let [(behavior, part)] = drivers.as_slice() else {
                break;
            };
            match repeated(behavior, part, &path, &self.by_id, &self.above) {
                Some(next) => (node, path) = next,
                None => break,
            }
        }
        way
    }

    /// Notes what the parameter of `node` at `path` was worked out from by
    /// `behavior`, a link.
    pub(super) fn follows_link(&mut self, behavior: &'p Node, node: &'p Node, path: &[u64]) {
        let Extra::Target(link) = &behavior.extra else {
            return;
        };
        let source = fixed(behavior, &SOURCE).and_then(|id| self.by_id.get(&(id as u64)).copied());
        let Some(source) = source else {
            return;
        };
        if fixed(behavior, &SIZE_OF).is_some_and(|size| size != 0.0) {
            return self.follows(source, &WORDS, node, path);
        }
        let taken = link
            .parts
            .iter()
            .find(|taken| path.last() == Some(&taken.to));
        if let Some(taken) = taken {
            let (from, what) = resolved(source, taken.source.clone(), &self.by_id, &self.above);
            self.follows(from, &what, node, path);
        }
    }

    /// Notes that the parameter `to` of `node` was worked out from the one of
    /// `from` at `path`, for the report on what a slot does not reach.
    pub(super) fn follows(&mut self, from: &'p Node, path: &[u64], node: &'p Node, to: &[u64]) {
        // A part of a colour is published as the colour.
        for path in [Some(path), path.split_last().map(|(_, around)| around)] {
            let way = self.origin(from, path.unwrap_or_default());
            if let Some(key) = way.last().filter(|key| self.slots.sets(key)).cloned() {
                self.followed.push((key, node, to.to_vec()));
                return;
            }
        }
    }

    /// Names what follows a published parameter in a way its slot does not
    /// move.
    pub(super) fn unmoved(&mut self) {
        for (from, node, to) in std::mem::take(&mut self.followed) {
            let place = node.place;
            let reached = (0..=to.len()).any(|end| {
                let key = (place, to[..end].to_vec());
                key == from || self.live.contains(&key)
            });
            if reached || !self.live.contains(&from) {
                continue;
            }
            if let Some(name) = self.slots.name(&from) {
                let what = format!(
                    "what follows the slot of `{name}` (as the file has it, whatever is put there)"
                );
                self.note(node, what);
            }
        }
    }
}
