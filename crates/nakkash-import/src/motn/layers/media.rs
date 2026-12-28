//! Pictures: the files a project names, the places it leaves open for media,
//! fields of one colour, and the pictures of other objects.

use super::place::{Own, under};
use super::shape::{box_of, shape_group};
use super::{Lowering, Stage, group_of};
use crate::channel::{Channel, Kind as Moves};
use crate::layered::{REMAP, groups};
use crate::model::{Child, Footage, Group, ItemKind, Layer, LayerKind, Property, Source, Value};
use crate::motn::model::{Extra, Kind, Node};
use crate::outline::corner;
use crate::timeline::property;

/// The clip a picture shows, by its number.
const CLIP: [u64; 3] = [1, 324, 300];
/// Which frame of the clip shows, from 1, in frames of the project.
const FRAME: [u64; 2] = [1, 304];
/// The size of a picture.
const SIZE: [[u64; 2]; 2] = [[2, 313], [2, 314]];
/// It is a place for media.
const OPEN: [u64; 2] = [2, 311];
/// How much is cut off its foot and its top, in px.
const CROP: [u64; 2] = [1, 216];
const FOOT: u64 = 3;
const HEAD: u64 = 4;

/// The object whose picture a clone shows, and which frame of it.
const CLONED: [u64; 3] = [2, 1, 300];
const CLONED_FRAME: [u64; 2] = [1, 309];

/// The plugin that fills a field with one colour, its colour and its size.
const FIELD: &str = "C18E8B62-C24F-4F8D-8597-858675A40BBC";
const COLOR: [u64; 3] = [2, 1, 1];
const FIELD_SIZE: [[u64; 3]; 2] = [[2, 1, 300], [2, 1, 301]];
/// Blue, as the files at hand have it by default.
const BLUE: [f64; 3] = [0.0, 0.0, 1.0];

/// How far a frame may be from where an even pace has it, in frames.
const NEAR: f64 = 0.05;

/// What the plugin `node` is of is called.
pub(super) fn plugin(node: &Node) -> &str {
    match &node.extra {
        Extra::Plugin(plugin) => &plugin.name,
        _ => &node.name,
    }
}

impl<'p> Lowering<'p> {
    /// The picture `node` shows of a file, or the open place it is.
    pub(super) fn image(&mut self, node: &'p Node, stage: Stage) -> Option<Layer> {
        let clip = self.fixed(node, &CLIP, 0.0);
        let clip = self.by_id.get(&(clip as u64)).copied();
        let file = clip.and_then(|clip| match &clip.extra {
            Extra::File(file) => Some(file),
            _ => None,
        });
        let own = SIZE.map(|path| self.fixed(node, &path, 0.0));
        let stated = own.iter().all(|side| *side >= 1.0).then_some(own);
        let size = stated.or(file.and_then(|file| file.size));
        let size = size.unwrap_or_else(|| {
            self.note(
                node,
                "a picture whose size the file does not state (as large as the frame)",
            );
            self.frame
        });
        let frame = self.number(node, &FRAME, 1.0);
        // The picture that stands for a place left open is the
        // application's own.
        let path = file
            .and_then(|file| file.path.as_deref())
            .map(crate::xml::path)
            .filter(|path| path.contains('/'));
        let open = self.fixed(node, &OPEN, 0.0) != 0.0 || path.is_none();
        // A still is a clip of one frame.
        let length = file.and_then(|file| file.duration).unwrap_or(0.0);
        let plays = !open && length > 1.5 / self.clock.rate;
        let [width, height] = crate::timeline::whole(size).map(u32::from);
        let item = self.add(
            clip.map_or(&node.name, |clip| &clip.name),
            ItemKind::Footage(Footage {
                width,
                height,
                pixel_aspect: 1.0,
                frame_rate: if plays { self.clock.rate } else { 0.0 },
                duration: if plays { length } else { 0.0 },
                alpha: crate::model::AlphaMode::Straight,
                source: match open {
                    true => Source::Placeholder,
                    false => Source::File { path },
                },
            }),
        );
        let mut layer = self.layer(&node.name, LayerKind::Av, &stage);
        layer.source = Some(item);
        layer.switches.audio = false;
        if plays {
            self.retimed(&mut layer, &frame);
        }
        let mut layer = self.finished(node, layer, &stage, Own::Middle(size));
        self.cropped(node, &mut layer, size[1]);
        Some(layer)
    }

    /// Has `layer` show the frames `shown` says of its clip, from 1.
    fn retimed(&mut self, layer: &mut Layer, shown: &Channel) {
        let ahead: Vec<f64> = shown.keys().map(|(frame, value)| frame - value).collect();
        if let Some(first) = ahead.first()
            && ahead.iter().all(|other| (other - first).abs() < NEAR)
        {
            // At its own pace all along.
            layer.start_time = (first + 1.0) / self.clock.rate;
            return;
        }
        if shown.still().is_some() {
            return;
        }
        let seconds = shown.scaled(1.0 / self.clock.rate, -1.0 / self.clock.rate);
        let seconds = self.stream(&[&seconds], Moves::Numbers, super::place::number);
        layer
            .properties
            .children
            .push(Property::new(REMAP, seconds).into());
    }

