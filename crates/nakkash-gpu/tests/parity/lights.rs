//! Lights on a plane's buffer ([D162]): the GPU's shading kernel against
//! the rasteriser's `shade_pixels`, by every kind of light and falloff,
//! the material's terms, planes turned and far out, and a buffer drawn in
//! 8 bits rounded back to whole levels.
//!
//! [D162]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D162-lights-shade-a-plane-on-the-gpu-where-its-buffer-is.md

use std::sync::Arc;

use nakkash_raster::kurbo::{Affine, Rect, Shape};
use nakkash_raster::shade::{
    self, Depths, FALLOFFS, LIGHTS, Light, Lighting, Material, Vec3, falloff_index, light_index,
};
use nakkash_raster::{
    Accelerator, Color, DrawStyle, Effect, FillRule, Frame, Homography, Layer, Node, Paint,
    ParamValue, PathDraw, Pixels, Projection, RenderOptions, render_on,
};

use super::{check, gpu, largest_difference, pattern};

/// A buffer of a 400 by 300 layer drawn at half its size.
const WIDTH: u16 = 200;
const HEIGHT: u16 = 150;

fn local() -> Affine {
    Affine::scale(0.5)
}

const MATTE: Material = Material {
    ambient: 1.0,
    diffuse: 1.0,
    specular: 0.0,
    shininess: 32.0,
    metal: 0.0,
    rim: 0.0,
    rim_power: 2.0,
    bands: 0,
    band_softness: 0.0,
    specular_color: [1.0; 3],
    two_sided: 1.0,
};

fn light(kind: &str, falloff: &str, color: Vec3, position: Vec3, direction: Vec3) -> Light {
    let length = direction.iter().map(|x| x * x).sum::<f64>().sqrt();
    Light {
        kind: light_index(kind).expect("a kind"),
        falloff: falloff_index(falloff).expect("a falloff"),
        color,
        intensity: 1.0,
        position,
        direction: direction.map(|x| x / length),
        radius: 400.0,
        cone: 60.0,
        cone_feather: 12.0,
        cone_spill: 0.0,
        shadow: 0.0,
        shadow_softness: 0.0,
        shadow_bias: 1.0,
    }
}

/// A plane's matrix, by columns: its layer turned by `yaw` about Y and
/// `pitch` about X (degrees), its anchor at the middle of the layer, its
/// middle at `at`.
fn world(yaw: f64, pitch: f64, at: Vec3) -> [[f64; 4]; 4] {
    let (sy, cy) = yaw.to_radians().sin_cos();
    let (sp, cp) = pitch.to_radians().sin_cos();
    // Y turn then X turn, columns of the 3 × 3.
    let x = [cy, sp * sy, -cp * sy];
    let y = [0.0, cp, sp];
    let z = [sy, -sp * cy, cp * cy];
    // The layer's middle (200, 150) lands on `at`.
    let t: Vec3 = std::array::from_fn(|r| at[r] - x[r] * 200.0 - y[r] * 150.0);
    [
        [x[0], x[1], x[2], 0.0],
        [y[0], y[1], y[2], 0.0],
        [z[0], z[1], z[2], 0.0],
        [t[0], t[1], t[2], 1.0],
    ]
}

