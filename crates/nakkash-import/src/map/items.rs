//! Rows, items and the groups around them: each property of a group goes
//! where its row says, each item group becomes a scene item of its kind,
//! and every other group follows its policy.

use nakkash_format::item::{EFFECT_COMMON, ItemKind, Primary, Role};
use nakkash_format::property::{Registry, Rest, Target, default_zoom};
use serde_json::{Map, Value as Json, json};

use super::keys::{Clock, Convert, Written, num, sized_path, split, track, written};
use super::report::{ControlReport, Fate};
use super::rows::{self, Kind, Missing, Part, Policy, Row, To};
use super::slots::{Held, address};
use super::sources::{Marks, Writable};
use super::{Walk, curves, cycle, grade, hue, levels};
use crate::bake::{Bake, Sampled};
use crate::model::{
    Child, ComposedLine, Control, EffectDefinition, Group, Keyframe, LayerKind, Property, Stream,
    Value,
};

/// Why a hidden property or group is ignored.
const NOT_APPLYING: &str =
    "it does not apply to the layer as it is (3D-only, or the unused half of a position)";

/// A text animator's position, whose depth the scene keeps as the
/// animator's `z` (per-character 3D). The project shows it (it is not
/// hidden) only when the layer's per-character 3D is on, where a depth off
/// 0 brings the parts towards the camera or away from it.
const PART_DEPTH: (&str, &str) = ("ADBE Text Position 3D", "z");

/// The 3D properties of text animators whose depth the scene drops: an
/// animator anchors its parts in the plane. Shown, as [`PART_DEPTH`] is,
/// only under per-character 3D.
const FLAT_DEPTH: [&str; 1] = ["ADBE Text Anchor Point 3D"];

/// What the report says of a [`FLAT_DEPTH`] property whose depth is off 0,
/// and of a [`PART_DEPTH`] off 0 on a layer that is not 3D.
const PER_CHARACTER_DEPTH: &str =
    "per-character 3D: a text animator's depth, which the scene drops (drawn in the plane)";

/// A text animator's match name.
const ANIMATOR: &str = "ADBE Text Animator";

/// The match name of a text animator's track type, whose value 1 (its
/// default, "Before & After") tracks each part half before and half after
/// it ([D119]).
///
/// [D119]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D119-a-text-animator-tracks-in-pixels-and-around-each-part.md
const TRACK_TYPE: &str = "ADBE Text Track Type";

/// Whether the text animator written into `out` tracks: its `tracking`
/// rests or moves there.
fn tracks(out: &Out) -> bool {
    out.keys.contains_key("tracking") || out.anim.contains_key("tracking")
}

/// Whether a text animator of `properties` tracks around each part: its
/// track type is "Before & After", left out, set so, or keyed so at every
/// key. Its letters then sit as far from the letters on either side, and a
/// centred line keeps its middle (m570). The other types are reported as
/// the scene's default, `after`.
fn before_and_after(properties: &[&Property]) -> bool {
    properties
        .iter()
        .find(|p| p.match_name == TRACK_TYPE)
        .is_none_or(|p| {
            let one = |value: &Value| matches!(value, Value::Number(n) if *n == 1.0);
            match &p.value {
                Stream::Static(value) => one(value),
                Stream::Animated(keys) => keys.iter().all(|key| one(&key.value)),
            }
        })
}

/// Whether a three-component value, or any key of one, has a depth off 0.
fn has_depth(stream: &Stream) -> bool {
    let deep = |value: &Value| matches!(value, Value::Vector3([_, _, z]) if *z != 0.0);
    match stream {
        Stream::Static(value) => deep(value),
        Stream::Animated(keys) => keys.iter().any(|key| deep(&key.value)),
    }
}

/// Where a group sits, for its defaults and its findings.
#[derive(Debug, Clone)]
pub(super) struct Place<'p> {
    /// Where it is, as `composition/layer/match name/…`.
    pub at: String,
    /// The layer's clock.
    pub clock: Clock,
    /// The size of the layer's composition.
    pub comp_size: [f64; 2],
    /// The frame rate of the layer's composition, at which what the scene
    /// cannot key exactly is keyed at every frame.
    pub frame_rate: f64,
    /// Whether the layer collapses its composition's transformations.
    pub collapsed: bool,
    /// Where the layer's anchor point rests when the project leaves it out,
    /// in the project's units ([`Place::source_unit`]): the middle of its
    /// source, the top-left corner of a null's, or the origin.
    pub anchor_rest: [f64; 2],
    /// The layer's size: its source's, else its composition's, which an
    /// effect's points are stored in fractions of.
    pub size: [f64; 2],
    /// Where the layer's own origin sits in the box of `size` its effects'
    /// points are measured in: the top left for a layer with a source, the
    /// middle for a shape or text layer, whose content is drawn about its
    /// origin in a box the size of its composition. A flat shape layer
    /// runs its effects after its transform (D120), so their points are
    /// measured from its composition's top left.
    pub origin: [f64; 2],
    /// What one unit of the geometry the project stores in the layer's own
    /// space spans, in px: its source's size, as the project keeps a
    /// layer's mask paths and anchor point in fractions of its source, or
    /// 1 on a layer without a source, whose masks and anchor are in px.
    pub source_unit: [f64; 2],
    /// The definition of the effect being mapped, if any.
    pub effect: Option<&'p EffectDefinition>,
}

impl Place<'_> {
    /// The place of `name` inside this one.
    pub(super) fn inside(&self, name: &str) -> Self {
        Place {
            at: format!("{}/{name}", self.at),
            ..self.clone()
        }
    }
}

/// An object being written: its keys and its `anim` tracks.
#[derive(Debug, Default)]
pub(super) struct Out {
    /// Its keys, resting values among them.
    pub keys: Map<String, Json>,
    /// Its tracks, by target name.
    pub anim: Map<String, Json>,
    /// The lines the project laid its text out in, for a text layer.
    pub lines: Option<Vec<ComposedLine>>,
    /// How much of the height of its line a text hangs by
    /// ([`TextFrame::Hung`](crate::model::TextFrame::Hung)).
    pub hung: Option<super::Hang>,
    /// Where it holds values the project stores, for an export.
    pub marks: Marks,
    /// The items of the same kind that go before it, each a step of
    /// one effect the scene writes as several, such as a levels effect's
    /// channels before its RGB levels.
    pub before: Vec<Out>,
}

impl Out {
    /// Sets one component of a property's resting value, which a scene
    /// writes whole: the other components stay as set, or at the property's
    /// rest until they are, so an axis the project leaves out keeps its
    /// rest (a scale of 1, not 0).
    pub(super) fn set_component(&mut self, target: Target, value: Json) {
        let (Some(index), name) = (target.component, target.prop.name()) else {
            return;
        };
        let spec = target.prop.spec();
        let count = spec.components.len();
        let whole = self.keys.entry(name).or_insert_with(|| {
            let rest = match &spec.rest {
                Rest::Value(rest) if rest.components().len() == count => rest.components(),
                _ => &[],
            };
            Json::Array(
                (0..count)
                    .map(|i| rest.get(i).map_or(json!(0), |&c| num(c)))
                    .collect(),
            )
        });
        if let Some(slot) = whole.as_array_mut().and_then(|parts| parts.get_mut(index)) {
            *slot = value;
        }
    }

    /// The object, with its tracks under `anim` when it has any, and the
    /// marks of where it holds values the project stores.
    pub(super) fn finish(mut self) -> Map<String, Json> {
        if !self.anim.is_empty() {
            self.keys.insert("anim".into(), Json::Object(self.anim));
        }
        self.marks.write(&mut self.keys);
        self.keys
    }
}

