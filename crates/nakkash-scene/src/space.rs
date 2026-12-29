//! 2.5D space ([D58]): a 3D layer's matrix to its composition's space, the
//! camera a composition is seen through, and the projective matrix that lays
//! a layer's plane onto the canvas.
//!
//! Space is in px with X to the right, Y down and Z away from the viewer, so
//! a turn about Z is clockwise on screen, as `rotate` is on a flat layer.
//!
//! [D58]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D058-2-5d-layers-are-planes-projected-through-a-camera.md

use std::cmp::Ordering;

use glam::{DMat3, DMat4, DQuat, DVec2, DVec3, DVec4, EulerRot};
use kurbo::{Affine, Point, Rect};
use nakkash_format::Value;
use nakkash_format::property::{Prop, default_zoom};

/// How close to the camera's plane a point may come before it counts as
/// behind it, in px of depth.
pub const NEAR: f64 = 1e-3;

/// The turn three orientation angles in degrees give: about X, then Y, then
/// Z as the layer sees it, so a point turns about Z first.
pub fn orientation(angles: [f64; 3]) -> DQuat {
    let [x, y, z] = angles.map(f64::to_radians);
    DQuat::from_rotation_x(x) * DQuat::from_rotation_y(y) * DQuat::from_rotation_z(z)
}

/// The three angles in degrees of `turn`, as [`orientation`] reads them.
pub fn angles(turn: DQuat) -> [f64; 3] {
    let (x, y, z) = turn.to_euler(EulerRot::XYZ);
    [x, y, z].map(f64::to_degrees)
}

/// A 3D node's own matrix from its values, one per layer property in
/// registry order: move the anchor to the origin, scale, turn about Z, then
/// Y, then X, then orient, then move to the position.
///
/// # Panics
/// If `values` does not follow the registry's types.
pub fn local_matrix(values: &[Value]) -> DMat4 {
    oriented_matrix(values, None)
}

/// A 3D node's own matrix from its values, as [`local_matrix`], turned by
/// `turn` before its orientation and rotations when it turns by itself
/// ([D129]): towards the camera, or along its path.
///
/// [D129]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D129-a-layer-may-turn-by-itself-along-its-path-or-to-face-the.md
///
/// # Panics
/// If `values` does not follow the registry's types.
pub fn oriented_matrix(values: &[Value], turn: Option<DMat4>) -> DMat4 {
    let number = |prop: Prop| values[prop.index()].as_number().expect("a number property");
    let point = |prop: Prop| values[prop.index()].as_point().expect("a point property");
    let [x, y] = point(Prop::POSITION);
    let [ax, ay] = point(Prop::ANCHOR);
    let [sx, sy] = point(Prop::SCALE);
    let orient = values[Prop::ORIENT.index()]
        .as_orientation()
        .expect("an orientation property");
    let moved = DMat4::from_translation(DVec3::new(x, y, number(Prop::Z)));
    // Only a turning node multiplies by its turn, so every other matrix
    // keeps its bits.
    let moved = match turn {
        Some(turn) => moved * turn,
        None => moved,
    };
    moved
        * DMat4::from_quat(orientation(orient))
        * DMat4::from_rotation_x(number(Prop::ROTATE_X).to_radians())
        * DMat4::from_rotation_y(number(Prop::ROTATE_Y).to_radians())
        * DMat4::from_rotation_z(number(Prop::ROTATE).to_radians())
        * DMat4::from_scale(DVec3::new(sx, sy, number(Prop::SCALE_Z)))
        * DMat4::from_translation(-DVec3::new(ax, ay, number(Prop::ANCHOR_Z)))
}

/// A flat transform as a matrix of space that keeps depth.
pub fn lift(transform: Affine) -> DMat4 {
    let [a, b, c, d, e, f] = transform.as_coeffs();
    DMat4::from_cols(
        DVec4::new(a, b, 0.0, 0.0),
        DVec4::new(c, d, 0.0, 0.0),
        DVec4::Z,
        DVec4::new(e, f, 0.0, 1.0),
    )
}

/// A matrix of space seen straight on, without depth or perspective: what a
/// flat layer under a 3D parent moves with, and how checks that read flat
/// boxes see a 3D layer.
pub fn flatten(matrix: DMat4) -> Affine {
    let [x, y, _, w] = matrix.to_cols_array_2d();
    Affine::new([x[0], x[1], y[0], y[1], w[0], w[1]])
}