/// The cases: a name, the plane's matrix, the eye, the lights and the
/// material.
fn cases() -> Vec<(&'static str, Lighting)> {
    let middle = [960.0, 540.0, 0.0];
    let eye = [960.0, 540.0, -2666.7];
    let white = [1.0; 3];
    let warm = [1.0, 0.85, 0.6];
    let sky = [0.25, 0.3, 0.45];
    let lit = |world, eye, lights: Vec<Light>, material| Lighting {
        world,
        eye,
        lights: Arc::from(lights),
        material,
        depths: None,
        casters: [].into(),
        own: None,
    };
    let glossy = Material {
        specular: 0.8,
        shininess: 48.0,
        metal: 0.4,
        ..MATTE
    };
    let rimmed = Material {
        rim: 0.9,
        rim_power: 3.0,
        ..glossy
    };
    let banded = Material {
        bands: 3,
        band_softness: 0.3,
        specular_color: [1.0; 3],
        two_sided: 1.0,
        ..MATTE
    };
    vec![
        (
            "ambient and directional",
            lit(
                world(0.0, 0.0, middle),
                eye,
                vec![
                    light("ambient", "none", sky, [0.0; 3], [0.0, 0.0, 1.0]),
                    light("directional", "none", warm, [0.0; 3], [0.4, 0.3, 1.0]),
                ],
                MATTE,
            ),
        ),
        (
            "point, inverse-square, highlight",
            lit(
                world(35.0, -15.0, middle),
                eye,
                vec![
                    light("ambient", "none", sky, [0.0; 3], [0.0, 0.0, 1.0]),
                    light(
                        "point",
                        "inverse-square",
                        white,
                        [900.0, 400.0, -500.0],
                        [0.0, 0.0, 1.0],
                    ),
                ],
                glossy,
            ),
        ),
        (
            "spot, smooth, feathered cone, rim",
            lit(
                world(-50.0, 20.0, middle),
                eye,
                vec![
                    light(
                        "spot",
                        "smooth",
                        warm,
                        [800.0, 300.0, -600.0],
                        [0.3, 0.4, 1.0],
                    ),
                    light("directional", "none", sky, [0.0; 3], [-0.5, 0.0, -1.0]),
                ],
                rimmed,
            ),
        ),
        (
            "soft bands",
            lit(
                world(25.0, 30.0, middle),
                eye,
                vec![light(
                    "point",
                    "none",
                    white,
                    [1100.0, 500.0, -300.0],
                    [0.0, 0.0, 1.0],
                )],
                banded,
            ),
        ),
        (
            "seen from behind",
            lit(
                world(160.0, 10.0, middle),
                eye,
                vec![
                    light("directional", "none", warm, [0.0; 3], [0.2, -0.3, 1.0]),
                    light(
                        "point",
                        "smooth",
                        white,
                        [960.0, 540.0, 600.0],
                        [0.0, 0.0, 1.0],
                    ),
                ],
                rimmed,
            ),
        ),
        (
            "3,000 px out",
            lit(
                world(20.0, -10.0, [3800.0, 2600.0, 1500.0]),
                [3600.0, 2400.0, -1800.0],
                vec![
                    light("ambient", "none", sky, [0.0; 3], [0.0, 0.0, 1.0]),
                    light(
                        "spot",
                        "inverse-square",
                        white,
                        [3700.0, 2300.0, 800.0],
                        [0.1, 0.2, 1.0],
                    ),
                ],
                glossy,
            ),
        ),
        (
            "falloffs of a scene, a cone that spills, coloured highlights",
            lit(
                world(-20.0, 25.0, middle),
                eye,
                vec![
                    light(
                        "point",
                        "inverse",
                        warm,
                        [1000.0, 300.0, -350.0],
                        [0.0, 0.0, 1.0],
                    ),
                    Light {
                        cone: 20.0,
                        cone_feather: 0.0,
                        cone_spill: 15.0,
                        shadow: 0.0,
                        shadow_softness: 0.0,
                        shadow_bias: 1.0,
                        ..light(
                            "spot",
                            "square-law",
                            white,
                            [850.0, 450.0, -450.0],
                            [0.2, 0.2, 1.0],
                        )
                    },
                ],
                Material {
                    specular_color: [1.0, 0.4, 0.1],
                    two_sided: 1.0,
                    ..glossy
                },
            ),
        ),
        (
            "cut near the eye and faded behind that",
            Lighting {
                depths: Some(Depths {
                    way: [0.0, 0.0, 1.0],
                    near: 2580.0,
                    opaque: 2760.0,
                    clear: 2560.0,
                }),
                casters: [].into(),
                own: None,
                ..lit(
                    world(50.0, 0.0, middle),
                    eye,
                    vec![
                        light("ambient", "none", [0.9; 3], [0.0; 3], [0.0, 0.0, 1.0]),
                        light("directional", "none", white, [0.0; 3], [0.4, 0.3, 1.0]),
                    ],
                    glossy,
                )
            },
        ),
    ]
}

