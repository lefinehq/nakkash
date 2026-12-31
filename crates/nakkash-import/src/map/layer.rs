//! One layer: what it draws, its switches and timing, its transform and its
//! effects. A layer whose content the scene cannot draw yet becomes a
//! `pivot`, so its children keep their parent and its time stays its own.

use std::collections::HashMap;

use nakkash_format::Address;
use nakkash_format::property::LAYER;
use serde_json::{Value as Json, json};

use super::footage::{Media, MediaKey, media, vector_region};
use super::items::{Out, Place, Sink};
use super::keys::{Clock, num};
use super::report::Fate;
use super::rows::{
    CAMERA_AIMED, CAMERA_FREE, CAMERA_OPTIONS, CAMERA_OPTIONS_DOF, LAYER_ROOT, LIGHT_TRANSFORM,
    Row, TRANSFORM, TRANSFORM_3D,
};
use super::sources::rename_key;
use super::{StoredText, Vector, Walk};
use crate::format::EffectSpace;
use crate::model::{
    AlphaMode, AutoOrient, BlendMode, Child, Composition, Footage, Group, Item, ItemKind, Layer,
    LayerKind, LightType, Property, Source, Stream, TrackMatte, Value,
};
use nakkash_format::shorthand::MatteMode;

/// The scene's `alpha` shorthand for non-default footage alpha interpretation.
fn alpha_json(alpha: AlphaMode) -> Option<Json> {
    match alpha {
        AlphaMode::Straight => None,
        AlphaMode::Premultiplied { color: [0, 0, 0] } => Some(json!("premultiplied")),
        AlphaMode::Premultiplied { color: [r, g, b] } => {
            Some(json!(format!("premultiplied #{r:02X}{g:02X}{b:02X}")))
        }
        AlphaMode::Ignore => Some(json!("ignore")),
    }
}

/// The scene's matte mode for a project's track matte, none without one,
/// or the file's code for a kind the scene has no mode for.
fn matte_mode(matte: TrackMatte) -> Result<Option<MatteMode>, u8> {
    match matte {
        TrackMatte::None => Ok(None),
        TrackMatte::Alpha => Ok(Some(MatteMode::Alpha)),
        TrackMatte::AlphaInverted => Ok(Some(MatteMode::AlphaInverted)),
        TrackMatte::Luma => Ok(Some(MatteMode::Luma)),
        TrackMatte::LumaInverted => Ok(Some(MatteMode::LumaInverted)),
        TrackMatte::Other(code) => Err(code),
    }
}

/// The key of an image layer's file.
const IMAGE: &str = "image";
/// The key of a video layer's file.
const VIDEO: &str = "video";

/// Why a layer of controls is left out of the scene.
pub(super) const DROPPED: &str =
    "a layer of expression controls only, which draws nothing (left out)";

/// Whether `layer` is left out of the scene: its effects are all controls,
/// whose reads are slots or baked, it draws nothing, and no layer of
/// `composition` has it as its parent or its matte.
pub(super) fn is_dropped(layer: &Layer, composition: &Composition) -> bool {
    let switches = &layer.switches;
    let draws_nothing = layer.kind == LayerKind::Av
        && (switches.null || switches.guide || switches.adjustment || !switches.enabled);
    draws_nothing
        && super::slots::is_control_layer(layer)
        && !composition.layers.iter().any(|other| {
            other.parent == Some(layer.id)
                || (other.track_matte != TrackMatte::None
                    && matte_layer(other, composition) == Some(layer.id))
        })
}

/// Whether `layer` is soloed out: another layer of its kind in
/// `composition` is soloed and it is not. A solo leaves the other layers of
/// its kind out of what the composition draws, in its final output too, so
/// such a layer draws nothing; as with its video switch off, a layer that
/// mattes or carries another still does.
pub(super) fn soloed_out(layer: &Layer, composition: &Composition) -> bool {
    !layer.switches.solo
        && composition
            .layers
            .iter()
            .any(|other| other.switches.solo && solo_kind(other.kind) == solo_kind(layer.kind))
}

/// The kind of layer a solo leaves out the others of: lights and cameras
/// are each a kind of their own, and every layer that draws is one kind.
fn solo_kind(kind: LayerKind) -> LayerKind {
    match kind {
        LayerKind::Light | LayerKind::Camera => kind,
        _ => LayerKind::Av,
    }
}

/// The id of `layer`'s matte layer: the one its file names, or in files
/// that name none, the layer just above it.
fn matte_layer(layer: &Layer, composition: &Composition) -> Option<u32> {
    layer.matte_layer.or_else(|| {
        let index = composition.layers.iter().position(|l| l.id == layer.id)?;
        Some(composition.layers.get(index.checked_sub(1)?)?.id)
    })
}

/// The match names of the root groups a layer's content comes from.
const TRANSFORM_GROUP: &str = "ADBE Transform Group";
const VECTORS: &str = "ADBE Root Vectors Group";
pub(super) const TEXT: &str = "ADBE Text Properties";
pub(super) const EFFECTS: &str = "ADBE Effect Parade";
pub(super) const MASKS: &str = "ADBE Mask Parade";
const STYLES: &str = "ADBE Layer Styles";
const AUDIO_GROUP: &str = "ADBE Audio Group";
const AUDIO_LEVELS: &str = "ADBE Audio Levels";
/// A layer's time remapping.
const TIME_REMAPPING: &str = "ADBE Time Remapping";
const CAMERA_OPTIONS_GROUP: &str = "ADBE Camera Options Group";