/// Where rows write: the registry of the object and the item kind, if any,
/// whose settings and primary key the rows may fill.
#[derive(Debug, Clone, Copy)]
pub(super) struct Sink {
    /// The registry the rows' property names are in.
    pub registry: &'static Registry,
    /// The item kind, for its settings.
    pub kind: Option<&'static ItemKind>,
}

impl Walk<'_> {
    /// Writes `properties` through `rows` into `out`, then the defaults of the
    /// rows they leave out; a property without a row is unsupported.
    pub(super) fn rows(
        &mut self,
        properties: &[&Property],
        rows: &[Row],
        sink: Sink,
        out: &mut Out,
        place: &Place<'_>,
    ) {
        properties.iter().for_each(|property| {
            let here = place.inside(&property.match_name);
            match rows
                .iter()
                .find(|row| row.match_name == property.match_name)
            {
                // How a property applies, while that property is 0, changes nothing.
                Some(Row {
                    to: To::OnlyDefaultWith(_, other),
                    ..
                }) if properties
                    .iter()
                    .find(|p| p.match_name == *other)
                    .is_none_or(|p| always_zero(&p.value)) =>
                {
                    self.mapping.ignore(
                        &property.match_name,
                        "it says how a value applies that is 0 or left out",
                    );
                }
                Some(row) => self.put(row, Some(property), sink, out, &here),
                None => self.unknown_property(property, &here),
            }
        });
        rows.iter()
            .filter(|row| !properties.iter().any(|p| p.match_name == row.match_name))
            .for_each(|row| self.put(row, None, sink, out, &place.inside(row.match_name)));
    }

    /// A property no row names: unsupported, unless it does not apply.
    pub(super) fn unknown_property(&mut self, property: &Property, place: &Place<'_>) {
        if property.hidden {
            self.mapping.ignore(&property.match_name, NOT_APPLYING);
        } else {
            self.mapping.count(&property.match_name, Fate::Unsupported);
            self.mapping
                .unsupported(&place.at, format!("`{}`", property.match_name));
        }
    }

    /// Writes one row's property, or its default when `property` is `None`.
    fn put(
        &mut self,
        row: &Row,
        property: Option<&Property>,
        sink: Sink,
        out: &mut Out,
        place: &Place<'_>,
    ) {
        let Some(property) = property else {
            return self.put_default(row, sink, out, place);
        };
        let name = row.match_name;
        if property.hidden && name != rows::SHAPE_DIRECTION {
            return self.mapping.ignore(name, NOT_APPLYING);
        }
        let baked = self.evaluated(property, place);
        // A setting its expression holds at one value takes that value.
        let held = match row.to {
            To::Setting(..) | To::Settings(..) => baked.and_then(held_number),
            _ => None,
        };
        if baked.is_some()
            && held.is_none()
            && !matches!(
                row.to,
                To::Ignore(_) | To::Prop(_) | To::Split(..) | To::ChannelLevel(..)
            )
        {
            self.mapping.unsupported(
                &place.at,
                "an expression on a property the scene does not animate (its value is kept)",
            );
        }
        match row.to {
            To::Ignore(why) => self.mapping.ignore(name, why),
            To::OnlyDefault(why) | To::OnlyDefaultWith(why, _) => {
                match self.is_default(&property.value, row, place) {
                    true => self.mapping.ignore(name, "at its default"),
                    false => {
                        self.mapping.count(name, Fate::Unsupported);
                        self.mapping.unsupported(&place.at, why);
                    }
                }
            }
            To::DrawnOnlyAt(..) => self
                .mapping
                .ignore(name, "at the one choice the scene draws"),
            To::OnlyAt(code, why) => {
                let value = match &property.value {
                    Stream::Static(value) => Some(value),
                    Stream::Animated(keys) => one_value(keys),
                };
                self.only_at(row, value, code, why, place);
            }
            To::Prop(target) => {
                let deep = has_depth(&property.value);
                // Written only off 0, so the many animators that never
                // leave the plane keep the scene they had.
                let three_d = self
                    .writing
                    .is_some_and(|(_, layer)| layer.switches.three_d);
                let depth = (name == PART_DEPTH.0 && deep && three_d).then_some(PART_DEPTH.1);
                let flat = (FLAT_DEPTH.contains(&name) || name == PART_DEPTH.0) && depth.is_none();
                if flat && deep {
                    self.mapping.unsupported(&place.at, PER_CHARACTER_DEPTH);
                }
                self.put_value(row, (property, baked), (target, depth), sink, out, place);
            }
            To::Split(point, depth) => {
                self.put_value(
                    row,
                    (property, baked),
                    (point, Some(depth)),
                    sink,
                    out,
                    place,
                );
            }
            To::Input => {
                let named = match &property.value {
                    Stream::Static(Value::Layer(id)) => Some(*id),
                    _ => None,
                };
                let key = sink.kind.and_then(|kind| kind.input).map(|input| input.key);
                let scope = self.layer_scopes.last();
                // The layer itself, or none, is what the effect reads anyway.
                let other = named.filter(|id| scope.is_none_or(|(_, own)| own != id));
                match (other, key) {
                    (None, _) => self.mapping.count(name, Fate::Defaulted),
                    (Some(id), Some(key)) => match scope.and_then(|(ids, _)| ids.get(&id)) {
                        Some(layer) => {
                            out.keys.insert(key.into(), json!(layer));
                            self.mapping.count(name, Fate::Mapped);
                        }
                        None => {
                            self.mapping.count(name, Fate::Unsupported);
                            self.mapping.unsupported(
                                &place.at,
                                "a layer parameter naming a layer outside its composition",
                            );
                        }
                    },
                    (Some(_), None) => self.mapping.ignore(name, "a layer the scene does not read"),
                }
            }
            To::Outline => {
                let key = sink.kind.and_then(|kind| kind.outline);
                match (&property.value, key) {
                    (Stream::Static(Value::Mask(mask)), Some(key)) => {
                        match self.mask_ids.get(mask) {
                            Some(id) => {
                                out.keys.insert(key.into(), json!(id));
                                self.mapping.count(name, Fate::Mapped);
                            }
                            None => {
                                self.mapping.count(name, Fate::Unsupported);
                                self.mapping.unsupported(
                                    &place.at,
                                    "a path parameter naming a mask its layer does not have",
                                );
                            }
                        }
                    }
                    (Stream::Static(Value::Mask(_)), None) => {
                        self.mapping
                            .ignore(name, "a mask the scene does not follow");
                    }
                    // Its value without a mask is 0: the line or circle of
                    // the effect's points.
                    (Stream::Static(_), _) => self.mapping.count(name, Fate::Defaulted),
                    (Stream::Animated(_), _) => {
                        self.mapping.count(name, Fate::Unsupported);
                        self.mapping
                            .unsupported(&place.at, "a path parameter keyed to other masks");
                    }
                }
            }
            To::Curves => match &property.value {
                Stream::Static(value) => self.put_curves(value, name, out, place),
                Stream::Animated(keys) => self.put_animated_curves(keys, name, sink, out, place),
            },
            To::Cycle => {
                let first = match &property.value {
                    Stream::Static(value) => Some(value),
                    Stream::Animated(keys) => {
                        self.mapping.unsupported(
                            &place.at,
                            "an animated output cycle (the first keyframe's is kept)",
                        );
                        keys.first().map(|key| &key.value)
                    }
                };
                let stops = match first {
                    Some(Value::Data(data)) => cycle::read(data),
                    _ => None,
                };
                let Some(stops) = stops.filter(|stops| (1..=cycle::MOST).contains(&stops.len()))
                else {
                    self.mapping.count(name, Fate::Unsupported);
                    return self.mapping.unsupported(
                        &place.at,
                        "an output cycle kept in a layout the import does not read, or of more \
                         than 16 stops",
                    );
                };
                for (channel, points) in cycle::NAMES.iter().zip(cycle::curves(&stops)) {
                    out.keys
                        .insert((*channel).into(), json!(curves::path(&points)));
                }
                self.mapping.count(name, Fate::Mapped);
            }
            To::Levels => {
                let first = match &property.value {
                    Stream::Static(value) => Some(value),
                    Stream::Animated(keys) => {
                        self.mapping.unsupported(
                            &place.at,
                            "animated levels (the first keyframe's are kept)",
                        );
                        keys.first().map(|key| &key.value)
                    }
                };
                let sets = match first {
                    Some(Value::Data(data)) => levels::read(data),
                    _ => None,
                };
                let Some([rgb, channels @ ..]) = sets else {
                    self.mapping.count(name, Fate::Unsupported);
                    return self.mapping.unsupported(
                        &place.at,
                        "levels kept in a layout the import does not read",
                    );
                };
                let set_keys = |set: &levels::Set| -> Map<String, Json> {
                    levels::NAMES
                        .iter()
                        .zip(set.iter().zip(levels::IDENTITY))
                        .filter(|(_, (value, rest))| **value != *rest)
                        .map(|(name, (value, _))| ((*name).to_owned(), json!(value)))
                        .collect()
                };
                // Each channel first, then RGB, as the effect applies them.
                for (channel, set) in levels::CHANNELS[1..].iter().zip(&channels) {
                    if *set != levels::IDENTITY {
                        let mut step = Out {
                            keys: set_keys(set),
                            ..Default::default()
                        };
                        step.keys.insert("channel".into(), json!(channel));
                        out.before.push(step);
                    }
                }
                out.keys.extend(set_keys(&rgb));
                self.mapping.count(name, Fate::Mapped);
            }
            To::ChannelLevel(channel, target) => {
                let mut step = Out::default();
                self.put_value(
                    row,
                    (property, baked),
                    (target, None),
                    sink,
                    &mut step,
                    place,
                );
                if !step.keys.is_empty() || !step.anim.is_empty() {
                    let entry = if let Some(existing) = out
                        .before
                        .iter_mut()
                        .find(|b| b.keys.get("channel") == Some(&json!(channel)))
                    {
                        existing
                    } else {
                        let mut created = Out::default();
                        created.keys.insert("channel".into(), json!(channel));
                        out.before.push(created);
                        out.before.last_mut().expect("just pushed channel step")
                    };
                    entry.keys.extend(step.keys);
                    entry.anim.extend(step.anim);
                }
            }
            To::HueSaturation => self.put_hue_saturation(name, property, sink, out, place),
            To::Stops => self.put_stops(name, property, sink, out, place),
            To::Setting(..) | To::Settings(..) => {
                let held = held.map(Value::Number);
                let first = match &property.value {
                    _ if held.is_some() => held.as_ref(),
                    Stream::Static(value) => Some(value),
                    // Keys that all hold one value hold it all the time.
                    Stream::Animated(keys) if one_value(keys).is_some() => one_value(keys),
                    Stream::Animated(keys) => {
                        self.mapping.unsupported(
                            &place.at,
                            "an animated setting (its first value is kept)",
                        );
                        keys.first().map(|key| &key.value)
                    }
                };
                let code = match first {
                    Some(Value::Number(n)) => Some(n.round() as i64),
                    _ => None,
                };
                match row.to.chosen(code).expect("a row that sets settings") {
                    Ok(chosen) => {
                        for (setting, choice) in chosen {
                            out.keys.insert(setting.into(), json!(choice));
                        }
                        self.mapping.count(name, Fate::Mapped);
                    }
                    Err(setting) => {
                        self.mapping.count(name, Fate::Unsupported);
                        self.mapping.unsupported(
                            &place.at,
                            format!("a `{setting}` the scene does not have"),
                        );
                    }
                }
            }
        }
    }

    /// Writes `property` to `target`, and its depth to `depth` when the row
    /// splits a 3D vector: what its expression gave where it was `baked`,
    /// else its value or keys.
    fn put_value(
        &mut self,
        row: &Row,
        (property, baked): (&Property, Option<&Bake>),
        (target, depth): (&str, Option<&str>),
        sink: Sink,
        out: &mut Out,
        place: &Place<'_>,
    ) {
        let name = row.match_name;
        let convert = convert(row, place);
        let found = sink.registry.target(target);
        let spatial = found.is_some_and(Target::moves_in_space);
        if let Some(bake) = baked {
            let depth = depth.and_then(|d| Some((d, sink.registry.target(d)?)));
            if let Some(mut tracks) =
                self.baked_tracks(bake, property, (target, found), depth, convert, place)
            {
                self.follow_slot(&bake.source, convert, &mut tracks);
                let source = self.source(Writable::Expression);
                for track in tracks {
                    let (name, component) = (&track.name, track.component);
                    insert(out, sink, name, component, track.written, Some(source));
                }
                return self.mapping.count(name, Fate::Mapped);
            }
        }
        let along_path = match (&property.value, convert) {
            (Stream::Animated(keys), Convert::Sized { .. })
                if !spatial && depth.is_none() && property.value.is_spatial() =>
            {
                sized_path(keys, convert, place.clock, place.frame_rate)
            }
            _ => None,
        };
        let parts = match (depth, along_path) {
            (None, Some(path)) => Some((path, None)),
            (None, None) => {
                written(&property.value, convert, spatial, place.clock).map(|w| (w, None))
            }
            (Some(_), _) => split(
                &property.value,
                convert,
                spatial,
                place.clock,
                place.frame_rate,
            ),
        };
        let Some((point, in_depth)) = parts else {
            self.mapping.count(name, Fate::Unsupported);
            return self
                .mapping
                .unsupported(&place.at, "a value of a type its row does not take");
        };
        self.place_written(point, (target, convert), property, sink, out, place);
        if let (Some(depth), Some(written)) = (depth, in_depth) {
            self.place_written(
                written,
                (depth, convert.depth()),
                property,
                sink,
                out,
                place,
            );
        }
        self.mapping.count(name, Fate::Mapped);
    }

    /// Puts `written`, read from `property` through `convert`, at `target`:
    /// clamped into the property's range, following the slot of a panel
    /// control that drives it, and marked with how it goes back.
    fn place_written(
        &mut self,
        mut written: Written,
        (target, convert): (&str, Convert),
        property: &Property,
        sink: Sink,
        out: &mut Out,
        place: &Place<'_>,
    ) {
        let found = sink.registry.target(target);
        let component = found.filter(|t| t.component.is_some());
        let expression = property.expression.as_ref().is_some_and(|e| e.enabled);
        if let Some(range) = found.and_then(|t| t.prop.spec().range) {
            let clamped = written.clamp(range);
            if clamped.count > 0 {
                let between = match clamped.between_keys {
                    true => {
                        "; the motion between those keys can differ, as the original clamps after it interpolates"
                    }
                    false => "",
                };
                self.mapping.clamped(
                    &place.at,
                    format!(
                        "{} outside {}{between}",
                        plural(clamped.count, "value"),
                        range_text(range)
                    ),
                );
            }
        }
        // A still value a panel control drives follows its slot, and goes
        // back through the slot. A control drives a point, not its depth.
        let followed = match &mut written {
            Written::Value(value) if !expression && !matches!(convert, Convert::Depth(_)) => self
                .follow_panel(&Held::Stored(address(property)), value, Some(convert))
                .map(|marked| *value = marked)
                .is_some(),
            _ => false,
        };
        let writable = match (&written, &property.value, &property.origin) {
            _ if followed => None,
            _ if expression => Some(Writable::Expression),
            (Written::Track { .. }, ..) => Some(Writable::Keyed),
            (Written::Value(_), Stream::Static(value), Some(origin)) => Some(Writable::Static {
                origin: origin.clone(),
                convert,
                template: value.clone(),
            }),
            _ => None,
        };
        let source = writable.map(|w| self.source(w));
        insert(out, sink, target, component, written, source);
    }

    /// Writes the five curves of a curves effect from the data it keeps.
    fn put_curves(&mut self, value: &Value, name: &str, out: &mut Out, place: &Place<'_>) {
        let curves = match value {
            Value::Data(data) => curves::read(data),
            _ => None,
        };
        let Some(curves) = curves else {
            return self.unread_curves(name, out, place);
        };
        // The kind's key holds `rgb`, so it is written even straight.
        for (curve, points) in curves::NAMES.iter().zip(&curves) {
            if *curve == "rgb" || !curves::is_straight(points) {
                out.keys
                    .insert((*curve).into(), json!(curves::path(points)));
            }
        }
        self.mapping.count(name, Fate::Mapped);
    }

    /// Writes the five curves of an animated curves effect, each as a track
    /// whose keys share their inputs ([`curves::on_shared_inputs`]), so it
    /// moves from key to key as the original does, level by level.
    fn put_animated_curves(
        &mut self,
        keys: &[Keyframe],
        name: &str,
        sink: Sink,
        out: &mut Out,
        place: &Place<'_>,
    ) {
        let read: Option<Vec<[curves::Points; 5]>> = keys
            .iter()
            .map(|key| match &key.value {
                Value::Data(data) => curves::read(data),
                _ => None,
            })
            .collect();
        let Some(read) = read.filter(|read| !read.is_empty()) else {
            return self.unread_curves(name, out, place);
        };
        let mut whole = true;
        for (i, curve) in curves::NAMES.iter().enumerate() {
            let each: Vec<curves::Points> = read.iter().map(|key| key[i].clone()).collect();
            let kept = match curves::on_shared_inputs(&each) {
                curves::Shared::Straight => None,
                curves::Shared::Points(points) => {
                    let values: Vec<Json> = points.iter().map(|p| json!(curves::path(p))).collect();
                    match track(keys, &values, Convert::Path, false, place.clock) {
                        Some(written) => {
                            insert(out, sink, curve, None, written, None);
                            continue;
                        }
                        None => None,
                    }
                }
                curves::Shared::TooMany(inputs) => Some(format!(
                    "an animated curve whose keys have {inputs} inputs together, more than {} (the first key's is kept)",
                    curves::MOST_POINTS
                )),
                curves::Shared::Strays(stray) => Some(format!(
                    "an animated curve whose keys start or end at other inputs, off by up to {} levels (the first key's is kept)",
                    nakkash_format::fmt_num(stray * 255.0)
                )),
            };
            if let Some(why) = kept {
                whole = false;
                self.mapping.unsupported(&place.at, why);
            }
            // A straight curve, or one kept at its first key.
            if *curve == "rgb" || !curves::is_straight(&each[0]) {
                out.keys
                    .insert((*curve).into(), json!(curves::path(&each[0])));
            }
        }
        let fate = match whole {
            true => Fate::Mapped,
            false => Fate::Unsupported,
        };
        self.mapping.count(name, fate);
    }

    /// Writes a hue/saturation effect's master hue, saturation and
    /// lightness from the data its channel ranges parameter keeps (see
    /// [`hue`]), keyed where the data is keyed. A colour range's own
    /// change is reported: the scene's effect has only the master.
    fn put_hue_saturation(
        &mut self,
        name: &str,
        property: &Property,
        sink: Sink,
        out: &mut Out,
        place: &Place<'_>,
    ) {
        let read: Option<Vec<hue::Channels>> = match &property.value {
            Stream::Static(value) => hue::read_value(value).map(|read| vec![read]),
            Stream::Animated(keys) => keys.iter().map(|key| hue::read_value(&key.value)).collect(),
        };
        let Some(read) = read.filter(|read| !read.is_empty()) else {
            self.mapping.count(name, Fate::Unsupported);
            return self.mapping.unsupported(
                &place.at,
                "hue and saturation kept in a layout the import does not read",
            );
        };
        for (i, row) in hue::MASTER.iter().enumerate() {
            // At 0 all the time the number changes nothing: the effect's rest.
            if read.iter().all(|channels| channels.master[i] == 0.0) {
                continue;
            }
            let value = match &property.value {
                Stream::Static(_) => Stream::Static(Value::Number(read[0].master[i])),
                Stream::Animated(keys) => Stream::Animated(
                    keys.iter()
                        .zip(&read)
                        .map(|(key, channels)| Keyframe {
                            value: Value::Number(channels.master[i]),
                            ..key.clone()
                        })
                        .collect(),
                ),
            };
            let master = Property {
                match_name: row.match_name.to_owned(),
                value,
                ..property.clone()
            };
            if let To::Prop(target) = row.to {
                self.put_value(row, (&master, None), (target, None), sink, out, place);
            }
        }
        match read.iter().any(|channels| channels.ranges_change) {
            false => self.mapping.count(name, Fate::Mapped),
            true => {
                self.mapping.count(name, Fate::Unsupported);
                self.mapping.unsupported(
                    &place.at,
                    "a hue, saturation or lightness change of one colour range (the master's is kept)",
                );
            }
        }
    }

    /// Reports curves data laid out in a way the import does not read; the
    /// effect is written straight, so it changes nothing.
    fn unread_curves(&mut self, name: &str, out: &mut Out, place: &Place<'_>) {
        // The kind's key holds `rgb`: straight, the effect changes nothing.
        out.keys.insert("rgb".into(), json!(curves::path(&[])));
        self.mapping.count(name, Fate::Unsupported);
        self.mapping.unsupported(
            &place.at,
            "curves kept in a layout the import does not read",
        );
    }

    /// Writes the default of a row the project leaves out, where the scene's
    /// own rest differs from it.
    fn put_default(&mut self, row: &Row, sink: Sink, out: &mut Out, place: &Place<'_>) {
        let (target, depth) = match row.to {
            To::Prop(target) => (target, None),
            To::Split(point, depth) => (point, Some(depth)),
            To::Setting(..) | To::Settings(..) => {
                return self.put_default_setting(row, sink, out, place);
            }
            To::OnlyAt(code, why) => {
                let value = default_value(row, place);
                return self.only_at(row, value.as_ref(), code, why, place);
            }
            _ => return,
        };
        let Some(value) = default_value(row, place) else {
            return;
        };
        let conv = convert(row, place);
        let Some(json) = conv.value(&value) else {
            return;
        };
        self.mapping.count(row.match_name, Fate::Defaulted);
        // A default with depth writes it where it is not the scene's rest.
        if let Some((depth, at)) = depth.zip(conv.depth().value(&value)) {
            let differs = sink
                .registry
                .target(depth)
                .is_none_or(|target| rest_json(target).is_none_or(|rest| rest != at));
            if differs {
                out.keys.insert(depth.into(), at);
            }
        }
        // A transform value the project leaves out at its default can still
        // be driven by a panel control: it follows the slot, written even
        // at rest.
        let held = self
            .writing
            .map(|(_, layer)| Held::Default(address(layer), row.match_name.to_owned()));
        if let Some(marked) =
            held.and_then(|held| self.follow_panel(&held, &json, Some(convert(row, place))))
        {
            out.keys.insert(target.into(), marked);
            return;
        }
        let differs = sink
            .registry
            .target(target)
            .is_none_or(|target| rest_json(target).is_none_or(|rest| rest != json));
        if differs {
            out.keys.insert(target.into(), json);
        }
    }

    /// Why `group` draws something other than its kind, if a menu of the
    /// kind's that it is drawn only at holds another code
    /// ([`To::DrawnOnlyAt`]).
    fn drawn_otherwise(
        &self,
        kind: &'static Kind,
        group: &Group,
        place: &Place<'_>,
    ) -> Option<&'static str> {
        let place = Place {
            effect: self.project.effects.get(kind.match_name).or(place.effect),
            ..place.clone()
        };
        kind.rows.iter().find_map(|row| {
            let To::DrawnOnlyAt(code, why) = row.to else {
                return None;
            };
            let stored = group.children.iter().find_map(|child| match child {
                Child::Property(p) if p.match_name == row.match_name => Some(p),
                _ => None,
            });
            let value = match stored.map(|p| &p.value) {
                Some(Stream::Static(value)) => Some(value.clone()),
                Some(Stream::Animated(keys)) => one_value(keys).cloned(),
                None => default_value(row, &place),
            };
            match value {
                Some(Value::Number(n)) if n.round() as i64 == code => None,
                _ => Some(why),
            }
        })
    }

    /// A menu that is right only at `code` ([`To::OnlyAt`]): ignored while
    /// `value` is that code, else unsupported for `why`.
    fn only_at(
        &mut self,
        row: &Row,
        value: Option<&Value>,
        code: i64,
        why: &'static str,
        place: &Place<'_>,
    ) {
        match value {
            Some(Value::Number(n)) if n.round() as i64 == code => {
                self.mapping
                    .ignore(row.match_name, "at the one choice the scene draws");
            }
            _ => {
                self.mapping.count(row.match_name, Fate::Unsupported);
                self.mapping.unsupported(&place.at, why);
            }
        }
    }

    /// Writes the default of a setting the project leaves out, the choice
    /// its effect's definition gives, where the scene's own default differs.
    fn put_default_setting(&mut self, row: &Row, sink: Sink, out: &mut Out, place: &Place<'_>) {
        let Some(Value::Number(code)) = default_value(row, place) else {
            return;
        };
        let chosen = match row.to.chosen(Some(code.round() as i64)) {
            Some(Ok(chosen)) => chosen,
            Some(Err(setting)) => {
                self.mapping.count(row.match_name, Fate::Unsupported);
                return self
                    .mapping
                    .unsupported(&place.at, format!("a `{setting}` the scene does not have"));
            }
            None => return,
        };
        self.mapping.count(row.match_name, Fate::Defaulted);
        for (setting, choice) in chosen {
            let rest = sink
                .kind
                .and_then(|kind| kind.setting(setting))
                .map(|spec| spec.default);
            if rest != Some(choice) {
                out.keys.insert(setting.into(), json!(choice));
            }
        }
    }

    /// Whether `stream` holds the row's default all the time. A row whose
    /// default is unknown holds it only where the project leaves it out.
    fn is_default(&self, stream: &Stream, row: &Row, place: &Place<'_>) -> bool {
        let value = match stream {
            Stream::Static(value) => Some(value),
            Stream::Animated(keys) => one_value(keys),
        };
        let (Some(value), Some(default)) = (value, default_value(row, place)) else {
            return false;
        };
        let same = |a: f64, b: f64| (a - b).abs() < 1e-6;
        match (value, &default) {
            (Value::Number(a), Value::Number(b)) => same(*a, *b),
            (Value::Vector2(a), Value::Vector2(b)) => a.iter().zip(b).all(|(a, b)| same(*a, *b)),
            (Value::Color(a), Value::Color(b)) => [a.r, a.g, a.b, a.a]
                .iter()
                .zip([b.r, b.g, b.b, b.a])
                .all(|(a, b)| same(*a, b)),
            _ => false,
        }
    }

    /// The items among `group`'s children, each of a kind a table names; any
    /// other child group follows its policy, and the items of groups that
    /// pass their children through join the list.
    pub(super) fn items(&mut self, group: &Group, place: &Place<'_>) -> Vec<Json> {
        group
            .children
            .iter()
            .flat_map(|child| match child {
                Child::Property(property) => {
                    self.unknown_property(property, &place.inside(&property.match_name));
                    Vec::new()
                }
                Child::Group(child) => self.child_items(child, place),
            })
            .collect()
    }

    /// The items `group` stands for: itself, those it passes through, or
    /// none, as its kind or its policy says.
    fn child_items(&mut self, group: &Group, place: &Place<'_>) -> Vec<Json> {
        let here = place.inside(&group.match_name);
        if group.hidden {
            self.mapping.ignore(&group.match_name, NOT_APPLYING);
            return Vec::new();
        }
        if group.match_name == grade::EFFECT {
            return self.colour_panel(group, &here);
        }
        match rows::kind(&group.match_name) {
            Some(kind) => self.item(kind, group, &here),
            None => match rows::policy(&group.match_name) {
                Some(Policy::Through) => {
                    self.mapping.count(&group.match_name, Fate::Mapped);
                    self.items(group, &here)
                }
                _ => {
                    self.group(group, &here);
                    Vec::new()
                }
            },
        }
    }

    /// The item of `kind` from `group`, after the items of the steps its
    /// effect takes first, if the scene writes it as several.
    fn item(&mut self, kind: &'static Kind, group: &Group, place: &Place<'_>) -> Vec<Json> {
        if let Some(why) = self.drawn_otherwise(kind, group, place) {
            self.mapping.count(kind.match_name, Fate::Unsupported);
            self.mapping.unsupported(&place.at, why);
            return Vec::new();
        }
        self.mapping.count(kind.match_name, Fate::Mapped);
        let scene_kind = kind.scene_kind();
        let sink = Sink {
            registry: scene_kind.registry,
            kind: Some(scene_kind),
        };
        let effect = self.project.effects.get(kind.match_name);
        let place = Place {
            effect: effect.or(place.effect),
            ..place.clone()
        };
        let mut out = Out::default();
        let mut properties = Vec::new();
        let mut sub_items = Vec::new();
        group.children.iter().for_each(|child| match child {
            Child::Property(property) => properties.push(property),
            Child::Group(child) => match kind.part(&child.match_name) {
                Some(Part::Items) => {
                    sub_items.extend(self.items(child, &place.inside(&child.match_name)))
                }
                Some(Part::Rows) => {
                    let inner = place.inside(&child.match_name);
                    child
                        .children
                        .iter()
                        .for_each(|grandchild| match grandchild {
                            Child::Property(property) => properties.push(property),
                            Child::Group(nested) => {
                                self.group(nested, &inner.inside(&nested.match_name))
                            }
                        });
                }
                None if scene_kind.role == Role::Effect
                    && child.match_name == rows::EFFECT_BUILT_IN =>
                {
                    self.effect_built_in(child, &mut out, &place.inside(&child.match_name));
                }
                None => self.group(child, &place.inside(&child.match_name)),
            },
        });
        // An expression selector's amount becomes its parts.
        if let Some(at) = properties
            .iter()
            .position(|p| p.match_name == crate::parts::AMOUNT)
        {
            let amount = properties.remove(at);
            self.mapping.count(&amount.match_name, Fate::Mapped);
            let here = place.inside(&amount.match_name);
            // One that cannot be baked keeps no parts, and chooses nothing.
            if let Some((by, replaces_prior, parts)) = self.part_items(amount, &here) {
                out.keys.insert("by".into(), json!(by));
                if replaces_prior {
                    out.keys.insert("mode".into(), json!("replace"));
                }
                sub_items = parts;
            }
        }
        self.rows(
            &properties,
            kind.rows_for(&properties, |p| self.held(p)),
            sink,
            &mut out,
            &place,
        );
        if kind.match_name == ANIMATOR && tracks(&out) {
            // `.aep` text animators track in px of the layer, whatever the size.
            out.keys.insert("tracking-units".into(), json!("px"));
            if before_and_after(&properties) {
                out.keys.insert("track".into(), json!("around"));
            }
        }
        if kind.part(rows::DASHES).is_some() {
            self.repeat_dashes(&properties, &mut out, &place);
        }
        // When `ADBE Stroke` omits its Path parameter and does not select All Masks,
        // it defaults to the layer's first mask.
        if kind.match_name == "ADBE Stroke"
            && !properties
                .iter()
                .any(|p| p.match_name == "ADBE Stroke-0001")
            && out.keys.get("masks") != Some(&json!("all"))
            && let Some(key) = scene_kind.outline
            && let Some(id) = self.first_mask_id.as_ref()
        {
            out.keys.insert(key.into(), json!(id));
        }
        if kind.match_name == "APC Shatter" {
            self.shatter_post(&properties, &mut out, &place);
        }
        for (_, target) in rows::FRAME_TIMES
            .iter()
            .filter(|(item, _)| *item == kind.item)
        {
            let frame = 1.0 / place.frame_rate;
            let rest = sink
                .registry
                .target(target)
                .and_then(rest_json)
                .and_then(|rest| rest.as_f64());
            // The scene's rest is a frame at 24 a second, to a float's rounding.
            if frame.is_finite() && rest.is_none_or(|rest| (rest - frame).abs() > 1e-6) {
                out.keys.insert((*target).into(), json!(frame));
            }
        }
        let primary = match scene_kind.primary {
            // A gradient's stops come from its colours' row.
            Primary::Items(_) if sub_items.is_empty() => {
                out.keys.remove(kind.item).unwrap_or(Json::Array(sub_items))
            }
            Primary::Items(_) => Json::Array(sub_items),
            Primary::Property(name) => out
                .keys
                .remove(name)
                .inspect(|_| out.marks.rename(name, kind.item))
                .or_else(|| sink.registry.target(name).and_then(rest_json))
                .unwrap_or(Json::Null),
            Primary::Setting(name) => out
                .keys
                .remove(name)
                .unwrap_or_else(|| json!(scene_kind.setting(name).map(|s| s.default))),
        };
        let before = std::mem::take(&mut out.before);
        let mut keys = Map::new();
        keys.insert(kind.item.into(), primary);
        keys.extend(out.finish());
        if let Some(settings) = group.mask {
            self.mask(settings, &mut keys, &place);
        }
        // A step before shares the item's switch, which turns the whole
        // effect off, and writes its primary key as the item does.
        let steps = before.into_iter().map(|mut step| {
            let primary = match scene_kind.primary {
                Primary::Property(name) => step
                    .keys
                    .remove(name)
                    .or_else(|| sink.registry.target(name).and_then(rest_json))
                    .unwrap_or(Json::Null),
                _ => Json::Null,
            };
            let mut keys = Map::new();
            keys.insert(kind.item.into(), primary);
            keys.extend(step.finish());
            keys
        });
        let mut items: Vec<_> = steps.chain([keys]).collect();
        if !group.enabled {
            for keys in &mut items {
                keys.insert("hidden".into(), json!(true));
            }
        }
        items.into_iter().map(Json::Object).collect()
    }

    /// Repeats an odd count of a stroke's dash lengths to an even one, as
    /// the original does (`[4]` dashes as `[4, 4]`, `[4, 2, 1]` as
    /// `[4, 2, 1, 4, 2, 1]`): the scene's lengths come in dash and gap
    /// pairs. Five lengths repeat to ten, more than the scene's six, and are
    /// reported.
    fn repeat_dashes(&mut self, properties: &[&Property], out: &mut Out, place: &Place<'_>) {
        let given = rows::DASH_LENGTHS
            .iter()
            .take_while(|(match_name, _)| {
                properties
                    .iter()
                    .any(|p| p.match_name == *match_name && !p.hidden)
            })
            .count();
        match given {
            1 | 3 => {
                for i in 0..given {
                    let (from, to) = (rows::DASH_LENGTHS[i].1, rows::DASH_LENGTHS[given + i].1);
                    if let Some(value) = out.keys.get(from).cloned() {
                        out.keys.insert(to.into(), value);
                    }
                    if let Some(track) = out.anim.get(from).cloned() {
                        out.anim.insert(to.into(), track);
                    }
                }
            }
            5 => self.mapping.unsupported(
                &place.inside(rows::DASHES).at,
                "dashes of five lengths, which repeat to ten (drawn as six, the last gap 0)",
            ),
            _ => {}
        }
    }

    /// Built-in compositing options on an effect (`ADBE Effect Built In Params`):
    /// maps its effect opacity (`ADBE Effect Mask Opacity`) to the universal `mix`
    /// property, ignores empty groups, and reports any non-empty masks or unknown
    /// compositing options inside it.
    pub(super) fn effect_built_in(&mut self, group: &Group, out: &mut Out, place: &Place<'_>) {
        if group.hidden {
            return self.mapping.ignore(&group.match_name, NOT_APPLYING);
        }
        let mut opacity = Vec::new();
        let mut saw_other = false;
        for child in &group.children {
            match child {
                Child::Property(property) => {
                    if property.match_name == rows::EFFECT_MASK_OPACITY {
                        opacity.push(property);
                    } else if property.hidden {
                        self.mapping.ignore(&property.match_name, NOT_APPLYING);
                    } else {
                        saw_other = true;
                        self.unknown_property(property, &place.inside(&property.match_name));
                    }
                }
                Child::Group(nested) => {
                    let here = place.inside(&nested.match_name);
                    if nested.hidden {
                        self.mapping.ignore(&nested.match_name, NOT_APPLYING);
                    } else if nested.properties().any(|property| !property.hidden) {
                        saw_other = true;
                        self.mapping.count(&nested.match_name, Fate::Unsupported);
                        self.mapping
                            .unsupported(&here.at, "an effect's compositing options");
                    } else {
                        self.mapping.ignore(&nested.match_name, "empty");
                    }
                }
            }
        }
        if !opacity.is_empty() {
            let sink = Sink {
                registry: &EFFECT_COMMON,
                kind: None,
            };
            self.rows(&opacity, &rows::EFFECT_BUILT_IN_ROWS, sink, out, place);
        } else if !saw_other {
            self.mapping.ignore(&group.match_name, "empty");
        }
    }

    /// Resolves `APC Shatter` light type and validates non-extrusion features
    /// (preview views, pieces-only render, separate custom/texture layers, and
    /// active shatter forces or thresholds).
    fn shatter_post(&mut self, properties: &[&Property], out: &mut Out, place: &Place<'_>) {
        let static_number = |match_name: &str| -> Option<f64> {
            if let Some(prop) = properties.iter().find(|p| p.match_name == match_name) {
                match &prop.value {
                    Stream::Static(Value::Number(n)) => Some(*n),
                    Stream::Animated(keys) => match one_value(keys) {
                        Some(Value::Number(n)) => Some(*n),
                        _ => None,
                    },
                    _ => None,
                }
            } else {
                let param = place.effect?.parameter(match_name)?;
                match &param.control {
                    Control::Slider { default, .. } | Control::Angle { default } => Some(*default),
                    Control::Popup { default, .. } => Some(f64::from(*default)),
                    Control::Checkbox { default } => Some(f64::from(u8::from(*default))),
                    _ => None,
                }
            }
        };

        if static_number("APC Shatter-0002").is_none_or(|v| (v - 1.0).abs() > 1e-6) {
            self.mapping.unsupported(
                &place.inside("APC Shatter-0002").at,
                "a shatter preview view (drawn rendered)",
            );
        }
        if static_number("APC Shatter-0004").is_some_and(|v| (v - 3.0).abs() <= 1e-6) {
            self.mapping.unsupported(
                &place.inside("APC Shatter-0004").at,
                "shatter pieces-only render mode",
            );
        }

        let own_id = self.writing.map(|(_, l)| l.id);
        let names_other_layer = |match_name: &str| -> bool {
            let Some(prop) = properties.iter().find(|p| p.match_name == match_name) else {
                return false;
            };
            match &prop.value {
                Stream::Static(Value::Number(n)) => *n != 0.0,
                Stream::Static(Value::Layer(id)) => *id != 0 && own_id != Some(*id),
                _ => true,
            }
        };
        if names_other_layer("APC Shatter-0008") {
            self.mapping.unsupported(
                &place.inside("APC Shatter-0008").at,
                "a custom shatter map layer",
            );
        }
        for (suffix, what) in [
            ("APC Shatter-0062", "a separate shatter texture layer"),
            ("APC Shatter-0066", "a separate shatter texture layer"),
            ("APC Shatter-0070", "a separate shatter texture layer"),
        ] {
            if names_other_layer(suffix) {
                self.mapping.unsupported(&place.inside(suffix).at, what);
                break;
            }
        }

        let is_zero = |match_name: &str| static_number(match_name).is_some_and(|v| v.abs() <= 1e-6);
        let force1 = !is_zero("APC Shatter-0028") && !is_zero("APC Shatter-0030");
        let force2 = !is_zero("APC Shatter-0036") && !is_zero("APC Shatter-0038");
        let threshold = !is_zero("APC Shatter-0018");
        if force1 || force2 || threshold {
            self.mapping
                .unsupported(&place.at, "shatter physics forces (drawn unshattered)");
        }

        match static_number("APC Shatter-0108").map(|v| v.round() as i64) {
            Some(1) => {
                out.keys.insert("light-type".into(), json!("point"));
            }
            Some(2) => {
                out.keys.insert("light-type".into(), json!("distant"));
            }
            Some(3) => {
                let has_comp_light = self.writing.is_some_and(|(comp, _)| {
                    comp.layers
                        .iter()
                        .any(|l| l.kind == LayerKind::Light && l.switches.enabled)
                });
                if has_comp_light {
                    self.mapping.unsupported(
                        &place.inside("APC Shatter-0108").at,
                        "a shatter effect linked to a composition light",
                    );
                    out.keys.insert("light-type".into(), json!("distant"));
                }
            }
            _ => {
                self.mapping.unsupported(
                    &place.inside("APC Shatter-0108").at,
                    "an animated shatter light type",
                );
                out.keys.insert("light-type".into(), json!("distant"));
            }
        }
    }

    /// A group that is not an item, by its policy; one without a policy is
    /// unsupported.
    pub(super) fn group(&mut self, group: &Group, place: &Place<'_>) {
        let name = group.match_name.as_str();
        if group.hidden {
            return self.mapping.ignore(name, NOT_APPLYING);
        }
        match rows::policy(name) {
            Some(Policy::Ignore(why)) => self.mapping.ignore(name, why),
            Some(Policy::Control) => {
                self.mapping
                    .ignore(name, "an expression control, which draws nothing");
                self.control(group, place);
            }
            Some(Policy::OnlyEmpty(why)) => {
                match group.properties().any(|property| !property.hidden) {
                    false => self.mapping.ignore(name, "empty"),
                    true => {
                        self.mapping.count(name, Fate::Unsupported);
                        self.mapping.unsupported(&place.at, why);
                    }
                }
            }
            Some(Policy::Styles) => {
                self.styles(group, place);
            }
            // Its layer reports drawing nothing in its place.
            Some(Policy::Through | Policy::InPlace) | None => {
                self.mapping.count(name, Fate::Unsupported);
                self.mapping.unsupported(&place.at, format!("`{name}`"));
            }
        }
    }
}

