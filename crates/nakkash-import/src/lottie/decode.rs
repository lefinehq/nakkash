//! From JSON to the [`Animation`] it says. Exporters differ in what they
//! leave out and how they write a flag, so a missing key has the value a
//! player gives it, and a key nobody has described is counted.

use std::collections::BTreeMap;

use nakkash_format::{Diagnostic, Kind as Failure, Result};
use serde_json::{Map, Value as Json};

use super::kinds::{self, As, Field};
use super::model::{
    Animation, Animator, Asset, AssetKind, Content, Document, Effect, EffectValue, Font, Glyph,
    Layer, Marker, Mask, Matte, Problem, Properties, Property, Selector, Shape, Slot, Text,
};
use super::value::{Of, flag, from_places, number, numbers, path, property};

/// An object of the JSON.
type Object = Map<String, Json>;

/// The most layers and shapes a file may have.
const MOST: usize = 500_000;
/// The most problems kept.
const PROBLEMS: usize = 1_000;
/// Frames a second of a file that does not say.
const RATE: f64 = 30.0;

/// The keys of an animation the reader takes or that draw nothing.
const ANIMATION: &[&str] = &[
    "v", "nm", "mn", "fr", "ip", "op", "w", "h", "ddd", "layers", "assets", "fonts", "chars",
    "markers", "slots", "meta", "metadata", "props", "tgs", "comps", "$schema", "ver", "id",
];
/// The keys of a layer the reader takes or that draw nothing.
const LAYER: &[&str] = &[
    "ty",
    "nm",
    "mn",
    "ind",
    "ip",
    "op",
    "st",
    "sr",
    "ddd",
    "bm",
    "parent",
    "hd",
    "td",
    "tt",
    "tp",
    "ao",
    "ks",
    "ef",
    "masksProperties",
    "hasMask",
    "refId",
    "w",
    "h",
    "tm",
    "sw",
    "sh",
    "sc",
    "shapes",
    "t",
    "bounds",
    "cl",
    "ln",
    "tg",
    "ix",
    "cix",
    "np",
    "ct",
    "au",
    "pe",
    "singleShape",
    // Told apart where the layer is read.
    "sy",
    "mb",
    "cp",
];

/// The animation of `json`, called `name` where it does not say.
///
/// # Errors
/// An invalid diagnostic when it has no size or no length, or more layers
/// and shapes than a file may have.
pub(super) fn animation(json: &Json, name: &str) -> Result<Animation> {
    let invalid = |what: &str| Diagnostic::new(Failure::Invalid, format!("the animation {what}"));
    let object = json
        .as_object()
        .ok_or_else(|| invalid("is not a JSON object"))?;
    let of = |key: &str| object.get(key).and_then(number);
    let (Some(width), Some(height)) = (of("w"), of("h")) else {
        return Err(invalid("has no size").expected("`w` and `h`, in px"));
    };
    if width < 1.0 || height < 1.0 {
        return Err(invalid("has no size").expected("`w` and `h` of at least 1 px"));
    }
    let version = object.get("v").and_then(Json::as_str).map(str::to_owned);
    let mut reader = Reader {
        version: version.as_deref().map_or([u32::MAX; 3], numbered),
        slots: object.get("slots").and_then(Json::as_object),
        skipped: BTreeMap::new(),
        problems: Vec::new(),
        count: 0,
    };
    reader.count_unknown("animation", object, &[ANIMATION]);
    let frame_rate = match of("fr") {
        Some(rate) if rate > 0.0 => rate,
        _ => {
            reader.problem("animation", format!("no frame rate (played at {RATE})"));
            RATE
        }
    };
    let list = |key: &str| object.get(key).and_then(Json::as_array).map(Vec::as_slice);
    let layers = reader.layers(list("layers").unwrap_or_default());
    let first = of("ip").unwrap_or(0.0);
    let last = of("op").unwrap_or_else(|| layers.iter().map(|l| l.last).fold(first, f64::max));
    if last <= first {
        return Err(invalid("has no length").expected("an `op` after its `ip`, in frames"));
    }
    let assets = list("assets").unwrap_or_default();
    let assets = assets.iter().filter_map(|a| reader.asset(a)).collect();
    let fonts = object.get("fonts").and_then(|fonts| fonts.get("list"));
    let animation = Animation {
        name: string(object, "nm").unwrap_or_else(|| name.to_owned()),
        version,
        frame_rate,
        first,
        last,
        size: [width, height],
        layers,
        assets,
        fonts: objects(fonts).map(font).collect(),
        glyphs: list("chars")
            .unwrap_or_default()
            .iter()
            .filter_map(|c| reader.glyph(c))
            .collect(),
        markers: list("markers")
            .unwrap_or_default()
            .iter()
            .filter_map(marker)
            .collect(),
        slots: reader
            .slots
            .iter()
            .flat_map(|slots| slots.keys())
            .map(|id| Slot { id: id.clone() })
            .collect(),
        skipped: reader.skipped,
        problems: reader.problems,
    };
    match reader.count > MOST {
        true => Err(invalid(&format!("has more than {MOST} layers and shapes"))),
        false => Ok(animation),
    }
}