/// The scene key of an audio layer's file.
const AUDIO: &str = "audio";

/// The loudest a `volume` plays, as a gain: +12 dB.
const LOUDEST: f64 = 4.0;

impl<'p> Walk<'p> {
    /// The scene layer for `layer`, in `composition` called `comp_name`,
    /// whose layers have the ids in `ids`.
    pub(super) fn layer(
        &mut self,
        layer: &'p Layer,
        composition: &'p Composition,
        comp_name: &str,
        ids: &HashMap<u32, String>,
    ) -> Json {
        self.writing = Some((composition, layer));
        let source = layer.source.and_then(|id| self.items.get(&id).copied());
        let half = |w: f64, h: f64| [w / 2.0, h / 2.0];
        let collapsed =
            layer.kind == LayerKind::Av && layer.switches.collapse && !layer.switches.adjustment;
        // Shape and flat text layers are continuously rasterised: a flat one
        // runs its effects after its transform, with their points in the px
        // of the composition it sits in (D120, D172), unless its format
        // runs them before.
        let continuous = self.effects == EffectSpace::Placed
            && matches!(layer.kind, LayerKind::Shape | LayerKind::Text)
            && !layer.switches.three_d
            && !layer.switches.adjustment;
        let mut place = Place {
            at: format!("{comp_name}/{}", layer.name),
            clock: Clock {
                start: layer.start_time,
                stretch: layer.stretch,
            },
            comp_size: [f64::from(composition.width), f64::from(composition.height)],
            frame_rate: composition.frame_rate,
            collapsed,
            // A null's anchor rests at its top-left corner, not its centre,
            // so the children it moves keep their place; the anchor of a
            // layer with a source is kept in fractions of it.
            anchor_rest: match source.map(|item| &item.kind) {
                _ if layer.switches.null => [0.0, 0.0],
                Some(ItemKind::Composition(_) | ItemKind::Footage(_)) => [0.5, 0.5],
                _ => [0.0, 0.0],
            },
            // A collapsed composition's effects run over the composition it
            // sits in, in that composition's coordinates.
            size: match source.map(|item| &item.kind) {
                Some(ItemKind::Composition(_)) if collapsed => {
                    [f64::from(composition.width), f64::from(composition.height)]
                }
                Some(ItemKind::Composition(c)) => [f64::from(c.width), f64::from(c.height)],
                Some(ItemKind::Footage(f)) => [f64::from(f.width), f64::from(f.height)],
                _ => [f64::from(composition.width), f64::from(composition.height)],
            },
            source_unit: match source.map(|item| &item.kind) {
                Some(ItemKind::Composition(c)) => [f64::from(c.width), f64::from(c.height)],
                Some(ItemKind::Footage(f)) => [f64::from(f.width), f64::from(f.height)],
                _ => [1.0, 1.0],
            },
            origin: match (source, layer.kind) {
                _ if continuous => [0.0, 0.0],
                (None, LayerKind::Shape | LayerKind::Text) => {
                    half(f64::from(composition.width), f64::from(composition.height))
                }
                _ => [0.0, 0.0],
            },
            effect: None,
        };
        let mut out = Out::default();
        out.keys.insert("id".into(), json!(ids[&layer.id]));
        let replaced = replacing_effect(layer);
        self.content(layer, source, replaced, &mut out, &place);
        // A flat continuously rasterised vector image layer runs its effects
        // over the composition it sits in, in that composition's coordinates
        // (D517). Masks and anchor still use `source_unit`.
        if out.keys.contains_key("continuous") && !layer.switches.three_d {
            place.size = place.comp_size;
        }
        // A layer that plays a file, and one that may play its
        // composition's sound.
        let plays = out.keys.contains_key(AUDIO);
        let hears = plays || out.keys.contains_key("comp");
        let sink = Sink {
            registry: &LAYER,
            kind: None,
        };
        // The transform's rows run even without the group, which a project
        // leaves out when every property in it is at its default.
        let transform: Vec<&Property> = layer
            .properties
            .children
            .iter()
            .filter_map(|child| match child {
                Child::Group(group) if group.match_name == TRANSFORM_GROUP => Some(group),
                _ => None,
            })
            .flat_map(Group::properties)
            .collect();
        // A sound has no picture to place.
        match plays {
            true => self.mapping.ignore(
                TRANSFORM_GROUP,
                "the transform of a layer that only plays a sound",
            ),
            false => {
                self.mapping.count(TRANSFORM_GROUP, Fate::Mapped);
                self.rows(
                    &transform,
                    transform_rows(layer),
                    sink,
                    &mut out,
                    &place.inside(TRANSFORM_GROUP),
                );
            }
        }
        let mut root = Vec::new();
        // The masks its effects follow get ids before either is written.
        let outer = std::mem::replace(&mut self.mask_ids, super::masks::followed(layer));
        let outer_first = std::mem::replace(
            &mut self.first_mask_id,
            super::masks::first_id(layer, &self.mask_ids),
        );
        layer
            .properties
            .children
            .iter()
            .for_each(|child| match child {
                Child::Property(property) => root.push(property),
                Child::Group(group) => {
                    let here = place.inside(&group.match_name);
                    match group.match_name.as_str() {
                        TRANSFORM_GROUP => {}
                        VECTORS | TEXT if replaced.is_some() => self.mapping.ignore(
                            &group.match_name,
                            "what a layer draws where an effect draws in its place",
                        ),
                        VECTORS | TEXT if adjusts_nothing(layer) => self.mapping.ignore(
                            &group.match_name,
                            "the content of an adjustment layer with no effect the scene \
                             draws, which changes nothing",
                        ),
                        VECTORS if layer.kind == LayerKind::Shape => {
                            self.mapping.count(VECTORS, Fate::Mapped);
                            let shapes = self.items(group, &here);
                            out.keys.insert("shapes".into(), Json::Array(shapes));
                        }
                        TEXT if layer.kind == LayerKind::Text => self.text(group, &mut out, &here),
                        MASKS => {
                            self.mapping.count(MASKS, Fate::Mapped);
                            let masks = self.items(group, &here);
                            if !masks.is_empty() {
                                out.keys.insert("mask".into(), Json::Array(masks));
                            }
                        }
                        // Hidden, it is a group the layer does not apply.
                        STYLES if !group.hidden => {
                            let finish = self.styles(group, &here);
                            if !finish.is_empty() {
                                out.keys.insert("finish".into(), Json::Array(finish));
                            }
                        }
                        EFFECTS if plays => {
                            if !group.children.is_empty() {
                                self.mapping.count(EFFECTS, Fate::Unsupported);
                                self.mapping.unsupported(
                                    &here.at,
                                    "effects on a sound (played without them)",
                                );
                            }
                        }
                        AUDIO_GROUP if hears => self.levels(group, composition, &mut out, &here),
                        CAMERA_OPTIONS_GROUP if layer.kind == LayerKind::Camera => {}
                        super::light::LIGHT_OPTIONS_GROUP if layer.kind == LayerKind::Light => {}
                        EFFECTS => {
                            self.mapping.count(EFFECTS, Fate::Mapped);
                            let effects = self.items(group, &here);
                            if !effects.is_empty() && replaced.is_none() {
                                out.keys.insert("fx".into(), Json::Array(effects));
                            }
                        }
                        _ => self.group(group, &here),
                    }
                }
            });
        self.mask_ids = outer;
        self.first_mask_id = outer_first;
        self.rows(&root, &LAYER_ROOT, sink, &mut out, &place);
        // Only a composition or a clip plays in time; a still, a solid or a
        // null shows the same whatever time it is remapped to.
        let timed = out.keys.contains_key("comp") || out.keys.contains_key("video");
        if !timed && (out.keys.remove("remap").is_some() | out.anim.remove("remap").is_some()) {
            self.mapping.ignore(
                TIME_REMAPPING,
                "on a layer whose content does not play in time",
            );
        }
        // A camera's options run even without the group, for its zoom.
        if layer.kind == LayerKind::Camera {
            let options: Vec<&Property> = layer
                .properties
                .children
                .iter()
                .filter_map(|child| match child {
                    Child::Group(group) if group.match_name == CAMERA_OPTIONS_GROUP => Some(group),
                    _ => None,
                })
                .flat_map(Group::properties)
                .collect();
            self.mapping.count(CAMERA_OPTIONS_GROUP, Fate::Mapped);
            let here = place.inside(CAMERA_OPTIONS_GROUP);
            let dof_on = options
                .iter()
                .find(|p| p.match_name == "ADBE Camera Depth of Field")
                .is_some_and(|p| {
                    p.expression.as_ref().is_none_or(|e| !e.enabled)
                        && matches!(p.value, Stream::Static(Value::Number(v)) if v != 0.0)
                });
            let rows = match dof_on {
                true => &CAMERA_OPTIONS_DOF,
                false => &CAMERA_OPTIONS,
            };
            self.rows(&options, rows, sink, &mut out, &here);
        }
        if layer.kind == LayerKind::Light {
            self.light_options(layer, sink, &mut out, &place);
        }
        // Any layer can adjust: its content, a solid's, a shape's or a
        // text's, says where its effects apply to what is below it.
        if layer.switches.adjustment
            && out.keys.contains_key("fx")
            && !out.keys.contains_key("pivot")
        {
            out.keys.insert("adjust".into(), json!(true));
            self.mapping.count("layer: adjustment", Fate::Mapped);
            if let Some(effects) = out.keys.get_mut("fx") {
                fills_mix_where_they_adjust(effects);
            }
        }
        // A finish lands on what its layer draws: a null, a camera, a sound
        // or an adjustment layer draws nothing of its own for it.
        let draws_nothing = ["pivot", "camera", "light", AUDIO, "adjust"]
            .iter()
            .any(|key| out.keys.contains_key(*key));
        if draws_nothing && out.keys.remove("finish").is_some() {
            self.mapping
                .ignore(STYLES, "a finish on a layer that draws nothing of its own");
        }
        if layer.switches.three_d && !draws_nothing {
            self.solid_options(layer, sink, &mut out, &place);
            self.ball_options(layer, sink, &mut out, &place);
        }
        // In compositions with enabled lights, imported 3D layers default to
        // 50 % diffuse reflectance (whereas the scene format defaults to 100 %).
        if layer.switches.three_d
            && !draws_nothing
            && composition
                .layers
                .iter()
                .any(|l| l.kind == LayerKind::Light && l.switches.enabled)
        {
            self.material_options(layer, sink, &mut out, &place);
        }
        if continuous
            && out.keys.contains_key("fx")
            && (out.keys.contains_key("shapes") || out.keys.contains_key("text"))
        {
            out.keys.insert("collapse".into(), json!(true));
        }
        self.switches(layer, composition, ids, &mut out, &place);
        self.audio_switch(layer, source, plays, &mut out);
        self.timing(layer, composition, source, &mut out, &place);
        if let Some(by) = out
            .hung
            .take()
            .filter(|hang| hang.by != 0.0 || hang.whole || hang.aside != 0.0)
        {
            let id = ids[&layer.id].parse().expect("the import writes valid ids");
            self.hung
                .insert(Address::written(self.scope.as_deref(), id), by);
        }
        if let Some(lines) = out.lines.take() {
            let id = ids[&layer.id].parse().expect("the import writes valid ids");
            self.texts.push(StoredText {
                layer: Address::written(self.scope.as_deref(), id),
                lines,
            });
        }
        Json::Object(out.finish())
    }

