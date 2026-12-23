//! A graphic clip as a composition of its texts and shapes. The clip's
//! chain applies from its last component to its first, so the last text or
//! shape is the lowest; each effect applies to everything drawn before it,
//! and a text or shape that masks cuts all of that to its own outline,
//! within the group it is in.
//!
//! What an effect or a mask between them applies to goes into a composition
//! of its own, which the effect or the matte is then on. A group moves,
//! scales and turns what is in it as the parent of its layers, so it stays
//! sharp at any scale. The effects after the last text or shape are the
//! clip's own.

use std::collections::HashSet;

use super::stream::{self, Clock};
use super::{Anchor, Content, Frame, Lowering, PERCENT, PLACED, Place, Placing, is_placing};
use crate::layered::groups;
use crate::model::{
    Child, Color, Composition, Group, ItemKind, Layer, LayerKind, LineJoin, Property, Span, Stream,
    TrackMatte, Value,
};
use crate::prproj::graphic::{Masking, Paint, Shadow, ShapeStyle, Stroke, Text};
use crate::prproj::model::{Clip, Component, Media, Stream as Param, Value as Stored};
use crate::prproj::{SHAPE, TEXT};
use crate::timeline::{centred, grouped, shown_at};

/// The components that place everything a graphic draws, and a group in it.
const WHOLE: &str = "ADBE Graphic Group";
const GROUP: &str = "ADBE Graphic SubGroup";

/// The most groups inside one another.
const DEEPEST: usize = 32;

/// What a text's parameters are, by number.
const TEXT_PARAMS: Drawn = Drawn {
    placing: Placing {
        position: 3,
        scale: 4,
        width: 5,
        uniform: 6,
        rotation: 7,
        anchor: 9,
    },
    opacity: 8,
    pins: 15..=18,
    parent: 19..=21,
};

/// What a shape's parameters are, by number.
const SHAPE_PARAMS: Drawn = Drawn {
    placing: Placing {
        position: 4,
        scale: 5,
        width: 6,
        uniform: 7,
        rotation: 8,
        anchor: 10,
    },
    opacity: 9,
    pins: 12..=15,
    parent: 16..=18,
};

/// The parameters of a text's document, and of a shape's outline and paints.
const DOCUMENT: u32 = 1;
const OUTLINE: u32 = 1;
const APPEARANCE: u32 = 2;

/// The numbers of the parameters every text and shape has.
struct Drawn {
    placing: Placing,
    opacity: u32,
    /// Whether each side is pinned to what it is pinned to.
    pins: std::ops::RangeInclusive<u32>,
    /// The size and the turn of what it is pinned to.
    parent: std::ops::RangeInclusive<u32>,
}

/// Whether `component` draws a text or a shape.
pub(super) fn is_content(component: &Component) -> bool {
    matches!(component.match_name.as_str(), TEXT | SHAPE)
}

/// Whether `component` draws, or places what others draw.
pub(super) fn is_drawing(component: &Component) -> bool {
    is_content(component) || matches!(component.match_name.as_str(), WHOLE | GROUP)
}

/// Where the first text or shape of `clip`'s chain is, the last to apply.
fn first_drawn(clip: &Clip) -> Option<usize> {
    clip.components.iter().position(is_content)
}

/// How many effects of `clip` apply before its last text or shape is drawn,
/// so to a part of its graphic.
pub(super) fn inner_effects(clip: &Clip) -> usize {
    first_drawn(clip).map_or(0, |first| {
        clip.components[first..]
            .iter()
            .filter(|component| !is_drawing(component) && !is_placing(component))
            .count()
    })
}

