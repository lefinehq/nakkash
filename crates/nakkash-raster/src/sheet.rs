//! `sheet`: the layer's drawing on a sheet in space ([D474]): pushed towards
//! the camera by how bright a map is, twisted along its length, seen by a
//! camera of its own and lit from one way.
//!
//! The sheet is a net of `columns` by `rows` cells of two triangles. Its
//! space has the middle of the layer's box as its origin, x to the right, y
//! up and z towards the camera, in px. The map moves the corners of the net;
//! what lies between them is flat, and is lit by a normal between theirs.
//!
//! [D474]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D474-a-drawing-on-a-sheet-in-space.md

use vello_cpu::kurbo::{Affine, Point, Rect};

use crate::colour::{LUMA, choice, number, rgb};
use crate::distort::layer_box;
use crate::effect::{ParamValue, Space};
use crate::pixels::{Pixel, Pixels};
use crate::shade::{Vec3, cross, dot, length, scale, sub};

/// How many points a px is cast at, each way.
const CASTS: usize = 3;
/// How wide a tile is whose triangles are listed, in px.
const TILE: usize = 16;
/// The most cells the net has each way.
const MOST_CELLS: f64 = 400.0;
/// The nearest to the camera a corner is drawn, as a share of how far away
/// the camera is.
const NEAREST: f64 = 0.025;
/// The most sides of the sheet that are laid over each other at a point.
const MOST_SIDES: usize = 8;

/// A corner of the net.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Corner {
    /// Where it is in the sheet's space.
    at: Vec3,
    /// Its normal there.
    normal: Vec3,
    /// Its place in the layer's own drawing, in px of the grid.
    reads: [f64; 2],
    /// Where the camera sees it, in px of the grid.
    seen: [f64; 2],
    /// One over how far it is from the camera; 0 for one that is not in
    /// front of it.
    near: f64,
}

/// The light on the sheet.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Light {
    /// The way to it.
    towards: Vec3,
    color: [f64; 3],
    ambient: f64,
    diffuse: f64,
    specular: f64,
    shininess: f64,
}

/// The net of the sheet: its corners, row by row from the foot, and its
/// triangles by their corners.
#[derive(Debug, Clone, PartialEq)]
struct Net {
    corners: Vec<Corner>,
    triangles: Vec<[u32; 3]>,
}

/// `a` and `b` one after the other.
fn add(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// `v` as long as 1; a normal towards the camera for one that has no length.
fn unit(v: Vec3) -> Vec3 {
    match length(v) {
        long if long > 0.0 => scale(v, 1.0 / long),
        _ => [0.0, 0.0, 1.0],
    }
}

/// How the sheet stands, from the effect's values.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Stand {
    relief: f64,
    lift: f64,
    /// How far its right end is turned from its left one, in radians.
    twist: f64,
    scale: f64,
    /// How far the camera is from it, and how long its lens is.
    distance: f64,
    zoom: f64,
    cells: [usize; 2],
}

impl Stand {
    fn of(values: &[ParamValue]) -> Stand {
        let wide = |at: usize| f64::from(number(values, at));
        Stand {
            relief: wide(0),
            lift: wide(1),
            twist: wide(2).to_radians(),
            scale: wide(3),
            distance: wide(4).max(1.0),
            zoom: wide(5).max(1.0),
            cells: [6, 7].map(|at| wide(at).round().clamp(1.0, MOST_CELLS) as usize),
        }
    }