    /// What the layer draws; a pivot, reported, for what the scene cannot
    /// draw yet.
    fn content(
        &mut self,
        layer: &Layer,
        source: Option<&Item>,
        replaced: Option<&str>,
        out: &mut Out,
        place: &Place<'_>,
    ) {
        let pivot = |walk: &mut Walk<'_>, out: &mut Out, why: Option<&str>| {
            out.keys.insert("pivot".into(), json!(true));
            if let Some(why) = why {
                walk.mapping
                    .count(&format!("layer: {why}"), Fate::Unsupported);
                walk.mapping
                    .unsupported(&place.at, format!("{why} (drawn as nothing)"));
            }
        };
        if let Some(effect) = replaced {
            return pivot(
                self,
                out,
                Some(&format!("layers whose `{effect}` draws in their place")),
            );
        }
        match layer.kind {
            // An adjustment layer applies its effects to what is below it,
            // where its content draws; without an effect the scene draws,
            // it changes nothing.
            LayerKind::Av | LayerKind::Shape | LayerKind::Text if adjusts_nothing(layer) => {
                pivot(self, out, None)
            }
            LayerKind::Shape => {
                out.keys.insert("shapes".into(), json!([]));
            }
            LayerKind::Text => {
                out.keys.insert("text".into(), json!(""));
            }
            LayerKind::Av if layer.switches.null => pivot(self, out, None),
            LayerKind::Av if Self::ball(layer).is_some() => {
                out.keys
                    .insert("sphere".into(), super::keys::num(Self::ball_radius(layer)));
                self.mapping.count("layer: ball", Fate::Mapped);
            }
            LayerKind::Av => match source.map(|item| (item, &item.kind)) {
                Some((item, ItemKind::Composition(_))) => {
                    let comp = self.comp_id(item);
                    out.keys.insert("comp".into(), json!(comp));
                    // On a vector layer the switch changes nothing we draw,
                    // and an adjustment layer draws nothing to collapse.
                    if layer.switches.collapse && !layer.switches.adjustment {
                        out.keys.insert("collapse".into(), json!(true));
                    } else if layer.switches.continuous {
                        out.keys.insert("continuous".into(), json!(true));
                    }
                }
                Some((item, ItemKind::Footage(footage))) => {
                    // The same switch draws vector footage at the output's
                    // resolution (D70).
                    let continuous = layer.switches.collapse && !layer.switches.adjustment;
                    self.footage((item, footage), continuous, out, place, pivot)
                }
                Some((_, ItemKind::Folder)) => pivot(self, out, None),
                // The layer names a source the project does not hold.
                None if layer.source.is_some() => {
                    pivot(self, out, Some("a source the project does not hold"))
                }
                None => pivot(self, out, None),
            },
            LayerKind::Camera => {
                out.keys.insert("camera".into(), json!(true));
                self.mapping.count("layer: camera", Fate::Mapped);
            }
            LayerKind::Light => {
                out.keys.insert(
                    "light".into(),
                    json!(super::light::kind_name(layer.light_type)),
                );
                self.mapping.count("layer: light", Fate::Mapped);
            }
            other => pivot(self, out, Some(&format!("{other} layers"))),
        }
    }

    /// A footage layer: a solid is a rectangle of its colour, a still
    /// picture that was found an image filling the footage's size, found
    /// vector footage that was read an image too, `continuous` when the
    /// layer's switch says so, a found
    /// clip with a decoder or a found image sequence a video filling it, and a found sound with a
    /// decoder an audio layer. Other footage is a pivot, reported with why.
    fn footage(
        &mut self,
        (item, footage): (&Item, &Footage),
        continuous: bool,
        out: &mut Out,
        place: &Place<'_>,
        pivot: impl Fn(&mut Walk<'_>, &mut Out, Option<&str>),
    ) {
        match &footage.source {
            Source::Solid { color } => {
                out.keys.insert(
                    "rect".into(),
                    json!(format!("{}x{}", footage.width, footage.height)),
                );
                out.keys
                    .insert("fill".into(), super::keys::color_json(color));
                self.mapping.count("footage: solid", Fate::Mapped);
            }
            Source::File { path: Some(stored) } | Source::Sequence { path: stored } => {
                let file = media(footage, stored, self.files);
                self.media_report(item, footage, &file, place);
                if let Some(why) = file.why() {
                    // Footage without a picture is a sound, which no layer
                    // draws.
                    return match footage.has_picture() {
                        true => self.no_file((item, footage), Some(stored), &why, out, place),
                        false => pivot(self, out, Some(&why)),
                    };
                }
                let is_vector = matches!(file, Media::Vector(..));
                let (key, path) = match file {
                    Media::Vector(path, vector) => {
                        self.vector(footage, vector, continuous, out, place);
                        (IMAGE, path)
                    }
                    Media::Clip(path) => (VIDEO, path),
                    Media::Sequence(path) => {
                        if footage.frame_rate > 0.0 {
                            out.keys
                                .insert("frame-rate".into(), json!(footage.frame_rate));
                        }
                        (VIDEO, path)
                    }
                    // A sound draws nothing, so it has no box.
                    Media::Sound(path) => {
                        out.keys.insert(AUDIO.into(), json!(path));
                        self.mapping.count("footage: audio", Fate::Mapped);
                        return;
                    }
                    Media::Still(path) => (IMAGE, path),
                    Media::Unusable(_) => return,
                };
                out.keys.insert(key.into(), json!(path));
                out.keys
                    .insert("box".into(), json!([footage.width, footage.height]));
                if !is_vector && let Some(alpha) = alpha_json(footage.alpha) {
                    out.keys.insert("alpha".into(), alpha);
                }
                self.mark_media(item, Some(stored), key, true, None, out);
                self.mapping.count(&format!("footage: {key}"), Fate::Mapped);
                if footage.pixel_aspect != 1.0 {
                    self.mapping
                        .unsupported(&place.at, "non-square pixels (drawn square)");
                }
            }
            Source::File { path: None } | Source::Placeholder | Source::Track(_) => {
                let why = match footage.source {
                    Source::Placeholder | Source::Track(_) => "missing footage",
                    _ => "footage whose file path it cannot read",
                };
                let file = Media::Unusable(why.into());
                self.media_report(item, footage, &file, place);
                match footage.source {
                    Source::Placeholder | Source::Track(_) if footage.has_picture() => {
                        self.no_file((item, footage), None, why, out, place);
                    }
                    _ => pivot(self, out, Some(why)),
                }
            }
        }
    }

    /// Lists the footage `item` in the report as the `file` it became, once
    /// however many layers show it and however many items name its file.
    fn media_report(
        &mut self,
        item: &Item,
        footage: &Footage,
        file: &Media<'_>,
        place: &Place<'_>,
    ) {
        let report = super::footage::report(&item.name, footage, file);
        let key = match &report.path {
            Some(path) => MediaKey::File(path.clone(), report.kind, report.size),
            None => MediaKey::Item(item.id),
        };
        let index = *self.media_met.entry(key).or_insert_with(|| {
            self.mapping.media.push(report);
            self.mapping.media.len() - 1
        });
        self.mapping.media[index].at.push(place.at.clone());
    }

    /// A layer of footage the scene cannot draw, `why`: an image layer,
    /// or a video layer where the footage lasts, of no file yet, the footage's size, which draws nothing
    /// until a variant gives its slot a file ([D77]); reported as drawn as
    /// nothing.
    ///
    /// [D77]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D077-every-imported-template-names-what-a-designer-would-vary.md
    fn no_file(
        &mut self,
        (item, footage): (&Item, &Footage),
        stored: Option<&str>,
        why: &str,
        out: &mut Out,
        place: &Place<'_>,
    ) {
        let key = match footage.duration > 0.0 {
            true => VIDEO,
            false => IMAGE,
        };
        self.mapping
            .count(&format!("layer: {why}"), Fate::Unsupported);
        self.mapping
            .unsupported(&place.at, format!("{why} (drawn as nothing)"));
        out.keys.insert(key.into(), Json::Null);
        out.keys
            .insert("box".into(), json!([footage.width, footage.height]));
        if let Some(alpha) = alpha_json(footage.alpha) {
            out.keys.insert("alpha".into(), alpha);
        }
        self.mark_media(item, stored, key, false, Some(why), out);
    }

    /// Marks `out` as drawing the footage `item`, stored at `stored`, as
    /// `key`, so its file becomes a slot once the scene is written.
    fn mark_media(
        &mut self,
        item: &Item,
        stored: Option<&str>,
        key: &'static str,
        found: bool,
        why: Option<&str>,
        out: &mut Out,
    ) {
        self.media.push(super::variable::MediaFact {
            item: item.id,
            name: item.name.clone(),
            stored: stored.map(str::to_owned),
            key,
            found,
            why: why.map(str::to_owned),
        });
        out.keys
            .insert(super::variable::MEDIA.into(), json!(self.media.len() - 1));
    }

    /// What vector footage adds to its image layer ([D70]): the part of its
    /// page the box shows, `continuous` when the layer draws it at the
    /// output's resolution, and a report of what it holds that cannot be
    /// drawn.
    ///
    /// [D70]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D070-vector-footage-is-drawn-from-its-outlines.md
    fn vector(
        &mut self,
        footage: &Footage,
        vector: &Vector,
        continuous: bool,
        out: &mut Out,
        place: &Place<'_>,
    ) {
        match vector_region(footage, vector) {
            Ok(None) => {}
            Ok(Some(region)) => {
                out.keys.insert("crop".into(), json!(region));
            }
            Err(()) => self.mapping.unsupported(
                &place.at,
                "vector footage whose size is neither its page's nor its art's (its page stretched over the box)",
            ),
        }
        if continuous {
            out.keys.insert("continuous".into(), json!(true));
        }
        for what in &vector.unsupported {
            self.mapping
                .unsupported(&place.at, format!("vector footage: {what}"));
        }
    }

    /// The layer's audio levels as its `volume`, a gain of 10^(dB/20) for
    /// the levels in decibels the project keeps for left and right. The
    /// original moves between keys in decibels, which a gain does not, so
    /// moving levels are keyed every frame of the composition from the
    /// first key to the last.
    fn levels(
        &mut self,
        group: &Group,
        composition: &Composition,
        out: &mut Out,
        place: &Place<'_>,
    ) {
        let Some(levels) = group.properties().find(|p| p.match_name == AUDIO_LEVELS) else {
            return self.mapping.count(AUDIO_GROUP, Fate::Mapped);
        };
        self.mapping.count(AUDIO_LEVELS, Fate::Mapped);
        let mut uneven = false;
        let mut loud = false;
        let mut gain = |value: &Value| {
            let (left, right) = match value {
                Value::Vector2([l, r]) | Value::Vector3([l, r, _]) => (*l, *r),
                Value::Number(n) => (*n, *n),
                _ => (0.0, 0.0),
            };
            uneven |= (left - right).abs() > 1e-6;
            let gain = 10_f64.powf(f64::midpoint(left, right) / 20.0);
            loud |= gain > LOUDEST + 1e-9;
            gain.min(LOUDEST)
        };
        match &levels.value {
            Stream::Static(value) => {
                let gain = gain(value);
                if (gain - 1.0).abs() > 1e-6 {
                    out.keys.insert("volume".into(), num(gain));
                }
            }
            Stream::Animated(keys) => {
                let (Some(first), Some(last)) = (keys.first(), keys.last()) else {
                    return;
                };
                // Along the layer's own time, which runs from its last key
                // to its first in the composition's on a reversed layer.
                let step = (1.0 / composition.frame_rate.max(1.0)).copysign(last.time - first.time);
                let count = ((last.time - first.time) / step).ceil().max(0.0) as usize;
                let times = (0..count)
                    .map(|k| first.time + k as f64 * step)
                    .chain(std::iter::once(last.time));
                let written: Vec<Json> = times
                    .map(|t| {
                        json!({
                            "t": place.clock.time(t),
                            "v": num(gain(&levels.value.value_at(t))),
                        })
                    })
                    .collect();
                out.anim.insert("volume".into(), Json::Array(written));
            }
        }
        if levels.expression.is_some() {
            self.mapping
                .unsupported(&place.at, "an expression on audio levels (its keys play)");
        }
        if uneven {
            self.mapping.unsupported(
                &place.at,
                "different levels for left and right (both play at their mean)",
            );
        }
        if loud {
            self.mapping
                .unsupported(&place.at, "levels above +12 dB (played at +12 dB)");
        }
    }

    /// The layer's audio switch: an audio layer plays when it is on,
    /// whatever its video switch says, and a composition layer that would
    /// play a sound is muted when it is off.
    fn audio_switch(&mut self, layer: &Layer, source: Option<&Item>, plays: bool, out: &mut Out) {
        let on = layer.switches.audio;
        if plays {
            match on {
                true => out.keys.remove("hidden"),
                false => out.keys.insert("hidden".into(), json!(true)),
            };
            return;
        }
        let composition = source.and_then(|item| match &item.kind {
            ItemKind::Composition(c) => Some(c),
            _ => None,
        });
        if !on && composition.is_some_and(|c| self.sounds_in(c, 0)) {
            out.anim.remove("volume");
            out.keys.insert("volume".into(), json!(0));
        }
    }

    /// Whether `composition` plays a sound: a layer of audio footage, or of
    /// a composition that plays one, with its audio switch on.
    fn sounds_in(&self, composition: &Composition, depth: usize) -> bool {
        // Projects do not nest compositions in a loop, but a broken one
        // must not overflow the stack.
        if depth > 64 {
            return false;
        }
        composition.layers.iter().any(|layer| {
            let source = layer.source.and_then(|id| self.items.get(&id));
            layer.switches.audio
                && match source.map(|item| &item.kind) {
                    Some(ItemKind::Footage(footage)) => !footage.has_picture(),
                    Some(ItemKind::Composition(c)) => self.sounds_in(c, depth + 1),
                    _ => false,
                }
        })
    }

    /// The layer's switches, parent, blending and matte.
    fn switches(
        &mut self,
        layer: &Layer,
        composition: &Composition,
        ids: &HashMap<u32, String>,
        out: &mut Out,
        place: &Place<'_>,
    ) {
        let switches = layer.switches;
        if !switches.enabled || switches.guide || soloed_out(layer, composition) {
            out.keys.insert("hidden".into(), json!(true));
        }
        let mut unsupported = |what: String| self.mapping.unsupported(&place.at, what);
        match layer.parent.map(|id| ids.get(&id)) {
            Some(Some(parent)) => {
                out.keys.insert("parent".into(), json!(parent));
            }
            Some(None) => unsupported(
                "a parent that is not in its composition (drawn without a parent)".into(),
            ),
            None => {}
        }
        // A camera is always 3D, and a light is drawn as nothing in space.
        match layer.kind {
            LayerKind::Camera | LayerKind::Light => {}
            _ if switches.three_d => {
                out.keys.insert("3d".into(), json!(true));
            }
            _ => {}
        }
        // How it turns by itself ([D129]); a camera's turn towards its
        // point of interest is its `target`, among its transform's rows.
        //
        // [D129]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D129-a-layer-may-turn-by-itself-along-its-path-or-to-face-the.md
        match (switches.orient, layer.kind) {
            (AutoOrient::Off, _)
            | (AutoOrient::TowardsPoint, LayerKind::Camera | LayerKind::Light) => {}
            (AutoOrient::AlongPath, _) => {
                out.keys.insert("auto-orient".into(), json!("path"));
            }
            (AutoOrient::TowardsCamera, kind) if switches.three_d && kind != LayerKind::Camera => {
                out.keys.insert("auto-orient".into(), json!("camera"));
            }
            (AutoOrient::CharactersTowardCamera, _) if switches.three_d => {
                unsupported(
                    "characters turning to face the camera (drawn as they are turned)".into(),
                );
            }
            // The original ignores the setting where the layer cannot take it.
            _ => {}
        }
        // A layer's switch blurs it only where its composition's is on. It
        // blurs the layer alone, so a pivot, whose blur blurs what it
        // carries, does not take it.
        if switches.motion_blur
            && composition.motion_blur.on
            && !out.keys.contains_key("pivot")
            && !out.keys.contains_key("light")
        {
            out.keys.insert("mblur".into(), json!(true));
        }
        match blend(layer.blend_mode) {
            Some("normal") => {}
            Some(mode) => {
                out.keys.insert("blend".into(), json!(mode));
            }
            None => unsupported(format!("the blend mode `{}`", layer.blend_mode)),
        }
        let mode = match matte_mode(layer.track_matte) {
            Ok(mode) => mode,
            Err(code) => {
                unsupported(format!("a track matte of an unknown kind ({code})"));
                None
            }
        };
        if let Some(mode) = mode {
            match matte_layer(layer, composition).map(|id| ids.get(&id)) {
                // The matte layer keeps its own visibility: projects switch
                // off the layers they use as mattes, which still matte.
                Some(Some(id)) => {
                    out.keys
                        .insert("matte".into(), json!(format!("{id} {}", mode.name())));
                }
                Some(None) => unsupported("a track matte without its matte layer".into()),
                // A file that names no matte layer takes the one just above;
                // the top layer has none, and the original draws it
                // unmatted ([D314]).
                //
                // [D314]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D314-a-top-layers-track-matte-with-no-layer-above-is-ignored.md
                None => {}
            }
        }
    }

    /// When the layer shows, where its own time starts and how fast it runs,
    /// and, on a stretched composition layer, the time it shows of a
    /// composition with protected regions ([D223]).
    ///
    /// [D223]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D223-a-stretched-composition-plays-its-protected-regions-at.md
    fn timing(
        &mut self,
        layer: &Layer,
        composition: &Composition,
        source: Option<&Item>,
        out: &mut Out,
        place: &Place<'_>,
    ) {
        let (first, last) = layer.shown();
        let start = first.max(0.0);
        let end = last;
        if end <= start {
            out.keys.insert("hidden".into(), json!(true));
        } else if start > 0.0 || end != composition.duration {
            // A span past the composition's end is kept: a remap may
            // show the composition at its end, where such a layer still
            // shows and one that ends there does not.
            out.keys.insert(
                "span".into(),
                json!(format!("{}s-{}s", num(start), num(end))),
            );
        }
        if layer.start_time != 0.0 {
            out.keys.insert(
                "offset".into(),
                json!(format!("{}s", num(layer.start_time))),
            );
        }
        if layer.stretch != 1.0 {
            out.keys.insert("stretch".into(), num(layer.stretch));
        }
        // A layer that remaps its time itself shows the time it remaps to.
        let remapped = out.keys.contains_key("remap") || out.anim.contains_key("remap");
        let protected = match source.map(|item| &item.kind) {
            Some(ItemKind::Composition(inner)) if !remapped => inner.protected_time(layer.stretch),
            _ => None,
        };
        if let Some(knots) = protected {
            let keys = knots
                .iter()
                .map(|&[elapsed, shown]| {
                    json!({
                        "t": place.clock.time(layer.start_time + elapsed),
                        "v": num(shown),
                    })
                })
                .collect();
            out.anim.insert("remap".into(), Json::Array(keys));
        }
    }
}