impl Walk<'_> {
    /// The finish items of a layer's styles group ([D99], [D171], [D226]):
    /// each colour overlay switched on and laid by normal, and each drop
    /// shadow, inset shadow, outer glow, inner glow and outline switched on,
    /// in the group's order. Every other style switched on is unsupported, and one switched off,
    /// or the group's own blending options, is ignored.
    ///
    /// [D99]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D099-layer-finishes-draw-where-the-layer-lands.md
    /// [D171]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D171-layer-finish-shadows-render-where-the-layer-lands.md
    /// [D226]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D226-outline-inner-shadow-and-glow-finishes.md
    pub(super) fn styles(&mut self, group: &Group, place: &Place<'_>) -> Vec<Json> {
        self.mapping
            .ignore(&group.match_name, "layer styles, all switched off");
        let mut finish = Vec::new();
        for child in &group.children {
            match child {
                Child::Group(style) if style.enabled && style.match_name == rows::OVERLAY_STYLE => {
                    let here = place.inside(&style.match_name);
                    match style
                        .properties()
                        .any(|p| p.match_name == rows::OVERLAY_STYLE_MODE)
                    {
                        true => {
                            self.mapping.count(&style.match_name, Fate::Unsupported);
                            self.mapping.unsupported(
                                &here.at,
                                "a colour overlay laid by another blend mode than normal",
                            );
                        }
                        false => finish.extend(self.child_items(style, place)),
                    }
                }
                Child::Group(style)
                    if style.enabled
                        && (style.match_name == rows::SHADOW_STYLE
                            || rows::STYLE_FINISHES.contains(&style.match_name.as_str())
                            || style.match_name == rows::BEVEL_EMBOSS_STYLE
                            || style.match_name == rows::GRADIENT_OVERLAY_STYLE) =>
                {
                    finish.extend(self.child_items(style, place));
                }
                Child::Group(style) if style.enabled && !style.match_name.starts_with("ADBE") => {
                    self.mapping.count(&style.match_name, Fate::Unsupported);
                    let what = style.match_name.split('/').next().unwrap_or_default();
                    self.mapping.unsupported(
                        &place.inside(&style.match_name).at,
                        format!("the layer style `{what}`"),
                    );
                }
                Child::Group(style) => self.mapping.count(&style.match_name, Fate::Ignored),
                Child::Property(property) => {
                    self.mapping.count(&property.match_name, Fate::Ignored);
                }
            }
        }
        finish
    }

    /// Records an expression control with its values.
    fn control(&mut self, group: &Group, place: &Place<'_>) {
        let definition = self.project.effects.get(&group.match_name);
        let name = group
            .name
            .clone()
            .or_else(|| definition.map(|d| d.name.clone()))
            .unwrap_or_else(|| group.match_name.clone());
        let stored = |p: &Property| match &p.value {
            Stream::Static(value) => serde_json::to_value(value),
            Stream::Animated(keys) => serde_json::to_value(keys),
        };
        let values = match definition {
            // Every parameter, those the project leaves at their default too.
            Some(definition) => definition
                .parameters
                .iter()
                .filter(|d| !d.match_name.ends_with("-0000"))
                .map(|d| {
                    let value = match group.properties().find(|p| p.match_name == d.match_name) {
                        Some(p) => stored(p),
                        None => serde_json::to_value(&d.control).map(|c| json!({ "default": c })),
                    };
                    (d.name.clone(), value.unwrap_or(Json::Null))
                })
                .collect(),
            None => group
                .properties()
                .map(|p| (p.match_name.clone(), stored(p).unwrap_or(Json::Null)))
                .collect(),
        };
        self.mapping.controls.push(ControlReport {
            at: place.at.clone(),
            name,
            kind: group.match_name.clone(),
            values,
        });
    }
}

