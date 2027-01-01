//! An animation as the layered project every format maps through: each
//! layer a layer, each composition a composition of the size it is cut to,
//! and shapes, masks and effects by the match names they were exported from.
//!
//! What the player leaves out is left out here too and noted, with where it
//! is: nothing is dropped in silence.

use std::collections::{HashMap, HashSet};

use crate::format::{Embedded, Note};
use crate::layered::{Numbers, REMAP, groups};
use crate::marks::Marks;
use crate::model::{
    AutoOrient, BlendMode, Child, CompMarker, Composition, ControlKind, Expression, Footage, Group,
    Item, ItemKind, Layer as Made, LayerKind, Marker, MaskSettings, Path, Project, Property,
    Source, Span, Stream, TrackMatte, Value,
};
use crate::template::Control;
use crate::timeline::whole;

use super::CAMERA;
use super::model::{
    Animation, Asset, AssetKind, Content, File, Layer, Mask, Properties, Property as Kept, Raw,
    Track,
};
use shape::{outline, web_color};
use stream::{Clock, number, part, point, space, stream};

mod effect;
mod expression;
mod glyphs;
mod shape;
mod stream;
mod text;

/// The most layers a file may become: a composition drawn at several sizes
/// is one of each.
const MOST: usize = 500_000;
/// The most notes kept.
const NOTES: usize = 10_000;
/// How many compositions deep the lowering follows.
const DEEPEST: usize = 40;
/// The most frames a composition nobody ends lasts.
const LONGEST: f64 = 1_000_000.0;
/// How far a camera that sees no perspective stands from the picture, in px.
const FAR: f64 = 1e7;

/// What a file becomes.
pub(super) struct Lowered {
    pub(super) project: Project,
    pub(super) notes: Vec<Note>,
    /// What each animation lets a player set, by its composition.
    pub(super) panels: Vec<(u32, Vec<Control>)>,
    /// The fonts made of the outlines its texts keep.
    pub(super) fonts: Vec<Embedded>,
}

/// Every animation of `file` as a composition of its own.
pub(super) fn lower(file: &File) -> Lowered {
    let mut numbers = Numbers::default();
    let mut lowered = Lowered {
        project: Project::of(Vec::new()),
        notes: Vec::new(),
        panels: Vec::new(),
        fonts: Vec::new(),
    };
    for (place, animation) in file.animations.iter().enumerate() {
        let mut lowering = Lowering {
            animation,
            assets: animation
                .assets
                .iter()
                .rev()
                .map(|asset| (asset.id.as_str(), asset))
                .collect(),
            numbers: &mut numbers,
            items: Vec::new(),
            notes: Vec::new(),
            item: None,
            within: Vec::new(),
            compositions: HashMap::new(),
            needed: HashMap::new(),
            files: HashMap::new(),
            solids: HashMap::new(),
            marks: Marks::default(),
            count: 0,
            fonts: glyphs::Fonts::of(animation, place),
        };
        let root = lowering.root();
        let mut items = lowering.items;
        let panel = lowering.marks.panel(&mut items, &[root]);
        if !panel.is_empty() {
            lowered.panels.push((root, panel));
        }
        items.sort_by_key(|item| item.id != root);
        lowered.project.items.extend(items);
        lowered.notes.extend(lowering.notes);
        lowered.fonts.extend(lowering.fonts.made());
    }
    lowered
}

/// Notes `what` of the composition `item` was not carried over `at` a place.
fn note(notes: &mut Vec<Note>, item: Option<u32>, at: &str, what: &str) {
    if notes.len() < NOTES {
        notes.push(Note {
            item,
            at: at.to_owned(),
            what: what.to_owned(),
        });
    }
}