/// The rows of `layer`'s transform: a flat layer's, a 3D layer's, a
/// camera's, with its point of interest as its target where it turns
/// towards it, or a light's.
fn transform_rows(layer: &Layer) -> &'static [Row] {
    match layer.kind {
        LayerKind::Camera if layer.switches.orient == AutoOrient::TowardsPoint => &CAMERA_AIMED,
        LayerKind::Camera => &CAMERA_FREE,
        LayerKind::Light
            if layer.switches.orient == AutoOrient::TowardsPoint
                && matches!(
                    layer.light_type,
                    Some(LightType::Spot | LightType::Parallel)
                ) =>
        {
            &CAMERA_AIMED
        }
        LayerKind::Light => &LIGHT_TRANSFORM,
        _ if layer.switches.three_d => &TRANSFORM_3D,
        _ => &TRANSFORM,
    }
}

/// The first effect on `layer` that draws in place of its content and that
/// the scene cannot draw yet, if any.
fn replacing_effect(layer: &Layer) -> Option<&str> {
    layer
        .properties
        .children
        .iter()
        .find_map(|child| match child {
            Child::Group(parade) if parade.match_name == EFFECTS => {
                parade.children.iter().find_map(|effect| match effect {
                    Child::Group(effect)
                        if effect.enabled
                            && !effect.hidden
                            && matches!(
                                super::rows::policy(&effect.match_name),
                                Some(super::rows::Policy::InPlace)
                            ) =>
                    {
                        Some(effect.match_name.as_str())
                    }
                    _ => None,
                })
            }
            _ => None,
        })
}