impl<'p> Lowering<'p> {
    /// The composition of the graphic `media` the clip at `place` shows,
    /// which is its own: its texts and shapes are the clip's components.
    pub(super) fn graphic(&mut self, place: &Place<'p>, media: &Media) -> Content {
        let clip = place.clip;
        let sides = [media.size, clip.frame]
            .into_iter()
            .find(|size| size.iter().all(|side| *side > 0))
            .unwrap_or(place.size.map(|side| side as u32));
        let mut draw = Drawing {
            size: self.size(sides, &place.at),
            rate: place.sequence.frame_rate,
            length: place.span.end - place.span.start,
            // The graphic's own time runs with its composition's.
            clock: Clock {
                start: clip.start - place.span.start,
                in_point: clip.in_point,
                speed: clip.speed,
                backwards: false,
            },
            layers: Vec::new(),
        };
        let inner = first_drawn(clip).map_or(&[][..], |first| &clip.components[first..]);
        // The components in no group of this clip's are the graphic's own.
        let known: HashSet<u32> = clip
            .components
            .iter()
            .filter(|component| component.match_name == GROUP)
            .filter_map(|component| component.id)
            .collect();
        let from = clip.components.len() - inner.len();
        let mut top: Vec<&'p Component> = Vec::new();
        self.members.clear();
        for (at, component) in clip.components.iter().enumerate() {
            match component.group.filter(|group| known.contains(group)) {
                Some(group) => self.members.entry(group).or_default().push(component),
                None if component.match_name == GROUP
                    || at >= from && component.match_name != WHOLE && !is_placing(component) =>
                {
                    top.push(component);
                }
                None => {}
            }
        }
        self.draw_all(&top, &mut draw, place, 0);
        if !self.members.is_empty() {
            self.note(&place.at, "groups inside themselves (left out)");
        }
        if let Some(whole) = clip
            .components
            .iter()
            .find(|component| component.match_name == WHOLE && component.enabled)
        {
            self.under(whole, 0, &mut draw, place);
        }
        let size = draw.size.map(f64::from);
        let composition = draw.composition();
        Content {
            item: Some(self.item(&clip.name, ItemKind::Composition(composition))),
            size,
            plays: false,
            graphic: true,
        }
    }