/// A camera's depth of field ([D244]): where planes are sharp, how wide the
/// lens opens, and how strongly out-of-focus planes blur.
///
/// [D244]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D244-camera-depth-of-field-blurs-out-of-focus-3d-layers.md
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dof {
    /// The distance in front of the camera where 3D planes are sharp, in px.
    pub focus_distance: f64,
    /// The lens opening, in px; 0 draws sharp at every depth.
    pub aperture: f64,
    /// A multiplier on the blur (1 is 100 %).
    pub blur_level: f64,
}

/// Which depths in front of a camera its 3D nodes show at ([D461]), in px.
///
/// [D461]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D461-a-camera-cuts-what-is-too-near-and-fades-what-is-far.md
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Depths {
    /// Nothing nearer shows.
    pub near: f64,
    /// Where they are whole.
    pub opaque: f64,
    /// Where they are gone; the same as `opaque` fades nothing.
    pub clear: f64,
}

/// The viewpoint a composition's 3D nodes are seen through.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    /// From the composition's space to the camera's, whose origin is the
    /// camera, X right, Y down and Z the way it looks.
    pub matrix: DMat4,
    /// The distance in px at which a plane facing the camera shows at 100 %.
    pub zoom: f64,
    /// Where the camera's axis meets the canvas, its centre.
    pub centre: DVec2,
    /// Depth of field, when the camera has a non-zero aperture and blur level.
    pub dof: Option<Dof>,
    /// The depths it shows, where not all of them.
    pub depths: Option<Depths>,
}

impl View {
    /// The default camera of a canvas `width` by `height` px: a 39.6°
    /// horizontal view, centred, at minus its zoom, so a plane at depth 0
    /// shows as a flat layer would.
    pub fn default_for(width: f64, height: f64) -> View {
        let zoom = default_zoom(width);
        let centre = DVec2::new(width / 2.0, height / 2.0);
        View {
            matrix: DMat4::from_translation(-centre.extend(-zoom)),
            zoom,
            centre,
            dof: None,
            depths: None,
        }
    }

    /// The view of a camera whose matrix to the composition's space is
    /// `world`, with `zoom`, on a canvas `width` by `height` px.
    pub fn camera(world: DMat4, zoom: f64, width: f64, height: f64) -> View {
        View {
            matrix: world.inverse(),
            zoom,
            centre: DVec2::new(width / 2.0, height / 2.0),
            dof: None,
            depths: None,
        }
    }

    /// The view with `depths` alone shown, where that leaves any out.
    pub fn with_depths(mut self, depths: Depths) -> View {
        self.depths = Some(depths).filter(|d| d.near > 0.0 || d.opaque != d.clear);
        self
    }

    /// Gives the view depth of field when `dof` has positive aperture and
    /// blur level.
    pub fn with_dof(mut self, dof: Dof) -> View {
        if dof.aperture > 0.0 && dof.blur_level > 0.0 {
            self.dof = Some(dof);
        }
        self
    }

    /// Circle-of-confusion diameter in screen px at camera-space `depth`,
    /// or `0.0` when depth of field is off or `depth` is behind the camera.
    pub fn coc(&self, depth: f64) -> f64 {
        let Some(dof) = self.dof else {
            return 0.0;
        };
        if !depth.is_finite() || depth <= NEAR || dof.focus_distance <= NEAR {
            return 0.0;
        }
        let diameter = dof.blur_level
            * dof.aperture
            * (self.zoom / dof.focus_distance)
            * (depth - dof.focus_distance).abs()
            / depth;
        if diameter.is_finite() { diameter } else { 0.0 }
    }

    /// The perspective, from the camera's space to the canvas in
    /// homogeneous coordinates whose third is the depth.
    fn perspective(&self) -> DMat4 {
        DMat4::from_cols(
            DVec4::new(self.zoom, 0.0, 0.0, 0.0),
            DVec4::new(0.0, self.zoom, 0.0, 0.0),
            DVec4::new(self.centre.x, self.centre.y, 1.0, 0.0),
            DVec4::W,
        )
    }

    /// The projective matrix from the plane `z = 0` of a node whose matrix
    /// to the composition's space is `world` to the canvas: `(x, y, 1)` maps
    /// to `(X, Y, W)`, the point `(X/W, Y/W)`, with `W` its depth in front
    /// of the camera; at or below [`NEAR`] it is behind it.
    pub fn plane(&self, world: DMat4) -> DMat3 {
        let m = self.perspective() * self.matrix * world;
        // The perspective writes the depth into the third row, and the
        // plane's own depth is 0, so its column drops out.
        let rows = |c: DVec4| c.truncate();
        DMat3::from_cols(rows(m.x_axis), rows(m.y_axis), rows(m.w_axis))
    }