/// The effects of `layer`, in order.
pub(super) fn effects(layer: &Layer) -> impl Iterator<Item = &Group> {
    layer
        .properties
        .children
        .iter()
        .filter_map(|child| match child {
            Child::Group(parade) if parade.match_name == EFFECTS => Some(parade),
            _ => None,
        })
        .flat_map(|parade| parade.children.iter())
        .filter_map(|effect| match effect {
            Child::Group(effect) => Some(effect),
            Child::Property(_) => None,
        })
}

/// On an adjustment layer, an imported Fill mixes its colour into what
/// is below by its opacity, where on any other layer it fades the layer
/// (`layer-opacity`): the import wrote the opacity to `layer-opacity`, and
/// this moves it, keys and tracks, to the fill's `opacity`.
///
/// Measured: m614's adjustment layer with a white Fill keyed 50 % to 0 %
/// shows the reference frame as the mix, where fading leaves its composition half
/// transparent; m567's and m636's Fill on text and shapes fade.
fn fills_mix_where_they_adjust(effects: &mut Json) {
    let fills = effects
        .as_array_mut()
        .into_iter()
        .flatten()
        .filter_map(Json::as_object_mut)
        .filter(|effect| effect.keys().next().is_some_and(|name| name == "fill"));
    for fill in fills {
        rename_key(fill, "layer-opacity", "opacity");
        if let Some(Json::Object(tracks)) = fill.get_mut("anim") {
            rename_key(tracks, "layer-opacity", "opacity");
        }
    }
}