/// Puts a track for `name` into `out`, with the resting value its first key
/// gives where the scene needs one: a component's, or a kind's primary
/// property's.
pub(super) fn insert(
    out: &mut Out,
    sink: Sink,
    name: &str,
    component: Option<Target>,
    written: Written,
    source: Option<usize>,
) {
    // Where the resting value is: a component of a whole value, or the key.
    let rest = match component {
        Some(c) => format!("{}/{}", c.prop.name(), c.component.unwrap_or(0)),
        None => name.to_owned(),
    };
    let (marked, rest_written) = match written {
        Written::Value(value) => {
            match component {
                Some(component) => out.set_component(component, value),
                None => {
                    out.keys.insert(name.into(), value);
                }
            }
            (vec![rest], true)
        }
        Written::Track { keys, first } => {
            out.anim.insert(name.into(), keys);
            let rest_written = match component {
                Some(component) => {
                    out.set_component(component, first);
                    true
                }
                None if primary_property(sink.kind) == Some(name) => {
                    out.keys.insert(name.into(), first);
                    true
                }
                None => false,
            };
            (vec![format!("anim/{name}"), rest], rest_written)
        }
    };
    let Some(source) = source else { return };
    for (i, path) in marked.into_iter().enumerate() {
        // A track's resting value is marked only where it was written.
        if i == 0 || rest_written {
            out.marks.add(path, source);
        }
    }
}