/// The buffer shaded on the CPU and on the GPU, from floats or from bytes.
fn both(lighting: &Lighting, buffer: &Pixels, bytes: bool) -> Option<(Pixels, Pixels)> {
    let gpu = gpu()?;
    let mut cpu = buffer.clone();
    match bytes {
        true => shade::shade_levels(&mut cpu, lighting, local()),
        false => shade::shade_pixels(&mut cpu, lighting, local()),
    }
    let mut held = gpu.upload(buffer).expect("uploaded");
    gpu.shade(&mut held, lighting, local(), bytes)
        .expect("shaded");
    Some((cpu, gpu.download(&held).expect("downloaded")))
}

/// `pixels` as a buffer the rasteriser drew in 8 bits: every channel a
/// whole level, colour within alpha.
fn levels(pixels: &Pixels) -> Pixels {
    let level = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round();
    let data = pixels
        .data()
        .iter()
        .map(|&[r, g, b, a]| {
            let a = level(a);
            let [r, g, b] = [r, g, b].map(|c| level(c).min(a) / 255.0);
            [r, g, b, a / 255.0]
        })
        .collect();
    Pixels::from_data(pixels.width(), pixels.height(), data)
}

#[test]
fn a_plane_is_shaded_as_on_the_cpu() {
    for (case, lighting) in cases() {
        let buffer = pattern(WIDTH, HEIGHT, 11);
        let Some((cpu, gpu)) = both(&lighting, &buffer, false) else {
            return;
        };
        // The case must shade: a test of lights that changed nothing
        // would hold the kernel to nothing.
        assert!(largest_difference(&cpu, &buffer) > 0.05, "{case} shades");
        check("lights", case, &cpu, &gpu);
    }
}

#[test]
fn a_buffer_drawn_in_8_bits_goes_back_to_whole_levels_as_on_the_cpu() {
    for (case, lighting) in cases() {
        let buffer = levels(&pattern(WIDTH, HEIGHT, 12));
        let Some((cpu, gpu)) = both(&lighting, &buffer, true) else {
            return;
        };
        // A shaded channel within a float's rounding of half a level
        // rounds to either side, a level apart.
        let differing = cpu
            .data()
            .iter()
            .zip(gpu.data())
            .flat_map(|(p, q)| p.iter().zip(q))
            .filter(|(x, y)| x != y)
            .count();
        eprintln!("lights-levels {case}: {differing} channels a level apart");
        // Measured: at most 1 of the 120,000.
        assert!(differing <= 12, "{case}: {differing} channels off");
        check("lights-levels", case, &cpu, &gpu);
    }
}

/// Hard edges, bands without softness and a cone without feather, are
/// thresholds: a px whose angle or level is within a float's rounding of
/// one takes either side, so a few px along the edge may differ by a
/// whole step. Every other px is held to the kernel's tolerance.
#[test]
fn hard_band_and_cone_edges_fall_where_the_cpu_puts_them() {
    let mut lighting = cases().swap_remove(2).1;
    let mut lights = lighting.lights.to_vec();
    lights[0].cone_feather = 0.0;
    lighting.lights = Arc::from(lights);
    lighting.material.bands = 4;
    lighting.material.band_softness = 0.0;
    let buffer = pattern(WIDTH, HEIGHT, 13);
    let Some((cpu, gpu)) = both(&lighting, &buffer, false) else {
        return;
    };
    let allowed = super::tolerance("lights");
    let off: Vec<f32> = cpu
        .data()
        .iter()
        .zip(gpu.data())
        .map(|(p, q)| (0..4).map(|c| (p[c] - q[c]).abs()).fold(0.0, f32::max))
        .filter(|&d| d > allowed)
        .collect();
    let px = usize::from(WIDTH) * usize::from(HEIGHT);
    eprintln!(
        "lights hard edges: {} of {px} px past {allowed:e}",
        off.len()
    );
    // At most one px in a thousand, of a buffer whose every row crosses a
    // band's edge.
    assert!(off.len() * 1000 <= px, "{} px off the edge", off.len());
}