    /// The net of the sheet the box `bounds` lies on, whose `level` says how
    /// bright the map is at a share of the way across and down it. `to` maps
    /// the layer's own px to those of the grid.
    fn net(&self, bounds: Rect, to: Affine, level: impl Fn(f64, f64) -> f64) -> Net {
        let [columns, rows] = self.cells;
        let (width, height) = (bounds.width(), bounds.height());
        let middle = bounds.center();
        let shares: Vec<[f64; 2]> = (0..=rows)
            .flat_map(|j| {
                (0..=columns).map(move |i| [i as f64 / columns as f64, j as f64 / rows as f64])
            })
            .collect();
        let mut at: Vec<Vec3> = shares
            .iter()
            .map(|&[u, v]| {
                [
                    (u - 0.5) * width * self.scale,
                    (v - 0.5) * height * self.scale,
                    self.relief * level(u, 1.0 - v) + self.lift,
                ]
            })
            .collect();
        if self.twist != 0.0 {
            // It turns about the line through the middle of the box it fills.
            let deep =
                |pick: fn(f64, f64) -> f64, from: f64| at.iter().map(|p| p[2]).fold(from, pick);
            let axis = (deep(f64::min, f64::INFINITY) + deep(f64::max, f64::NEG_INFINITY)) / 2.0;
            for (p, [u, _]) in at.iter_mut().zip(&shares) {
                let (sin, cos) = (self.twist * (u - 0.5)).sin_cos();
                let (y, z) = (p[1], p[2] - axis);
                *p = [p[0], y * cos - z * sin, y * sin + z * cos + axis];
            }
        }
        let corner = |i: usize, j: usize| (j * (columns + 1) + i) as u32;
        let triangles: Vec<[u32; 3]> = (0..rows)
            .flat_map(|j| (0..columns).map(move |i| (i, j)))
            .flat_map(|(i, j)| {
                let [a, b] = [corner(i, j), corner(i + 1, j)];
                let [c, d] = [corner(i + 1, j + 1), corner(i, j + 1)];
                [[a, b, c], [a, c, d]]
            })
            .collect();
        // A corner faces the way its triangles do, the larger ones more.
        let mut normals = vec![[0.0; 3]; at.len()];
        for triangle in &triangles {
            let [a, b, c] = triangle.map(|k| at[k as usize]);
            let faces = cross(sub(b, a), sub(c, a));
            for &k in triangle {
                normals[k as usize] = add(normals[k as usize], faces);
            }
        }
        let corners = at
            .iter()
            .zip(&normals)
            .zip(&shares)
            .map(|((&at, &normal), &[u, v])| {
                let away = self.distance - at[2];
                let near = match away > NEAREST * self.distance {
                    true => 1.0 / away,
                    false => 0.0,
                };
                let reads = Point::new(bounds.x0 + u * width, bounds.y1 - v * height);
                let seen = Point::new(
                    middle.x + self.zoom * at[0] * near,
                    middle.y - self.zoom * at[1] * near,
                );
                let [reads, seen] = [reads, seen].map(|p| {
                    let p = to * p;
                    [p.x, p.y]
                });
                Corner {
                    at,
                    normal: unit(normal),
                    reads,
                    seen,
                    near,
                }
            })
            .collect();
        Net { corners, triangles }
    }
}

/// Which triangles each tile of a grid may show.
struct Tiles {
    across: usize,
    of: Vec<Vec<u32>>,
}

impl Tiles {
    fn new(net: &Net, width: usize, height: usize) -> Tiles {
        let (across, down) = (width.div_ceil(TILE), height.div_ceil(TILE));
        let mut of = vec![Vec::new(); across * down];
        for (at, triangle) in net.triangles.iter().enumerate() {
            let corners = triangle.map(|k| net.corners[k as usize]);
            if corners.iter().any(|corner| corner.near <= 0.0) {
                continue;
            }
            let span = |axis: usize, most: usize| {
                let sides = corners.map(|corner| corner.seen[axis] / TILE as f64);
                let low = sides.into_iter().fold(f64::INFINITY, f64::min);
                let high = sides.into_iter().fold(f64::NEG_INFINITY, f64::max);
                // Off the grid, or not a number.
                if !(high >= 0.0 && low < most as f64) {
                    return 0..0;
                }
                (low.max(0.0) as usize)..((high as usize).min(most - 1) + 1)
            };
            for row in span(1, down) {
                for column in span(0, across) {
                    of[row * across + column].push(at as u32);
                }
            }
        }
        Tiles { across, of }
    }

    /// Those of the tile the px `x`, `y` is in.
    fn at(&self, x: usize, y: usize) -> &[u32] {
        &self.of[y / TILE * self.across + x / TILE]
    }
}