/// The walk over one animation.
struct Lowering<'a> {
    animation: &'a Animation,
    assets: HashMap<&'a str, &'a Asset>,
    numbers: &'a mut Numbers,
    items: Vec<Item>,
    notes: Vec<Note>,
    /// The composition whose layers are being made.
    item: Option<u32>,
    /// The assets being drawn, each in the one before.
    within: Vec<&'a str>,
    /// The compositions made, by their asset and size.
    compositions: HashMap<(&'a str, [u16; 2]), u32>,
    /// The second of each composition its layers are read to.
    needed: HashMap<u32, f64>,
    /// The footage made, by asset.
    files: HashMap<&'a str, (u32, [f64; 2])>,
    /// The solids made, by size and colour.
    solids: HashMap<([u32; 2], &'a str), u32>,
    /// What a player may set.
    marks: Marks<String>,
    count: usize,
    fonts: glyphs::Fonts,
}

impl<'a> Lowering<'a> {
    /// The animation's own composition.
    fn root(&mut self) -> u32 {
        let animation = self.animation;
        let id = self.numbers.next();
        self.item = Some(id);
        // The player shows whole frames, from the one its first rounds to.
        let first = animation.first.round();
        let frames = (animation.last - animation.first).floor().max(1.0);
        let clock = Clock {
            first,
            rate: animation.frame_rate,
        };
        for problem in &animation.problems {
            note(&mut self.notes, None, &problem.at, &problem.what);
        }
        for (key, times) in &animation.skipped {
            let what = format!("a key the reader does not know ({times})");
            note(&mut self.notes, None, key, &what);
        }
        let duration = frames / animation.frame_rate;
        let layers = self.layers(&animation.layers, clock, duration, "");
        let mut composition =
            Composition::new(whole(animation.size), animation.frame_rate, duration);
        composition.background.a = 0.0;
        composition.layers = layers;
        composition.markers = animation
            .markers
            .iter()
            .map(|marker| CompMarker {
                time: clock.at(marker.frame),
                marker: Marker {
                    comment: marker.comment.clone(),
                    duration: marker.frames / animation.frame_rate,
                    ..Marker::default()
                },
            })
            .collect();
        self.items.push(Item {
            id,
            name: animation.name.clone(),
            folder: None,
            kind: ItemKind::Composition(composition),
        });
        self.last();
        id
    }

    /// Ends each composition where its layers do, or where nothing reads it
    /// any more.
    fn last(&mut self) {
        let frame = 1.0 / self.animation.frame_rate;
        for item in &mut self.items {
            let ItemKind::Composition(composition) = &mut item.kind else {
                continue;
            };
            let Some(needed) = self.needed.get(&item.id) else {
                continue;
            };
            let ends = composition.layers.iter().map(|layer| layer.out_point);
            let last = ends.fold(0.0, f64::max).min(LONGEST * frame);
            let duration = last.min(*needed).max(frame);
            composition.duration = duration;
            composition.work_area.end = duration;
            for layer in &mut composition.layers {
                if layer.out_point >= last {
                    layer.out_point = duration.max(layer.in_point);
                }
            }
        }
    }

    /// `layers` of one composition, on `clock`, which lasts `duration`
    /// seconds; `at` is where it is.
    fn layers(&mut self, layers: &'a [Layer], clock: Clock, duration: f64, at: &str) -> Vec<Made> {
        let ids: Vec<u32> = layers.iter().map(|_| self.numbers.next()).collect();
        let mut by_index = HashMap::new();
        for (layer, id) in layers.iter().zip(&ids) {
            if let Some(index) = layer.index {
                by_index.entry(index).or_insert(*id);
            }
        }
        let deep = deep(layers);
        let mut made = Vec::with_capacity(layers.len());
        for ((layer, id), deep) in layers.iter().zip(ids).zip(&deep) {
            self.count += 1;
            if self.count > MOST {
                let what = format!("more than {MOST} layers (the rest left out)");
                if self.count == MOST + 1 {
                    note(&mut self.notes, self.item, at, &what);
                }
                break;
            }
            let stage = Stage {
                clock,
                duration,
                deep: *deep,
                by_index: &by_index,
            };
            made.push(self.layer(layer, id, &stage, at));
        }
        if deep.contains(&true) {
            made.push(self.camera(duration));
        }
        made
    }

    /// A camera so far away that depth changes neither size nor place, as
    /// the player lays layers in space flat.
    fn camera(&mut self, duration: f64) -> Made {
        let span = Span {
            start: 0.0,
            end: duration,
        };
        let mut camera = Made::new(self.numbers.next(), "Camera", LayerKind::Camera, span);
        camera.start_time = 0.0;
        let size = self.size();
        let still =
            |name: &str, value: Value| Child::from(Property::new(name, Stream::Static(value)));
        let position = Value::Vector3([size[0] / 2.0, size[1] / 2.0, -FAR]);
        camera.properties.children = vec![
            Group::new(groups::TRANSFORM, vec![still("ADBE Position", position)]).into(),
            Group::new(
                "ADBE Camera Options Group",
                vec![still("ADBE Camera Zoom", Value::Number(FAR))],
            )
            .into(),
        ];
        camera
    }

    /// The size of the composition being made.
    fn size(&self) -> [f64; 2] {
        let within = self
            .compositions
            .iter()
            .find(|(_, id)| Some(**id) == self.item);
        match within {
            Some(((_, size), _)) => size.map(f64::from),
            None => self.animation.size,
        }
    }

    /// `layer`, with the number `id`, on its `stage`.
    fn layer(&mut self, layer: &'a Layer, id: u32, stage: &Stage<'_>, at: &str) -> Made {
        let at = match at.is_empty() {
            true => layer.name.clone(),
            false => format!("{at}/{}", layer.name),
        };
        let clock = stage.clock;
        // Past the end of the composition it shows nothing.
        let far = LONGEST / clock.rate;
        let span = Span {
            start: clock.at(layer.first).clamp(-far, far),
            end: clock.at(layer.last).clamp(-far, far),
        };
        let mut made = Made::new(id, layer.name.clone(), LayerKind::Av, span);
        if made.out_point > stage.duration {
            made.out_point = stage.duration.max(made.in_point);
        }
        made.start_time = 0.0;
        made.switches.enabled = !layer.hidden && !layer.cuts;
        made.switches.three_d = stage.deep;
        if layer.oriented {
            made.switches.orient = AutoOrient::AlongPath;
        }
        let unit = self.content(layer, &mut made, stage, &at);
        made.blend_mode = match blend(layer.blend) {
            Some(mode) => mode,
            None => {
                let what = format!("the blend mode {} (drawn as normal)", layer.blend);
                note(&mut self.notes, self.item, &at, &what);
                BlendMode::Normal
            }
        };
        let find = |index: i64| stage.by_index.get(&index).copied();
        match layer.parent.map(find) {
            Some(Some(parent)) if parent != id => made.parent = Some(parent),
            Some(_) => note(
                &mut self.notes,
                self.item,
                &at,
                "a parent that is not there (drawn without one)",
            ),
            None => {}
        }
        if let Some(matte) = layer.matte {
            made.track_matte = match u8::try_from(matte.mode) {
                Ok(mode) => TrackMatte::from(mode),
                Err(_) => TrackMatte::None,
            };
            made.matte_layer = matte.layer.and_then(find);
            if matte.layer.is_some() && made.matte_layer.is_none() {
                made.track_matte = TrackMatte::None;
                let what = "a matte that is not there (drawn without one)";
                note(&mut self.notes, self.item, &at, what);
            }
        }
        let transform = self.transform(layer, unit, stage, &at);
        let children = &mut made.properties.children;
        children.push(Group::new(groups::TRANSFORM, transform).into());
        if !layer.masks.is_empty() {
            let masks = layer.masks.iter().zip(1_u32..);
            let masks = masks
                .map(|(mask, number)| self.mask(mask, number, unit, clock, &at).into())
                .collect();
            children.push(Group::new(groups::MASKS, masks).into());
        }
        let effects = self.effects(layer, stage, &at);
        if !effects.is_empty() {
            children.push(Group::new(groups::EFFECTS, effects).into());
        }
        // Expressions name what a layer has by these numbers.
        for child in &mut made.properties.children {
            if let Child::Group(group) = child {
                group.number = match group.match_name.as_str() {
                    groups::VECTORS | groups::TEXT => Some(2),
                    groups::MASKS => Some(3),
                    groups::EFFECTS => Some(4),
                    groups::TRANSFORM => Some(6),
                    _ => None,
                };
            }
        }
        made
    }

    /// What `layer` draws, into `made`; the size its anchor point and masks
    /// are kept in fractions of.
    fn content(
        &mut self,
        layer: &'a Layer,
        made: &mut Made,
        stage: &Stage<'_>,
        at: &str,
    ) -> [f64; 2] {
        const NONE: [f64; 2] = [1.0, 1.0];
        let clock = stage.clock;
        match &layer.content {
            Content::Null => made.switches.null = true,
            Content::Other(code) => {
                made.switches.null = true;
                let what = match *code {
                    CAMERA => "a camera (the player looks through none)".to_owned(),
                    code => format!("a layer of the kind {code} (drawn as nothing)"),
                };
                note(&mut self.notes, self.item, at, &what);
            }
            Content::Shapes(shapes) => {
                made.kind = LayerKind::Shape;
                let shapes = self.shapes(shapes, clock, at);
                let root = Group::new(groups::VECTORS, shapes);
                made.properties.children.push(root.into());
            }
            Content::Text(text) => {
                made.kind = LayerKind::Text;
                let text = self.text(text, layer, clock, at);
                made.properties.children.push(text.into());
            }
            Content::Solid { size, color } => {
                let sides = size.map(|side| side.round().clamp(1.0, 30_000.0) as u32);
                let id = *self.solids.entry((sides, color)).or_insert_with(|| {
                    let id = self.numbers.next();
                    let source = Source::Solid {
                        color: web_color(color),
                    };
                    self.items.push(footage(id, color.clone(), sides, source));
                    id
                });
                made.source = Some(id);
                return sides.map(f64::from);
            }
            Content::Image { asset } | Content::Sound { asset } => {
                let sound = matches!(layer.content, Content::Sound { .. });
                match self.file(asset, sound) {
                    Some((id, size)) => {
                        made.source = Some(id);
                        return size;
                    }
                    None => {
                        made.switches.null = true;
                        let what = format!("the asset `{asset}`, which is not there");
                        note(&mut self.notes, self.item, at, &what);
                    }
                }
            }
            Content::Composition { asset, size, remap } => {
                let Some((id, size)) = self.composition(asset, *size, at) else {
                    made.switches.null = true;
                    return NONE;
                };
                made.source = Some(id);
                // The player keeps outlines to the very end.
                made.switches.continuous = true;
                made.start_time = clock.at(layer.start);
                made.stretch = layer.stretch;
                let reads = match remap {
                    Some(remap) => {
                        let value = stream(remap, clock, number(1.0), None);
                        let value = self.finished(REMAP, value, remap, at);
                        made.properties.children.push(value.into());
                        f64::INFINITY
                    }
                    None => (made.out_point - made.start_time) / made.stretch,
                };
                // One that runs backwards is read from where it starts.
                let reads = match made.stretch > 0.0 {
                    true => reads,
                    false => f64::INFINITY,
                };
                let needed = self.needed.entry(id).or_insert(0.0);
                *needed = needed.max(reads);
                return size.map(f64::from);
            }
        }
        NONE
    }

    /// The composition of `asset` cut to `size`, and that size whole; none
    /// where it is not there or in itself, which is noted.
    fn composition(&mut self, asset: &'a str, size: [f64; 2], at: &str) -> Option<(u32, [u16; 2])> {
        let Some(Asset {
            name,
            kind: AssetKind::Layers(layers),
            ..
        }) = self.assets.get(asset).copied()
        else {
            let what = format!("the composition `{asset}`, which is not there");
            note(&mut self.notes, self.item, at, &what);
            return None;
        };
        let size = whole(match size[0] >= 1.0 && size[1] >= 1.0 {
            true => size,
            false => self.animation.size,
        });
        if self.within.contains(&asset) || self.within.len() >= DEEPEST {
            let what = format!("the composition `{asset}` inside itself (left out)");
            note(&mut self.notes, self.item, at, &what);
            return None;
        }
        if let Some(id) = self.compositions.get(&(asset, size)) {
            return Some((*id, size));
        }
        let id = self.numbers.next();
        self.compositions.insert((asset, size), id);
        let name = name.clone().unwrap_or_else(|| asset.to_owned());
        let outer = self.item.replace(id);
        self.within.push(asset);
        let clock = Clock {
            first: 0.0,
            rate: self.animation.frame_rate,
        };
        let layers = self.layers(layers, clock, f64::INFINITY, &name);
        self.within.pop();
        self.item = outer;
        let mut composition = Composition::new(size, self.animation.frame_rate, 0.0);
        composition.layers = layers;
        self.items.push(Item {
            id,
            name,
            folder: None,
            kind: ItemKind::Composition(composition),
        });
        Some((id, size))
    }

    /// The picture or `sound` of `asset`, and its size.
    fn file(&mut self, asset: &'a str, sound: bool) -> Option<(u32, [f64; 2])> {
        if let Some(found) = self.files.get(asset) {
            return Some(*found);
        }
        let Some(Asset {
            id: named,
            name,
            kind: AssetKind::File { path, size },
        }) = self.assets.get(asset).copied()
        else {
            return None;
        };
        let sides = match sound {
            true => [0, 0],
            false => size.map(|side| side.round().clamp(1.0, 30_000.0) as u32),
        };
        let id = self.numbers.next();
        let source = Source::File {
            path: Some(path.clone()),
        };
        let name = name.clone().unwrap_or_else(|| named.clone());
        self.items.push(footage(id, name, sides, source));
        let found = (id, sides.map(|side| f64::from(side.max(1))));
        self.files.insert(asset, found);
        Some(found)
    }

    /// Where `layer` sits; its anchor point in fractions of `unit`.
    fn transform(
        &mut self,
        layer: &Layer,
        unit: [f64; 2],
        stage: &Stage<'_>,
        at: &str,
    ) -> Vec<Child> {
        let clock = stage.clock;
        let given = &layer.transform;
        let mut made: Vec<Child> = Vec::new();
        let zero = |values: Vec<f64>| Kept {
            value: Track::Still(Raw::Numbers(values)),
            expression: None,
            slot: None,
        };
        // The player starts from zero where the file leaves a value out,
        // the layered project from a middle.
        let anchor = given
            .get("a")
            .cloned()
            .unwrap_or_else(|| zero(vec![0.0; 3]));
        let into = [1.0 / unit[0], 1.0 / unit[1]];
        let value = match stage.deep {
            true => stream(
                &anchor,
                clock,
                // Its depth is in shares of the height ([D507]).
                space([into[0], into[1], into[1]], 0.0),
                Some([into[0], into[1], into[1]]),
            ),
            false => stream(&anchor, clock, point(into), Some([into[0], into[1], 1.0])),
        };
        made.push(
            self.finished("ADBE Anchor Point", value, &anchor, at)
                .into(),
        );
        let axes = ["px", "py", "pz"].map(|key| given.get(key));
        if axes.iter().any(Option::is_some) {
            let mut whole =
                Property::new("ADBE Position", Stream::Static(Value::Vector3([0.0; 3])));
            whole.separated = true;
            whole.hidden = true;
            made.push(whole.into());
            let names = ["ADBE Position_0", "ADBE Position_1", "ADBE Position_2"];
            let nothing = zero(vec![0.0]);
            for (axis, name) in axes.iter().zip(names).take(2 + usize::from(stage.deep)) {
                let axis = axis.unwrap_or(&nothing);
                let value = stream(axis, clock, number(1.0), None);
                made.push(self.finished(name, value, axis, at).into());
            }
        } else {
            let position = given
                .get("p")
                .cloned()
                .unwrap_or_else(|| zero(vec![0.0; 3]));
            let value = match stage.deep {
                true => stream(&position, clock, space([1.0; 3], 0.0), Some([1.0; 3])),
                false => stream(&position, clock, point([1.0; 2]), Some([1.0; 3])),
            };
            made.push(self.finished("ADBE Position", value, &position, at).into());
        }
        if let Some(scale) = given.get("s") {
            let value = match stage.deep {
                true => stream(scale, clock, space([0.01; 3], 100.0), None),
                false => stream(scale, clock, point([0.01; 2]), None),
            };
            made.push(self.finished("ADBE Scale", value, scale, at).into());
        }
        for (key, name) in [
            ("r", "ADBE Rotate Z"),
            ("rz", "ADBE Rotate Z"),
            ("rx", "ADBE Rotate X"),
            ("ry", "ADBE Rotate Y"),
        ] {
            if key == "r" && given.contains_key("rz") {
                continue;
            }
            if matches!(key, "rx" | "ry") && !stage.deep {
                continue;
            }
            if let Some(turn) = given.get(key) {
                let value = stream(turn, clock, number(1.0), None);
                made.push(self.finished(name, value, turn, at).into());
            }
        }
        if let Some(orient) = given.get("or").filter(|_| stage.deep) {
            let value = stream(orient, clock, space([1.0; 3], 0.0), None);
            made.push(self.finished("ADBE Orientation", value, orient, at).into());
        }
        if let Some(opacity) = given.get("o") {
            let value = stream(opacity, clock, number(0.01), None);
            made.push(self.finished("ADBE Opacity", value, opacity, at).into());
        }
        for key in ["sk", "sa"] {
            if given.get(key).is_some_and(|skew| !always(skew, 0.0)) && key == "sk" {
                let what = "a skewed layer (drawn upright)";
                note(&mut self.notes, self.item, at, what);
            }
        }
        made
    }

    /// `mask`, the `number`th of its layer, whose path is kept in fractions
    /// of `unit`.
    fn mask(&mut self, mask: &Mask, number: u32, unit: [f64; 2], clock: Clock, at: &str) -> Group {
        let at = format!("{at}/{}", mask.name.as_deref().unwrap_or("mask"));
        let mut children: Vec<Child> = Vec::new();
        let mut open = false;
        if let Some(path) = mask.properties.get("pt") {
            let scaled = |raw: &Raw| scaled(outline(raw), unit);
            let value = stream(path, clock, scaled, None);
            open = match &value {
                Stream::Static(Value::Path(path)) => !path.closed,
                _ => false,
            };
            children.push(self.finished("ADBE Mask Shape", value, path, &at).into());
        }
        let still = |value: f64| Stream::Static(Value::Number(value));
        match mask.properties.get("o") {
            // The player fills no path that is open.
            _ if open => children.push(Property::new("ADBE Mask Opacity", still(0.0)).into()),
            Some(opacity) => {
                let value = stream(opacity, clock, self::number(0.01), None);
                children.push(
                    self.finished("ADBE Mask Opacity", value, opacity, &at)
                        .into(),
                );
            }
            None => {}
        }
        if let Some(offset) = mask.properties.get("x") {
            let value = stream(offset, clock, self::number(1.0), None);
            children.push(self.finished("ADBE Mask Offset", value, offset, &at).into());
        }
        if mask.properties.get("f").is_some_and(|f| !always(f, 0.0)) {
            note(
                &mut self.notes,
                self.item,
                &at,
                "a mask's feather (sharp, as the player draws it)",
            );
        }
        let mode = match mask.mode.as_str() {
            "n" => 0,
            "s" => 2,
            "i" => 3,
            // The player knows no other way to combine two.
            _ => 1,
        };
        if matches!(mask.mode.as_str(), "l" | "d" | "f") {
            let what = format!("the mask mode `{}` (added, as the player does)", mask.mode);
            note(&mut self.notes, self.item, &at, &what);
        }
        let mut made = Group::new("ADBE Mask Atom", children);
        made.name.clone_from(&mask.name);
        made.mask = Some(MaskSettings {
            inverted: mask.inverted,
            motion_blur: 0,
            linear_falloff: false,
            mode,
            id: number,
        });
        made
    }

    /// The property `name` with `value`, made of `kept`: with its
    /// expression, and marked for the slot that gives it.
    fn finished(&mut self, name: &str, value: Stream, kept: &Kept, _at: &str) -> Property {
        let mut made = Property::new(name, value);
        made.expression = kept.expression.as_deref().map(|text| Expression {
            text: expression::written(text),
            enabled: true,
        });
        if let Some(slot) = &kept.slot {
            let first = match &made.value {
                Stream::Static(value) => Some(value),
                Stream::Animated(keys) => keys.first().map(|key| &key.value),
            };
            let kind = match first {
                Some(Value::Color(_)) => ControlKind::Color,
                Some(Value::Vector2(_) | Value::Vector3(_)) if name.ends_with("Scale") => {
                    ControlKind::Scale
                }
                Some(Value::Vector2(_) | Value::Vector3(_)) => ControlKind::Point,
                Some(Value::Number(_)) if name.contains("Rotate") || name.contains("Rotation") => {
                    ControlKind::Angle
                }
                _ => ControlKind::Slider,
            };
            made.name = self.marked(slot, kind);
        }
        made
    }

    /// The mark of a property the slot `slot` gives.
    fn marked(&mut self, slot: &str, kind: ControlKind) -> Option<String> {
        let slot = slot.to_owned();
        self.marks.offer(
            slot.clone(),
            Control {
                id: slot.clone(),
                kind,
                name: slot.clone(),
                value: serde_json::Value::Null,
                min: None,
                max: None,
            },
        );
        self.marks.mark(&slot)
    }
}

/// Where a layer is put.
struct Stage<'s> {
    clock: Clock,
    /// How long its composition lasts, in seconds.
    duration: f64,
    /// It is turned out of the picture's plane, or hangs from one that is.
    deep: bool,
    /// The layers of its composition by the number others name them by.
    by_index: &'s HashMap<i64, u32>,
}

