//! 3D extrusion effect (`extrude`): pushes a layer's alpha outline back in
//! depth into a lit solid viewed through a 3D camera, sharing [`crate::solid`]
//! ray-casting subsampling and [`crate::shade::shade`] lighting ([D159],
//! [D161]).
//!
//! [D159]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D159-lights-are-layers-that-shade-3d-planes-px-by-px.md
//! [D161]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D161-a-3d-layer-may-be-extruded-into-a-lit-solid.md

use nakkash_format::property::default_zoom;
use vello_cpu::kurbo::{Affine, Point, Rect, Vec2};

use crate::colour::{choice, number, rgb};
use crate::distort::layer_box;
use crate::effect::{Growth, ParamValue, Reach, Space};
use crate::light::{self, FAR};
use crate::par;
use crate::pixels::{Pixel, Pixels};
use crate::shade::{self, Light, Material, Vec3};
use crate::solid::{INWARD, SUBSAMPLES, slab_2d};

/// Maximum sphere-tracing iterations across the SDF crop per pixel ray.
const MAX_TRACE_STEPS: usize = 128;

/// Bisection steps after crossing the SDF zero contour to pinpoint the wall.
const REFINE_STEPS: usize = 6;

/// Surface intersection distance threshold in grid pixels.
const HIT_EPS: f64 = 1e-3;

/// Minimum step in grid pixels to ensure monotonic progress through grazing zones.
const MIN_STEP: f64 = 0.15;

/// Margin around the ink bounding box in pixels so border pixels always have
/// clean transparent space on every side.
const CROP_PAD: isize = 2;

/// Minimum depth in front of the camera for a corner to be considered in front
/// of the eye plane.
const NEAR_CLIP: f64 = 1e-3;

/// How a face (`front`, `side-mode`, or `back`) gets its colour and alpha.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FaceMode {
    Layer,
    Color,
    Tinted,
    ColorOpacity,
    LayerOpacity,
    TintedOpacity,
}

impl FaceMode {
    fn from_choice(index: usize) -> FaceMode {
        match index {
            1 => FaceMode::Color,
            2 => FaceMode::Tinted,
            3 => FaceMode::ColorOpacity,
            4 => FaceMode::LayerOpacity,
            5 => FaceMode::TintedOpacity,
            _ => FaceMode::Layer,
        }
    }

    fn uses_opacity(self) -> bool {
        matches!(
            self,
            FaceMode::ColorOpacity | FaceMode::LayerOpacity | FaceMode::TintedOpacity
        )
    }

    fn is_solid_color(self) -> bool {
        matches!(self, FaceMode::Color | FaceMode::ColorOpacity)
    }

    fn is_tinted(self) -> bool {
        matches!(self, FaceMode::Tinted | FaceMode::TintedOpacity)
    }
}

/// Which face of the extruded slab a ray met.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Face {
    Front,
    Back,
    Side,
}

impl Face {
    fn code(self) -> u8 {
        match self {
            Face::Front => 1,
            Face::Back => 2,
            Face::Side => 3,
        }
    }
}

struct Hit {
    face: Face,
    point: Vec3,
    normal: Vec3,
    grid_pos: [f64; 2],
}

/// Extracted parameters and camera transform for one `extrude` pass.
struct Params {
    depth: f64,
    rot: [[f64; 3]; 3],
    rot_t: [[f64; 3]; 3],
    cam_off: [f64; 2],
    pos_first: bool,
    dist: f64,
    zoom: f64,
    side_rgb: Vec3,
    opacity: f32,
    front_mode: FaceMode,
    side_mode: FaceMode,
    back_mode: FaceMode,
    material: Material,
    lights: Vec<Light>,
}

