//! A text layer: its document becomes `text`, `font`, `fill`, `style`,
//! `runs`, `paragraphs` and `box`, and its animators the `animate` list. The
//! first character run sets the base style; later runs write only what
//! differs from it.

use std::collections::BTreeMap;

use nakkash_format::item::ANIMATORS as KINDS;
use nakkash_format::text::style_key;
use serde_json::{Map, Value as Json, json};

use super::Walk;
use super::expressions::BakedText;
use super::items::{Out, Place, Sink};
use super::keys::{color_json, num};
use super::report::Fate;
use super::slots::{Held, address};
use crate::bake::{Sampled, Samples};
use crate::layered::groups::OWN_TEXT;
use crate::layered::own_text;
use crate::model::{
    BaselineOption, Caps, CharacterStyle, Child, Color, ComposedLine, Composer, GradientStops,
    Group, Justification, Kerning, Keyframe, LeadingType, Outlines, ParagraphStyle, Platform,
    Property, Stream, TextDocument, TextFrame, Value,
};

/// The match names of a text layer's document and its animators.
const DOCUMENT: &str = "ADBE Text Document";
const ANIMATORS: &str = "ADBE Text Animators";
/// The match name of a text layer's options for the whole text.
const MORE: &str = "ADBE Text More Options";
/// The match name of a text layer's options for standing along a mask.
const PATH_OPTIONS: &str = "ADBE Text Path Options";

/// The codes of the project's anchor grouping, by the scene's `anchor-by`.
const ANCHORS_BY: [(i64, &str); 4] = [(1, "char"), (2, "word"), (3, "line"), (4, "all")];
/// The codes of the project's fill and stroke order across characters, by
/// the scene's `paint-across`.
const PAINTS_ACROSS: [(i64, &str); 3] = [(1, "each"), (2, "fills-over"), (3, "strokes-over")];
/// The code of blending between characters that blends nothing: each
/// character drawn over the ones before it.
const NORMAL_BLEND: i64 = 1;

