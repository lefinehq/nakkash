//! The allocator's block store under the budget ([D90]): what it keeps is
//! counted as held, never as memory beside the grids, so it never shrinks
//! the room grids have; and a frame drawn again with room maps nothing
//! new, every big block coming back from the store.
//!
//! The budget and the store are the process's, so these tests take turns.
//!
//! [D90]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D090-a-frame-is-drawn-from-a-plan-that-knows-what-each-drawing-is.md

mod common;

use common::turn;
use nakkash_machine::blocks;
use nakkash_raster::kurbo::{Circle, Rect, Shape};
use nakkash_raster::memory;
use nakkash_raster::{
    Color, DrawStyle, Effect, FillRule, Frame, Layer, Matte, MatteMode, Node, Paint, ParamValue,
    PathDraw, Pixels, RenderOptions, render_with,
};

const WIDTH: u16 = 1280;
const HEIGHT: u16 = 720;

const MIB: u64 = 1 << 20;

fn fill(path: impl Shape, color: [f32; 4]) -> Node {
    Node::Path(PathDraw {
        path: path.to_path(0.1),
        paint: Paint::Solid(Color::rgba(color[0], color[1], color[2], color[3])),
        style: DrawStyle::Fill(FillRule::NonZero),
    })
}

/// A blurred, glowing, matted layer: float grids, byte pixmaps and masks,
/// all past a mebibyte at 1280 × 720.
fn frame() -> Frame {
    let mut layer = Layer::new(vec![
        fill(Circle::new((640.0, 360.0), 250.0), [0.9, 0.2, 0.1, 1.0]),
        fill(Rect::new(100.0, 80.0, 700.0, 500.0), [0.1, 0.8, 0.3, 0.8]),
    ]);
    layer.effects = vec![
        Effect::new("gaussian-blur", &[("blurriness", ParamValue::Number(20.0))])
            .expect("a known effect"),
        Effect::new("glow", &[("radius", ParamValue::Number(12.0))]).expect("a known effect"),
    ];
    layer.matte = Some(Matte {
        source: Box::new(fill(
            Circle::new((640.0, 360.0), 330.0),
            [1.0, 1.0, 1.0, 1.0],
        )),
        mode: MatteMode::Alpha,
    });
    Frame {
        background: Some(Color::rgba(0.97, 0.96, 0.92, 1.0)),
        nodes: vec![Node::Layer(layer)],
        ..Frame::default()
    }
}

/// Draws the frame on one thread, so two draws ask for the same blocks in
/// the same order.
fn draw(frame: &Frame) {
    let one = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .expect("a pool of one thread");
    one.install(|| {
        render_with(
            frame,
            u32::from(WIDTH),
            u32::from(HEIGHT),
            RenderOptions::default(),
        )
        .expect("drawn")
    });
}

/// Blocks the store keeps are held: a resident reading after 64 MiB of
/// byte buffers went into the store does not read them as memory beside
/// the grids, and a grid freed next is still kept, where an uncounted
/// cache of freed blocks shrank the grids' room and the pool let them go.
#[test]
fn blocks_the_store_keeps_are_held_and_leave_the_grids_their_room() {
    let _turn = turn();
    memory::set_budget(512 * MIB);
    memory::reset_peaks();
    let reading = || {
        memory::note_resident(nakkash_machine::resident().expect("this system says"));
        memory::stats().outside
    };
    let beside = reading();
    let kept = blocks::kept();
    // 64 MiB of byte buffers, written, then freed into the store.
    let buffers: Vec<Vec<u8>> = (0..16).map(|i| vec![i as u8 + 1; 4 << 20]).collect();
    drop(buffers);
    assert!(blocks::kept() >= kept + 64 * MIB, "{:?}", blocks::stats());
    assert!(memory::stats().held >= 64 * MIB, "{:?}", memory::stats());
    // Read as held, not beside the grids: what rose beside them is the
    // little the process allocated meanwhile, far from the 64 MiB.
    let after = reading();
    assert!(
        after < beside + 16 * MIB,
        "beside the grids rose from {beside} to {after}"
    );
    // A grid freed next still has its room: kept, not unmapped.
    let grid = Pixels::transparent(WIDTH, HEIGHT);
    let before = blocks::stats();
    drop(grid);
    let freed = blocks::stats();
    assert_eq!(freed.unmapped, before.unmapped, "{freed:?}");
    assert!(freed.kept > before.kept, "{freed:?}");
}

/// Drawn again with room, a frame maps no block: every big block it asks
/// for is of a class the draws before it left in the store.
#[test]
fn a_warm_frame_maps_nothing() {
    let _turn = turn();
    memory::set_budget(u64::MAX);
    let frame = frame();
    draw(&frame);
    // The second time a drawing comes it is kept for the frames after it
    // (D453), in a block of its own.
    draw(&frame);
    let warm = blocks::stats();
    draw(&frame);
    let again = blocks::stats();
    assert_eq!(again.mapped, warm.mapped, "{warm:?} then {again:?}");
    assert!(again.reused > warm.reused, "{again:?}");
}

/// Settled at a job's end, the store holds nothing, and the ledger holds
/// only the grids alive.
#[test]
fn a_settled_store_holds_nothing() {
    let _turn = turn();
    memory::set_budget(u64::MAX);
    draw(&frame());
    assert!(blocks::kept() > 0);
    memory::settle();
    assert_eq!(blocks::kept(), 0);
    assert_eq!(memory::stats().held, 0, "{:?}", memory::stats());
}

/// While a guard says so, the store keeps nothing: a block freed leaves
/// the process, as with no store, and keeping comes back once it goes.
#[test]
fn a_store_keeps_nothing_while_told_to() {
    let _turn = turn();
    memory::set_budget(u64::MAX);
    let nothing = memory::keep_nothing();
    let before = blocks::stats();
    drop(vec![1u8; 8 << 20]);
    let after = blocks::stats();
    assert_eq!(after.kept, before.kept, "{after:?}");
    assert_eq!(after.unmapped, before.unmapped + 1, "{after:?}");
    drop(nothing);
    drop(vec![1u8; 8 << 20]);
    assert!(blocks::kept() > before.kept, "{:?}", blocks::stats());
    assert_eq!(memory::kept_blocks(), blocks::kept());
}

/// A transparent grid the store has no block for is asked for as zeroed
/// memory: the system's zero pages, mapped and never written, so a big
/// grid nothing draws on raises what is resident by far less than its
/// bytes (a grid written whole as it is made would raise it by all of
/// them).
#[test]
fn a_fresh_transparent_grid_is_never_written() {
    let _turn = turn();
    memory::set_budget(u64::MAX);
    // 3840 × 2160 pixels of 16 bytes: 126.6 MiB, of a class no block the
    // empty store keeps.
    let bytes = 3840 * 2160 * 16;
    let before = blocks::stats();
    let resident = nakkash_machine::resident().expect("this system says");
    let grid = Pixels::transparent(3840, 2160);
    let after = blocks::stats();
    let risen = nakkash_machine::resident()
        .expect("this system says")
        .saturating_sub(resident);
    assert_eq!(after.mapped, before.mapped + 1, "{before:?} then {after:?}");
    assert_eq!(after.reused, before.reused, "{after:?}");
    assert!(
        risen < bytes / 8,
        "resident rose {risen} bytes for a grid of {bytes}"
    );
    // The grid reads as cleared all the same.
    assert!(grid.data().iter().all(|p| *p == [0.0; 4]));
}
