//! The memory budget changes how fast a frame is drawn, never what is
//! drawn ([D90]): frames drawn with no room to keep anything, under memory
//! pressure, and from blocks the store hands out again dirty or poisoned,
//! are the frames drawn with room for everything and a store that keeps
//! nothing, bit for bit.
//!
//! The frames are 1280 × 720, so their byte buffers pass the mebibyte from
//! which the allocator's block store keeps a block, as their float grids
//! do. The budget and the store are the process's, so these tests take
//! turns.
//!
//! [D90]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D090-a-frame-is-drawn-from-a-plan-that-knows-what-each-drawing-is.md

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::{WAYS, Way, draw_in, turn};
use nakkash_raster::kurbo::{Affine, Circle, Rect, Shape};
use nakkash_raster::memory::{self, Pressure};
use nakkash_raster::{
    Color, DrawStyle, Effect, FillRule, Frame, Image, Layer, Matte, MatteMode, Node, Paint,
    ParamValue, PathDraw, RenderOptions, render_with,
};
use rstest::rstest;

const WIDTH: u32 = 1280;
const HEIGHT: u32 = 720;

/// The frame is laid out on 400 × 300 and stretched to the canvas.
fn stretched() -> Affine {
    Affine::scale_non_uniform(f64::from(WIDTH) / 400.0, f64::from(HEIGHT) / 300.0)
}

fn fill(path: impl Shape, color: [f32; 4]) -> Node {
    Node::Path(PathDraw {
        path: stretched() * path.to_path(0.1),
        paint: Paint::Solid(Color::rgba(color[0], color[1], color[2], color[3])),
        style: DrawStyle::Fill(FillRule::NonZero),
    })
}

fn effect(name: &str, params: &[(&str, ParamValue)]) -> Effect {
    Effect::new(name, params).expect("a known effect")
}

/// A frame is drawn within two seconds. Not asked of a coverage build: it
/// counts every region it runs, so its time is the counters' as much as the
/// drawing's. What the frame holds is asked of both.
fn assert_quick(took: Duration) {
    if std::env::var_os("CARGO_LLVM_COV").is_none() {
        assert!(took < Duration::from_secs(2), "{took:?}");
    }
}

/// A frame whose layers read one blurred layer three times each, glow,
/// wrap and are matted: drawings kept for later reads, blocks kept, and
/// copies the budget can refuse.
fn heavy() -> Frame {
    let mut map = Layer::new(vec![
        fill(Circle::new((200.0, 150.0), 90.0), [0.9, 0.2, 0.1, 1.0]),
        fill(Rect::new(40.0, 40.0, 160.0, 120.0), [0.1, 0.8, 0.3, 0.8]),
    ]);
    map.effects = vec![effect(
        "gaussian-blur",
        &[("blurriness", ParamValue::Number(12.0))],
    )];
    let map: Arc<Node> = Arc::new(Node::Layer(map));
    // Two layers, so a frame of 1280 × 720 draws quickly unoptimised.
    let layers = (0..2)
        .map(|i| {
            let x = 30.0 + 160.0 * f64::from(i);
            let mut layer = Layer::new(vec![
                fill(Rect::new(x, 30.0, x + 140.0, 270.0), [0.2, 0.3, 0.9, 1.0]),
                fill(Circle::new((x + 70.0, 150.0), 50.0), [1.0, 1.0, 0.6, 1.0]),
            ]);
            layer.effects = vec![
                effect(
                    "displacement-map",
                    &[
                        ("horizontal", ParamValue::Number(14.0)),
                        ("vertical", ParamValue::Number(9.0)),
                    ],
                )
                .with_input(Arc::clone(&map)),
                effect("glow", &[("radius", ParamValue::Number(10.0))]),
                effect("wrap", &[("blend", ParamValue::Number(0.3))]),
                effect("set-matte", &[]).with_input(Arc::clone(&map)),
                effect(
                    "displacement-map",
                    &[("horizontal", ParamValue::Number(-6.0))],
                )
                .with_input(Arc::clone(&map)),
            ];
            layer.opacity = 0.85;
            layer.matte = Some(Matte {
                source: Box::new(fill(
                    Circle::new((200.0, 150.0), 140.0),
                    [1.0, 1.0, 1.0, 1.0],
                )),
                mode: MatteMode::Alpha,
            });
            let centre = stretched() * nakkash_raster::kurbo::Point::new(200.0, 150.0);
            layer.transform = Affine::rotate_about(0.05 * f64::from(i), centre);
            Node::Layer(layer)
        })
        .collect();
    Frame {
        background: Some(Color::rgba(0.97, 0.96, 0.92, 1.0)),
        nodes: layers,
        ..Frame::default()
    }
}