impl Walk<'_> {
    /// The text in `group`, a layer's `ADBE Text Properties`, into `out`.
    pub(super) fn text(&mut self, group: &Group, out: &mut Out, place: &Place<'_>) {
        self.mapping.count(&group.match_name, Fate::Mapped);
        self.count_parts(group);
        group.children.iter().for_each(|child| match child {
            Child::Property(property) if property.match_name == DOCUMENT => {
                self.document(property, out, &place.inside(DOCUMENT));
            }
            Child::Property(property) => {
                self.unknown_property(property, &place.inside(&property.match_name));
            }
            Child::Group(animators) if animators.match_name == ANIMATORS => {
                self.mapping.count(ANIMATORS, Fate::Mapped);
                let list = self.items(animators, &place.inside(ANIMATORS));
                animate(out, list);
            }
            Child::Group(more) if more.match_name == MORE => {
                self.whole_text(more, out, &place.inside(MORE));
            }
            Child::Group(own) if own.match_name == OWN_TEXT => {
                self.own_text(own, out);
                let moves = own
                    .properties()
                    .find(|property| property.match_name == own_text::GRADIENT_MOVES);
                if let Some(moves) = moves {
                    self.moving_gradient(moves, out, &place.inside(OWN_TEXT));
                }
            }
            Child::Group(path) if path.match_name == PATH_OPTIONS => {
                self.text_path(path, out, &place.inside(PATH_OPTIONS));
            }
            Child::Group(other) => self.group(other, &place.inside(&other.match_name)),
        });
    }

    /// The colours of the text's gradient as they move, in `property`, as an
    /// item of its `animate` list ([D457]).
    ///
    /// [D457]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D457-the-rest-of-the-titles-of-a-drp.md
    fn moving_gradient(&mut self, property: &Property, out: &mut Out, place: &Place<'_>) {
        let kind = KINDS.iter().find(|kind| kind.name == "gradient");
        let Some(kind) = kind else { return };
        let sink = Sink {
            registry: kind.registry,
            kind: Some(kind),
        };
        let mut item = Out::default();
        self.put_stops(own_text::GRADIENT_MOVES, property, sink, &mut item, place);
        if let Some(stops) = item.keys.remove(kind.name) {
            let mut written = Map::new();
            written.insert(kind.name.into(), stops);
            animate(out, vec![Json::Object(written)]);
        }
    }

    /// The options of the whole text in `group`, `ADBE Text More Options`,
    /// as `style` keys of the text level: whose anchor its characters take,
    /// how far the anchors move, and how fills and strokes stack across
    /// characters. Blending between characters is supported only where it
    /// blends nothing.
    fn whole_text(&mut self, group: &Group, out: &mut Out, place: &Place<'_>) {
        if !group.properties().any(|property| !property.hidden) {
            return self.mapping.ignore(MORE, "empty");
        }
        self.mapping.count(MORE, Fate::Mapped);
        let mut keys = Map::new();
        for child in &group.children {
            let Child::Property(property) = child else {
                if let Child::Group(other) = child {
                    self.group(other, &place.inside(&other.match_name));
                }
                continue;
            };
            if property.hidden {
                continue;
            }
            let at = place.inside(&property.match_name);
            let name = property.match_name.as_str();
            let value = self.still(property, &at);
            let code = |table: &[(i64, &'static str)]| match value {
                Some(Value::Number(n)) => table
                    .iter()
                    .find(|(c, _)| *c == n.round() as i64)
                    .map(|(_, name)| *name),
                _ => None,
            };
            let (key, json) = match name {
                "ADBE Text Anchor Point Option" => {
                    ("anchor-by", code(&ANCHORS_BY).map(|c| json!(c)))
                }
                "ADBE Text Render Order" => {
                    ("paint-across", code(&PAINTS_ACROSS).map(|c| json!(c)))
                }
                // Percent of the part's width and of its size, as fractions.
                "ADBE Text Anchor Point Align" => match value {
                    Some(Value::Vector2([x, y]) | Value::Vector3([x, y, _])) => (
                        "anchor-align",
                        Some(json!([num(x / 100.0), num(y / 100.0)])),
                    ),
                    _ => ("anchor-align", None),
                },
                "ADBE Text Character Blend Mode" => match value {
                    Some(Value::Number(n)) if n.round() as i64 == NORMAL_BLEND => {
                        self.mapping.count(name, Fate::Defaulted);
                        continue;
                    }
                    _ => {
                        self.mapping.count(name, Fate::Unsupported);
                        self.mapping
                            .unsupported(&at.at, "blending between the characters of a text");
                        continue;
                    }
                },
                _ => {
                    self.unknown_property(property, &at);
                    continue;
                }
            };
            match json {
                Some(json) => {
                    self.mapping.count(name, Fate::Mapped);
                    if !is_default(key, &json) {
                        keys.insert(key.to_owned(), json);
                    }
                }
                None => {
                    self.mapping.count(name, Fate::Unsupported);
                    self.mapping
                        .unsupported(&at.at, format!("an `{key}` the scene does not have"));
                }
            }
        }
        merge_style(out, keys);
    }

    /// What `group` has of the scene's own: how the corners of the outline
    /// are joined, and the boxes behind the words.
    fn own_text(&mut self, group: &Group, out: &mut Out) {
        self.mapping.count(OWN_TEXT, Fate::Mapped);
        let mut keys = Map::new();
        let mut boxed = Map::new();
        let mut gradient = Map::new();
        let mut dashes = Vec::new();
        let mut matrix = Vec::new();
        for property in group.properties() {
            self.mapping.count(&property.match_name, Fate::Mapped);
            let code = |names: &[&'static str]| match &property.value {
                Stream::Static(Value::Number(n)) => names.get(*n as usize).copied(),
                _ => None,
            };
            let json = match &property.value {
                Stream::Static(Value::Number(n)) => json!(num(*n)),
                Stream::Static(Value::Vector2([x, y])) => json!([num(*x), num(*y)]),
                Stream::Static(Value::Color(paint)) => color_json(paint),
                Stream::Static(Value::Gradient(stops)) => stops_json(stops),
                _ => continue,
            };
            match property.match_name.as_str() {
                own_text::JOIN => {
                    let join = json!(code(&["miter", "round", "bevel"]));
                    if !is_default("stroke-join", &join) {
                        keys.insert("stroke-join".into(), join);
                    }
                }
                own_text::SPACE => {
                    let space = json!(code(&["layer", "screen", "canvas"]));
                    if !is_default("stroke-space", &space) {
                        keys.insert("stroke-space".into(), space);
                    }
                }
                own_text::AROUND => {
                    let around = code(&["text", "line", "word", "char"]);
                    boxed.insert("around".into(), json!(around));
                }
                own_text::GRADIENT_AROUND => {
                    let around = code(&["text", "line", "word", "char"]);
                    gradient.insert("around".into(), json!(around));
                }
                own_text::GRADIENT_OF => {
                    gradient.insert("of".into(), json!(code(&["fill", "stroke", "box"])));
                }
                own_text::GRADIENT_ANGLE => drop(gradient.insert("angle".into(), json)),
                own_text::GRADIENT_SCALE => drop(gradient.insert("scale".into(), json)),
                own_text::GRADIENT => drop(gradient.insert("stops".into(), json)),
                own_text::PAD => drop(boxed.insert("pad".into(), json)),
                own_text::MATRIX => {
                    if let Json::Array(sides) = json {
                        matrix.extend(sides);
                    }
                }
                own_text::DASH => dashes.push(json),
                own_text::ROUND => drop(boxed.insert("round".into(), json)),
                own_text::FILL => drop(boxed.insert("fill".into(), json)),
                own_text::EDGE => drop(boxed.insert("stroke".into(), json)),
                own_text::EDGE_WIDTH => drop(boxed.insert("stroke-width".into(), json)),
                _ => {}
            }
        }
        if !matrix.is_empty() {
            boxed.insert("matrix".into(), Json::Array(matrix));
        }
        if !dashes.is_empty() {
            let of = match boxed.is_empty() {
                true => &mut keys,
                false => &mut boxed,
            };
            of.insert("stroke-dash".into(), Json::Array(dashes));
            of.insert("stroke-cap".into(), json!("round"));
        }
        if !boxed.is_empty() {
            keys.insert("box".into(), Json::Object(boxed));
        }
        if !gradient.is_empty() {
            // A box around more than a character goes past it as far as the
            // font does ([`size_layer_by_line`](super::fonts)).
            gradient.insert("pad".into(), json!([0, 0]));
            keys.insert("gradient".into(), Json::Object(gradient));
        }
        merge_style(out, keys);
    }

    /// The options in `group`, `ADBE Text Path Options`, as the `path`
    /// keys of the text level ([D302]): the mask its characters stand
    /// along, by the id the layer's masks give it, whether they run back
    /// along it, turn square to it or spread across it, and its margins.
    /// Options with no mask chosen set nothing.
    ///
    /// [D302]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D302-text-may-be-set-along-one-of-its-layer-masks.md
    fn text_path(&mut self, group: &Group, out: &mut Out, place: &Place<'_>) {
        let mask = group.properties().find_map(|p| match (&p.value, p.hidden) {
            (Stream::Static(Value::Mask(id)), false) if p.match_name == "ADBE Text Path" => {
                Some(*id)
            }
            _ => None,
        });
        let Some(mask) = mask else {
            return self
                .mapping
                .ignore(PATH_OPTIONS, "no mask chosen, so straight lines");
        };
        let Some(id) = self.mask_ids.get(&mask).cloned() else {
            self.mapping.count(PATH_OPTIONS, Fate::Unsupported);
            return self.mapping.unsupported(
                &place.at,
                "text on a path naming a mask its layer does not have",
            );
        };
        self.mapping.count(PATH_OPTIONS, Fate::Mapped);
        let mut keys = Map::new();
        keys.insert("path".into(), json!(id));
        let mut margins = [0.0; 2];
        for child in &group.children {
            let Child::Property(property) = child else {
                if let Child::Group(other) = child {
                    self.group(other, &place.inside(&other.match_name));
                }
                continue;
            };
            if property.hidden || property.match_name == "ADBE Text Path" {
                continue;
            }
            let at = place.inside(&property.match_name);
            let name = property.match_name.as_str();
            let number = match self.still(property, &at) {
                Some(Value::Number(n)) => n,
                _ => {
                    self.unknown_property(property, &at);
                    continue;
                }
            };
            let flag = |key: &'static str| (key, json!(number >= 0.5));
            let (key, json) = match name {
                "ADBE Text Reverse Path" => flag("path-reverse"),
                "ADBE Text Perpendicular To Path" => flag("path-perpendicular"),
                "ADBE Text Force Align Path" => flag("path-force-align"),
                "ADBE Text First Margin" | "ADBE Text Last Margin" => {
                    margins[usize::from(name == "ADBE Text Last Margin")] = number;
                    self.mapping.count(name, Fate::Mapped);
                    continue;
                }
                _ => {
                    self.unknown_property(property, &at);
                    continue;
                }
            };
            self.mapping.count(name, Fate::Mapped);
            if !is_default(key, &json) {
                keys.insert(key.to_owned(), json);
            }
        }
        let margins = json!([num(margins[0]), num(margins[1])]);
        if !is_default("path-margins", &margins) {
            keys.insert("path-margins".into(), margins);
        }
        merge_style(out, keys);
    }

    /// The one value `property` holds for the whole text: its own, or what
    /// its expression gives when that is the same at every frame. A value
    /// that changes is reported, and its first is kept.
    fn still(&mut self, property: &Property, place: &Place<'_>) -> Option<Value> {
        if let Some(bake) = self.evaluated(property, place) {
            let first = match &bake.outcome {
                Ok(Samples {
                    values: Sampled::Numbers { channels, .. },
                    ..
                }) if channels
                    .iter()
                    .all(|c| c.iter().all(|v| c.first() == Some(v))) =>
                {
                    channels
                        .iter()
                        .map(|c| c.first().copied())
                        .collect::<Option<Vec<f64>>>()
                }
                _ => None,
            };
            return match (first.as_deref(), &property.value) {
                (Some(&[n]), _) => Some(Value::Number(n)),
                (Some(&[x, y]), _) => Some(Value::Vector2([x, y])),
                (_, stream) => {
                    self.mapping.unsupported(
                        &place.at,
                        "an expression on a property the scene does not animate (its value is kept)",
                    );
                    first_value(stream)
                }
            };
        }
        if let Stream::Animated(keys) = &property.value
            && keys.len() > 1
        {
            self.mapping
                .unsupported(&place.at, "an animated setting (its first value is kept)");
        }
        first_value(&property.value)
    }

    /// The document of a Source Text property. Words that change over
    /// time, keyed or from an expression, become held keys of the layer's
    /// words over the document they start from ([D92]).
    ///
    /// [D92]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D092-a-text-layer-words-may-be-keyed.md
    fn document(&mut self, property: &Property, out: &mut Out, place: &Place<'_>) {
        let baked = self.evaluated(property, place);
        let document = match &property.value {
            Stream::Static(Value::Text(document)) => Some(document),
            Stream::Animated(keys) => keys.first().and_then(|key| match &key.value {
                Value::Text(document) => Some(document),
                _ => None,
            }),
            Stream::Static(_) => None,
        };
        let Some(document) = document else {
            self.mapping.count(DOCUMENT, Fate::Unsupported);
            return self
                .mapping
                .unsupported(&place.at, "a text document it could not read");
        };
        self.mapping.count(DOCUMENT, Fate::Mapped);
        let still = baked.is_none() && matches!(property.value, Stream::Static(_));
        match baked.and_then(|bake| self.baked_document(bake, document, property, place)) {
            Some(BakedText::Still(set)) => self.write_document(&set, out, place),
            Some(BakedText::Keyed(keys)) => {
                self.write_document(document, out, place);
                out.anim.insert("text".into(), keys);
            }
            None => {
                self.write_document(document, out, place);
                if let Stream::Animated(keys) = &property.value
                    && keys.len() > 1
                {
                    self.keyed_words(keys, document, out, place);
                }
            }
        }
        // A still text a panel control drives follows its slot.
        if let Some(text) = out.keys.get_mut("text").filter(|_| still)
            && let Some(marked) = self.follow_panel(&Held::Stored(address(property)), text, None)
        {
            *text = marked;
        }
    }

    /// The keys of a keyed Source Text as held keys of the layer's words,
    /// at the times the project keeps them ([D92]). Each key's words are set
    /// in the style of the first key's first characters and paragraph; a
    /// key whose own style differs is reported, its words kept.
    ///
    /// [D92]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D092-a-text-layer-words-may-be-keyed.md
    fn keyed_words(
        &mut self,
        keys: &[Keyframe],
        first: &TextDocument,
        out: &mut Out,
        place: &Place<'_>,
    ) {
        let base = first.characters.first().map(|run| &run.style);
        let paragraph = first.paragraphs.first().map(|run| &run.style);
        let mut restyled = 0;
        let mut written = Vec::with_capacity(keys.len());
        for key in keys {
            let Value::Text(document) = &key.value else {
                return self
                    .mapping
                    .unsupported(&place.at, "a text document it could not read");
            };
            let same = document
                .characters
                .iter()
                .all(|run| Some(&run.style) == base)
                && document
                    .paragraphs
                    .iter()
                    .all(|run| Some(&run.style) == paragraph);
            restyled += usize::from(!same);
            written.push(json!([
                place.clock.time(key.time),
                document.text.replace('\r', "\n")
            ]));
        }
        if restyled > 0 {
            self.mapping.unsupported(
                &place.at,
                format!(
                    "keyed source text whose keys change its style: {} (their words are kept, in the first key's style)",
                    super::items::plural(restyled, "key")
                ),
            );
        }
        out.anim.insert("text".into(), Json::Array(written));
    }

    /// Writes `document` into `out`.
    fn write_document(&mut self, document: &TextDocument, out: &mut Out, place: &Place<'_>) {
        out.keys.insert("text".into(), json!(document.text));
        // Box text stores its lines from its box's top-left corner
        // ([evidence B4](https://github.com/lefinehq/nakkash/blob/main/docs/design/aep-evidence.md#the-composed-line-cache)).
        let (dx, dy) = match document.frame {
            TextFrame::Box { left, top, .. } => (left, top),
            TextFrame::Point | TextFrame::Hung { .. } => (0.0, 0.0),
        };
        out.lines = Some(
            document
                .lines
                .iter()
                .map(|line| ComposedLine {
                    origin: [line.origin[0] + dx, line.origin[1] + dy],
                    baseline: line.baseline + dy,
                    segments: line.segments.clone(),
                })
                .collect(),
        );
        let Some(base) = document.characters.first().map(|run| &run.style) else {
            return;
        };
        out.keys.insert("font".into(), json!(font(base)));
        self.uses_font(&base.font, &place.at);
        out.keys.insert("fill".into(), fill(base));
        let platform = self.project.platform;
        let kerns = stored_kerns(document);
        let base_keys = character(base, &kerns, platform);
        let mut style: Map<String, Json> = base_keys
            .iter()
            .filter(|(name, value)| !is_default(name, value))
            .map(|(name, value)| ((*name).to_owned(), value.clone()))
            .collect();
        let (runs, uses) = runs(document, base, &base_keys, &kerns, platform);
        uses.into_iter()
            .for_each(|font| self.uses_font(font, &place.at));
        if !runs.is_empty() {
            out.keys.insert("runs".into(), Json::Array(runs));
        }
        let paragraphs: Vec<Map<String, Json>> = document
            .paragraphs
            .iter()
            .map(|run| paragraph(&run.style))
            .collect();
        match paragraphs.split_first() {
            Some((first, rest)) if rest.iter().all(|p| p == first) => style.extend(first.clone()),
            Some(_) => {
                out.keys.insert(
                    "paragraphs".into(),
                    json!(paragraphs.into_iter().map(Json::Object).collect::<Vec<_>>()),
                );
            }
            None => {}
        }
        merge_style(out, style);
        if let TextFrame::Box {
            left,
            top,
            width,
            height,
        } = document.frame
        {
            let frame = match left == 0.0 && top == 0.0 {
                true => json!([num(width), num(height)]),
                false => json!([num(left), num(top), num(width), num(height)]),
            };
            out.keys.insert("box".into(), frame);
        }
        if let TextFrame::Hung {
            by,
            whole,
            moves,
            round,
            aside,
        } = document.frame
        {
            out.hung = Some(super::Hang {
                by,
                whole,
                moves,
                round,
                aside,
            });
        }
        self.unsupported_style(document, place);
    }

    /// Reports the character and paragraph features the scene has no key for.
    fn unsupported_style(&mut self, document: &TextDocument, place: &Place<'_>) {
        unsupported_features(document)
            .into_iter()
            .for_each(|what| self.mapping.unsupported(&place.at, what));
    }
}