    /// Where a part of a node whose matrix is `world`, moved `depth` px
    /// along the node's own Z, shows on the node's plane: the map from the
    /// part's coordinates to the node's own, so that the node's
    /// [`plane`](View::plane) lays the part where the camera sees it. This
    /// is how a glyph of a per-character 3D text layer is drawn.
    ///
    /// The part's plane is parallel to the node's, so the camera's rays
    /// carry one onto the other by a scale about the camera, the ratio of
    /// the two planes' distances from it: the map is a scale about the
    /// point of the node's plane in line with the camera, and nearer parts
    /// grow. Made of the two planes' projective matrices, its perspective
    /// terms are rounding, and are dropped.
    ///
    /// `None` where the node's plane cannot show the part: the camera lies
    /// between the two planes or on the part's, or the node's plane is
    /// seen edge-on.
    pub fn in_depth(&self, world: DMat4, depth: f64) -> Option<Affine> {
        let node = self.plane(world);
        let part = self.plane(world * DMat4::from_translation(DVec3::new(0.0, 0.0, depth)));
        let m = node.inverse() * part;
        let w = m.z_axis.z;
        let map = Affine::new([
            m.x_axis.x / w,
            m.x_axis.y / w,
            m.y_axis.x / w,
            m.y_axis.y / w,
            m.z_axis.x / w,
            m.z_axis.y / w,
        ]);
        // The scale is the same both ways; below 0 the part is beyond the
        // camera, seen from the node's side.
        let [a, _, _, d, _, _] = map.as_coeffs();
        let scale = (a + d) / 2.0;
        (map.is_finite() && scale > 0.0).then_some(map)
    }

    /// The first-order affine projection onto the layer's plane of a glyph
    /// translated by `depth` along local Z and rotated about `center` by
    /// `rotate_x` and `rotate_y` degrees ([D276]). Matches [`Self::in_depth`]
    /// identically when both angles are 0.
    ///
    /// [D276]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D276-text-animator-rotate-x-and-rotate-y-turn-glyphs-in-3d.md
    pub fn in_glyph_3d(
        &self,
        world: DMat4,
        depth: f64,
        center: Point,
        rotate_x: f64,
        rotate_y: f64,
    ) -> Option<Affine> {
        if rotate_x == 0.0 && rotate_y == 0.0 {
            return self.in_depth(world, depth);
        }
        let cam_z = (self.matrix * world)
            .transform_point3(DVec3::new(center.x, center.y, depth))
            .z;
        if cam_z <= NEAR {
            return None;
        }
        let g3d = DMat4::from_translation(DVec3::new(center.x, center.y, depth))
            * DMat4::from_rotation_x(rotate_x.to_radians())
            * DMat4::from_rotation_y(rotate_y.to_radians())
            * DMat4::from_translation(DVec3::new(-center.x, -center.y, 0.0));
        let h = self.plane(world).inverse() * self.plane(world * g3d);
        let v = h * DVec3::new(center.x, center.y, 1.0);
        if !v.is_finite() || v.z.abs() <= 1e-12 {
            return None;
        }
        let inv_z = 1.0 / v.z;
        let inv_z2 = inv_z * inv_z;
        let px = v.x * inv_z;
        let py = v.y * inv_z;
        let dx_du = (h.x_axis.x * v.z - v.x * h.x_axis.z) * inv_z2;
        let dy_du = (h.x_axis.y * v.z - v.y * h.x_axis.z) * inv_z2;
        let dx_dv = (h.y_axis.x * v.z - v.x * h.y_axis.z) * inv_z2;
        let dy_dv = (h.y_axis.y * v.z - v.y * h.y_axis.z) * inv_z2;
        let tx = px - dx_du * center.x - dx_dv * center.y;
        let ty = py - dy_du * center.x - dy_dv * center.y;
        let map = Affine::new([dx_du, dy_du, dx_dv, dy_dv, tx, ty]);
        map.is_finite().then_some(map)
    }