    /// Draws `components`, the first on top, over what `draw` has so far.
    fn draw_all(
        &mut self,
        components: &[&'p Component],
        draw: &mut Drawing,
        place: &Place<'p>,
        depth: usize,
    ) {
        // Whether the layer on top is a group an effect was just put on,
        // which the next effect goes on too.
        let mut grouped_for_effect = false;
        for component in components.iter().rev() {
            if component.match_name == GROUP {
                grouped_for_effect = false;
                self.draw_group(component, draw, place, depth);
                continue;
            }
            if is_content(component) {
                grouped_for_effect = false;
                self.draw(component, draw, place);
                continue;
            }
            if !component.masks.is_empty() {
                self.note(
                    &format!("{}/{}", place.at, component.match_name),
                    "a mask on an effect (the effect applies everywhere)",
                );
            }
            if !grouped_for_effect {
                self.group(draw, &place.clip.name);
                grouped_for_effect = true;
            }
            let size = draw.size.map(f64::from);
            let effect = Child::Group(self.effect(component, size, draw.clock));
            if let Some(layer) = draw.layers.last_mut() {
                let effects = layer
                    .properties
                    .children
                    .iter_mut()
                    .find_map(|child| match child {
                        Child::Group(group) if group.match_name == groups::EFFECTS => Some(group),
                        _ => None,
                    });
                match effects {
                    Some(effects) => effects.children.push(effect),
                    None => {
                        let transform = centred(size);
                        layer.properties.children = grouped(transform, vec![effect], Vec::new());
                    }
                }
            }
        }
    }

    /// Draws what is in the group `component`, moved as it is.
    fn draw_group(
        &mut self,
        component: &Component,
        draw: &mut Drawing,
        place: &Place<'p>,
        depth: usize,
    ) {
        let name = component.name.as_deref().unwrap_or("Group");
        let id = component
            .id
            .filter(|_| component.enabled && depth < DEEPEST);
        let Some(id) = id else {
            self.members.remove(&component.id.unwrap_or_default());
            self.note(
                &format!("{}/{name}", place.at),
                "a group that is switched off, or too deep in others (left out)",
            );
            return;
        };
        // Each part is drawn once, whatever the file's numbers say.
        let members = self.members.remove(&id).unwrap_or_default();
        // A mask in a group cuts what is in the group alone.
        let mut inner = Drawing {
            layers: Vec::new(),
            ..*draw
        };
        self.draw_all(&members, &mut inner, place, depth + 1);
        self.under(component, 0, &mut inner, place);
        if !component.masks.is_empty() {
            self.cut(component, 0, &mut inner, place);
        }
        draw.layers.append(&mut inner.layers);
    }

    /// Puts the layers `draw` has from `from` on under one that moves them
    /// all as `component` is, when it is moved at all.
    fn under(&mut self, component: &Component, from: usize, draw: &mut Drawing, place: &Place<'p>) {
        let name = component.name.as_deref().unwrap_or("Group");
        let at = format!("{}/{name}", place.at);
        let still = |id: u32, rest: &Stored| {
            component
                .param(id)
                .is_none_or(|param| param.value == Param::Still(rest.clone()))
        };
        let (middle, whole) = (Stored::Point([0.5; 2]), Stored::Number(100.0));
        let at_rest = still(PLACED.position, &middle)
            && still(PLACED.anchor, &middle)
            && still(PLACED.scale, &whole)
            && still(PLACED.rotation, &Stored::Number(0.0))
            && (still(PLACED.width, &whole) || still(PLACED.uniform, &Stored::Switch(true)));
        if at_rest || draw.layers.len() <= from {
            return;
        }
        let frame = Frame {
            space: draw.size.map(f64::from),
            anchor: Anchor::Px,
            rate: draw.rate,
            fit: 1.0,
        };
        let transform = self.placed(component, &PLACED, &frame, draw.clock, &at);
        let mut mover = Layer::new(self.numbers.next(), name, LayerKind::Av, draw.span());
        mover.switches.null = true;
        mover.properties.children = grouped(transform, Vec::new(), Vec::new());
        for layer in &mut draw.layers[from..] {
            layer.parent.get_or_insert(mover.id);
        }
        draw.layers.push(mover);
    }

    /// Cuts the layers `draw` has from `from` on to the masks of
    /// `component`, which stand in the frame however it is moved.
    fn cut(&mut self, component: &Component, from: usize, draw: &mut Drawing, place: &Place<'p>) {
        let masks = self.masks(component, draw.clock, &place.at);
        if masks.is_empty() || draw.layers.len() <= from {
            return;
        }
        let below = draw.layers.drain(..from).collect::<Vec<_>>();
        self.group(draw, component.name.as_deref().unwrap_or(&place.clip.name));
        if let Some(layer) = draw.layers.last_mut() {
            let size = draw.size.map(f64::from);
            layer.properties.children = grouped(centred(size), Vec::new(), masks);
        }
        draw.layers.splice(0..0, below);
    }

    /// Puts the layers `draw` has so far into a composition of their own,
    /// called `name`, and one layer of it in their place.
    fn group(&mut self, draw: &mut Drawing, name: &str) {
        let inner = Drawing {
            layers: std::mem::take(&mut draw.layers),
            ..*draw
        };
        let item = self.item(name, ItemKind::Composition(inner.composition()));
        let mut layer = Layer::new(self.numbers.next(), name, LayerKind::Av, draw.span());
        layer.source = Some(item);
        layer.properties.children =
            grouped(centred(draw.size.map(f64::from)), Vec::new(), Vec::new());
        draw.layers.push(layer);
    }

    /// Draws the text or shape `component` over what `draw` has so far, or
    /// cuts that to it when it masks. One that is switched off is kept,
    /// switched off.
    fn draw(&mut self, component: &Component, draw: &mut Drawing, place: &Place<'p>) {
        let name = component.name.clone().unwrap_or_default();
        let at = match name.is_empty() {
            true => format!("{}/{}", place.at, component.match_name),
            false => format!("{}/{name}", place.at),
        };
        let first = |id: u32| component.param(id).and_then(|param| param.value.first());
        let made = match component.match_name.as_str() {
            TEXT => match (first(DOCUMENT), component.param(DOCUMENT)) {
                (Some(Stored::Text(text)), Some(param)) => {
                    let document = stream::text(&param.value, draw.clock);
                    document.map(|document| self.text(text, document, &at))
                }
                _ => None,
            },
            _ => match (component.param(OUTLINE), first(APPEARANCE)) {
                (Some(outline), Some(Stored::Style(style))) => {
                    for what in &style.unsupported {
                        self.note(&at, *what);
                    }
                    stream::outline(&outline.value, draw.clock).map(|path| shape(path, style))
                }
                _ => None,
            },
        };
        let Some(Made {
            kind,
            content,
            shadow,
            mask,
        }) = made
        else {
            self.note(
                &at,
                "a text or shape kept in a layout the reader does not know (left out)",
            );
            return;
        };
        if component.param(APPEARANCE).is_some_and(|param| {
            matches!((&param.value, kind), (Param::Keyed(_), LayerKind::Shape))
        }) {
            self.note(&at, "a shape's paints over time (its first are kept)");
        }
        let params = match kind {
            LayerKind::Text => &TEXT_PARAMS,
            _ => &SHAPE_PARAMS,
        };
        self.pinned(component, params, &at);
        let frame = Frame {
            space: draw.size.map(f64::from),
            anchor: Anchor::Px,
            rate: draw.rate,
            fit: 1.0,
        };
        let mut transform = self.placed(component, &params.placing, &frame, draw.clock, &at);
        transform.extend(
            component
                .param(params.opacity)
                .and_then(|param| stream::numbers(&param.value, PERCENT, draw.clock))
                .map(shown_at),
        );
        let effects = shadow
            .map(|shadow| {
                if shadow.size != 0.0 {
                    self.note(
                        &at,
                        "the size of a shadow (drawn as large as what casts it)",
                    );
                }
                vec![Child::Group(cast(&shadow))]
            })
            .unwrap_or_default();
        let shown = match (name.is_empty(), kind) {
            (false, _) => name,
            (true, LayerKind::Text) => "Text".to_owned(),
            (true, _) => "Shape".to_owned(),
        };
        let mut layer = Layer::new(self.numbers.next(), shown, kind, draw.span());
        layer.switches.enabled = component.enabled;
        layer.properties.children = vec![Child::Group(content)];
        layer
            .properties
            .children
            .extend(grouped(transform, effects, Vec::new()));
        let Some(Masking { inverted }) = mask.filter(|_| component.enabled) else {
            draw.layers.push(layer);
            if component.enabled && !component.masks.is_empty() {
                self.cut(component, draw.layers.len() - 1, draw, place);
            }
            return;
        };
        if draw.layers.is_empty() {
            self.note(&at, "a mask with nothing below it (left out)");
            return;
        }
        self.group(draw, &place.clip.name);
        // A matte is no picture of its own.
        layer.switches.enabled = false;
        if let Some(cut) = draw.layers.last_mut() {
            cut.matte_layer = Some(layer.id);
            cut.track_matte = match inverted {
                true => TrackMatte::AlphaInverted,
                false => TrackMatte::Alpha,
            };
        }
        draw.layers.push(layer);
        // What comes next covers the cut, not the matte's neighbours.
        self.group(draw, &place.clip.name);
    }

    /// Notes a text or shape pinned to another: it is drawn where the file
    /// has it, and will not follow.
    fn pinned(&mut self, component: &Component, params: &Drawn, at: &str) {
        let set = |id: u32| match component.param(id).map(|param| &param.value) {
            Some(Param::Still(Stored::Switch(on))) => *on,
            Some(Param::Still(Stored::Number(n))) => *n != 0.0,
            Some(Param::Keyed(_)) => true,
            _ => false,
        };
        if params.pins.clone().any(set) {
            self.note(
                at,
                "sides pinned to another layer (drawn where the project has them)",
            );
        }
        if params.parent.clone().any(set) {
            self.note(
                at,
                "a parent it is placed in (drawn as placed in the frame)",
            );
        }
    }

    /// A text as a text layer's content.
    fn text(&mut self, text: &Text, document: Stream, at: &str) -> Made {
        for what in &text.unsupported {
            self.note(at, *what);
        }
        if !text.more_strokes.is_empty() {
            self.note(at, "more than one stroke on a text (the first is drawn)");
        }
        if text.backdrop.is_some() {
            self.note(at, "a box of colour behind a text (left out)");
        }
        Made {
            kind: LayerKind::Text,
            content: Group::new(
                groups::TEXT,
                vec![Child::Property(Property::new(
                    "ADBE Text Document",
                    document,
                ))],
            ),
            shadow: text.shadow,
            mask: text.mask,
        }
    }
}

/// A text or shape as a layer's content.
struct Made {
    kind: LayerKind,
    content: Group,
    shadow: Option<Shadow>,
    mask: Option<Masking>,
}

/// The composition being drawn.
struct Drawing {
    size: [u16; 2],
    rate: f64,
    length: f64,
    clock: Clock,
    /// Its layers so far, the lowest first.
    layers: Vec<Layer>,
}

impl Drawing {
    /// Its whole length.
    fn span(&self) -> Span {
        Span {
            start: 0.0,
            end: self.length,
        }
    }