impl Params {
    fn from_values(values: &[ParamValue], box_width: f64) -> Params {
        let depth = f64::from(number(values, 0)).max(0.0);
        let rx = f64::from(number(values, 1)).to_radians();
        let ry = f64::from(number(values, 2)).to_radians();
        let rz = f64::from(number(values, 3)).to_radians();
        let cam_off = point(values, 4);
        let dist_raw = f64::from(number(values, 5));
        let zoom_raw = f64::from(number(values, 6));
        let zoom = if zoom_raw > 0.0 {
            zoom_raw
        } else {
            default_zoom(box_width.max(1.0))
        };
        let dist = if dist_raw != 0.0 { dist_raw } else { zoom };
        let side_rgb = rgb(values, 7).map(f64::from);
        let opacity = number(values, 8).clamp(0.0, 1.0);
        let ambient = f64::from(number(values, 9)).max(0.0);
        let diffuse = f64::from(number(values, 10)).max(0.0);
        let specular = f64::from(number(values, 11)).max(0.0);
        let shininess = f64::from(number(values, 12)).max(0.0);
        let light_intensity = f64::from(number(values, 13)).max(0.0);
        let light_color = rgb(values, 14).map(f64::from);
        let light_off = point(values, 15);
        let light_depth_raw = f64::from(number(values, 16));

        let front_mode = FaceMode::from_choice(choice(values, 17));
        let side_mode = FaceMode::from_choice(choice(values, 18));
        let back_mode = FaceMode::from_choice(choice(values, 19));
        let order = choice(values, 20);
        let light_type = choice(values, 21);

        let pos_first = order >= 6;
        let rot = rotation_matrix(order % 6, rx, ry, rz);
        let rot_t = transpose3(rot);

        let material = Material {
            ambient,
            diffuse,
            specular,
            shininess,
            metal: 0.0,
            rim: 0.0,
            rim_power: 1.0,
            bands: 0,
            band_softness: 0.0,
            specular_color: [1.0; 3],
            two_sided: 1.0,
        };

        let mut lights = Vec::with_capacity(2);
        if ambient > 0.0 {
            lights.push(Light {
                kind: shade::light_index("ambient").expect("ambient light row"),
                falloff: 0,
                color: [1.0, 1.0, 1.0],
                intensity: 1.0,
                position: [0.0; 3],
                direction: [0.0, 0.0, 1.0],
                radius: 1.0,
                cone: 0.0,
                cone_feather: 0.0,
                cone_spill: 0.0,
                shadow: 0.0,
                shadow_softness: 0.0,
                shadow_bias: 1.0,
            });
        }
        let ld = if light_depth_raw != 0.0 {
            light_depth_raw
        } else {
            dist.abs().max(zoom)
        };
        if light_intensity > 0.0 {
            match light_type {
                1 => {
                    lights.push(Light {
                        kind: shade::light_index("point").expect("point light row"),
                        falloff: shade::falloff_index("none").expect("none falloff row"),
                        color: light_color,
                        intensity: light_intensity,
                        position: [
                            light_off[0] - cam_off[0],
                            light_off[1] - cam_off[1],
                            dist - ld,
                        ],
                        direction: [0.0, 0.0, 1.0],
                        radius: 1.0,
                        cone: 0.0,
                        cone_feather: 0.0,
                        cone_spill: 0.0,
                        shadow: 0.0,
                        shadow_softness: 0.0,
                        shadow_bias: 1.0,
                    });
                }
                2 => {
                    let dir =
                        shade::unit([-light_off[0], -light_off[1], ld]).unwrap_or([0.0, 0.0, 1.0]);
                    lights.push(Light {
                        kind: shade::light_index("directional").expect("directional light row"),
                        falloff: 0,
                        color: light_color,
                        intensity: light_intensity,
                        position: [0.0; 3],
                        direction: dir,
                        radius: 1.0,
                        cone: 0.0,
                        cone_feather: 0.0,
                        cone_spill: 0.0,
                        shadow: 0.0,
                        shadow_softness: 0.0,
                        shadow_bias: 1.0,
                    });
                }
                _ => {}
            }
        }

        Params {
            depth,
            rot,
            rot_t,
            cam_off,
            pos_first,
            dist,
            zoom,
            side_rgb,
            opacity,
            front_mode,
            side_mode,
            back_mode,
            material,
            lights,
        }
    }