#[test]
fn the_kernel_names_every_kind_and_falloff() {
    let source = include_str!("../../src/shaders/shade.wgsl");
    let names = (LIGHTS.iter().map(|row| ("LIGHT", row.name)))
        .chain(FALLOFFS.iter().map(|row| ("FALLOFF", row.name)));
    for (table, name) in names {
        let constant = format!("{table}_{}", name.to_uppercase().replace('-', "_"));
        assert!(source.contains(&constant), "shade.wgsl handles {constant}");
    }
}

/// A lit plane's layer: a `side` px square of `colour` in its own
/// coordinates, projected head on at the canvas's `(x, y)` and lit by
/// `lighting`, with `effects`.
fn lit_plane(x: f64, y: f64, colour: Color, lighting: &Lighting, effects: Vec<Effect>) -> Node {
    let side = 60.0;
    let square = Rect::new(0.0, 0.0, side, side);
    let mut layer = Layer::new(vec![Node::Path(PathDraw {
        path: square.to_path(0.1),
        paint: Paint::Solid(colour),
        style: DrawStyle::Fill(FillRule::NonZero),
    })]);
    layer.bounds = Some(square);
    layer.effects = effects;
    let mut world = lighting.world;
    world[3][0] += x;
    world[3][1] += y;
    layer.projection = Some(Projection {
        lighting: Some(Arc::new(Lighting {
            world,
            ..lighting.clone()
        })),
        ..Projection::new(Homography::from(Affine::translate((x, y))))
    });
    Node::Layer(layer)
}

/// Whole frames of lit planes, one drawn in 8 bits by the rasteriser and
/// one held on the GPU by its effect: within a level of the CPU's, and
/// neither plane's buffer comes back to the CPU to be shaded.
#[test]
fn lit_planes_are_shaded_where_their_buffers_are() {
    if gpu().is_none() {
        return;
    }
    // A GPU of its own, so no other test's work is counted.
    let gpu = nakkash_gpu::Gpu::open().expect("a GPU, as the shared one opened");
    let lighting = Lighting {
        // Head on; `lit_plane` moves each plane to where it is laid.
        world: [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ],
        eye: [80.0, 60.0, -400.0],
        lights: Arc::from(vec![
            light("ambient", "none", [0.2; 3], [0.0; 3], [0.0, 0.0, 1.0]),
            light(
                "point",
                "smooth",
                [1.0, 0.9, 0.7],
                [60.0, 40.0, -120.0],
                [0.0, 0.0, 1.0],
            ),
        ]),
        material: Material {
            specular: 0.6,
            ..MATTE
        },
        depths: None,
        casters: [].into(),
        own: None,
    };
    let blur =
        Effect::new("gaussian-blur", &[("blurriness", ParamValue::Number(2.0))]).expect("a blur");
    let frame = Frame {
        background: Some(Color::rgba(0.05, 0.05, 0.1, 1.0)),
        nodes: vec![
            lit_plane(
                10.0,
                20.0,
                Color::rgba(0.8, 0.6, 0.4, 1.0),
                &lighting,
                vec![],
            ),
            lit_plane(
                90.0,
                30.0,
                Color::rgba(0.3, 0.6, 0.9, 1.0),
                &lighting,
                vec![blur],
            ),
        ],
        ..Frame::default()
    };
    let (width, height) = (160, 120);
    let cpu = render_on(&frame, width, height, RenderOptions::default(), None).expect("drawn");
    let on_gpu =
        render_on(&frame, width, height, RenderOptions::default(), Some(&gpu)).expect("drawn");
    let (mut largest, mut differing) = (0u8, 0usize);
    for (a, b) in cpu.pixels().iter().zip(on_gpu.pixels()) {
        largest = largest.max(a.abs_diff(*b));
        differing += usize::from(a != b);
    }
    let tally = gpu.tally();
    eprintln!("lit planes: largest {largest} levels, {differing} channels differ; {tally:?}");
    assert!(largest <= 1, "frames differ by {largest} levels");
    // Only the frame comes back.
    assert_eq!(tally.downloads.0, 1, "{tally:?}");
    // The lit square is not its unlit colour.
    assert_ne!(cpu.pixel(40, 50), Some([204, 153, 102, 255]));
}