    /// The composition, its layers top first as the model stacks them.
    fn composition(mut self) -> Composition {
        self.layers.reverse();
        Composition {
            layers: self.layers,
            ..Composition::new(self.size, self.rate, self.length)
        }
    }
}

/// A shape of the outline `path` painted by `style`: its strokes over its
/// fill, the first stroke on top.
fn shape(path: Stream, style: &ShapeStyle) -> Made {
    let property =
        |name: &str, value: Value| Child::Property(Property::new(name, Stream::Static(value)));
    let mut contents = vec![Child::Group(Group::new(
        "ADBE Vector Shape - Group",
        vec![Child::Property(Property::new("ADBE Vector Shape", path))],
    ))];
    contents.extend(
        style
            .strokes
            .iter()
            .map(|stroke| Child::Group(stroked(stroke, style))),
    );
    contents.extend(style.fill.as_ref().map(|fill| {
        Child::Group(match fill {
            Paint::Solid(color) => Group::new(
                "ADBE Vector Graphic - Fill",
                vec![property("ADBE Vector Fill Color", Value::Color(*color))],
            ),
            Paint::Gradient {
                radial,
                start,
                end,
                stops,
            } => Group::new(
                "ADBE Vector Graphic - G-Fill",
                vec![
                    property(
                        "ADBE Vector Grad Type",
                        Value::Number(if *radial { 2.0 } else { 1.0 }),
                    ),
                    property("ADBE Vector Grad Start Pt", Value::Vector2(*start)),
                    property("ADBE Vector Grad End Pt", Value::Vector2(*end)),
                    property(
                        "ADBE Vector Grad Colors",
                        Value::Gradient(Box::new(stops.clone())),
                    ),
                ],
            ),
        })
    }));
    Made {
        kind: LayerKind::Shape,
        content: Group::new(
            groups::VECTORS,
            vec![Child::Group(Group::new(
                "ADBE Vector Group",
                vec![Child::Group(Group::new("ADBE Vectors Group", contents))],
            ))],
        ),
        shadow: style.shadow,
        mask: style.mask,
    }
}

/// A stroke of a shape painted by `style`.
fn stroked(stroke: &Stroke, style: &ShapeStyle) -> Group {
    let join = match style.join {
        LineJoin::Round => 2.0,
        LineJoin::Bevel => 3.0,
        LineJoin::Miter | LineJoin::Other(_) => 1.0,
    };
    let property =
        |name: &str, value: Value| Child::Property(Property::new(name, Stream::Static(value)));
    Group::new(
        "ADBE Vector Graphic - Stroke",
        vec![
            property("ADBE Vector Stroke Color", Value::Color(stroke.color)),
            property("ADBE Vector Stroke Width", Value::Number(stroke.width)),
            property(
                "ADBE Vector Stroke Line Cap",
                Value::Number(f64::from(style.cap.min(2)) + 1.0),
            ),
            property("ADBE Vector Stroke Line Join", Value::Number(join)),
            property("ADBE Vector Stroke Miter Limit", Value::Number(style.miter)),
        ],
    )
}

/// A shadow as the effect that casts one.
fn cast(shadow: &Shadow) -> Group {
    let parameter = |id: u32, value: Value| {
        Child::Property(Property::new(
            format!("ADBE Drop Shadow-{id:04}"),
            Stream::Static(value),
        ))
    };
    Group::new(
        "ADBE Drop Shadow",
        vec![
            parameter(
                1,
                Value::Color(Color {
                    a: 1.0,
                    ..shadow.color
                }),
            ),
            // The effect keeps its opacity as a level, 0 to 255.
            parameter(2, Value::Number(shadow.opacity * 2.55)),
            parameter(3, Value::Number(shadow.angle)),
            parameter(4, Value::Number(shadow.distance)),
            parameter(5, Value::Number(shadow.blur)),
        ],
    )
}

#[cfg(test)]
#[path = "../../../tests/unit/prproj/layers/graphic.rs"]
mod tests;