/// The character and paragraph features of `document` that the scene has no
/// key for, sorted and deduplicated.
fn unsupported_features(document: &TextDocument) -> Vec<&'static str> {
    let mut found: Vec<&str> = Vec::new();
    document
        .characters
        .iter()
        .map(|run| &run.style)
        .for_each(|style| {
            if let BaselineOption::Other(_) = style.baseline_option {
                found.push("a baseline option the scene does not have");
            }
            if style.tsume != 0.0 {
                found.push("tsume");
            }
            if let Kerning::Other(_) = style.kerning {
                found.push("a kerning the scene does not have (the font's is kept)");
            }
        });
    document.paragraphs.iter().for_each(|run| {
        if run.style.leading_type != LeadingType::Roman {
            found.push("leading measured top to top");
        }
    });
    found.sort_unstable();
    found.dedup();
    found
}

impl Walk<'_> {
    /// Notes that the text at `at` is set in `font`, a PostScript name.
    fn uses_font(&mut self, font: &str, at: &str) {
        let places = self.fonts.entry(font.to_owned()).or_default();
        if !places.iter().any(|place| place == at) {
            places.push(at.to_owned());
        }
    }
}

/// The `runs` a document writes after its first, which sets the base
/// style: each later run that covers at least one character and differs
/// from the base, with only what differs and its character range. A run
/// covering no character, such as the one a project keeps for the closing
/// paragraph break the text drops, styles nothing and is left out. Also
/// the fonts those runs use.
fn runs<'d>(
    document: &'d TextDocument,
    base: &CharacterStyle,
    base_keys: &[(&'static str, Json)],
    kerns: &StoredKerns<'_>,
    platform: Platform,
) -> (Vec<Json>, Vec<&'d String>) {
    let mut uses = Vec::new();
    let chars = |byte: usize| document.text.get(..byte).map_or(0, |s| s.chars().count());
    let runs = document
        .characters
        .iter()
        .skip(1)
        .filter(|run| !run.range.is_empty())
        .filter_map(|run| {
            let mut differs: Map<String, Json> = character(&run.style, kerns, platform)
                .into_iter()
                .filter(|(name, value)| base_keys.iter().all(|(n, v)| n != name || v != value))
                .map(|(name, value)| (name.to_owned(), value))
                .collect();
            if run.style.font != base.font || run.style.size != base.size {
                differs.insert("font".into(), json!(font(&run.style)));
                uses.push(&run.style.font);
            }
            if fill(&run.style) != fill(base) {
                differs.insert("fill".into(), fill(&run.style));
            }
            if differs.is_empty() {
                return None;
            }
            differs.insert(
                "range".into(),
                json!([chars(run.range.start), chars(run.range.end)]),
            );
            Some(Json::Object(differs))
        })
        .collect();
    (runs, uses)
}

/// The kerns a project stores for optically kerned text, by font and by the
/// two characters as they are drawn, in thousandths of an em.
type StoredKerns<'d> = BTreeMap<&'d str, BTreeMap<String, Json>>;

/// The kern of each pair of optically kerned characters in `document`'s
/// stored lines: the space after the first one's glyph less its tracking
/// (`OK2` in `docs/design/aep-evidence.md`).
///
/// A segment is read when it holds one glyph and one space for each of its
/// characters, so the two match up. Small capitals and scripts are set at a
/// size of their own and are left to the layout, as is a character whose
/// capital is more than one.
fn stored_kerns(document: &TextDocument) -> StoredKerns<'_> {
    // One entry per UTF-16 code unit, the project's count of characters;
    // `None` for half a character.
    let units: Vec<Option<(usize, char)>> = document
        .text
        .char_indices()
        .flat_map(|(byte, c)| {
            let whole = (c.len_utf16() == 1).then_some((byte, c));
            std::iter::repeat_n(whole, c.len_utf16())
        })
        .collect();
    let set_in = |byte: usize| {
        let run = document.characters.iter().find(|r| r.range.contains(&byte));
        run.map(|run| &run.style).filter(|style| {
            style.kerning == Kerning::Optical
                && style.baseline_option == BaselineOption::Normal
                && matches!(style.caps, Caps::Normal | Caps::All)
        })
    };
    let mut kerns = StoredKerns::new();
    let mut start = 0;
    for segment in document.lines.iter().flat_map(|line| &line.segments) {
        let characters = start..start + segment.characters;
        start = characters.end;
        let matched = segment.glyphs.len() == segment.characters
            && segment.spaces.len() == segment.characters;
        let Some(units) = units.get(characters.start..characters.end.min(units.len())) else {
            continue;
        };
        if !matched {
            continue;
        }
        for (pair, space) in units.windows(2).zip(&segment.spaces) {
            let &[Some((at, first)), Some((next, second))] = pair else {
                continue;
            };
            let (Some(style), Some(other)) = (set_in(at), set_in(next)) else {
                continue;
            };
            let em = style.size * style.horizontal_scale;
            let drawn = drawn(first, style).zip(drawn(second, other));
            let Some((first, second)) = drawn.filter(|_| style.font == other.font && em > 0.0)
            else {
                continue;
            };
            let kern = space / em * 1000.0 - style.tracking;
            // To a hundredth: the project stores the space to five decimals.
            kerns
                .entry(style.font.as_str())
                .or_default()
                .entry(String::from_iter([first, second]))
                .or_insert_with(|| num((kern * 100.0).round() / 100.0));
        }
    }
    kerns
}