    /// Orthographic 2D projection of a per-character 3D rotation about
    /// `center` on a flat text layer ([D276]).
    ///
    /// [D276]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D276-text-animator-rotate-x-and-rotate-y-turn-glyphs-in-3d.md
    pub fn flat_glyph_3d(center: Point, rotate_x: f64, rotate_y: f64) -> Affine {
        let g3d = DMat4::from_translation(DVec3::new(center.x, center.y, 0.0))
            * DMat4::from_rotation_x(rotate_x.to_radians())
            * DMat4::from_rotation_y(rotate_y.to_radians())
            * DMat4::from_translation(DVec3::new(-center.x, -center.y, 0.0));
        flatten(g3d)
    }

    /// The depth in front of the camera of `point` on the plane of a node
    /// whose matrix is `world`: what 3D nodes are sorted by.
    pub fn depth(&self, world: DMat4, point: Point) -> f64 {
        (self.matrix * world)
            .transform_point3(DVec3::new(point.x, point.y, 0.0))
            .z
    }

    /// The corners of `rect` on the plane of a node whose matrix is
    /// `world`, in the camera's space: what [`depth_order`] compares.
    pub fn corners(&self, world: DMat4, rect: Rect) -> [DVec3; 4] {
        let m = self.matrix * world;
        [
            (rect.x0, rect.y0),
            (rect.x1, rect.y0),
            (rect.x1, rect.y1),
            (rect.x0, rect.y1),
        ]
        .map(|(x, y)| m.transform_point3(DVec3::new(x, y, 0.0)))
    }
}

/// How far a point may sit off a plane, in px, and still count as on it:
/// two layers this close are one plane, whose order the list decides.
pub const ON_PLANE: f64 = 1e-4;

/// Where a rectangle lies from a plane, seen from the camera.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    /// All of it on the camera's side, some of it off the plane.
    Front,
    /// All of it on the far side, some of it off the plane.
    Behind,
    /// All of it on the plane.
    On,
    /// Some of it on each side: it crosses the plane.
    Across,
}

/// Where the rectangle `of` lies from the plane of the rectangle `plane`,
/// both by their corners in the camera's space, whose origin is the camera;
/// `None` when that plane has no area or the camera sits in it, edge-on.
fn side(plane: &[DVec3; 4], of: &[DVec3; 4]) -> Option<Side> {
    let origin = plane[0];
    let normal = (plane[1] - origin)
        .cross(plane[3] - origin)
        .try_normalize()?;
    // The normal turned towards the camera.
    let normal = match normal.dot(-origin) {
        towards if towards.abs() <= ON_PLANE => return None,
        towards if towards < 0.0 => -normal,
        _ => normal,
    };
    let off = of.map(|corner| normal.dot(corner - origin));
    let front = off.iter().any(|&d| d > ON_PLANE);
    let behind = off.iter().any(|&d| d < -ON_PLANE);
    Some(match (front, behind) {
        (true, false) => Side::Front,
        (false, true) => Side::Behind,
        (false, false) => Side::On,
        (true, true) => Side::Across,
    })
}

/// Which of two flat rectangles, by their corners in the camera's space,
/// draws first so the nearer hides the other where they overlap: `Less`
/// when `a` is behind `b`, `Greater` when it is in front, `Equal` when both
/// lie in one plane. One that lies wholly on one side of the other's plane
/// is behind it or in front of it, wherever their centres are, so a small
/// layer just in front of a large one stays in front however the two turn.
/// `None` when the planes say nothing that holds: each crosses the other's
/// plane, or the two tests disagree.
pub fn depth_order(a: &[DVec3; 4], b: &[DVec3; 4]) -> Option<Ordering> {
    let (b_from_a, a_from_b) = (side(a, b), side(b, a));
    let b_nearer = b_from_a == Some(Side::Front) || a_from_b == Some(Side::Behind);
    let a_nearer = b_from_a == Some(Side::Behind) || a_from_b == Some(Side::Front);
    match (a_nearer, b_nearer) {
        (false, true) => Some(Ordering::Less),
        (true, false) => Some(Ordering::Greater),
        (false, false) if b_from_a == Some(Side::On) || a_from_b == Some(Side::On) => {
            Some(Ordering::Equal)
        }
        _ => None,
    }
}

/// The matrix of a camera's own turn to look from `from` at `to`, both in
/// its parent's space: its Z towards `to`, its Y as close to down as it can.
/// `None` when the two points meet.
pub fn aim(from: DVec3, to: DVec3) -> Option<DMat4> {
    let z = (to - from).try_normalize()?;
    // Down, unless the camera looks straight up or down: then away.
    let reference = match z.cross(DVec3::Y).length_squared() < 1e-12 {
        true => DVec3::Z,
        false => DVec3::Y,
    };
    let x = reference.cross(z).normalize();
    let y = z.cross(x);
    Some(DMat4::from_cols(
        x.extend(0.0),
        y.extend(0.0),
        z.extend(0.0),
        DVec4::W,
    ))
}