/// The property a kind's key holds, if it holds one.
fn primary_property(kind: Option<&ItemKind>) -> Option<&'static str> {
    match kind?.primary {
        Primary::Property(name) => Some(name),
        _ => None,
    }
}

/// The scene value a target rests at when the object sets none, where that
/// is a fixed value.
fn rest_json(target: Target) -> Option<Json> {
    let Rest::Value(value) = &target.prop.spec().rest else {
        return None;
    };
    let whole = match value {
        nakkash_format::Value::Number(n) => num(*n),
        nakkash_format::Value::Point([x, y]) => json!([num(*x), num(*y)]),
        nakkash_format::Value::Color([r, g, b, a]) => json!([num(*r), num(*g), num(*b), num(*a)]),
        _ => return None,
    };
    match (target.component, whole) {
        (Some(i), Json::Array(parts)) => parts.get(i).cloned(),
        (_, whole) => Some(whole),
    }
}

/// How `row`'s values become the scene's at `place`: an effect's point
/// parameter is stored in fractions of the layer's effect space, so it
/// becomes pixels of that space, measured from the layer's origin, or from
/// where the parameter rests for a row that converts [`Convert::FromRest`],
/// to the middle of the px it names for [`Convert::PixelMiddle`]; a value
/// the row keeps in fractions of the layer's source (a mask's path, a
/// layer's anchor point) becomes pixels of the source.
fn convert(row: &Row, place: &Place<'_>) -> Convert {
    let rest = place
        .effect
        .and_then(|effect| effect.parameter(row.match_name))
        .and_then(|parameter| match &parameter.control {
            Control::Point { default } => Some(default),
            _ => None,
        });
    match (rest, row.convert) {
        // Measured from where the parameter rests: its default, in px.
        (Some(default), Convert::FromRest) => Convert::Sized {
            size: place.size,
            origin: [0, 1].map(|i| default.get(i).copied().unwrap_or(0.5) * place.size[i]),
        },
        (Some(_), Convert::PixelMiddle) => Convert::Sized {
            size: place.size,
            origin: place.origin.map(|o| o - 0.5),
        },
        (Some(_), _) => Convert::Sized {
            size: place.size,
            origin: place.origin,
        },
        (None, Convert::OfWidth(share)) => Convert::Times(share * place.size[0]),
        (None, Convert::OfDiagonal(share)) => {
            Convert::Times(share * place.size[0].hypot(place.size[1]))
        }
        (None, Convert::PathIn(_)) => Convert::PathIn(place.source_unit),
        (None, Convert::Sized { origin, .. }) => Convert::Sized {
            size: place.source_unit,
            origin,
        },
        (None, convert) => convert,
    }
}

