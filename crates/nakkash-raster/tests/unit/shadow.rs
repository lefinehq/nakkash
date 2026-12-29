//! Unit tests for `src/shadow.rs`: what stands between a spot light and a
//! point, how soft its shadow is there, and a surface's own ([D488]).
//!
//! [D488]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D488-a-spot-light-casts-shadows.md

use super::*;
use crate::shade::light_index;
use rstest::rstest;

/// A spot light 1000 px before the plane `z = 0`, which sees 2000 px of it
/// each way.
fn light(softness: f64) -> Light {
    Light {
        kind: light_index("spot").unwrap(),
        falloff: 0,
        color: [1.0; 3],
        intensity: 1.0,
        position: [0.0, 0.0, -1000.0],
        direction: [0.0, 0.0, 1.0],
        radius: 100.0,
        cone: 80.0,
        cone_feather: 0.0,
        cone_spill: 5.0,
        shadow: 1.0,
        shadow_softness: softness,
        shadow_bias: 1.0,
    }
}

/// A caster of `form` whose origin is at `at`.
fn caster(form: Form, at: Vec3) -> Caster {
    let mut from_world = [[0.0; 4]; 4];
    for (k, column) in from_world.iter_mut().enumerate().take(3) {
        column[k] = 1.0;
    }
    from_world[3] = [-at[0], -at[1], -at[2], 1.0];
    Caster {
        from_world,
        form,
        opacity: 1.0,
    }
}

/// A box of 200 px halfway to the light, whose shadow is 400 px wide.
fn card() -> Caster {
    let form = Form::Sheet {
        size: [200.0; 2],
        corner: 0.0,
    };
    caster(form, [-100.0, -100.0, -500.0])
}

/// How dark it is at `(x, y)` of the plane.
fn at(light: &Light, casters: &[Caster], x: f64, y: f64) -> f64 {
    let receiver = Receiver {
        point: [x, y, 0.0],
        normal: [0.0, 0.0, -1.0],
        own: None,
    };
    dark(light, casters, &receiver)
}

#[rstest]
#[case::under_it(0.0, 0.0, 1.0)]
#[case::just_in(199.0, -199.0, 1.0)]
#[case::just_out(201.0, 0.0, 0.0)]
#[case::far_out(600.0, 0.0, 0.0)]
fn a_hard_shadow_ends_where_the_ray_past_the_edge_falls(
    #[case] x: f64,
    #[case] y: f64,
    #[case] expected: f64,
) {
    assert_eq!(at(&light(0.0), &[card()], x, y), expected);
}

#[test]
fn a_soft_edge_is_as_wide_as_its_share_of_the_lights_view() {
    // A tenth of 2000 px: from 100 px in to 100 px out.
    let light = light(0.1);
    let near = |x: f64, dark: f64| {
        let is = at(&light, &[card()], x, 0.0);
        assert!((is - dark).abs() < 0.02, "{is} is not {dark} at {x}");
    };
    near(99.0, 1.0);
    near(200.0, 0.25);
    near(250.0, 0.0625);
    near(301.0, 0.0);
}

#[test]
fn what_is_behind_the_point_or_is_its_own_casts_nothing_on_it() {
    let light = light(0.0);
    let behind = Caster {
        from_world: caster(
            Form::Sheet {
                size: [200.0; 2],
                corner: 0.0,
            },
            [-100.0, -100.0, 50.0],
        )
        .from_world,
        ..card()
    };
    assert_eq!(at(&light, &[behind], 0.0, 0.0), 0.0);
    let own = Receiver {
        point: [0.0, 0.0, -500.0],
        normal: [0.0, 0.0, -1.0],
        own: Some(0),
    };
    assert_eq!(dark(&light, &[card()], &own), 0.0);
}

#[test]
fn a_see_through_caster_keeps_as_much_light_as_it_is_opaque() {
    let glass = Caster {
        opacity: 0.5,
        ..card()
    };
    let light = light(0.01);
    assert_eq!(at(&light, std::slice::from_ref(&glass), 0.0, 0.0), 0.5);
    assert_eq!(at(&light, &[glass.clone(), glass], 0.0, 0.0), 0.75);
}

#[test]
fn a_ball_darkens_its_far_side_and_not_the_one_the_light_meets() {
    let ball = |sweep| {
        caster(
            Form::Ball {
                radius: 100.0,
                sweep,
            },
            [0.0; 3],
        )
    };
    let on = |z: f64| Receiver {
        point: [0.0, 0.0, z],
        normal: [0.0, 0.0, z / 100.0],
        own: Some(0),
    };
    let light = light(0.0);
    assert_eq!(dark(&light, &[ball(None)], &on(-100.0)), 0.0);
    assert_eq!(dark(&light, &[ball(None)], &on(100.0)), 1.0);
    // The half that faces the light taken away, it shines in.
    let back = ball(Sweep::of(180.0, 360.0));
    assert_eq!(dark(&light, &[back], &on(100.0)), 0.0);
}

#[test]
fn a_leaning_surface_darkens_itself_where_its_bias_is_small() {
    let leaning = Receiver {
        point: [0.0; 3],
        normal: [0.6, 0.0, -0.8],
        own: None,
    };
    let own = |bias: f64| {
        let light = Light {
            shadow_bias: bias,
            ..light(0.02)
        };
        dark(&light, &[card_far()], &leaning)
    };
    assert_eq!(own(1.0), 0.0);
    // Let off by nothing, half of the square is nearer to the light.
    assert!((own(0.0) - 0.25).abs() < 1e-9, "{}", own(0.0));
    // By a quarter of the soft edge, a quarter of it.
    assert!((own(0.005) - 0.0625).abs() < 1e-9, "{}", own(0.005));
}

/// A card that is nowhere near.
fn card_far() -> Caster {
    let form = Form::Sheet {
        size: [1.0; 2],
        corner: 0.0,
    };
    caster(form, [900.0, 900.0, -10.0])
}

#[rstest]
#[case([1.0, 1.0], 0.0)]
#[case([1.0, 0.4], 0.3)]
#[case([-0.2, 0.9], 0.8)]
#[case([1.0, 1.0], 1.5)]
#[case([1.0, 0.0], 0.5)]
fn how_much_of_a_square_is_nearer_is_its_area(#[case] slope: [f64; 2], #[case] let_off: f64) {
    const SIDE: usize = 400;
    let place = |k: usize| (k as f64 + 0.5) / SIDE as f64 * 2.0 - 1.0;
    let steep = slope[0].abs().max(slope[1].abs()) * let_off;
    let count = (0..SIDE * SIDE)
        .filter(|k| slope[0] * place(k % SIDE) + slope[1] * place(k / SIDE) > steep)
        .count();
    let counted = count as f64 / (SIDE * SIDE) as f64;
    let share = nearer(slope, 1.0, let_off);
    assert!((share - counted).abs() < 5e-3, "{share} is not {counted}");
}