    fn is_identity_noop(&self) -> bool {
        self.depth == 0.0
            && self.rot == [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
            && self.cam_off == [0.0, 0.0]
            && (self.dist - self.zoom).abs() <= 1e-6
            && self.front_mode == FaceMode::Layer
            && (self.material.ambient - 1.0).abs() <= 1e-6
            && self.lights.len() <= 1
    }

    /// Forward camera-space position of slab-local point `p_local`.
    fn to_camera(&self, p_local: Vec3) -> Vec3 {
        if self.pos_first {
            let shifted = [
                p_local[0] - self.cam_off[0],
                p_local[1] - self.cam_off[1],
                p_local[2],
            ];
            let r = mul3(self.rot, shifted);
            [r[0], r[1], r[2] + self.dist]
        } else {
            let r = mul3(self.rot, p_local);
            [
                r[0] - self.cam_off[0],
                r[1] - self.cam_off[1],
                r[2] + self.dist,
            ]
        }
    }

    /// Ray origin in slab-local coordinates.
    fn eye_local(&self) -> Vec3 {
        if self.pos_first {
            let e = mul3(self.rot_t, [0.0, 0.0, -self.dist]);
            [e[0] + self.cam_off[0], e[1] + self.cam_off[1], e[2]]
        } else {
            mul3(self.rot_t, [self.cam_off[0], self.cam_off[1], -self.dist])
        }
    }

    /// Project a layer-centered point `(u, v, z)` into layer-centered canvas coordinates.
    fn project_local(&self, u: f64, v: f64, z: f64) -> Option<[f64; 2]> {
        let cam = self.to_camera([u, v, z]);
        if !cam[2].is_finite() || cam[2] <= NEAR_CLIP * self.zoom.max(1.0) {
            return None;
        }
        let scale = self.zoom / cam[2];
        Some([cam[0] * scale, cam[1] * scale])
    }
}

/// Precomputed padded signed distance field over the layer's drawn alpha.
struct SdfCrop {
    gx0: isize,
    gy0: isize,
    cw: usize,
    ch: usize,
    sdf: Vec<f64>,
    bounds_grid: Rect,
}

impl SdfCrop {
    fn build(src: &Pixels, ink: Rect) -> Option<SdfCrop> {
        let w = src.width() as isize;
        let h = src.height() as isize;
        if w <= 0 || h <= 0 {
            return None;
        }
        let gx0 = (ink.x0.floor() as isize) - CROP_PAD;
        let gy0 = (ink.y0.floor() as isize) - CROP_PAD;
        let gx1 = (ink.x1.ceil() as isize) + CROP_PAD;
        let gy1 = (ink.y1.ceil() as isize) + CROP_PAD;
        let cw = (gx1 - gx0).max(0) as usize;
        let ch = (gy1 - gy0).max(0) as usize;
        if cw == 0 || ch == 0 {
            return None;
        }
        let n = cw * ch;
        let mut alphas = vec![0.0_f64; n];
        let mut inside = vec![false; n];
        let mut sq_to_out = vec![FAR; n];
        let mut sq_to_in = vec![FAR; n];
        for dy in 0..ch {
            let sy = gy0 + dy as isize;
            for dx in 0..cw {
                let sx = gx0 + dx as isize;
                let a = if sx >= 0 && sx < w && sy >= 0 && sy < h {
                    f64::from(src.get(sx as i64, sy as i64)[3]).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let idx = dy * cw + dx;
                alphas[idx] = a;
                let is_in = a >= 0.5;
                inside[idx] = is_in;
                if is_in {
                    sq_to_in[idx] = 0.0;
                } else {
                    sq_to_out[idx] = 0.0;
                }
            }
        }
        light::edt_2d(cw, ch, &mut sq_to_out);
        light::edt_2d(cw, ch, &mut sq_to_in);
        let mut sdf = vec![0.0_f64; n];
        for i in 0..n {
            let a = alphas[i];
            sdf[i] = if inside[i] {
                if sq_to_out[i] <= 1.01 && a < 1.0 {
                    -(a - 0.5)
                } else {
                    -(sq_to_out[i].sqrt() - 0.5).max(0.0)
                }
            } else if sq_to_in[i] <= 1.01 && a > 0.0 {
                0.5 - a
            } else {
                (sq_to_in[i].sqrt() - 0.5).max(0.0)
            };
        }
        Some(SdfCrop {
            gx0,
            gy0,
            cw,
            ch,
            sdf,
            bounds_grid: Rect::new(gx0 as f64, gy0 as f64, gx1 as f64, gy1 as f64),
        })
    }

    /// Bilinear SDF value at grid coordinate `(gx, gy)`.
    fn at(&self, gx: f64, gy: f64) -> f64 {
        let px = gx - 0.5 - self.gx0 as f64;
        let py = gy - 0.5 - self.gy0 as f64;
        let max_x = (self.cw - 1) as f64;
        let max_y = (self.ch - 1) as f64;
        let cx = px.clamp(0.0, max_x);
        let cy = py.clamp(0.0, max_y);
        let x0 = (cx.floor() as usize).min(self.cw.saturating_sub(2));
        let y0 = (cy.floor() as usize).min(self.ch.saturating_sub(2));
        let fx = (cx - x0 as f64).clamp(0.0, 1.0);
        let fy = (cy - y0 as f64).clamp(0.0, 1.0);
        let i00 = y0 * self.cw + x0;
        let top = self.sdf[i00] + (self.sdf[i00 + 1] - self.sdf[i00]) * fx;
        let bot =
            self.sdf[i00 + self.cw] + (self.sdf[i00 + self.cw + 1] - self.sdf[i00 + self.cw]) * fx;
        let val = top + (bot - top) * fy;
        let ex = px - cx;
        let ey = py - cy;
        if ex != 0.0 || ey != 0.0 {
            val + ex.hypot(ey)
        } else {
            val
        }
    }

    /// Outward unit gradient in grid coordinates at `(gx, gy)`.
    fn grad(&self, gx: f64, gy: f64) -> [f64; 2] {
        let dx = self.at(gx + 0.5, gy) - self.at(gx - 0.5, gy);
        let dy = self.at(gx, gy + 0.5) - self.at(gx, gy - 0.5);
        let len = dx.hypot(dy);
        if len > 1e-12 && len.is_finite() {
            [dx / len, dy / len]
        } else {
            [1.0, 0.0]
        }
    }
}

struct Caster<'a> {
    params: &'a Params,
    src: &'a Pixels,
    crop: &'a SdfCrop,
    to_grid: Affine,
    from_grid: Affine,
    center: [f64; 2],
    eye_local: Vec3,
    g_origin: Point,
    grid_linear: [f64; 4],
    normal_to_layer: [f64; 4],
}

impl<'a> Caster<'a> {
    fn ray_local(&self, gx: f64, gy: f64) -> (Vec3, Vec2) {
        let layer_pt = self.from_grid * Point::new(gx, gy);
        let rx = (layer_pt.x - self.center[0]) / self.params.zoom;
        let ry = (layer_pt.y - self.center[1]) / self.params.zoom;
        let d_local = mul3(self.params.rot_t, [rx, ry, 1.0]);
        let dg = Vec2::new(
            self.grid_linear[0] * d_local[0] + self.grid_linear[2] * d_local[1],
            self.grid_linear[1] * d_local[0] + self.grid_linear[3] * d_local[1],
        );
        (d_local, dg)
    }

