//! A clip's mask, when it is one a draft may hold: one box, its corners
//! sharp or round, or one ellipse, that never changes.

use nakkash_format::item::props::{MASK_EXPAND, MASK_FEATHER, MASK_OPACITY, MASK_PATH};
use nakkash_raster::kurbo::{BezPath, ParamCurve, Point, Rect, Shape};
use nakkash_scene::{ItemNode, ItemState, bezier};
use serde_json::{Value as Json, json};

/// The share of its bounds an ellipse covers.
const ROUND: f64 = std::f64::consts::FRAC_PI_4;

/// How far from the share of its form an outline's area may be.
const NEAR: f64 = 2e-3;

/// How far an outline may run from the rounded box it is taken for, in px.
const NEAR_EDGE: f64 = 0.5;

/// A mask of a form a draft has.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Mask {
    /// Its bounds, in the layer's own coordinates.
    bounds: Rect,
    /// It is an ellipse, and not a box.
    round: bool,
    /// How far the corners of a box are rounded, in px.
    corner: f64,
    /// How far its edge fades, in px.
    feather: f64,
    /// It keeps what is outside it.
    outside: bool,
}

/// The one mask of `nodes`, whose state at some frame is `states`, or `None`
/// when a draft has none like it.
pub(super) fn read(nodes: &[ItemNode], states: &[ItemState]) -> Option<Mask> {
    let ([node], [state]) = (nodes, states) else {
        return None;
    };
    let mode = state.setting("mode");
    let outside = state.setting("keep") == "outside";
    if !node.tracks.iter().all(|t| t.is_constant())
        || !matches!(
            mode,
            "add" | "subtract" | "intersect" | "lighten" | "darken"
        )
        || state.number(MASK_OPACITY) < 1.0
        || state.number(MASK_EXPAND) != 0.0
    {
        return None;
    }
    let [across, down] = state.point(MASK_FEATHER);
    let mut outline = bezier(state.path(MASK_PATH));
    outline.close_path();
    let bounds = outline.bounding_box();
    let share = outline.area().abs() / bounds.area();
    let round = (share - ROUND).abs() < NEAR;
    let corner = match round {
        true => 0.0,
        false => corner(&outline, bounds)?,
    };
    if across != down {
        return None;
    }
    Some(Mask {
        bounds,
        round,
        corner,
        feather: across,
        outside: outside != (mode == "subtract"),
    })
}

/// How far the corners of the box `outline` draws in `bounds` are rounded,
/// 0 for a sharp one, or `None` when it draws no box.
fn corner(outline: &BezPath, bounds: Rect) -> Option<f64> {
    // Four quarters of a circle lack 4 - pi of the squares around them.
    let lacks = (bounds.area() - outline.area().abs()).max(0.0);
    let corner = (lacks / (4.0 - std::f64::consts::PI)).sqrt();
    let (w, h) = (bounds.width() / 2.0, bounds.height() / 2.0);
    if corner > w.min(h) + NEAR_EDGE {
        return None;
    }
    let corner = if corner < NEAR_EDGE {
        0.0
    } else {
        corner.min(w).min(h)
    };
    // How far a point is from the edge of that box.
    let off = |p: Point| {
        let q = (p - bounds.center()).to_point();
        let (x, y) = (q.x.abs() - w + corner, q.y.abs() - h + corner);
        x.max(0.0).hypot(y.max(0.0)) + x.max(y).min(0.0) - corner
    };
    outline
        .segments()
        .flat_map(|part| (0..=8).map(move |i| part.eval(f64::from(i) / 8.0)))
        .all(|p| off(p).abs() < NEAR_EDGE)
        .then_some(corner)
}

impl Mask {
    /// The box it keeps, when that is all it does: no fade, nothing outside.
    pub(super) fn square(&self) -> Option<Rect> {
        let hard = !self.round && self.corner == 0.0 && self.feather == 0.0;
        (hard && !self.outside).then_some(self.bounds)
    }

    /// Whether it lies over `frame`, the picture it cuts.
    pub(super) fn fits(&self, frame: Rect) -> bool {
        self.bounds.intersect(frame).area() > 0.0
    }

    /// Its material, for a clip that lies on `frame`.
    pub(super) fn material(&self, frame: Rect) -> Json {
        let (kind, name, resource) = match self.round {
            true => ("circle", "Circle", "7374021188315517456"),
            false => ("rectangle", "Rectangle", "7374021450748924432"),
        };
        let off = self.bounds.center() - frame.center();
        let least = frame.width().min(frame.height());
        let half = self.bounds.width().min(self.bounds.height()) / 2.0;
        json!({
            "type": "mask", "name": name, "resource_type": kind, "resource_id": resource,
            "category": "video", "category_id": "", "category_name": "", "platform": "all",
            "path": "", "position_info": "",
            "config": {
                "width": self.bounds.width() / frame.width(),
                "height": self.bounds.height() / frame.height(),
                "centerX": off.x / (frame.width() / 2.0),
                "centerY": -off.y / (frame.height() / 2.0),
                "rotation": 0.0, "roundCorner": self.corner / half, "invert": self.outside,
                "feather": (self.feather / least).min(1.0), "expansion": 0.0,
                "aspectRatio": 1.0,
            },
        })
    }
}

/// The part of `shown` that lies on `kept`, when all of it lies on `whole`.
pub(super) fn same_part(kept: Rect, whole: Rect, shown: Rect) -> Rect {
    let across = |x: f64| shown.x0 + (x - whole.x0) / whole.width() * shown.width();
    let down = |y: f64| shown.y0 + (y - whole.y0) / whole.height() * shown.height();
    Rect::new(
        across(kept.x0),
        down(kept.y0),
        across(kept.x1),
        down(kept.y1),
    )
}
