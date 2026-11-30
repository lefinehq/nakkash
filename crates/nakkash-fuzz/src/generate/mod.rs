//! Scenes generated from the format's tables ([D103]).
//!
//! A scene is drawn key by key from the rows of [`forms`], in the tables'
//! order: the scene's keys, its compositions, then its layers, each layer
//! with one content, its optional keys, some of the layer registry's
//! properties and its tracks. Every key is validated as it is added, so the
//! scene is always one the format reads; a key the validation refuses is
//! taken out again and counted in the [`Tally`] under its key, with the
//! first refusal's message. A refusal is a finding against the tables: the
//! generator drew from them what the format does not take.
//!
//! The same seed and [`Config`] draw the same scene.
//!
//! [D103]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d103-bugs-are-shrunk-to-minimal-scenes-by-delta-debugging-and-found-by-scenes-generated-from-the-formats-tables-and-judged-by-metamorphic-relations

pub mod draw;
pub mod fits;
pub mod forms;
pub mod items;
pub mod mutate;
pub mod rng;
pub mod tracks;
pub mod values;

use std::collections::BTreeMap;

use nakkash_format::property::LAYER as REGISTRY;
use nakkash_format::{COMP_REQUIRED, Document, SCENE_REQUIRED, key};
use serde::Serialize;
use serde_json::{Map, Value, json};

use self::draw::Place;
use self::forms::{COMP, Form, LAYER, Row, SCENE, Use};
use self::rng::Rng;
use crate::pointer::Pointer;

/// How big the scenes are drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Config {
    /// The most frames a scene or composition lasts.
    pub frames: i64,
    /// How many layers the scene has, from and to.
    pub layers: (i64, i64),
    /// How many layers a composition has, from and to.
    pub comp_layers: (i64, i64),
    /// The most compositions a scene has.
    pub comps: i64,
    /// How often a layer writes each property of the layer registry.
    pub properties: f64,
}

impl Default for Config {
    /// Small scenes, quick to draw: a probe renders a few of their frames
    /// in milliseconds.
    fn default() -> Config {
        Config {
            frames: 24,
            layers: (1, 6),
            comp_layers: (1, 3),
            comps: 2,
            properties: 0.12,
        }
    }
}

/// What the generator drew and what the validation refused of it.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Tally {
    /// Scenes drawn.
    pub scenes: u64,
    /// Scenes drawn with no key refused.
    pub clean: u64,
    /// Keys drawn and validated.
    pub keys: u64,
    /// Refusals by the key drawn, such as `layer.fx` or `layer.zoom`.
    pub refused: BTreeMap<String, Refusal>,
}

/// The refusals of one key.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Refusal {
    /// How many draws of it were refused.
    pub count: u64,
    /// The first refusal's message.
    pub message: String,
}

impl Tally {
    /// The share of keys the validation took, from 0 to 1.
    pub fn accepted(&self) -> f64 {
        let refused: u64 = self.refused.values().map(|r| r.count).sum();
        match self.keys {
            0 => 1.0,
            keys => 1.0 - refused as f64 / keys as f64,
        }
    }

    /// Adds what `other` counted to this tally, keeping the first message
    /// of a key refused in both.
    pub fn absorb(&mut self, other: Tally) {
        self.scenes += other.scenes;
        self.clean += other.clean;
        self.keys += other.keys;
        for (key, refusal) in other.refused {
            let kept = self.refused.entry(key).or_insert_with(|| Refusal {
                count: 0,
                message: refusal.message,
            });
            kept.count += refusal.count;
        }
    }

    /// The share of scenes drawn with no key refused, from 0 to 1.
    pub fn clean_share(&self) -> f64 {
        match self.scenes {
            0 => 1.0,
            scenes => self.clean as f64 / scenes as f64,
        }
    }
}

/// A scene drawn from `rng`, valid, with what was refused on the way
/// counted in `tally`.
pub fn scene(rng: &mut Rng, config: &Config, tally: &mut Tally) -> Value {
    let mut build = Build {
        scene: json!({}),
        tally,
        clean: true,
    };
    let root = Pointer::root();
    let canvas = Place {
        extent: (0.0, 0.0),
        frames: config.frames,
        earlier: &[],
        comps: &[],
        content: "",
        layer: &Map::new(),
        depth: 0,
    };
    build.object(rng, &root, &SCENE, &SCENE_REQUIRED, &canvas, "scene");
    let mut comps: Vec<String> = Vec::new();
    if build.scene.get(key::COMPS).is_some() {
        for n in 0..rng.int(1, config.comps.max(1)) {
            let id = format!("c{n}");
            let at = root.key(key::COMPS).key(&id);
            if let Some(Value::Object(list)) = root.key(key::COMPS).get_mut(&mut build.scene) {
                list.insert(id.clone(), json!({}));
            }
            match build.object(rng, &at, &COMP, &COMP_REQUIRED, &canvas, "comp") {
                true => {
                    build.layers(rng, &at, config, config.comp_layers, &comps);
                    comps.push(id);
                }
                false => {
                    at.remove(&mut build.scene);
                }
            }
        }
        if comps.is_empty() {
            root.key(key::COMPS).remove(&mut build.scene);
        }
    }
    build.layers(rng, &root, config, config.layers, &comps);
    build.tally.scenes += 1;
    build.tally.clean += u64::from(build.clean);
    build.scene
}