    fn grid_at(&self, dg: Vec2, t: f64) -> [f64; 2] {
        [self.g_origin.x + t * dg.x, self.g_origin.y + t * dg.y]
    }

    fn point_at(&self, d: Vec3, t: f64) -> Vec3 {
        [
            self.eye_local[0] + t * d[0],
            self.eye_local[1] + t * d[1],
            self.eye_local[2] + t * d[2],
        ]
    }

    fn layer_normal(&self, gx: f64, gy: f64, d_local: Vec3) -> Vec3 {
        let [ngx, ngy] = self.crop.grad(gx, gy);
        let layer_nx = self.normal_to_layer[0] * ngx + self.normal_to_layer[1] * ngy;
        let layer_ny = self.normal_to_layer[2] * ngx + self.normal_to_layer[3] * ngy;
        let len = layer_nx.hypot(layer_ny);
        let [mut nx, mut ny] = if len > 1e-12 && len.is_finite() {
            [layer_nx / len, layer_ny / len]
        } else {
            let l2 = d_local[0].hypot(d_local[1]);
            if l2 > 1e-12 {
                [-d_local[0] / l2, -d_local[1] / l2]
            } else {
                [1.0, 0.0]
            }
        };
        if nx * d_local[0] + ny * d_local[1] > 0.0 {
            nx = -nx;
            ny = -ny;
        }
        [nx, ny, 0.0]
    }

