//! Unit tests for `src/light.rs`.

use vello_cpu::kurbo::Affine;

use super::*;
use crate::style::Color;

use ParamValue::Number;

const ONE: Space = Space {
    transform: Affine::IDENTITY,
    bounds: None,
    input: None,
    time: 0.0,
    sound: None,
    outline: None,
    outlines: Vec::new(),
    totals: Vec::new(),
    original: None,
};

/// A 40 by 40 grid with an opaque mid-grey square from 10 to 30.
fn square() -> Pixels {
    let mut pixels = Pixels::transparent(40, 40);
    for (i, p) in pixels.data_mut().iter_mut().enumerate() {
        let (x, y) = (i % 40, i / 40);
        if (10..30).contains(&x) && (10..30).contains(&y) {
            *p = [0.5, 0.5, 0.5, 1.0];
        }
    }
    pixels
}

/// The values of a bevel `thickness` px thick lit from `angle` degrees.
fn bevel_of(thickness: f32, angle: f32, intensity: f32) -> [ParamValue; 4] {
    [
        Number(thickness),
        Number(angle),
        ParamValue::Color(Color::rgba(1.0, 1.0, 1.0, 1.0)),
        Number(intensity),
    ]
}

#[test]
fn depth_runs_in_from_the_outline() {
    let depth = depth(&square());
    let at = |x: usize, y: usize| depth[y * 40 + x];
    assert_eq!(at(5, 5), 0.0);
    assert!((at(10, 20) - 0.5).abs() < 1e-9);
    assert!((at(13, 20) - 3.5).abs() < 1e-9);
    // The corner is as far from both sides as its nearest.
    assert!((at(12, 12) - 2.5).abs() < 1e-9);
}

#[test]
fn a_bevel_lights_the_slope_facing_the_light_and_shades_the_other() {
    // Light from straight up: the top slope brightens, the bottom one
    // darkens, the flat middle and the sides keep their grey.
    let mut pixels = square();
    bevel(&mut pixels, &bevel_of(4.0, 0.0, 1.0), &ONE);
    let grey = |x: i64, y: i64| pixels.get(x, y)[0];
    assert!(grey(20, 11) > 0.9, "{}", grey(20, 11));
    assert!(grey(20, 28) < 0.1, "{}", grey(20, 28));
    assert_eq!(grey(20, 20), 0.5);
    assert!((grey(11, 20) - 0.5).abs() < 1e-6, "{}", grey(11, 20));
    assert_eq!(pixels.get(20, 11)[3], 1.0);
    assert_eq!(pixels.get(5, 5), [0.0; 4]);
}

#[test]
fn a_bevel_without_intensity_or_thickness_changes_nothing() {
    for values in [bevel_of(4.0, 0.0, 0.0), bevel_of(0.0, 0.0, 1.0)] {
        let mut pixels = square();
        bevel(&mut pixels, &values, &ONE);
        assert_eq!(pixels, square());
    }
}

/// The values of a blob softened by `softness`, cut at `cut` percent, lit
/// from `direction` degrees at `height` percent, with `ambient`, `diffuse`
/// and `specular` percent, of the blob layer's alpha.
fn blob_of(
    softness: f32,
    cut: f32,
    direction: f32,
    height: f32,
    shading: [f32; 3],
) -> Vec<ParamValue> {
    vec![
        Number(softness),
        Number(cut),
        Number(100.0),
        ParamValue::Color(Color::rgba(1.0, 1.0, 1.0, 1.0)),
        Number(direction),
        Number(height),
        Number(shading[0]),
        Number(shading[1]),
        Number(shading[2]),
        Number(0.025),
        Number(100.0),
        ParamValue::Choice(0),
    ]
}

/// A 40 by 40 grid filled with an opaque mid-grey.
fn grey() -> Pixels {
    Pixels::made(40, 40, |_| [0.5, 0.5, 0.5, 1.0])
}

/// `space` reading `blob` as its blob layer.
fn reading(blob: Pixels) -> Space {
    Space {
        input: Some(crate::effect::Input::new(blob, None)),
        ..ONE
    }
}