fn draw(frame: &Frame, options: RenderOptions) -> Image {
    render_with(frame, WIDTH, HEIGHT, options).expect("drawn")
}

/// The frame drawn with room for everything and a store that keeps
/// nothing: what every other way must draw.
fn unbounded(frame: &Frame, options: RenderOptions) -> Image {
    draw_in(Way::Off);
    memory::set_budget(u64::MAX);
    draw(frame, options)
}

#[rstest]
fn a_frame_drawn_with_no_room_is_the_frame_drawn_with_room(
    #[values(Way::Off, Way::On, Way::Poisoned(0xFF), Way::Poisoned(0x7F))] way: Way,
    #[values(RenderOptions::default(), RenderOptions::GOLDEN)] options: RenderOptions,
) {
    let _turn = turn();
    let frame = heavy();
    let roomy = unbounded(&frame, options);
    draw_in(way);
    let draws = |what: &str| {
        assert!(
            draw(&frame, options) == roomy,
            "{what}, {way:?}, {options:?}"
        );
    };
    // With room: the second draw takes its blocks from the store, as the
    // first left them, unless the store is off.
    draws("drawn with room");
    let reused = nakkash_machine::blocks::stats().reused;
    draws("drawn again with room");
    let again = nakkash_machine::blocks::stats().reused;
    assert_eq!(again > reused, way != Way::Off, "blocks reused, {way:?}");
    // No room at all: nothing kept, read layers drawn again at every read.
    memory::set_budget(0);
    let evicted = memory::stats().evictions;
    draws("drawn with no room");
    assert!(memory::stats().evictions > evicted, "drawings were let go");
    // A budget of one grid: some kept, some let go.
    memory::set_budget(u64::from(WIDTH * HEIGHT) * 16);
    draws("drawn with one grid's room");
}

#[test]
fn pressure_lowers_the_budget_until_it_has_been_calm() {
    let _turn = turn();
    let frame = heavy();
    let roomy = unbounded(&frame, RenderOptions::default());
    memory::set_budget(1 << 30);
    // Under critical pressure the budget is nothing: in every way, the
    // same pixels. Pressed again before each draw, which may itself take
    // longer than the calm on a busy machine.
    for way in WAYS {
        draw_in(way);
        memory::note_pressure(Pressure::Critical);
        assert_eq!(memory::stats().effective, 0);
        assert!(draw(&frame, RenderOptions::default()) == roomy, "{way:?}");
    }
    draw_in(Way::On);
    memory::note_pressure(Pressure::Critical);
    // Normal right after is not yet calm.
    memory::note_pressure(Pressure::Normal);
    assert_eq!(memory::stats().effective, 0);
    std::thread::sleep(memory::CALM + Duration::from_millis(50));
    memory::note_pressure(Pressure::Normal);
    assert_eq!(memory::stats().effective, 1 << 30);
    // A warning keeps at most three quarters of what is held.
    memory::note_pressure(Pressure::Warning);
    assert!(memory::stats().effective < 1 << 30);
    memory::set_budget(memory::DEFAULT_BUDGET);
}

#[test]
fn what_is_held_stays_within_the_budget_but_for_the_grids_being_worked() {
    let _turn = turn();
    let grid = u64::from(WIDTH * HEIGHT) * 16;
    // Room for three grids, which kept blocks and kept drawings share.
    memory::set_budget(3 * grid);
    let frame = heavy();
    for _ in 0..3 {
        draw(&frame, RenderOptions::default());
    }
    let stats = memory::stats();
    assert!(stats.hits > 0, "{stats:?}");
    // Kept blocks and kept drawings together never pass the budget.
    assert!(stats.peak <= stats.peak_working + 3 * grid, "{stats:?}");
    memory::set_budget(memory::DEFAULT_BUDGET);
}