    fn cast(&self, gx: f64, gy: f64) -> Option<Hit> {
        let (d, dg) = self.ray_local(gx, gy);
        let e = self.eye_local;
        let half_d = self.params.depth * 0.5;
        if half_d <= 0.0 {
            if d[2].abs() <= 1e-12 {
                return None;
            }
            let t = -e[2] / d[2];
            if t <= 0.0 || !t.is_finite() {
                return None;
            }
            let pos = self.grid_at(dg, t);
            let sample = self.src.sample(pos[0], pos[1]);
            if sample[3] <= 0.0 {
                return None;
            }
            let (face, normal) = if e[2] < 0.0 {
                (Face::Front, [0.0, 0.0, -1.0])
            } else {
                (Face::Back, [0.0, 0.0, 1.0])
            };
            return Some(Hit {
                face,
                point: self.point_at(d, t),
                normal,
                grid_pos: pos,
            });
        }

        let (mut t0, mut t1, mut entry) = if d[2].abs() > 1e-12 {
            let ta = (-half_d - e[2]) / d[2];
            let tb = (half_d - e[2]) / d[2];
            if ta < tb {
                (ta, tb, Some(Face::Front))
            } else {
                (tb, ta, Some(Face::Back))
            }
        } else if (-half_d..=half_d).contains(&e[2]) {
            (0.0, f64::INFINITY, None)
        } else {
            return None;
        };
        if t1 <= 0.0 {
            return None;
        }
        if t0 <= 0.0 {
            t0 = 0.0;
            entry = None;
        }

        let (lo, hi) = slab_2d(
            [self.g_origin.x, self.g_origin.y],
            [dg.x, dg.y],
            self.crop.bounds_grid,
        )?;
        let entered_at_cap = t0 >= lo;
        t0 = t0.max(lo);
        t1 = t1.min(hi);
        if t1 < t0 {
            return None;
        }

        let p0 = self.grid_at(dg, t0);
        let s0 = self.crop.at(p0[0], p0[1]);
        if let Some(face) = entry.filter(|_| entered_at_cap) {
            if s0 <= 0.0 {
                return Some(Hit {
                    face,
                    point: self.point_at(d, t0),
                    normal: match face {
                        Face::Back => [0.0, 0.0, 1.0],
                        _ => [0.0, 0.0, -1.0],
                    },
                    grid_pos: p0,
                });
            }
        } else if t0 <= 0.0 && s0 <= 0.0 {
            // Camera is inside the solid.
            return None;
        }

        let v2 = dg.x.hypot(dg.y);
        if v2 <= 1e-12 {
            return None;
        }
        let mut t = t0;
        let mut prev_t = t0;
        for _ in 0..MAX_TRACE_STEPS {
            let p = self.grid_at(dg, t);
            let s = self.crop.at(p[0], p[1]);
            if s <= HIT_EPS {
                let mut hit_t = t;
                if s <= 0.0 && t > prev_t {
                    let (mut a, mut b) = (prev_t, t);
                    for _ in 0..REFINE_STEPS {
                        let m = 0.5 * (a + b);
                        let pm = self.grid_at(dg, m);
                        if self.crop.at(pm[0], pm[1]) <= 0.0 {
                            b = m;
                        } else {
                            a = m;
                        }
                    }
                    hit_t = b;
                }
                let hit_pos = self.grid_at(dg, hit_t);
                return Some(Hit {
                    face: Face::Side,
                    point: self.point_at(d, hit_t),
                    normal: self.layer_normal(hit_pos[0], hit_pos[1], d),
                    grid_pos: hit_pos,
                });
            }
            if t >= t1 {
                return None;
            }
            prev_t = t;
            let step = (s * 0.85).max(MIN_STEP) / v2;
            t = (t + step).min(t1);
        }
        None
    }