/// The one character `c` is drawn as in `style`: `None` for a break between
/// lines and for a character whose capital is more than one.
fn drawn(c: char, style: &CharacterStyle) -> Option<char> {
    if c.is_control() {
        return None;
    }
    if style.caps != Caps::All {
        return Some(c);
    }
    let mut capital = c.to_uppercase();
    capital.next().filter(|_| capital.next().is_none())
}

/// Adds `keys` to the layer's `style`, which is written only when it holds a key.
fn merge_style(out: &mut Out, keys: Map<String, Json>) {
    if keys.is_empty() {
        return;
    }
    if let Json::Object(style) = out
        .keys
        .entry("style")
        .or_insert_with(|| Json::Object(Map::new()))
    {
        style.extend(keys);
    }
}

/// The value `stream` holds, or its first key's.
fn first_value(stream: &Stream) -> Option<Value> {
    match stream {
        Stream::Static(value) => Some(value.clone()),
        Stream::Animated(keys) => keys.first().map(|key| key.value.clone()),
    }
}

/// The base font of a run: its PostScript name and size.
fn font(style: &CharacterStyle) -> String {
    format!("{} {}", style.font, num(style.size))
}

/// A run's fill, or a clear colour when it has none.
fn fill(style: &CharacterStyle) -> Json {
    style
        .fill
        .as_ref()
        .map_or_else(|| json!([0, 0, 0, 0]), color_json)
}

