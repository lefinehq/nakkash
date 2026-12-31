//! Unit tests for `src/across.rs`: drawings kept from one frame to the next.

use std::sync::{Mutex, MutexGuard, PoisonError};

use super::*;
use crate::identity::Hasher;

/// The store is the process's: these tests take turns with it.
fn turn() -> MutexGuard<'static, ()> {
    static TURN: Mutex<()> = Mutex::new(());
    let turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    settle();
    turn
}

fn key(name: &str) -> Id {
    Hasher::new(name).id()
}

/// A 9 × 7 grid with a few px drawn, and some a canvas takes nothing or
/// only part of.
fn drawing() -> Pixels {
    Pixels::made(9, 7, |i| match i {
        // At (0, 0), (1, 6) and (8, 6): nothing a canvas takes.
        0 => [0.0, -0.0, 0.0, 0.0],
        55 => [0.5, 0.5, 0.5, 0.0],
        62 => [0.5, 0.5, 0.5, f32::NAN],
        // At (2, 2), (4, 3) and (6, 4).
        20 => [0.25, 0.5, 0.75, 1.0],
        31 => [0.9, -0.1, f32::NAN, 0.5],
        42 => [1e-30, 0.0, -0.0, 1e-30],
        // At (3, 3): more than opaque.
        30 => [1.5, 0.2, 0.3, 1.25],
        _ => [0.0; 4],
    })
}

#[test]
fn a_drawing_is_cut_to_what_a_canvas_takes_of_it() {
    let pixels = drawing();
    let within = drawn_box(&pixels);
    assert_eq!(within, [2, 2, 7, 5]);
    let cut = Cut::new(&pixels, within);
    assert_eq!((cut.within(), cut.data().len()), (within, 15));
    assert!(cut.is_of(&pixels) && cut.is_of(&cut.whole()));
    assert!(!cut.is_of(&Pixels::transparent(9, 7)));
    assert_eq!(drawn_box(&Pixels::transparent(9, 7)), [0; 4]);
}

#[test]
fn a_cut_drawing_is_laid_as_the_drawing_is() {
    use crate::blend::{BLEND_MODES, BlendMode};
    let pixels = drawing();
    let cut = Cut::new(&pixels, drawn_box(&pixels));
    let below = Pixels::made(9, 7, |i| [0.1, 0.2, 0.01 * i as f32, 0.7]);
    let amount = |i: usize| 1.0 - 0.01 * i as f32;
    for spec in BLEND_MODES {
        let mode = BlendMode::named(spec.name).expect("a mode");
        for below in [below.clone(), Pixels::transparent(9, 7)] {
            let (mut drawn, mut kept) = (below.clone(), below);
            drawn.lay(&pixels, mode, amount);
            kept.lay_cut(&cut, mode, amount);
            assert!(kept.same_bits(&drawn), "{}", spec.name);
        }
    }
    // Laid on nothing it is itself, and in 8 bits it is the drawing's.
    let mut canvas = Pixels::transparent(9, 7);
    canvas.lay(&pixels, BlendMode::Normal, |_| 1.0);
    assert!(canvas.same_bits(&cut.whole()));
    assert!(canvas.same_bits(&pixels.clone().laid_on_nothing()));
    let bytes = |pixels: &Pixels| pixels.to_pixmap().data_as_u8_slice().to_vec();
    assert_eq!(bytes(&pixels), bytes(&cut.whole()));
}

#[test]
fn only_a_drawing_asked_for_again_is_worth_keeping() {
    let _turn = turn();
    let key = key("again");
    frame_starts();
    assert!(matches!(find(key), Found::New));
    frame_starts();
    assert!(matches!(find(key), Found::Again));
    keep(key, &drawing());
    frame_starts();
    match find(key) {
        Found::Kept(kept) => assert!(kept.is_of(&drawing())),
        other => panic!("{other:?}"),
    }
    settle();
}

#[test]
fn a_drawing_of_nothing_is_kept_too() {
    let _turn = turn();
    let key = key("nothing");
    keep(key, &Pixels::transparent(3, 2));
    match find(key) {
        Found::Kept(kept) => assert!(kept.is_of(&Pixels::transparent(3, 2))),
        other => panic!("{other:?}"),
    }
    settle();
}

#[test]
fn a_drawing_no_frame_near_asks_for_goes() {
    let _turn = turn();
    let key = key("far");
    keep(key, &drawing());
    for _ in 0..NEAR {
        frame_starts();
    }
    assert!(
        matches!(find(key), Found::Kept(_)),
        "used at the last moment"
    );
    for _ in 0..=NEAR {
        frame_starts();
    }
    assert!(matches!(find(key), Found::New));
    settle();
}

#[test]
fn drawings_let_go_for_a_frame_are_not_kept_again_at_once() {
    let _turn = turn();
    let key = key("let go");
    keep(key, &drawing());
    assert!(let_go() > 0);
    // Asked for in every frame, it is drawn in each and not kept until the
    // frames that needed the room are past.
    for _ in 0..NEAR {
        assert!(matches!(find(key), Found::New));
        frame_starts();
    }
    assert!(matches!(find(key), Found::Again));
    settle();
}