/// A camera's own matrix from its values: its position, its turn towards
/// its target when it `aim`s, then its orientation and rotations. A camera's
/// scale and anchor do not apply.
///
/// # Panics
/// If `values` does not follow the registry's types.
pub fn camera_matrix(values: &[Value], aims: bool) -> DMat4 {
    let number = |prop: Prop| values[prop.index()].as_number().expect("a number property");
    let point = |prop: Prop| values[prop.index()].as_point().expect("a point property");
    let [x, y] = point(Prop::POSITION);
    let at = DVec3::new(x, y, number(Prop::Z));
    let [tx, ty] = point(Prop::TARGET);
    let turn = match aims {
        true => aim(at, DVec3::new(tx, ty, number(Prop::TARGET_Z))).unwrap_or(DMat4::IDENTITY),
        false => DMat4::IDENTITY,
    };
    camera_turned(values, turn)
}

/// A camera's own matrix from its values, turned by `turn` before its
/// orientation and rotations: towards its target ([`camera_matrix`]), or
/// along its path ([D129]).
///
/// [D129]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D129-a-layer-may-turn-by-itself-along-its-path-or-to-face-the.md
///
/// # Panics
/// If `values` does not follow the registry's types.
pub fn camera_turned(values: &[Value], turn: DMat4) -> DMat4 {
    let number = |prop: Prop| values[prop.index()].as_number().expect("a number property");
    let [x, y] = values[Prop::POSITION.index()]
        .as_point()
        .expect("a point property");
    let at = DVec3::new(x, y, number(Prop::Z));
    let orient = values[Prop::ORIENT.index()]
        .as_orientation()
        .expect("an orientation property");
    DMat4::from_translation(at)
        * turn
        * DMat4::from_quat(orientation(orient))
        * DMat4::from_rotation_x(number(Prop::ROTATE_X).to_radians())
        * DMat4::from_rotation_y(number(Prop::ROTATE_Y).to_radians())
        * DMat4::from_rotation_z(number(Prop::ROTATE).to_radians())
}

/// A flat transform as a projective matrix of the plane.
pub fn projective(transform: Affine) -> DMat3 {
    let [a, b, c, d, e, f] = transform.as_coeffs();
    DMat3::from_cols(
        DVec3::new(a, b, 0.0),
        DVec3::new(c, d, 0.0),
        DVec3::new(e, f, 1.0),
    )
}

/// The outline `rect` of a plane shows through the projective matrix
/// `plane`: its corners, cut where the plane passes behind the camera, so
/// what is behind is left out. Empty when all of it is behind.
pub fn outline(plane: DMat3, rect: Rect) -> Vec<Point> {
    let corners = [
        (rect.x0, rect.y0),
        (rect.x1, rect.y0),
        (rect.x1, rect.y1),
        (rect.x0, rect.y1),
    ]
    .map(|(x, y)| plane * DVec3::new(x, y, 1.0));
    // The depth is linear over the plane, so each edge that crosses the
    // camera's plane crosses it once, where a straight blend reaches NEAR.
    let mut kept = Vec::with_capacity(5);
    for (i, &a) in corners.iter().enumerate() {
        let b = corners[(i + 1) % corners.len()];
        if a.z > NEAR {
            kept.push(a);
        }
        if (a.z > NEAR) != (b.z > NEAR) {
            let t = (NEAR - a.z) / (b.z - a.z);
            kept.push(a.lerp(b, t));
        }
    }
    kept.into_iter()
        .map(|v| Point::new(v.x / v.z, v.y / v.z))
        .collect()
}

/// The axis-aligned box of `points`, or `None` for none.
pub fn bbox(points: &[Point]) -> Option<Rect> {
    let first = points.first()?;
    Some(
        points
            .iter()
            .fold(Rect::from_points(*first, *first), |r, p| r.union_pt(*p)),
    )
}

/// The point `p` of a plane through the projective matrix `plane`, or
/// `None` when it is behind the camera.
pub fn project(plane: DMat3, p: Point) -> Option<Point> {
    let v = plane * DVec3::new(p.x, p.y, 1.0);
    (v.z > NEAR).then(|| Point::new(v.x / v.z, v.y / v.z))
}

#[cfg(test)]
#[path = "../tests/unit/space.rs"]
mod tests;