#[test]
fn grids_of_a_new_size_let_kept_blocks_go_rather_than_pass_the_budget() {
    let _turn = turn();
    let (width, height) = (WIDTH / 2, HEIGHT / 2);
    let small = u64::from(width * height) * 16;
    memory::set_budget(4 * small);
    let frame = heavy();
    // The store fills with blocks of one size...
    render_with(&frame, width, height, RenderOptions::default()).expect("drawn");
    memory::reset_peaks();
    let trimmed = memory::stats().trimmed_bytes;
    // ...and a frame twice as wide and tall makes grids of another.
    draw(&frame, RenderOptions::default());
    let stats = memory::stats();
    // What is held passes the budget only by what is being worked and
    // kept, never by kept blocks beside them.
    assert!(
        stats.peak <= stats.budget.max(stats.peak_working + stats.budget / 2),
        "{stats:?}"
    );
    assert!(stats.trimmed_bytes > trimmed, "{stats:?}");
    memory::set_budget(memory::DEFAULT_BUDGET);
}

#[test]
fn what_is_resident_beside_the_grids_leaves_them_less_room() {
    let _turn = turn();
    let grid = u64::from(WIDTH * HEIGHT) * 16;
    memory::set_budget(8 * grid);
    let frame = heavy();
    let roomy = draw(&frame, RenderOptions::default());
    draw(&frame, RenderOptions::default());
    // Nothing is being drawn: what is held is what the store keeps.
    let kept = memory::stats().held;
    assert!(kept > grid, "the store keeps blocks: {kept}");
    let trimmed = memory::stats().trimmed_bytes;
    // The process holds seven grids' worth beside the grids: they have
    // room for one.
    memory::note_resident(kept + 7 * grid);
    let stats = memory::stats();
    assert_eq!(stats.outside, 7 * grid, "{stats:?}");
    assert!(stats.trimmed_bytes > trimmed, "{stats:?}");
    assert!(stats.held <= grid, "{stats:?}");
    // A smaller reading later does not give the room back: the most seen
    // stands for what the process may hold again.
    memory::note_resident(grid);
    assert_eq!(memory::stats().outside, 7 * grid);
    assert_eq!(memory::stats().rise, 0, "the first reading is no rise");
    // Drawn again in that room: the same pixels, and the store keeps
    // within it once the frame's grids are let go.
    assert!(draw(&frame, RenderOptions::default()) == roomy);
    assert!(memory::stats().held <= grid, "{:?}", memory::stats());
    // A rise of half a grid between readings is kept free too: the room
    // falls by the rise as well as by what rose.
    let held = memory::stats().held;
    memory::note_resident(held + 7 * grid + grid / 2);
    let stats = memory::stats();
    assert_eq!((stats.outside, stats.rise), (7 * grid + grid / 2, grid / 2));
    assert!(
        stats.held + stats.outside + stats.rise <= 8 * grid,
        "{stats:?}"
    );
    memory::reset_peaks();
    assert_eq!((memory::stats().outside, memory::stats().rise), (0, 0));
    memory::set_budget(memory::DEFAULT_BUDGET);
}