#[test]
fn a_flat_blob_lit_from_straight_above_takes_ambient_and_diffuse() {
    // A blob layer opaque everywhere is flat: its surface faces the light
    // squarely, and with no highlight each colour is ambient plus diffuse
    // of itself.
    let mut pixels = grey();
    let space = reading(Pixels::made(40, 40, |_| [1.0; 4]));
    blob(
        &mut pixels,
        &blob_of(4.0, 25.0, 0.0, 90.0, [60.0, 30.0, 0.0]),
        &space,
    );
    let p = pixels.get(20, 20);
    let lit = 0.5 * (BLOB_AMBIENT_PER_PERCENT * 60.0 + 0.3);
    assert!((p[0] - lit).abs() < 1e-4, "{p:?} against {lit}");
    assert_eq!(p[3], 1.0);
}

#[test]
fn a_blob_cuts_the_layer_where_its_softened_level_falls_below_the_cut() {
    // The blob layer is the square: far from it the layer is cut away, in
    // its middle it is kept, and where the softened level crosses the cut
    // the outline is smoothed across a px.
    let mut pixels = grey();
    blob(
        &mut pixels,
        &blob_of(4.0, 30.0, 0.0, 90.0, [100.0, 0.0, 0.0]),
        &reading(square()),
    );
    assert_eq!(pixels.get(2, 20)[3], 0.0);
    assert_eq!(pixels.get(20, 20)[3], 1.0);
    let edge: Vec<f32> = (6..12).map(|x| pixels.get(x, 20)[3]).collect();
    assert!(edge.iter().any(|&a| a > 0.0 && a < 1.0), "{edge:?}");
    assert!(edge.windows(2).all(|w| w[0] <= w[1]), "{edge:?}");
}

#[test]
fn a_blobs_slope_facing_the_light_is_brighter_than_the_one_facing_away() {
    // Light from straight up and low: the blob's top slope faces it, its
    // bottom slope faces away and keeps only the ambient part.
    let mut pixels = grey();
    blob(
        &mut pixels,
        &blob_of(8.0, 10.0, 0.0, 20.0, [50.0, 100.0, 0.0]),
        &reading(square()),
    );
    let (top, bottom) = (pixels.get(20, 10)[0], pixels.get(20, 29)[0]);
    assert!(top > bottom + 0.1, "{top} against {bottom}");
    let unlit = 0.5 * BLOB_AMBIENT_PER_PERCENT * 50.0;
    assert!((bottom - unlit).abs() < 0.02, "{bottom} against {unlit}");
}

#[test]
fn a_blobs_highlight_is_the_lights_colour_without_metal_and_the_layers_with_it() {
    // Straight above the flat blob the mirror direction is the surface's:
    // the whole highlight is added, white without metal, grey with it.
    let space = reading(Pixels::made(40, 40, |_| [1.0; 4]));
    let mut values = blob_of(4.0, 25.0, 0.0, 90.0, [0.0, 0.0, 50.0]);
    values[10] = Number(0.0);
    let mut plastic = grey();
    blob(&mut plastic, &values, &space);
    values[10] = Number(100.0);
    let mut metal = grey();
    blob(&mut metal, &values, &space);
    assert!(
        (plastic.get(20, 20)[0] - 0.5).abs() < 1e-4,
        "{:?}",
        plastic.get(20, 20)
    );
    assert!(
        (metal.get(20, 20)[0] - 0.25).abs() < 1e-4,
        "{:?}",
        metal.get(20, 20)
    );
}

#[test]
fn a_blob_without_a_blob_layer_reads_its_own_drawing() {
    // The square softened by its own alpha: the corners of the grid stay
    // clear and the square's middle is kept.
    let mut pixels = square();
    blob(
        &mut pixels,
        &blob_of(4.0, 25.0, 0.0, 90.0, [200.0, 0.0, 0.0]),
        &ONE,
    );
    assert_eq!(pixels.get(0, 0)[3], 0.0);
    assert_eq!(pixels.get(20, 20)[3], 1.0);
    assert!((pixels.get(20, 20)[0] - 0.5).abs() < 1e-4);
}