/// Whether `layer` is an adjustment layer none of whose effects the scene
/// draws, so it changes nothing and draws nothing of its own.
fn adjusts_nothing(layer: &Layer) -> bool {
    layer.switches.adjustment && !draws_an_effect(layer)
}

fn draws_an_effect(layer: &Layer) -> bool {
    layer.properties.children.iter().any(|child| match child {
        Child::Group(parade) if parade.match_name == EFFECTS => {
            parade.children.iter().any(|effect| match effect {
                Child::Group(effect) => {
                    effect.enabled
                        && !effect.hidden
                        && (super::rows::kind(&effect.match_name).is_some()
                            || effect.match_name == super::grade::EFFECT)
                }
                Child::Property(_) => false,
            })
        }
        _ => false,
    })
}

/// The scene's blend mode for the project's `mode`, if the scene has one
/// that blends the same way. The classic modes, kept from older versions
/// for their 8-bit arithmetic, blend as their current ones on the levels
/// the scene draws.
fn blend(mode: BlendMode) -> Option<&'static str> {
    Some(match mode {
        BlendMode::Normal => "normal",
        BlendMode::Add | BlendMode::LinearDodge => "add",
        BlendMode::Multiply => "multiply",
        BlendMode::Screen => "screen",
        BlendMode::Overlay => "overlay",
        BlendMode::SoftLight => "soft-light",
        BlendMode::HardLight => "hard-light",
        BlendMode::Darken => "darken",
        BlendMode::Lighten => "lighten",
        BlendMode::Difference | BlendMode::ClassicDifference => "difference",
        BlendMode::Exclusion => "exclusion",
        BlendMode::ColorDodge => "color-dodge",
        BlendMode::ColorBurn => "color-burn",
        BlendMode::Hue => "hue",
        BlendMode::Saturation => "saturation",
        BlendMode::Color => "color",
        BlendMode::Luminosity => "luminosity",
        BlendMode::LinearLight => "linear-light",
        BlendMode::Subtract => "subtract",
        BlendMode::Divide => "divide",
        BlendMode::HueClamped => "hue-clamped",
        BlendMode::SaturationClamped => "saturation-clamped",
        BlendMode::ColorClamped => "color-clamped",
        BlendMode::LuminosityClamped => "luminosity-clamped",
        BlendMode::LinearBurn => "linear-burn",
        BlendMode::VividLight => "vivid-light",
        BlendMode::PinLight => "pin-light",
        BlendMode::HardMix => "hard-mix",
        BlendMode::LighterColor => "lighter-color",
        BlendMode::DarkerColor => "darker-color",
        BlendMode::LighterLuma => "lighter-luma",
        BlendMode::StencilAlpha => "stencil-alpha",
        BlendMode::StencilLuma => "stencil-luma",
        BlendMode::SilhouetteAlpha => "silhouette-alpha",
        BlendMode::SilhouetteLuma => "silhouette-luma",
        _ => return None,
    })
}

#[cfg(test)]
#[path = "../../tests/unit/map/layer.rs"]
mod tests;