/// The three numbers of a version, 0 for each it lacks.
fn numbered(version: &str) -> [u32; 3] {
    let mut parts = version.split('.').map(|part| part.parse().unwrap_or(0));
    [(); 3].map(|()| parts.next().unwrap_or(0))
}

/// The objects of the list `json`.
fn objects(json: Option<&Json>) -> impl Iterator<Item = &Object> {
    json.and_then(Json::as_array)
        .into_iter()
        .flatten()
        .filter_map(Json::as_object)
}

/// The text under `key`, unless it is empty.
fn string(object: &Object, key: &str) -> Option<String> {
    let text = object.get(key)?.as_str()?;
    (!text.is_empty()).then(|| text.to_owned())
}

/// The whole number under `key`.
fn code(object: &Object, key: &str) -> Option<i64> {
    object.get(key).and_then(number).map(|n| n.round() as i64)
}

/// The font `object` lists.
fn font(object: &Object) -> Font {
    let of = |key| string(object, key).unwrap_or_default();
    Font {
        name: of("fName"),
        family: of("fFamily"),
        style: of("fStyle"),
        ascent: object.get("ascent").and_then(number),
    }
}

/// The marker `json` is.
fn marker(json: &Json) -> Option<Marker> {
    let object = json.as_object()?;
    Some(Marker {
        frame: object.get("tm").and_then(number)?,
        frames: object.get("dr").and_then(number).unwrap_or(0.0).max(0.0),
        comment: string(object, "cm").unwrap_or_default(),
    })
}

/// The walk over one animation.
struct Reader<'j> {
    /// The version of the exporter, the highest where it does not say.
    version: [u32; 3],
    /// The values a player may set.
    slots: Option<&'j Object>,
    skipped: BTreeMap<String, usize>,
    problems: Vec<Problem>,
    /// How many layers and shapes were met.
    count: usize,
}