/// How much of each corner of the triangle `seen` the point `at` is; `None`
/// outside it.
fn shares(seen: [[f64; 2]; 3], at: [f64; 2]) -> Option<[f64; 3]> {
    let [a, b, c] = seen;
    let area = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
    if area == 0.0 || !area.is_finite() {
        return None;
    }
    let to_b = ((at[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (at[1] - a[1])) / area;
    let to_c = ((b[0] - a[0]) * (at[1] - a[1]) - (at[0] - a[0]) * (b[1] - a[1])) / area;
    let to_a = 1.0 - to_b - to_c;
    (to_a >= 0.0 && to_b >= 0.0 && to_c >= 0.0).then_some([to_a, to_b, to_c])
}

impl Light {
    fn of(values: &[ParamValue]) -> Option<Light> {
        if choice(values, 15) == 1 {
            return None;
        }
        let wide = |at: usize| f64::from(number(values, at));
        let [(up, level), (right, ahead)] =
            [8, 9].map(|at| wide(at).to_radians()).map(f64::sin_cos);
        Some(Light {
            towards: [right * level, up, ahead * level],
            ambient: wide(10),
            diffuse: wide(11),
            specular: wide(12),
            shininess: wide(13),
            color: rgb(values, 14).map(f64::from),
        })
    }

    /// The premultiplied colour `p` at the point `at` of a surface with the
    /// normal `normal`, seen from `eye`.
    fn on(&self, p: Pixel, at: Vec3, normal: Vec3, eye: Vec3) -> Pixel {
        let back = unit(sub(eye, at));
        let normal = unit(normal);
        // Both sides are lit alike.
        let normal = match dot(normal, back) < 0.0 {
            true => scale(normal, -1.0),
            false => normal,
        };
        let faces = dot(normal, self.towards).max(0.0);
        let shines = match faces > 0.0 && self.specular > 0.0 {
            true => {
                let half = unit(add(back, self.towards));
                self.specular * dot(normal, half).max(0.0).powf(self.shininess)
            }
            false => 0.0,
        };
        let alpha = p[3];
        let lit = |c: usize| {
            let own = f64::from(p[c]) * (self.ambient + self.diffuse * faces * self.color[c]);
            let shine = f64::from(alpha) * shines * self.color[c];
            ((own + shine) as f32).min(alpha)
        };
        [lit(0), lit(1), lit(2), alpha]
    }
}

/// `sheet`, from its values: `relief`, `lift`, `twist`, `scale`, `distance`,
/// `zoom`, `columns`, `rows`, `light-elevation`, `light-azimuth`, `ambient`,
/// `diffuse`, `specular`, `shininess`, `light-color`, `lighting`.
pub(crate) fn sheet(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let stand = Stand::of(values);
    let light = Light::of(values);
    let bounds = layer_box(pixels, space);
    if !(bounds.width() > 0.0 && bounds.height() > 0.0) {
        return;
    }
    let to = space.transform;
    // The map is the layer the effect names, stretched over the sheet, or
    // the layer's own drawing.
    let (map, map_box, origin) = match &space.input {
        Some(input) => (input.pixels(), input.bounds.unwrap_or(bounds), input.origin),
        None => (&*pixels, bounds, [0.0; 2]),
    };
    let level = |across: f64, down: f64| {
        if stand.relief == 0.0 {
            return 0.0;
        }
        let at = to
            * Point::new(
                map_box.x0 + across * map_box.width(),
                map_box.y0 + down * map_box.height(),
            );
        let p = map.sample_repeating(at.x - origin[0], at.y - origin[1]);
        (0..3).map(|c| f64::from(p[c] * LUMA[c])).sum()
    };
    let net = stand.net(bounds, to, level);
    let (width, height) = (pixels.width(), pixels.height());
    let tiles = Tiles::new(&net, usize::from(width), usize::from(height));
    let eye = [0.0, 0.0, stand.distance];
    let step = 1.0 / CASTS as f64;
    let drawing = &*pixels;
    let seen = |at: [f64; 2], listed: &[u32]| {
        // The sides of the sheet at this point, the nearest first.
        let mut sides = [(0.0_f64, [0.0_f64; 3], [0_u32; 3]); MOST_SIDES];
        let mut count = 0;
        for &t in listed {
            let triangle = net.triangles[t as usize];
            let corners = triangle.map(|k| &net.corners[k as usize]);
            let Some(flat) = shares(corners.map(|corner| corner.seen), at) else {
                continue;
            };
            let parts: [f64; 3] = std::array::from_fn(|k| flat[k] * corners[k].near);
            let near: f64 = parts.iter().sum();
            let place = sides[..count].partition_point(|side| side.0 > near);
            // An edge that two triangles share is one side.
            let same = |side: &(f64, [f64; 3], [u32; 3])| (side.0 - near).abs() <= 1e-9 * near;
            if (place > 0 && same(&sides[place - 1]))
                || (place < count && same(&sides[place]))
                || place == MOST_SIDES
            {
                continue;
            }
            count = (count + 1).min(MOST_SIDES);
            sides[place..count].rotate_right(1);
            sides[place] = (near, parts.map(|part| part / near), triangle);
        }
        let mut out = [0.0_f32; 4];
        for (_, parts, triangle) in &sides[..count] {
            let corners = triangle.map(|k| &net.corners[k as usize]);
            let mix = |of: &dyn Fn(&Corner) -> f64| -> f64 {
                (0..3).map(|k| parts[k] * of(corners[k])).sum()
            };
            let p = drawing.sample(mix(&|c| c.reads[0]), mix(&|c| c.reads[1]));
            if p[3] <= 0.0 {
                continue;
            }
            let p = match &light {
                None => p,
                Some(light) => {
                    let at = std::array::from_fn(|axis| mix(&|c| c.at[axis]));
                    let normal = std::array::from_fn(|axis| mix(&|c| c.normal[axis]));
                    light.on(p, at, normal, eye)
                }
            };
            let left = 1.0 - out[3];
            out = std::array::from_fn(|c| out[c] + p[c] * left);
            if out[3] >= 1.0 {
                break;
            }
        }
        out
    };
    let across = usize::from(width);
    let drawn = Pixels::made(width, height, |i| {
        let (x, y) = (i % across, i / across);
        let listed = tiles.at(x, y);
        if listed.is_empty() {
            return [0.0; 4];
        }
        let mut sum = [0.0_f32; 4];
        for k in 0..CASTS * CASTS {
            let at = [
                x as f64 + ((k % CASTS) as f64 + 0.5) * step,
                y as f64 + ((k / CASTS) as f64 + 0.5) * step,
            ];
            for (sum, c) in sum.iter_mut().zip(seen(at, listed)) {
                *sum += c;
            }
        }
        sum.map(|c| c / (CASTS * CASTS) as f32)
    });
    *pixels = drawn;
}

#[cfg(test)]
#[path = "../tests/unit/sheet.rs"]
mod tests;
