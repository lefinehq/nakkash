//! What cuts an object: outlines on it, and the pictures of other objects.

use std::f64::consts::PI;

use super::place::{Own, under};
use super::{Lowering, ROOT, Stage};
use crate::channel::{Channel, Kind as Moves};
use crate::model::{Child, Layer, Path, Stream, TrackMatte, Value, Vertex};
use crate::motn::model::{Kind, Node};
use crate::outline::Outline;

const FEATHER: [u64; 3] = [2, 353, 102];
const INVERTED: [u64; 3] = [2, 353, 115];
/// How an outline cuts with those before it, and how a picture does.
const MODE: [u64; 3] = [2, 353, 103];
const IMAGE_MODE: [u64; 2] = [2, 103];
/// The object whose picture cuts.
const SOURCE: [u64; 3] = [2, 100, 1];

const POSITION: [u64; 3] = [1, 100, 101];
const SCALE: [u64; 3] = [1, 100, 105];
const ANCHOR: [u64; 3] = [1, 100, 107];
const TURN: [u64; 4] = [1, 100, 109, 3];

impl<'p> Lowering<'p> {
    /// The outlines on `node` that cut it, whose layer has its origin at
    /// `own`.
    pub(super) fn masks(&mut self, node: &'p Node, own: Own) -> Vec<Child> {
        let mut made: Vec<Child> = Vec::new();
        for mask in node.masks.iter().filter(|mask| mask.enabled) {
            match mask.kind {
                Kind::Shape => {}
                Kind::ImageMask => continue,
                _ => {
                    self.note(
                        mask,
                        format!("a mask of the kind `{}` (left out)", mask.kind),
                    );
                    continue;
                }
            }
            self.drawn.push(mask);
            for on in mask.behaviors.iter().filter(|on| on.enabled) {
                self.note(mask, format!("the behaviour `{}` (left out)", on.kind));
            }
            let Some(edge) = self.edge(mask) else {
                continue;
            };
            let sides = |lowering: &mut Self, path: &[u64; 3], usual: f64| {
                [1, 2].map(|side| lowering.number(mask, &under(path, side), usual))
            };
            let at = sides(self, &POSITION, 0.0);
            let scale = sides(self, &SCALE, 1.0);
            let anchor = sides(self, &ANCHOR, 0.0);
            let turn = self.number(mask, &TURN, 0.0);
            let moves = [
                &at[0], &at[1], &scale[0], &scale[1], &anchor[0], &anchor[1], &turn,
            ];
            let still = |channels: &[&Channel]| channels.iter().all(|c| c.still().is_some());
            // An outline goes straight from key to key when only where it is
            // moves, or only its own numbers do.
            let edges: Vec<&Channel> = edge.channels.iter().collect();
            let straight = still(&moves) || still(&moves[2..]) && still(&edges);
            let count = moves.len();
            let channels: Vec<&Channel> = moves.into_iter().chain(edges).collect();
            let kind = match straight {
                true => edge.moves,
                false => Moves::Bent,
            };
            let path: Stream = self.stream(&channels, kind, |v| {
                let (moved, points) = v.split_at(count);
                Value::Path(placed((edge.make)(points), moved, own))
            });
            let feather = self.fixed(mask, &FEATHER, 0.0);
            let inverted = self.fixed(mask, &INVERTED, 0.0) != 0.0;
            let mode = self.fixed(mask, &MODE, 0.0);
            if mode != 0.0 {
                self.note(
                    mask,
                    format!("a mask that mixes by the code {mode} (added)"),
                );
            }
            let id = made.len() as u32 + 1;
            made.push(self.soft_mask(path, feather, inverted, id));
        }
        made
    }