impl Reader<'_> {
    /// Notes what could not be followed `at` a place.
    fn problem(&mut self, at: &str, what: String) {
        if self.problems.len() < PROBLEMS {
            let at = at.to_owned();
            self.problems.push(Problem { at, what });
        }
    }

    /// Counts the keys of `object`, a `what`, that none of `known` has.
    fn count_unknown(&mut self, what: &str, object: &Object, known: &[&[&str]]) {
        for key in object.keys() {
            if !known.iter().any(|known| known.contains(&key.as_str())) {
                let key: String = key.chars().take(40).collect();
                *self.skipped.entry(format!("{what}.{key}")).or_default() += 1;
            }
        }
    }

    /// Whether the exporter is older than `version`, whose files keep some
    /// values elsewhere.
    fn before(&self, version: [u32; 3]) -> bool {
        self.version < version
    }

    /// The property under `key`, whose values are `of` a kind. A slot gives
    /// its value where it names one.
    fn property(&mut self, object: &Object, key: &str, of: Of, at: &str) -> Option<Property> {
        let json = object.get(key)?;
        let slot = json.get("sid").and_then(Json::as_str);
        let given = slot
            .and_then(|slot| self.slots?.get(slot)?.get("p")?.as_object())
            .and_then(|given| property(given, of));
        let own = match json {
            Json::Object(own) => property(own, of),
            // Some exporters write a still number as it is.
            other => number(other).map(|n| Property {
                value: super::model::Track::Still(super::model::Raw::Numbers(vec![n])),
                expression: None,
                slot: None,
            }),
        };
        let known = given.is_some();
        match given.or(own) {
            Some(mut found) => {
                found.slot = slot.filter(|_| known).map(str::to_owned);
                Some(found)
            }
            None => {
                let empty = json.as_object().is_some_and(Map::is_empty);
                if !empty {
                    self.problem(at, format!("a value of `{key}` it could not read"));
                }
                None
            }
        }
    }

    /// The properties `fields` lists that `object` has, and its choices.
    fn fields(
        &mut self,
        object: &Object,
        fields: &[Field],
        at: &str,
    ) -> (Properties, BTreeMap<String, f64>) {
        let mut properties = Properties::new();
        let mut settings = BTreeMap::new();
        let closed = self.before([4, 4, 18]).then(|| flag(object.get("closed")));
        for field in fields {
            let of = match field.kind {
                As::Choice => {
                    if let Some(code) = object.get(field.key).and_then(number) {
                        settings.insert(field.key.to_owned(), code);
                    }
                    continue;
                }
                As::Path => Of::Path(closed),
                As::Color if self.before([4, 1, 9]) => Of::Levels,
                As::Number | As::Opposite | As::Point | As::Color => Of::Numbers,
            };
            if let Some(found) = self.property(object, field.key, of, at) {
                properties.insert(field.key.to_owned(), found);
            }
        }
        (properties, settings)
    }

    /// The transform under `ks`, or in a group: every property of it, a
    /// position in parts as `px`, `py` and `pz`.
    fn transform(&mut self, object: &Object, at: &str) -> Properties {
        const KEYS: [&str; 13] = [
            "a", "p", "s", "r", "o", "sk", "sa", "rx", "ry", "rz", "or", "so", "eo",
        ];
        let mut found = Properties::new();
        for key in KEYS {
            let split = object
                .get(key)
                .and_then(Json::as_object)
                .filter(|value| key == "p" && flag(value.get("s")) && !value.contains_key("k"));
            match split {
                Some(parts) => {
                    for axis in ["x", "y", "z"] {
                        if let Some(part) = self.property(parts, axis, Of::Numbers, at) {
                            found.insert(format!("p{axis}"), part);
                        }
                    }
                }
                None => {
                    if let Some(value) = self.property(object, key, Of::Numbers, at) {
                        found.insert(key.to_owned(), value);
                    }
                }
            }
        }
        self.count_unknown("transform", object, &[&KEYS, kinds::SHAPE_ASIDES]);
        found
    }

    /// The layers of `list`.
    fn layers(&mut self, list: &[Json]) -> Vec<Layer> {
        list.iter()
            .enumerate()
            .filter_map(|(i, json)| self.layer(json.as_object()?, i))
            .collect()
    }

    /// The layer `object`, the `place`th of its list.
    fn layer(&mut self, object: &Object, place: usize) -> Option<Layer> {
        self.count += 1;
        if self.count > MOST {
            return None;
        }
        let name = string(object, "nm").unwrap_or_else(|| format!("Layer {}", place + 1));
        let at = name.as_str();
        self.count_unknown("layer", object, &[LAYER]);
        let of = |key: &str| object.get(key).and_then(number);
        let first = of("ip").unwrap_or(0.0);
        let stretch = match of("sr") {
            Some(stretch) if stretch != 0.0 => stretch,
            _ => 1.0,
        };
        let nowhere = Object::new();
        let sits = object.get("ks").and_then(Json::as_object);
        let transform = self.transform(sits.unwrap_or(&nowhere), at);
        let closed = self.before([4, 4, 18]);
        let masks = objects(object.get("masksProperties"))
            .map(|mask| self.mask(mask, closed, at))
            .collect();
        let effects = objects(object.get("ef"))
            .map(|effect| self.effect(effect, at))
            .collect();
        if objects(object.get("sy")).next().is_some() {
            self.problem(at, "layer styles (the player draws none)".into());
        }
        if flag(object.get("mb")) {
            self.problem(at, "motion blur (the player draws none)".into());
        }
        let content = self.content(object, at);
        Some(Layer {
            index: code(object, "ind"),
            parent: code(object, "parent"),
            first,
            last: of("op").unwrap_or(f64::from(u32::MAX)),
            start: of("st").unwrap_or(0.0),
            stretch,
            hidden: flag(object.get("hd")),
            cuts: flag(object.get("td")),
            matte: code(object, "tt")
                .filter(|mode| *mode != 0)
                .map(|mode| Matte {
                    mode,
                    layer: code(object, "tp"),
                }),
            blend: code(object, "bm").unwrap_or(0),
            three_d: flag(object.get("ddd")),
            oriented: flag(object.get("ao")),
            transform,
            masks,
            effects,
            content,
            name,
        })
    }

    /// What the layer `object` draws.
    fn content(&mut self, object: &Object, at: &str) -> Content {
        let size = |w: &str, h: &str| {
            [w, h].map(|key| object.get(key).and_then(number).unwrap_or(0.0).max(0.0))
        };
        let asset = || match object.get("refId") {
            Some(Json::String(id)) => id.clone(),
            Some(other) => other.to_string(),
            None => String::new(),
        };
        match code(object, "ty").unwrap_or(-1) {
            0 => Content::Composition {
                asset: asset(),
                size: size("w", "h"),
                remap: self.property(object, "tm", Of::Numbers, at).map(Box::new),
            },
            1 => Content::Solid {
                size: size("sw", "sh"),
                color: string(object, "sc").unwrap_or_default(),
            },
            2 => Content::Image { asset: asset() },
            3 => Content::Null,
            4 => {
                let list = object.get("shapes").and_then(Json::as_array);
                Content::Shapes(self.shapes(list.map_or(&[], Vec::as_slice), at))
            }
            5 => match object.get("t").and_then(Json::as_object) {
                Some(text) => Content::Text(Box::new(self.text(text, at))),
                None => Content::Null,
            },
            6 => Content::Sound { asset: asset() },
            other => Content::Other(other),
        }
    }

    /// The shapes of `list`.
    fn shapes(&mut self, list: &[Json], at: &str) -> Vec<Shape> {
        list.iter()
            .filter_map(|json| self.shape(json.as_object()?, at))
            .collect()
    }

    /// The shape `object`.
    fn shape(&mut self, object: &Object, at: &str) -> Option<Shape> {
        self.count += 1;
        if self.count > MOST {
            return None;
        }
        let code = string(object, "ty")?;
        let name = string(object, "nm");
        let place = format!("{at}/{}", name.as_deref().unwrap_or(&code));
        let mut shape = Shape {
            hidden: flag(object.get("hd")),
            name,
            settings: BTreeMap::new(),
            properties: Properties::new(),
            dashes: Vec::new(),
            items: Vec::new(),
            code,
        };
        match shape.code.as_str() {
            kinds::GROUP => {
                let list = object.get("it").and_then(Json::as_array);
                shape.items = self.shapes(list.map_or(&[], Vec::as_slice), &place);
                self.count_unknown("group", object, &[&["it"], kinds::SHAPE_ASIDES]);
            }
            kinds::TRANSFORM => shape.properties = self.transform(object, &place),
            kinds::MERGE => {
                let mode = object.get("mm").and_then(number);
                shape
                    .settings
                    .extend(mode.map(|mode| ("mm".to_owned(), mode)));
            }
            code => {
                let Some(kind) = kinds::kind(code) else {
                    if code == "pb" {
                        let amount = self.property(object, "a", Of::Numbers, &place);
                        shape.properties.extend(amount.map(|a| ("a".to_owned(), a)));
                    }
                    return Some(shape);
                };
                (shape.properties, shape.settings) = self.fields(object, kind.fields, &place);
                if let Some(stops) = object.get("g").and_then(Json::as_object) {
                    if let Some(found) = self.property(stops, "k", Of::Numbers, &place) {
                        shape.properties.insert("g".to_owned(), found);
                    }
                    let count = stops.get("p").and_then(number).unwrap_or(0.0);
                    shape.settings.insert("p".to_owned(), count);
                }
                for dash in objects(object.get("d")) {
                    let Some(length) = self.property(dash, "v", Of::Numbers, &place) else {
                        continue;
                    };
                    match dash.get("n").and_then(Json::as_str) {
                        Some("o") => {
                            shape.properties.insert("do".to_owned(), length);
                        }
                        _ => shape.dashes.push(length),
                    }
                }
                if code == kinds::REPEATER
                    && let Some(step) = object.get("tr").and_then(Json::as_object)
                {
                    shape.items.push(Shape {
                        code: kinds::TRANSFORM.to_owned(),
                        name: None,
                        hidden: false,
                        settings: BTreeMap::new(),
                        properties: self.transform(step, &place),
                        dashes: Vec::new(),
                        items: Vec::new(),
                    });
                }
                let own: Vec<&str> = kind.fields.iter().map(|field| field.key).collect();
                self.count_unknown(
                    kind.name,
                    object,
                    &[&own, &["g", "d", "tr", "c", "r"], kinds::SHAPE_ASIDES],
                );
            }
        }
        Some(shape)
    }

    /// The mask `object`; before `closed` files keep there whether it
    /// closes.
    fn mask(&mut self, object: &Object, closed: bool, at: &str) -> Mask {
        let closed = closed.then(|| flag(object.get("cl")));
        let mut properties = Properties::new();
        for (key, of) in [
            ("pt", Of::Path(closed)),
            ("o", Of::Numbers),
            ("x", Of::Numbers),
            ("f", Of::Numbers),
        ] {
            if let Some(found) = self.property(object, key, of, at) {
                properties.insert(key.to_owned(), found);
            }
        }
        self.count_unknown(
            "mask",
            object,
            &[&["pt", "o", "x", "f", "inv", "mode", "nm", "mn", "cl", "ix"]],
        );
        Mask {
            name: string(object, "nm"),
            mode: string(object, "mode").unwrap_or_else(|| "a".to_owned()),
            inverted: flag(object.get("inv")),
            properties,
        }
    }

    /// The effect `object`.
    fn effect(&mut self, object: &Object, at: &str) -> Effect {
        let name = string(object, "nm").unwrap_or_default();
        let place = format!("{at}/{name}");
        let values = objects(object.get("ef"))
            .map(|value| {
                let code = code(value, "ty").unwrap_or(0);
                // A heading has no value, and a path is named by a number.
                let kept = value
                    .get("v")
                    .and_then(Json::as_object)
                    .is_some_and(|value| value.contains_key("k"));
                EffectValue {
                    name: string(value, "nm").unwrap_or_default(),
                    match_name: string(value, "mn"),
                    value: match kept {
                        true => self.property(value, "v", Of::Numbers, &place),
                        false => None,
                    },
                    code,
                }
            })
            .collect();
        Effect {
            code: code(object, "ty").unwrap_or(-1),
            match_name: string(object, "mn"),
            enabled: object.get("en").is_none_or(|on| flag(Some(on))),
            values,
            name,
        }
    }

    /// The asset `json` is.
    fn asset(&mut self, json: &Json) -> Option<Asset> {
        let object = json.as_object()?;
        let id = match object.get("id")? {
            Json::String(id) => id.clone(),
            other => other.to_string(),
        };
        let kind = match object.get("layers").and_then(Json::as_array) {
            Some(layers) => AssetKind::Layers(self.layers(layers)),
            None => {
                let of = |key| string(object, key).unwrap_or_default();
                let inside = flag(object.get("e")) || of("p").starts_with("data:");
                AssetKind::File {
                    path: match inside {
                        true => of("p"),
                        false => format!("{}{}", of("u"), of("p")),
                    },
                    size: ["w", "h"].map(|key| object.get(key).and_then(number).unwrap_or(0.0)),
                }
            }
        };
        self.count_unknown(
            "asset",
            object,
            &[&[
                "id", "nm", "layers", "w", "h", "p", "u", "e", "fr", "t", "ip", "op", "xt", "ln",
                "cl", "ddd",
            ]],
        );
        Some(Asset {
            id,
            name: string(object, "nm"),
            kind,
        })
    }

    /// The character `json` outlines.
    fn glyph(&mut self, json: &Json) -> Option<Glyph> {
        let object = json.as_object()?;
        let of = |key| string(object, key).unwrap_or_default();
        let mut paths = Vec::new();
        let data = object.get("data").and_then(Json::as_object);
        let shapes = data.and_then(|data| data.get("shapes"));
        // Before 4.8 a second group holds the letter once more, an advance
        // further on, and the handles of the first stand in the em square
        // instead of from their points.
        let old = self.before([4, 7, 99]);
        let groups = objects(shapes).take(if old { 1 } else { usize::MAX });
        for shape in groups.flat_map(|group| objects(group.get("it"))) {
            let outline = shape
                .get("ks")
                .and_then(|ks| ks.get("k"))
                .and_then(|k| path(k, None));
            paths.extend(match old {
                true => outline.map(from_places),
                false => outline,
            });
        }
        if data.is_some_and(|data| data.contains_key("refId")) {
            let what = format!(
                "the character `{}` drawn as a composition (left out)",
                of("ch")
            );
            self.problem("chars", what);
        }
        Some(Glyph {
            character: of("ch"),
            family: of("fFamily"),
            style: of("style"),
            advance: object.get("w").and_then(number).unwrap_or(0.0),
            paths,
        })
    }

    /// The text `object`.
    fn text(&mut self, object: &Object, at: &str) -> Text {
        let words = object.get("d").and_then(Json::as_object);
        let slot = words
            .and_then(|words| words.get("sid"))
            .and_then(Json::as_str);
        let given = slot.and_then(|slot| self.slots?.get(slot)?.get("p")?.as_object());
        let source = given.or(words);
        let mut documents: Vec<(f64, Document)> = objects(source.and_then(|s| s.get("k")))
            .filter_map(|key| {
                let frame = key.get("t").and_then(number).unwrap_or(0.0);
                Some((frame, document(key.get("s")?.as_object()?)))
            })
            .collect();
        // Before 4.4.14 the document is there without keys.
        if documents.is_empty()
            && let Some(alone) = source.filter(|source| source.contains_key("t"))
        {
            documents.push((0.0, document(alone)));
        }
        if documents.is_empty() {
            self.problem(at, "a text it could not read".into());
        }
        let animators = objects(object.get("a"))
            .map(|animator| self.animator(animator, at))
            .collect();
        let nothing = Object::new();
        let along = object.get("p").and_then(Json::as_object);
        let path = along.unwrap_or(&nothing);
        let mut settings = Properties::new();
        for key in ["a", "f", "l", "r", "p"] {
            if let Some(found) = self.property(path, key, Of::Numbers, at) {
                settings.insert(key.to_owned(), found);
            }
        }
        let more = object.get("m").and_then(Json::as_object);
        let more = more.unwrap_or(&nothing);
        self.count_unknown("text", object, &[&["d", "a", "p", "m"]]);
        Text {
            expression: words.and_then(|words| string(words, "x")),
            slot: slot.filter(|_| given.is_some()).map(str::to_owned),
            documents,
            animators,
            along: code(path, "m").and_then(|mask| usize::try_from(mask).ok()),
            path: settings,
            anchor: (
                code(more, "g").unwrap_or(1),
                self.property(more, "a", Of::Numbers, at),
            ),
        }
    }

    /// The text animator `object`.
    fn animator(&mut self, object: &Object, at: &str) -> Animator {
        let mut gives = Properties::new();
        let given = object.get("a").and_then(Json::as_object);
        for (key, value) in given.into_iter().flatten() {
            if value.is_object()
                && let Some(given) = given
                && let Some(found) = self.property(given, key, Of::Numbers, at)
            {
                gives.insert(key.clone(), found);
            }
        }
        let mut settings = BTreeMap::new();
        let mut properties = Properties::new();
        let chosen = object.get("s").and_then(Json::as_object);
        for (key, value) in chosen.into_iter().flatten() {
            if let Some(code) = number(value) {
                settings.insert(key.clone(), code);
            } else if let Some(chosen) = chosen
                && let Some(found) = self.property(chosen, key, Of::Numbers, at)
            {
                properties.insert(key.clone(), found);
            }
        }
        Animator {
            name: string(object, "nm"),
            gives,
            selector: Selector {
                settings,
                properties,
            },
        }
    }
}