/// Adds `items` to the `animate` list of the text in `out`.
fn animate(out: &mut Out, items: Vec<Json>) {
    if items.is_empty() {
        return;
    }
    let list = out.keys.entry("animate").or_insert_with(|| json!([]));
    if let Some(list) = list.as_array_mut() {
        list.extend(items);
    }
}

/// The colours of `gradient` as a text's gradient has them, each with its
/// offset. Those the file states carry one alpha each.
fn stops_json(gradient: &GradientStops) -> Json {
    let alphas = gradient.alphas.iter().map(|stop| stop.alpha);
    let stops = gradient
        .colors
        .iter()
        .zip(alphas.chain(std::iter::repeat(1.0)));
    let written = stops.map(|(stop, a)| {
        let [r, g, b, _] = stop.color;
        json!([num(stop.offset), color_json(&Color { r, g, b, a })])
    });
    written.collect()
}

/// Whether the scene's style leaves `name` at `value` when it is not
/// written, by the format's own defaults.
fn is_default(name: &str, value: &Json) -> bool {
    style_key(name).is_some_and(|key| key.is_default(value))
}

/// How far a synthesised italic leans in the original renders, in degrees,
/// by the platform the project was saved on and the format of the font's
/// outlines; `None` where neither is known. Measured on the corpus references
/// ([D327]).
///
/// [D327]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D327-faux-italic-leans-by-platform-and-outline-format.md
fn faux_italic_degrees(platform: Platform, outlines: Option<Outlines>) -> Option<f64> {
    match (platform, outlines?) {
        (Platform::Windows, Outlines::TrueType) => Some(10.0),
        (Platform::Windows, Outlines::Cff) => Some(10.35),
        (Platform::Mac, Outlines::TrueType) => Some(11.0),
        (Platform::Mac, Outlines::Cff) => Some(11.15),
        (Platform::Other(_), _) | (_, Outlines::Other(_)) => None,
    }
}