    fn pulled(&self, mut pos: [f64; 2]) -> [f64; 2] {
        for _ in 0..2 {
            let s = self.crop.at(pos[0], pos[1]);
            if s <= -INWARD {
                break;
            }
            let n = self.crop.grad(pos[0], pos[1]);
            let pull = INWARD + s;
            let cand = [pos[0] - n[0] * pull, pos[1] - n[1] * pull];
            if self.crop.at(cand[0], cand[1]) < s {
                pos = cand;
            } else {
                let half = [pos[0] - n[0] * (pull * 0.5), pos[1] - n[1] * (pull * 0.5)];
                if self.crop.at(half[0], half[1]) < s {
                    pos = half;
                } else {
                    break;
                }
            }
        }
        pos
    }

    fn shade_hit(&self, hit: &Hit) -> Pixel {
        let mode = match hit.face {
            Face::Front => self.params.front_mode,
            Face::Back => self.params.back_mode,
            Face::Side => self.params.side_mode,
        };
        let (base_rgb, mut alpha): (Vec3, f32) = if mode.is_solid_color() {
            (self.params.side_rgb, 1.0)
        } else if self.params.depth <= 0.0 {
            let p = self.src.sample(hit.grid_pos[0], hit.grid_pos[1]);
            if p[3] <= 0.0 {
                return [0.0; 4];
            }
            let straight = [
                f64::from(p[0] / p[3]),
                f64::from(p[1] / p[3]),
                f64::from(p[2] / p[3]),
            ];
            let rgb = if mode.is_tinted() {
                [
                    straight[0] * self.params.side_rgb[0],
                    straight[1] * self.params.side_rgb[1],
                    straight[2] * self.params.side_rgb[2],
                ]
            } else {
                straight
            };
            (rgb, p[3].clamp(0.0, 1.0))
        } else {
            let pos = if matches!(hit.face, Face::Side) {
                self.pulled(hit.grid_pos)
            } else {
                hit.grid_pos
            };
            let p = self.src.sample(pos[0], pos[1]);
            let p = if p[3] > 0.0 {
                p
            } else {
                self.src.sample(hit.grid_pos[0], hit.grid_pos[1])
            };
            if p[3] <= 0.0 {
                return [0.0; 4];
            }
            let straight = [
                f64::from(p[0] / p[3]),
                f64::from(p[1] / p[3]),
                f64::from(p[2] / p[3]),
            ];
            let rgb = if mode.is_tinted() {
                [
                    straight[0] * self.params.side_rgb[0],
                    straight[1] * self.params.side_rgb[1],
                    straight[2] * self.params.side_rgb[2],
                ]
            } else {
                straight
            };
            (rgb, 1.0)
        };
        if mode.uses_opacity() {
            alpha *= self.params.opacity;
        }
        if alpha <= 0.0 {
            return [0.0; 4];
        }
        let p_cam = self.params.to_camera(hit.point);
        let n_cam = mul3(self.params.rot, hit.normal);
        let lit = shade::shade(
            &self.params.material,
            &self.params.lights,
            p_cam,
            n_cam,
            [0.0; 3],
            base_rgb,
        );
        [
            lit[0] as f32 * alpha,
            lit[1] as f32 * alpha,
            lit[2] as f32 * alpha,
            alpha,
        ]
    }