/// Which of `layers` are turned out of the picture's plane, or hang from one
/// that is. The player lays every layer flat, so depth alone changes
/// nothing.
fn deep(layers: &[Layer]) -> Vec<bool> {
    let turned = |layer: &Layer| {
        let turn = |key: &str| {
            layer
                .transform
                .get(key)
                .is_some_and(|turn| !always(turn, 0.0))
        };
        layer.three_d && ["rx", "ry", "or"].into_iter().any(turn)
    };
    let mut deep: Vec<bool> = layers.iter().map(turned).collect();
    if !deep.contains(&true) {
        return deep;
    }
    let mut turned: HashSet<i64> = HashSet::new();
    loop {
        let before = turned.len();
        for (layer, deep) in layers.iter().zip(&mut deep) {
            *deep |= layer.parent.is_some_and(|parent| turned.contains(&parent));
            if *deep && let Some(index) = layer.index {
                turned.insert(index);
            }
        }
        if turned.len() == before {
            return deep;
        }
    }
}

/// Whether every number of `kept` is `value` at all times.
fn always(kept: &Kept, value: f64) -> bool {
    let is = |raw: &Raw| match raw {
        Raw::Numbers(numbers) => numbers.iter().all(|n| *n == value),
        Raw::Path(_) => false,
    };
    kept.expression.is_none()
        && match &kept.value {
            Track::Still(raw) => is(raw),
            Track::Keys(keys) => keys.iter().all(|key| is(&key.value)),
        }
}