/// Every character key of `style` but its font and fill, with its value, for
/// a project saved on `platform` whose optical kerns are `kerns`.
fn character(
    style: &CharacterStyle,
    kerns: &StoredKerns<'_>,
    platform: Platform,
) -> Vec<(&'static str, Json)> {
    let mut keys = Vec::new();
    // No stroke is a clear one, which draws nothing whatever its width.
    match &style.stroke {
        Some(stroke) => {
            keys.push(("stroke", color_json(stroke)));
            keys.push(("stroke-width", num(style.stroke_width)));
        }
        None => keys.push(("stroke", json!([0, 0, 0, 0]))),
    }
    let paint = if style.stroke_over_fill {
        "stroke-over"
    } else {
        "fill-over"
    };
    keys.push(("paint", json!(paint)));
    keys.push(("tracking", num(style.tracking)));
    keys.push(("horizontal-scale", num(style.horizontal_scale)));
    keys.push(("vertical-scale", num(style.vertical_scale)));
    let kerning = match style.kerning {
        Kerning::None => "none",
        Kerning::Optical => "optical",
        Kerning::Metrics | Kerning::Other(_) => "font",
    };
    keys.push(("kerning", json!(kerning)));
    if style.kerning == Kerning::Optical {
        let pairs = kerns.get(style.font.as_str());
        keys.push(("optical-pairs", json!(pairs.cloned().unwrap_or_default())));
    }
    let leading = if style.auto_leading {
        json!("auto")
    } else {
        num(style.leading)
    };
    keys.push(("leading", leading));
    keys.push(("baseline", num(style.baseline_shift)));
    let caps = match style.caps {
        Caps::Small => "small",
        Caps::All => "all",
        Caps::AllSmall => "all-small",
        Caps::Normal | Caps::Other(_) => "normal",
    };
    keys.push(("caps", json!(caps)));
    let script = match style.baseline_option {
        BaselineOption::Superscript => "superscript",
        BaselineOption::Subscript => "subscript",
        BaselineOption::Normal | BaselineOption::Other(_) => "normal",
    };
    keys.push(("script", json!(script)));
    keys.push(("faux-bold", json!(style.faux_bold)));
    let faux_italic = match faux_italic_degrees(platform, style.outlines) {
        Some(degrees) if style.faux_italic => num(degrees),
        _ => json!(style.faux_italic),
    };
    keys.push(("faux-italic", faux_italic));
    // The face the import finds may be another build of the font.
    let outlines = match style.outlines {
        Some(Outlines::Cff) => "cff",
        Some(Outlines::TrueType) => "truetype",
        Some(Outlines::Other(_)) | None => "font",
    };
    keys.push(("outlines", json!(outlines)));
    keys
}

/// The paragraph keys of `style` that differ from the scene's defaults.
fn paragraph(style: &ParagraphStyle) -> Map<String, Json> {
    let align = match style.justification {
        Justification::Right => "right",
        Justification::Center => "center",
        Justification::JustifyLastLeft => "justify-left",
        Justification::JustifyLastRight => "justify-right",
        Justification::JustifyLastCenter => "justify-center",
        Justification::JustifyAll => "justify-all",
        Justification::Left | Justification::Other(_) => "left",
    };
    let composer = match style.composer {
        Composer::MultiScript => "multi-script",
        Composer::Latin | Composer::Other(_) => "latin",
    };
    [
        ("align", json!(align)),
        ("indent-first", num(style.first_line_indent)),
        ("indent-start", num(style.start_indent)),
        ("indent-end", num(style.end_indent)),
        ("space-before", num(style.space_before)),
        ("space-after", num(style.space_after)),
        ("composer", json!(composer)),
    ]
    .into_iter()
    .filter(|(name, value)| !is_default(name, value))
    .map(|(name, value)| (name.to_owned(), value))
    .collect()
}

#[cfg(test)]
#[path = "../../tests/unit/map/text.rs"]
mod tests;