    fn span(&self, ink_layer: Rect, width: u16, height: u16) -> Option<[usize; 4]> {
        let half_d = self.params.depth * 0.5;
        let xs = [ink_layer.x0 - self.center[0], ink_layer.x1 - self.center[0]];
        let ys = [ink_layer.y0 - self.center[1], ink_layer.y1 - self.center[1]];
        let zs = if half_d > 0.0 {
            [-half_d, half_d]
        } else {
            [0.0, 0.0]
        };
        let mut seen: Option<Rect> = None;
        for &z in &zs {
            for &y in &ys {
                for &x in &xs {
                    let Some([px, py]) = self.params.project_local(x, y, z) else {
                        return Some([0, 0, usize::from(width), usize::from(height)]);
                    };
                    let gp = self.to_grid * Point::new(self.center[0] + px, self.center[1] + py);
                    if !gp.x.is_finite() || !gp.y.is_finite() {
                        return Some([0, 0, usize::from(width), usize::from(height)]);
                    }
                    seen = Some(seen.map_or(Rect::from_points(gp, gp), |r| r.union_pt(gp)));
                }
            }
        }
        let seen = seen?.inflate(3.0, 3.0);
        let clamp = |v: f64, most: u16| v.clamp(0.0, f64::from(most)) as usize;
        let span = [
            clamp(seen.x0.floor(), width),
            clamp(seen.y0.floor(), height),
            clamp(seen.x1.ceil(), width),
            clamp(seen.y1.ceil(), height),
        ];
        (span[0] < span[2] && span[1] < span[3]).then_some(span)
    }
}

/// How far `extrude` grows the layer's box `from`: the screen-space bounding
/// box of the 8 extruded corners projected through its camera, inflated by 2 px
/// and unioned with `from`.
pub(crate) fn extrude_reach(_: &[ParamValue]) -> Reach {
    Reach::Grows(Growth::To(extrude_box))
}

/// Box growth callback for [`extrude_reach`].
pub(crate) fn extrude_box(from: Rect, values: &[ParamValue]) -> Rect {
    let params = Params::from_values(values, from.width().abs());
    let center = from.center();
    let half_d = params.depth * 0.5;
    let xs = [from.x0 - center.x, from.x1 - center.x];
    let ys = [from.y0 - center.y, from.y1 - center.y];
    let zs = if half_d > 0.0 {
        [-half_d, half_d]
    } else {
        [0.0, 0.0]
    };
    let mut seen: Option<Rect> = None;
    for &z in &zs {
        for &y in &ys {
            for &x in &xs {
                let Some([px, py]) = params.project_local(x, y, z) else {
                    return from;
                };
                if !px.is_finite() || !py.is_finite() {
                    return from;
                }
                let pt = Point::new(center.x + px, center.y + py);
                seen = Some(seen.map_or(Rect::from_points(pt, pt), |r| r.union_pt(pt)));
            }
        }
    }
    match seen {
        Some(r) => r.inflate(2.0, 2.0).union(from),
        None => from,
    }
}

/// Applies the `extrude` effect to `pixels` in `space`.
pub(crate) fn extrude(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let w = pixels.width();
    let h = pixels.height();
    if w == 0 || h == 0 {
        return;
    }
    let det = space.transform.determinant();
    if !det.is_finite() || det.abs() <= 1e-12 {
        return;
    }
    let Some(ink) = pixels.ink_bounds() else {
        return;
    };
    let from_grid = space.transform.inverse();
    let ink_layer = from_grid.transform_rect_bbox(ink);
    // The camera looks at the layer's box, or the canvas it sits on when it
    // has none (D343): never at its ink, which the grid it is drawn on cuts.
    let layer = layer_box(pixels, space);
    let box_width = Some(layer.width().abs())
        .filter(|&bw| bw > 0.0 && bw.is_finite())
        .unwrap_or_else(|| ink_layer.width().abs().max(1.0));
    let params = Params::from_values(values, box_width);
    if params.is_identity_noop() {
        return;
    }

    let Some(crop) = SdfCrop::build(pixels, ink) else {
        return;
    };
    let center_pt = layer.center();
    let center = [center_pt.x, center_pt.y];
    let eye_local = params.eye_local();
    let [a, b, c, d, _, _] = space.transform.as_coeffs();
    let caster = Caster {
        params: &params,
        src: pixels,
        crop: &crop,
        to_grid: space.transform,
        from_grid,
        center,
        eye_local,
        g_origin: space.transform * Point::new(center[0] + eye_local[0], center[1] + eye_local[1]),
        grid_linear: [a, b, c, d],
        normal_to_layer: [a, b, c, d],
    };

    let Some([x0, y0, x1, y1]) = caster.span(ink_layer, w, h) else {
        pixels.data_mut().fill([0.0; 4]);
        return;
    };

    let cols = x1 - x0 + 1;
    let mut corners = vec![0_u8; cols * (y1 - y0 + 1)];
    par::each(&mut corners, |i, face| {
        let (cx, cy) = (x0 + i % cols, y0 + i / cols);
        *face = caster
            .cast(cx as f64, cy as f64)
            .map_or(0, |h| h.face.code());
    });

    let rw = x1 - x0;
    let rh = y1 - y0;
    let mut region = vec![[0.0_f32; 4]; rw * rh];
    let step = 1.0 / SUBSAMPLES as f64;
    let samples_inv = 1.0 / (SUBSAMPLES * SUBSAMPLES) as f32;
    par::each(&mut region, |i, out| {
        let (lx, ly) = (i % rw, i / rw);
        let (gx, gy) = (x0 + lx, y0 + ly);
        let k = ly * cols + lx;
        let around = [
            corners[k],
            corners[k + 1],
            corners[k + cols],
            corners[k + cols + 1],
        ];
        let hit = caster.cast(gx as f64 + 0.5, gy as f64 + 0.5);
        let face_code = hit.as_ref().map_or(0, |h| h.face.code());
        let same_corners = around.iter().all(|&f| f == face_code);
        if same_corners && face_code == 0 {
            return;
        }
        if same_corners
            && face_code != Face::Side.code()
            && let Some(ref h) = hit
            && (params.depth <= 0.0 || crop.at(h.grid_pos[0], h.grid_pos[1]) <= -INWARD)
        {
            *out = caster.shade_hit(h);
            return;
        }
        let mut sum = [0.0_f32; 4];
        for sy in 0..SUBSAMPLES {
            for sx in 0..SUBSAMPLES {
                let px = gx as f64 + (sx as f64 + 0.5) * step;
                let py = gy as f64 + (sy as f64 + 0.5) * step;
                if let Some(sub_hit) = caster.cast(px, py) {
                    let c = caster.shade_hit(&sub_hit);
                    for (acc, v) in sum.iter_mut().zip(c) {
                        *acc += v;
                    }
                }
            }
        }
        *out = sum.map(|s| s * samples_inv);
    });

    let stride = usize::from(w);
    pixels.data_mut().fill([0.0; 4]);
    let dst = pixels.data_mut();
    for ly in 0..rh {
        let dst_off = (y0 + ly) * stride + x0;
        let src_off = ly * rw;
        dst[dst_off..dst_off + rw].copy_from_slice(&region[src_off..src_off + rw]);
    }
}

fn point(values: &[ParamValue], index: usize) -> [f64; 2] {
    match values[index] {
        ParamValue::Point([x, y]) => [f64::from(x), f64::from(y)],
        _ => unreachable!("`Effect::new` checks the parameter types"),
    }
}

fn rot_x(a: f64) -> [[f64; 3]; 3] {
    let (s, c) = a.sin_cos();
    [[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]]
}

fn rot_y(a: f64) -> [[f64; 3]; 3] {
    let (s, c) = a.sin_cos();
    [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]]
}