/// The path `value` with each side in units of `unit` px.
fn scaled(value: Value, unit: [f64; 2]) -> Value {
    let Value::Path(mut path) = value else {
        return value;
    };
    let into = |[x, y]: [f64; 2]| [x / unit[0], y / unit[1]];
    for vertex in &mut path.vertices {
        vertex.point = into(vertex.point);
        vertex.in_tangent = into(vertex.in_tangent);
        vertex.out_tangent = into(vertex.out_tangent);
    }
    Value::Path(Path { ..path })
}

/// The footage `source` called `name`, of `size`.
fn footage(id: u32, name: String, size: [u32; 2], source: Source) -> Item {
    Item {
        id,
        name,
        folder: None,
        kind: ItemKind::Footage(Footage {
            width: size[0],
            height: size[1],
            pixel_aspect: 1.0,
            frame_rate: 0.0,
            duration: 0.0,
            alpha: crate::model::AlphaMode::Straight,
            source,
        }),
    }
}

/// The blend mode with the code `code`; none where the player has none.
fn blend(code: i64) -> Option<BlendMode> {
    Some(match code {
        0 => BlendMode::Normal,
        1 => BlendMode::Multiply,
        2 => BlendMode::Screen,
        3 => BlendMode::Overlay,
        4 => BlendMode::Darken,
        5 => BlendMode::Lighten,
        6 => BlendMode::ColorDodge,
        7 => BlendMode::ColorBurn,
        8 => BlendMode::HardLight,
        9 => BlendMode::SoftLight,
        10 => BlendMode::Difference,
        11 => BlendMode::Exclusion,
        12 => BlendMode::Hue,
        13 => BlendMode::Saturation,
        14 => BlendMode::Color,
        15 => BlendMode::Luminosity,
        _ => return None,
    })
}

/// The number under `key` of `properties`, or its first where it moves.
fn still(properties: &Properties, key: &str, missing: f64) -> f64 {
    properties
        .get(key)
        .map_or(missing, |kept| still_of(kept, missing))
}

/// The number `kept` is, or its first where it moves.
fn still_of(kept: &Kept, missing: f64) -> f64 {
    match &kept.value {
        Track::Still(raw) => part(raw, 0, missing),
        Track::Keys(keys) => keys
            .first()
            .map_or(missing, |key| part(&key.value, 0, missing)),
    }
}

#[cfg(test)]
#[path = "../../tests/unit/lottie/layers.rs"]
mod tests;