/// A row's default as a project value, if it has one here.
fn default_value(row: &Row, place: &Place<'_>) -> Option<Value> {
    Some(match row.default {
        Missing::Absent => return None,
        Missing::Number(n) => Value::Number(n),
        Missing::Vector(v) => Value::Vector2(v),
        Missing::Color([r, g, b, a]) => Value::Color(crate::model::Color { r, g, b, a }),
        Missing::CompCentre => Value::Vector2(place.comp_size.map(|n| n / 2.0)),
        Missing::CameraZoom => Value::Number(default_zoom(place.comp_size[0])),
        Missing::CameraPosition => {
            let [width, height] = place.comp_size;
            Value::Vector3([width / 2.0, height / 2.0, -default_zoom(width)])
        }
        Missing::SourceCentre => Value::Vector2(place.anchor_rest),
        Missing::Parameter => {
            let parameter = place.effect?.parameter(row.match_name)?;
            match &parameter.control {
                Control::Slider { default, .. } | Control::Angle { default } => {
                    Value::Number(*default)
                }
                Control::Checkbox { default } => Value::Number(f64::from(u8::from(*default))),
                Control::Popup { default, .. } => Value::Number(f64::from(*default)),
                Control::Color { default } => Value::Color(*default),
                Control::Point { default } => Value::Vector2([
                    default.first().copied().unwrap_or(0.5),
                    default.get(1).copied().unwrap_or(0.5),
                ]),
                // A mask the effect reads, by its index among the layer's
                // masks: it rests at 0, no mask (D179).
                Control::Other { code: PATH_CONTROL } => Value::Number(0.0),
                Control::Layer | Control::Other { .. } => return None,
            }
        }
    })
}

