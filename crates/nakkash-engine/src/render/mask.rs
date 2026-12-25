//! A layer's `mask` as the rasteriser's masks ([D55]): each mask's outline,
//! mode, side and values at this frame.
//!
//! [D55]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D055-masks-are-items-that-cut-a-layer-content-before-its-effects.md

use std::sync::Arc;

use nakkash_format::item::props::{MASK_EXPAND, MASK_FEATHER, MASK_OPACITY, MASK_PATH};
use nakkash_raster::kurbo::BezPath;
use nakkash_raster::{LayerMask, MaskMode};
use nakkash_scene::{ItemState, NodeState, bezier, grow_outward};

/// The rasteriser's masks for those of `node`, in order.
pub(super) fn masks(node: &NodeState) -> Vec<LayerMask> {
    let layer: Option<Arc<str>> = (!node.mask.is_empty()).then(|| node.id.as_str().into());
    let mask = |item| LayerMask {
        layer: layer.clone(),
        ..mask(item)
    };
    node.mask.iter().map(mask).collect()
}

/// One mask. Its outline closes, as a filled outline does. A growth moves
/// the outline itself out by the same distance everywhere, its corners
/// rounded ([D204]); a shrink is left to the rasteriser.
///
/// [D204]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D204-a-mask-grows-by-the-same-distance-everywhere.md
fn mask(item: &ItemState) -> LayerMask {
    let outline = bezier(item.path(MASK_PATH));
    let expand = item.number(MASK_EXPAND);
    let (path, expand) = match expand > 0.0 {
        true => (grow_outward(&outline, expand), 0.0),
        false => (outline, expand),
    };
    LayerMask {
        path,
        mode: mode(item.setting("mode")),
        inverted: item.setting("keep") == "outside",
        opacity: item.number(MASK_OPACITY) as f32,
        feather: item.point(MASK_FEATHER).map(|f| f as f32),
        expand: expand as f32,
        layer: None,
    }
}

/// The outline of the mask `item`, as an effect follows it: open where
/// its path is, whatever its feather and expansion.
pub(super) fn outline(item: &ItemState) -> BezPath {
    bezier(item.path(MASK_PATH))
}

/// The rasteriser's mode for the scene's mode called `name`.
fn mode(name: &str) -> MaskMode {
    match name {
        "subtract" => MaskMode::Subtract,
        "intersect" => MaskMode::Intersect,
        "lighten" => MaskMode::Lighten,
        "darken" => MaskMode::Darken,
        "difference" => MaskMode::Difference,
        "none" => MaskMode::None,
        _ => MaskMode::Add,
    }
}

#[cfg(test)]
#[path = "../../tests/unit/render/mask.rs"]
mod tests;