    /// Cuts off `layer`, whose picture is `height` px high, what `node` has
    /// cut off.
    fn cropped(&mut self, node: &'p Node, layer: &mut Layer, height: f64) {
        if !self.is_on(node, &CROP) {
            return;
        }
        let [foot, head] =
            [FOOT, HEAD].map(|side| self.fixed(node, &under(&CROP, side), 0.0) / height);
        if foot == 0.0 && head == 0.0 {
            return;
        }
        let masks = group_of(layer, groups::MASKS);
        if !masks.children.is_empty() {
            self.note(
                node,
                "a picture cut both by its sides and by a mask (by the mask alone)",
            );
            return;
        }
        let bottom = (1.0 - foot).max(head);
        let sides = [[0.0, head], [1.0, head], [1.0, bottom], [0.0, bottom]];
        let path = Value::Path(crate::model::Path {
            closed: true,
            vertices: sides.map(corner).to_vec(),
        });
        let mask = self.soft_mask(crate::model::Stream::Static(path), 0.0, false, 1);
        group_of(layer, groups::MASKS).children = vec![mask];
    }

    /// The picture the plugin of `node` draws, where that is one colour.
    pub(super) fn generator(&mut self, node: &'p Node, stage: Stage) -> Option<Layer> {
        let code = match &node.extra {
            Extra::Plugin(plugin) => plugin.code.as_str(),
            _ => "",
        };
        if !code.eq_ignore_ascii_case(FIELD) {
            self.note(node, format!("the generator `{}` (left out)", plugin(node)));
            return None;
        }
        let layer = self.layer(&node.name, LayerKind::Shape, &stage);
        let mut layer = self.finished(node, layer, &stage, Own::Origin);
        let usual = [1920.0, 1080.0];
        let [w, h] = [0, 1].map(|side| self.number(node, &FIELD_SIZE[side], usual[side]));
        let color = self.paint(node, &COLOR, BLUE);
        let fill = Group::new(
            "ADBE Vector Graphic - Fill",
            vec![
                self.marked(node, &COLOR, Property::new("ADBE Vector Fill Color", color)),
                property("ADBE Vector Fill Opacity", Value::Number(100.0)),
            ],
        );
        let field: Child = box_of(self.sides_of(&w, &h)).into();
        group_of(&mut layer, groups::VECTORS).children =
            vec![shape_group(&node.name, vec![field, fill.into()])];
        Some(layer)
    }

    /// The picture `node` shows of another object.
    pub(super) fn clone_layer(&mut self, node: &'p Node, stage: Stage) -> Option<Layer> {
        let id = self.fixed(node, &CLONED, 0.0);
        let Some(source) = self.by_id.get(&(id as u64)).copied() else {
            self.note(
                node,
                "the picture of an object the file does not hold (left out)",
            );
            return None;
        };
        let shown = self.shared(source);
        let Some((item, size)) = shown else {
            self.note(
                node,
                format!(
                    "the picture of `{}`, which cannot be shown again (left out)",
                    source.name
                ),
            );
            return None;
        };
        let mut layer = self.layer(&node.name, LayerKind::Av, &stage);
        layer.source = Some(item);
        layer.switches.collapse = true;
        // It shows the frame of the object that the clock is at, as every
        // file at hand has it.
        let frame = self.number(node, &CLONED_FRAME, 1.0);
        let steady = frame
            .keys()
            .all(|(at, shown)| (at - shown + 1.0).abs() < NEAR);
        if !steady {
            self.note(
                node,
                "the picture of an object at another time (at the same)",
            );
        }
        Some(self.finished(node, layer, &stage, Own::Middle(size)))
    }

    /// The composition of what `node` draws, before it is moved, faded and
    /// mixed, and its size: the frame's, unless it is a group cut to its
    /// own. None for what shows itself, and what draws nothing.
    pub(super) fn shared(&mut self, node: &'p Node) -> Option<(u32, [f64; 2])> {
        let size = match node.kind {
            Kind::Group => self.cut(node).unwrap_or(self.frame),
            _ => self.frame,
        };
        if let Some(item) = self.shared.get(&node.place) {
            return Some((*item, size));
        }
        if !self.open.insert(node.place) {
            return None;
        }
        let stage = Stage {
            home: size.map(|side| side / 2.0),
            within: node.place,
            parent: None,
            span: self.span(),
            on: true,
            deep: false,
            bare: true,
        };
        self.drawn.push(node);
        let layers = match node.kind {
            Kind::Group => self.stack(
                &node.children,
                Stage {
                    bare: false,
                    ..stage
                },
            ),
            Kind::Shape | Kind::Text | Kind::Image | Kind::Generator | Kind::CloneLayer => {
                self.leaf(node, stage).into_iter().collect()
            }
            _ => Vec::new(),
        };
        self.open.remove(&node.place);
        if layers.is_empty() {
            return None;
        }
        let item = self.composition(&node.name, size, layers);
        self.shared.insert(node.place, item);
        Some((item, size))
    }
}