/// A layer whose effect reaches far past a small canvas widens the grid it
/// is drawn on only round what it reads where the layer draws, not by the
/// whole reach on every side. Found by the scene fuzzer (2026-12-15,
/// `stopped by its memory limit`): a 20 px rectangle with a drop shadow of
/// softness 29297, drawn at a quarter of a 116 × 182 canvas as the check's
/// gates draw it, made eight float grids of some 20 000 px a side, 55 GiB
/// in all. Tilted first, the layer was taken to draw anywhere once tilted,
/// as its pin had no box of its own, though the pin lays the box the
/// layer draws.
#[rstest]
fn a_far_reaching_shadow_widens_the_grid_only_where_the_layer_draws(
    #[values(false, true)] tilted: bool,
) {
    let _turn = turn();
    memory::reset_peaks();
    let shadow = effect(
        "drop-shadow",
        &[
            ("distance", ParamValue::Number(1488.0)),
            ("softness", ParamValue::Number(29297.0)),
        ],
    );
    let tilt = tilted.then(|| {
        effect(
            "swivel-tilt",
            &[
                ("swivel", ParamValue::Number(-2.0)),
                ("tilt", ParamValue::Number(-5.0)),
            ],
        )
    });
    let rect = Node::Path(PathDraw {
        path: Rect::new(0.0, 0.0, 20.0, 20.0).to_path(0.1),
        paint: Paint::Solid(Color::rgba(1.0, 0.0, 0.0, 1.0)),
        style: DrawStyle::Fill(FillRule::NonZero),
    });
    let frame = Frame {
        nodes: vec![Node::Layer(Layer {
            transform: Affine::scale(0.25),
            children: vec![Node::Layer(Layer {
                transform: Affine::translate((36.0, 29.0)),
                effects: tilt.into_iter().chain([shadow]).collect(),
                ..Layer::new(vec![rect])
            })],
            ..Layer::new(Vec::new())
        })],
        ..Frame::default()
    };
    render_with(&frame, 29, 46, RenderOptions::default()).expect("drawn");
    let stats = memory::stats();
    assert!(stats.peak_working < 64 << 20, "{stats:?}");
}

/// A shrunk layer (`whole_scale`, D76) or a 3D projected layer whose stack
/// contains a far-reaching spilling effect bounds its `projected::Plan` region
/// step by step ([D500]) rather than allocating an 8192 × 8192 float buffer.
/// Found by the scene fuzzer (`70890c59239d` `l0`, `stopped by its time limit`,
/// left open by D187): sharpen 4000, drop-shadow 4000 (softness 0) and
/// directional-blur 860 at quarter scale on a 54 × 40 canvas held 4096 MiB of
/// working grids.
#[rstest]
fn projected_and_whole_scale_far_spilling_effects_stay_within_budget(
    #[values(false, true)] as_3d: bool,
) {
    let _turn = turn();
    memory::reset_peaks();
    let effects = vec![
        effect("sharpen", &[("amount", ParamValue::Number(4000.0))]),
        effect(
            "drop-shadow",
            &[
                ("distance", ParamValue::Number(4000.0)),
                ("softness", ParamValue::Number(0.0)),
                ("opacity", ParamValue::Number(0.15)),
            ],
        ),
        effect("directional-blur", &[("length", ParamValue::Number(860.0))]),
    ];
    let rect = Node::Path(PathDraw {
        path: Rect::new(0.0, 0.0, 100.0, 100.0).to_path(0.1),
        paint: Paint::Solid(Color::rgba(1.0, 0.0, 0.0, 1.0)),
        style: DrawStyle::Fill(FillRule::NonZero),
    });
    let frame = if as_3d {
        let map = nakkash_raster::Homography::from(Affine::new([0.9, 0.1, -0.05, 0.9, 10.0, 10.0]));
        Frame {
            nodes: vec![Node::Layer(Layer {
                projection: Some(nakkash_raster::Projection::new(map)),
                effects,
                ..Layer::new(vec![rect])
            })],
            ..Frame::default()
        }
    } else {
        Frame {
            nodes: vec![Node::Layer(Layer {
                transform: Affine::scale(0.25),
                children: vec![Node::Layer(Layer {
                    effects,
                    ..Layer::new(vec![rect])
                })],
                ..Layer::new(Vec::new())
            })],
            ..Frame::default()
        }
    };
    render_with(&frame, 54, 40, RenderOptions::default()).expect("drawn");
    let stats = memory::stats();
    assert!(stats.peak_working < 64 << 20, "{stats:?}");
}