/// The SDK's code for a path parameter: one of the layer's masks, which
/// the project stores as its index among them, 0 for none.
const PATH_CONTROL: u32 = 12;

/// `n` and `noun`, in the plural when `n` is not one.
pub(super) fn plural(n: usize, noun: &str) -> String {
    match n {
        1 => format!("1 {noun}"),
        _ => format!("{n} {noun}s"),
    }
}

/// A property's range as the format writes it: `0..=1`, or `0..` with no top.
pub(super) fn range_text((lo, hi): (f64, f64)) -> String {
    match hi {
        f64::INFINITY => format!("{}..", nakkash_format::fmt_num(lo)),
        _ => format!(
            "{}..={}",
            nakkash_format::fmt_num(lo),
            nakkash_format::fmt_num(hi)
        ),
    }
}

impl Walk<'_> {
    /// The number `property`'s expression holds it at all the time, if it
    /// has one that does ([`held_number`]).
    pub(super) fn held(&self, property: &Property) -> Option<f64> {
        let enabled = property.expression.as_ref().is_some_and(|e| e.enabled);
        enabled
            .then(|| self.bakes.get(property))
            .flatten()
            .and_then(held_number)
    }
}

/// The number an expression gave at every frame it was evaluated, if it
/// gave one number all the time: a menu or checkbox an expression reads
/// off a control, such as a template's style picker.
fn held_number(bake: &Bake) -> Option<f64> {
    let Ok(samples) = &bake.outcome else {
        return None;
    };
    let Sampled::Numbers { channels, .. } = &samples.values else {
        return None;
    };
    let [channel] = channels.as_slice() else {
        return None;
    };
    let first = *channel.first()?;
    channel.iter().all(|v| *v == first).then_some(first)
}

/// The one value every key of `keys` holds, if they all hold the same.
pub(super) fn one_value(keys: &[Keyframe]) -> Option<&Value> {
    let first = &keys.first()?.value;
    keys.iter().all(|key| key.value == *first).then_some(first)
}

/// Whether `stream` holds the number 0 all the time.
fn always_zero(stream: &Stream) -> bool {
    let value = match stream {
        Stream::Static(value) => Some(value),
        Stream::Animated(keys) => one_value(keys),
    };
    matches!(value, Some(Value::Number(n)) if *n == 0.0)
}