/// Puts the keys of `object` in the order of `rows`; keys no row has, the
/// properties, go last in the order they were drawn.
fn in_order(object: &mut Map<String, Value>, rows: &[Row]) {
    let rank = |key: &str| {
        rows.iter()
            .position(|row| row.key == key)
            .unwrap_or(rows.len())
    };
    let mut entries: Vec<(String, Value)> = std::mem::take(object).into_iter().collect();
    entries.sort_by_key(|(key, _)| rank(key));
    object.extend(entries);
}

/// The first of `prefix0`, `prefix1`, … that `taken` lacks.
fn fresh(taken: &[String], prefix: &str) -> String {
    (0..)
        .map(|n| format!("{prefix}{n}"))
        .find(|id| !taken.contains(id))
        .unwrap_or_default()
}

/// A scene being drawn, validated as each key goes in.
struct Build<'t> {
    /// The scene so far, always valid.
    scene: Value,
    /// Where refusals are counted.
    tally: &'t mut Tally,
    /// Whether nothing was refused yet.
    clean: bool,
}

impl Build<'_> {
    /// Writes `value` under `key` of the object at `at`, and keeps it when
    /// the scene still validates; else counts the refusal under `label`.
    fn set(&mut self, at: &Pointer, key: &str, value: Value, label: &str) -> bool {
        let Some(Value::Object(object)) = at.get_mut(&mut self.scene) else {
            return false;
        };
        let before = object.insert(key.to_owned(), value);
        let refused = self.refusal();
        if refused.is_some()
            && let Some(Value::Object(object)) = at.get_mut(&mut self.scene)
        {
            match before {
                Some(before) => object.insert(key.to_owned(), before),
                None => object.shift_remove(key),
            };
        }
        self.count(label, refused)
    }

    /// Appends `value` to the list at `at`, and keeps it when the scene
    /// still validates; else counts the refusal under `label`.
    fn push(&mut self, at: &Pointer, value: Value, label: &str) -> bool {
        let Some(Value::Array(list)) = at.get_mut(&mut self.scene) else {
            return false;
        };
        list.push(value);
        let refused = self.refusal();
        if refused.is_some()
            && let Some(Value::Array(list)) = at.get_mut(&mut self.scene)
        {
            list.pop();
        }
        self.count(label, refused)
    }

    /// Why the scene does not validate, if it does not.
    fn refusal(&self) -> Option<String> {
        Document::from_value(self.scene.clone())
            .err()
            .map(|e| e.to_string())
    }

    /// Counts a key drawn under `label`, and its refusal; true when taken.
    fn count(&mut self, label: &str, refused: Option<String>) -> bool {
        self.tally.keys += 1;
        let Some(message) = refused else { return true };
        self.clean = false;
        let refusal = self.tally.refused.entry(label.to_owned()).or_default();
        refusal.count += 1;
        if refusal.message.is_empty() {
            refusal.message = message;
        }
        false
    }

    /// Writes the keys of `rows` on the new, empty object at `at`: the
    /// ones `required` names together, validated as one under `owner`, then
    /// each other by its chance, then all in the table's order. Layers and
    /// compositions are written empty, to be filled by [`Build::layers`].
    /// False when the required keys were refused, which leaves the object
    /// to its caller to take out.
    fn object(
        &mut self,
        rng: &mut Rng,
        at: &Pointer,
        rows: &[Row],
        required: &[&str],
        place: &Place,
        owner: &str,
    ) -> bool {
        let drawn: Vec<(&str, Value)> = rows
            .iter()
            .filter(|row| required.contains(&row.key))
            .filter_map(|row| match row.use_ {
                Use::Draw(form, _) => Some((row.key, draw::form(rng, form, row.key, place)?)),
                _ => None,
            })
            .collect();
        let Some(Value::Object(object)) = at.get_mut(&mut self.scene) else {
            return false;
        };
        object.extend(
            drawn
                .into_iter()
                .map(|(key, value)| (key.to_owned(), value)),
        );
        let refused = self.refusal();
        if !self.count(owner, refused) {
            return false;
        }
        for row in rows.iter().filter(|row| !required.contains(&row.key)) {
            let Use::Draw(form, chance) = row.use_ else {
                continue;
            };
            let value = rng
                .chance(chance)
                .then(|| draw::form(rng, form, row.key, place))
                .flatten();
            if let Some(value) = value {
                self.set(at, row.key, value, &format!("{owner}.{}", row.key));
            }
        }
        if let Some(Value::Object(object)) = at.get_mut(&mut self.scene) {
            in_order(object, rows);
        }
        true
    }

    /// Draws the layers of the scene or composition at `at`, `count` of
    /// them from and to, which may show the compositions `comps`.
    fn layers(
        &mut self,
        rng: &mut Rng,
        at: &Pointer,
        config: &Config,
        count: (i64, i64),
        comps: &[String],
    ) {
        let Some(extent) = self.extent(at) else {
            return;
        };
        let list = at.key(key::LAYERS);
        let mut ids: Vec<String> = Vec::new();
        for _ in 0..rng.int(count.0, count.1) {
            let index = list
                .get(&self.scene)
                .and_then(Value::as_array)
                .map_or(0, Vec::len);
            if self.layer(rng, &list, extent, &ids, comps, config) {
                let id = list
                    .index(index)
                    .key(key::ID)
                    .get(&self.scene)
                    .and_then(Value::as_str);
                ids.push(id.unwrap_or_default().to_owned());
            }
        }
    }

    /// The size and frames of the scene or composition at `at`, read back
    /// through the format.
    fn extent(&self, at: &Pointer) -> Option<((f64, f64), i64)> {
        let document = Document::from_value(self.scene.clone()).ok()?;
        let scene = document.scene();
        let id = match at.0.last() {
            Some(crate::pointer::Step::Key(id)) => Some(id.as_str()),
            _ => None,
        };
        let comp = match id {
            Some(id) => scene.comps.iter().find(|c| c.id == id)?,
            None => &scene.root,
        };
        let size = (f64::from(comp.size.width), f64::from(comp.size.height));
        Some((size, comp.duration.to_frames(comp.fps).round() as i64))
    }

    /// Draws one layer onto the list at `list`: a content and an id, then
    /// each optional key its content takes, then properties. False when
    /// its content was refused.
    fn layer(
        &mut self,
        rng: &mut Rng,
        list: &Pointer,
        ((w, h), frames): ((f64, f64), i64),
        earlier: &[String],
        comps: &[String],
        config: &Config,
    ) -> bool {
        let contents: Vec<(&'static str, Form)> = LAYER
            .iter()
            .filter_map(|row| match row.use_ {
                Use::Content(form) => Some((row.key, form)),
                _ => None,
            })
            .filter(|(_, form)| !matches!(form, Form::CompRef) || !comps.is_empty())
            .collect();
        let Some(&(content, form)) = rng.pick(&contents) else {
            return false;
        };
        let empty = Map::new();
        let base = Place {
            extent: (w, h),
            frames,
            earlier,
            comps,
            content,
            layer: &empty,
            depth: 0,
        };
        let Some(value) = draw::form(rng, form, content, &base) else {
            return false;
        };
        let id = fresh(earlier, "l");
        let layer = json!({ key::ID: id, content: value });
        if !self.push(list, layer, &format!("layer.{content}")) {
            return false;
        }
        let index = list
            .get(&self.scene)
            .and_then(Value::as_array)
            .map_or(1, Vec::len)
            - 1;
        let at = list.index(index);
        let written = |scene: &Value| {
            at.get(scene)
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default()
        };
        // What moves the layer is drawn once the layer says what it is, a 3D
        // layer or flat: its tracks and its entrance and exit.
        let late = |row: &&Row| {
            matches!(
                row.use_,
                Use::Draw(Form::Anim | Form::Entrance | Form::Exit, _)
            )
        };
        let rows = LAYER
            .iter()
            .filter(|row| !late(row))
            .chain(LAYER.iter().filter(late));
        for row in rows {
            let Use::Draw(form, chance) = row.use_ else {
                continue;
            };
            if row.key == key::ID || !rng.chance(chance) {
                continue;
            }
            let layer = written(&self.scene);
            let place = Place {
                layer: &layer,
                ..base.clone()
            };
            let value = fits::key(row, &layer, content)
                .then(|| draw::form(rng, form, row.key, &place))
                .flatten();
            if let Some(value) = value {
                self.set(&at, row.key, value, &format!("layer.{}", row.key));
            }
        }
        for spec in REGISTRY.rows {
            let layer = written(&self.scene);
            let fits = fits::property(spec.name, &layer, content) && fits::apart(spec.name, &layer);
            if fits && rng.chance(config.properties) {
                let value = values::value(rng, spec, (w, h));
                self.set(&at, spec.name, value, &format!("layer.{}", spec.name));
            }
        }
        if let Some(Value::Object(layer)) = at.get_mut(&mut self.scene) {
            in_order(layer, &LAYER);
        }
        true
    }
}

#[cfg(test)]
#[path = "../../tests/unit/generate/mod.rs"]
mod tests;