    /// `layer`, which draws `node`, and before it the matte that cuts it,
    /// where the picture of another object does.
    pub(super) fn matted(&mut self, node: &'p Node, mut layer: Layer, within: usize) -> Vec<Layer> {
        let mut cut = node
            .masks
            .iter()
            .filter(|mask| mask.enabled && mask.kind == Kind::ImageMask);
        let Some(mask) = cut.next() else {
            return vec![layer];
        };
        if cut.next().is_some() {
            self.note(node, "a second picture that cuts it (left out)");
        }
        self.drawn.push(mask);
        let mode = self.fixed(mask, &IMAGE_MODE, 1.0);
        if mode != 1.0 {
            self.note(mask, format!("a mask that mixes by the code {mode} (cuts)"));
        }
        let id = self.fixed(mask, &SOURCE, 0.0);
        let Some(source) = self.by_id.get(&(id as u64)).copied() else {
            self.note(
                mask,
                "a mask whose picture the file does not hold (left out)",
            );
            return vec![layer];
        };
        let Some(matte) = self.matte(source, within) else {
            self.note(
                mask,
                format!(
                    "a mask by `{}`, which draws nothing or is in another composition (left out)",
                    source.name
                ),
            );
            return vec![layer];
        };
        layer.matte_layer = Some(matte.id);
        layer.track_matte = TrackMatte::Alpha;
        vec![matte, layer]
    }

    /// The picture of `source`, where that is, as a layer that only cuts one
    /// in the composition `within`.
    fn matte(&mut self, source: &'p Node, within: usize) -> Option<Layer> {
        // A matte is a layer of the composition it cuts in; what it hangs
        // from there is its own.
        let around = self.above[source.place].map_or(ROOT, |group| group.place);
        let stage = self.stages.get(&around).copied()?;
        if stage.within != within {
            return None;
        }
        let span = self.shows(source, &stage)?;
        let stage = Stage {
            span,
            on: true,
            ..stage
        };
        if !self.open.insert(source.place) {
            return None;
        }
        self.drawn.push(source);
        let layer = match source.kind {
            Kind::Shape | Kind::Text | Kind::Image | Kind::Generator | Kind::CloneLayer => {
                self.leaf(source, stage)
            }
            Kind::Group => self.shared(source).map(|(item, size)| {
                let mut layer = self.layer(&source.name, crate::model::LayerKind::Av, &stage);
                layer.source = Some(item);
                layer.switches.collapse = true;
                self.finished(source, layer, &stage, Own::Middle(size))
            }),
            _ => None,
        };
        self.open.remove(&source.place);
        let mut layer = layer?;
        // A matte is no picture of its own.
        layer.switches.enabled = false;
        Some(layer)
    }
}

/// `outline`, about the origin of its mask, scaled, turned and moved by
/// `moved`, in the space of a layer whose origin is at `own`.
fn placed(outline: Outline, moved: &[f64], own: Own) -> Path {
    let [x, y, across, up, anchor_x, anchor_y, turn] = moved else {
        return Path {
            closed: true,
            vertices: Vec::new(),
        };
    };
    let (sin, cos) = (turn % (2.0 * PI)).sin_cos();
    let turned = |[px, py]: [f64; 2]| {
        let [px, py] = [px * across, py * up];
        [px * cos - py * sin, px * sin + py * cos]
    };
    let (unit, middle) = match own {
        Own::Origin => ([1.0; 2], 0.0),
        Own::Middle(size) => (size, 0.5),
    };
    let handle = |by: [f64; 2]| {
        let [hx, hy] = turned(by);
        [hx / unit[0], -hy / unit[1]]
    };
    let vertices = outline
        .into_iter()
        .map(|vertex| {
            let [px, py] = vertex.point;
            let [px, py] = turned([px - anchor_x, py - anchor_y]);
            Vertex {
                point: [(px + x) / unit[0] + middle, -(py + y) / unit[1] + middle],
                in_tangent: handle(vertex.in_tangent),
                out_tangent: handle(vertex.out_tangent),
            }
        })
        .collect();
    Path {
        closed: true,
        vertices,
    }
}