/// Giant off-canvas untapered strokes, dashed strokes, and tapered dashed
/// strokes cull to the painter's view ([D504]) so they stay bounded in both
/// working memory and runtime. Covers the geometry of open fuzz cases
/// `limit-time-stroke-17` (10^11-tall 100-point star) and `limit-memory-dash-16`
/// (2e6-unit dashed ellipse just past D188's 1 px cutoff).
#[test]
fn giant_off_canvas_strokes_and_dashes_stay_within_budget() {
    let _turn = turn();
    memory::reset_peaks();

    let mut star = nakkash_raster::kurbo::BezPath::new();
    for i in 0..200 {
        let angle = std::f64::consts::TAU * f64::from(i) / 200.0;
        let r = if i % 2 == 0 { 100.0 } else { 50.0 };
        let p = (angle.cos() * r, angle.sin() * r * 1e11);
        if i == 0 {
            star.move_to(p);
        } else {
            star.line_to(p);
        }
    }
    star.close_path();

    let ellipse =
        nakkash_raster::kurbo::Ellipse::new((0.0, 0.0), (990_000.0, 2.0), 0.0).to_path(0.1);
    let dashed = nakkash_raster::StrokeStyle {
        dashes: Some(nakkash_raster::Dashes {
            offset: 0.0,
            pattern: vec![1.5],
        }),
        ..nakkash_raster::StrokeStyle::new(2.0)
    };
    let tapered_dashed = nakkash_raster::StrokeStyle {
        taper: Some(nakkash_raster::taper::Taper {
            start: nakkash_raster::taper::TaperEnd {
                length: 0.5,
                ..nakkash_raster::taper::TaperEnd::default()
            },
            ..nakkash_raster::taper::Taper::default()
        }),
        ..dashed.clone()
    };

    let white = Paint::Solid(Color::rgba(1.0, 1.0, 1.0, 1.0));
    let frame = Frame {
        nodes: vec![
            Node::Path(PathDraw {
                path: star,
                paint: white.clone(),
                style: DrawStyle::Stroke(nakkash_raster::StrokeStyle::new(2.0)),
            }),
            Node::Path(PathDraw {
                path: ellipse.clone(),
                paint: white.clone(),
                style: DrawStyle::Stroke(dashed),
            }),
            Node::Path(PathDraw {
                path: ellipse,
                paint: white,
                style: DrawStyle::Stroke(tapered_dashed),
            }),
        ],
        ..Frame::default()
    };
    let start = std::time::Instant::now();
    render_with(&frame, WIDTH, HEIGHT, RenderOptions::default()).expect("drawn");
    assert_quick(start.elapsed());
    let stats = memory::stats();
    assert!(stats.peak_working < 64 << 20, "{stats:?}");
}

/// Giant `particles` and `particle-world` frames stay bounded by the
/// scale-invariant overdraw cap (`MOST_OVERDRAW`, [D522]) rather than
/// evaluating billions of pixels across all 20,000 live particles.
#[test]
fn giant_particles_stay_within_time_and_memory_budget() {
    let _turn = turn();
    memory::reset_peaks();
    let (w, h) = (640, 360);
    let mut layer_2d = Layer::new(Vec::new());
    layer_2d.time = 1.0;
    layer_2d.effects = vec![effect(
        "particles",
        &[
            ("rate", ParamValue::Number(20_000.0)),
            ("longevity", ParamValue::Number(1.0)),
            ("position", ParamValue::Point([320.0, 180.0])),
            ("birth-size", ParamValue::Number(500.0)),
            ("death-size", ParamValue::Number(500.0)),
            ("shape", ParamValue::Choice(0)),
            ("opacity-map", ParamValue::Choice(1)),
        ],
    )];
    let mut layer_3d = Layer::new(Vec::new());
    layer_3d.time = 1.0;
    layer_3d.bounds = Some(Rect::new(0.0, 0.0, f64::from(w), f64::from(h)));
    layer_3d.effects = vec![effect(
        "particle-world",
        &[
            ("rate", ParamValue::Number(20_000.0)),
            ("longevity", ParamValue::Number(1.0)),
            ("birth-size", ParamValue::Number(50.0)),
            ("death-size", ParamValue::Number(50.0)),
            ("shape", ParamValue::Choice(4)),
            ("opacity-map", ParamValue::Choice(1)),
        ],
    )];
    let frame = Frame {
        nodes: vec![Node::Layer(layer_2d), Node::Layer(layer_3d)],
        ..Frame::default()
    };
    let start = std::time::Instant::now();
    render_with(&frame, w, h, RenderOptions::default()).expect("drawn");
    assert_quick(start.elapsed());
    let stats = memory::stats();
    assert!(stats.peak_working < 64 << 20, "{stats:?}");
}