/// The words and style of `object`. A line ends at a carriage return or at
/// an end of text, and nowhere else, as in the player.
fn document(object: &Object) -> Document {
    let of = |key: &str| object.get(key).and_then(number);
    let list = |key: &str| object.get(key).and_then(numbers);
    let color =
        |key: &str| list(key).map(|color| [0, 1, 2].map(|i| color.get(i).copied().unwrap_or(0.0)));
    let corner = list("ps").unwrap_or_default();
    let frame = list("sz").filter(|size| size.len() >= 2).map(|size| {
        let corner = |i: usize| corner.get(i).copied().unwrap_or(0.0);
        [corner(0), corner(1), size[0], size[1]]
    });
    Document {
        words: match object.get("t") {
            Some(Json::String(words)) => words.replace('\n', "").replace(['\r', '\u{3}'], "\n"),
            Some(other) => number(other).map_or_else(String::new, |n| n.to_string()),
            None => String::new(),
        },
        font: string(object, "f").unwrap_or_default(),
        size: of("s").unwrap_or(0.0),
        align: code(object, "j").unwrap_or(0),
        tracking: of("tr").unwrap_or(0.0),
        leading: of("lh"),
        raised: of("ls").unwrap_or(0.0),
        fill: color("fc"),
        stroke: color("sc"),
        stroke_width: of("sw").unwrap_or(0.0),
        stroke_over: flag(object.get("of")),
        capitals: code(object, "ca").unwrap_or(0),
        frame,
    }
}

#[cfg(test)]
#[path = "../../tests/unit/lottie/decode.rs"]
mod tests;