fn rot_z(a: f64) -> [[f64; 3]; 3] {
    let (s, c) = a.sin_cos();
    [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]]
}

/// Builds the rotation matrix for `order % 6` (`xyz`, `xzy`, `yxz`, `yzx`, `zxy`, `zyx`):
/// first axis applies closest to the point (`M3 * M2 * M1`).
fn rotation_matrix(perm: usize, rx: f64, ry: f64, rz: f64) -> [[f64; 3]; 3] {
    let mx = rot_x(rx);
    let my = rot_y(ry);
    let mz = rot_z(-rz);
    let [a, b, c] = match perm {
        0 => [mx, my, mz], // xyz
        1 => [mx, mz, my], // xzy
        2 => [my, mx, mz], // yxz
        3 => [my, mz, mx], // yzx
        4 => [mz, mx, my], // zxy
        _ => [mz, my, mx], // zyx
    };
    mm3(c, mm3(b, a))
}

fn mm3(a: [[f64; 3]; 3], b: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
    std::array::from_fn(|r| {
        std::array::from_fn(|c| a[r][0] * b[0][c] + a[r][1] * b[1][c] + a[r][2] * b[2][c])
    })
}

fn mul3(m: [[f64; 3]; 3], v: Vec3) -> Vec3 {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

fn transpose3(m: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
    std::array::from_fn(|r| std::array::from_fn(|c| m[c][r]))
}

#[cfg(test)]
#[path = "../tests/unit/extrude.rs"]
mod tests;
