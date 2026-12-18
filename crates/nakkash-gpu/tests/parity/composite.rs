//! Compositing inside effects: the glow combined with its layer by every
//! operation, and the solid composite by every mode, in and out of a box.

use nakkash_raster::kurbo::{Affine, Point, Rect};
use nakkash_raster::{Accelerator, Effect, ParamValue};

use super::{effect_matches, gpu, pattern, space};

/// The glow's menu of operations (`GLOW_OPERATIONS`): 22 rows.
const GLOW_OPERATIONS: u8 = 22;

#[test]
fn a_glow_runs_on_the_gpu_by_every_operation_and_composite() {
    let Some(gpu) = gpu() else { return };
    for operation in 0..GLOW_OPERATIONS {
        for composite in 0..3 {
            let glow = Effect::new(
                "glow",
                &[
                    ("operation", ParamValue::Choice(operation)),
                    ("composite", ParamValue::Choice(composite)),
                ],
            )
            .expect("a glow");
            assert!(
                gpu.runs(&glow),
                "operation {operation}, composite {composite}"
            );
        }
    }
}

#[test]
fn glows_combine_by_every_operation_as_on_the_cpu() {
    let pixels = pattern(181, 117, 40);
    for operation in 0..GLOW_OPERATIONS {
        // With the original, and behind it.
        for composite in [0u8, 2] {
            let glow = Effect::new(
                "glow",
                &[
                    ("threshold", ParamValue::Number(0.3)),
                    ("radius", ParamValue::Number(14.0)),
                    ("intensity", ParamValue::Number(1.7)),
                    ("composite", ParamValue::Choice(composite)),
                    ("operation", ParamValue::Choice(operation)),
                ],
            )
            .expect("a glow");
            // The dissolve divides the light by its alpha and keeps a
            // pixel or not by a threshold, so it sharpens differences.
            let name = match operation {
                3 => "glow-dissolve",
                _ => "glow",
            };
            effect_matches(
                name,
                &format!("operation {operation} composite {composite}"),
                &glow,
                &pixels,
                &space(Affine::scale(1.1)),
            );
        }
    }
}

#[test]
fn solid_composites_match_by_every_mode() {
    let pixels = pattern(203, 129, 41);
    // A box the layer's transform keeps upright, one it turns, and none.
    let upright = space(Affine::translate((17.5, -9.0)) * Affine::scale_non_uniform(0.45, 0.3));
    let mut turned = space(Affine::rotate_about(0.35, Point::new(90.0, 60.0)) * Affine::scale(0.4));
    turned.bounds = Some(Rect::new(30.0, 25.0, 390.0, 260.0));
    let mut everywhere = space(Affine::IDENTITY);
    everywhere.bounds = None;
    for mode in 0..17u8 {
        for (name, space) in [
            ("upright", &upright),
            ("turned", &turned),
            ("everywhere", &everywhere),
        ] {
            let solid = Effect::new(
                "solid-composite",
                &[
                    ("source-opacity", ParamValue::Number(0.8)),
                    (
                        "color",
                        ParamValue::Color(nakkash_raster::Color::rgba(0.2, 0.7, 0.9, 1.0)),
                    ),
                    ("opacity", ParamValue::Number(0.65)),
                    ("mode", ParamValue::Choice(mode)),
                ],
            )
            .expect("a solid composite");
            effect_matches(
                "solid-composite",
                &format!("mode {mode} {name}"),
                &solid,
                &pixels,
                space,
            );
        }
    }
}

#[test]
fn composite_originals_match_by_every_mode_and_source() {
    use nakkash_raster::{COMPOSITE_MODES, Drawing, Space};
    use std::sync::Arc;

    let Some(gpu) = gpu() else { return };
    let curr = pattern(173, 109, 43);
    let orig = pattern(173, 109, 99);
    let held_orig = Arc::new(gpu.upload(&orig).expect("uploaded original"));

    for (mode_idx, &mode_name) in COMPOSITE_MODES.iter().enumerate() {
        for (rgb_only, alpha_label) in [(0u8, "rgb-only"), (1u8, "preserve-alpha")] {
            for opacity in [0.0f32, 0.55, 1.0] {
                let comp = Effect::new(
                    "composite-original",
                    &[
                        ("opacity", ParamValue::Number(opacity)),
                        ("mode", ParamValue::Choice(mode_idx as u8)),
                        ("rgb-only", ParamValue::Choice(rgb_only)),
                    ],
                )
                .expect("a composite-original");
                assert!(gpu.runs(&comp), "runs mode {mode_name}");

                let mut cpu_sp = space(Affine::IDENTITY);
                cpu_sp.original = Some(Drawing::Cpu(orig.clone()));
                let mut expected = curr.clone();
                comp.apply(&mut expected, &cpu_sp);

                // Drawing::Cpu original
                let mut held = gpu.upload(&curr).expect("uploaded curr");
                gpu.effect(&mut held, &comp, &cpu_sp).expect("ran cpu orig");
                let actual_cpu = gpu.download(&held).expect("downloaded");
                super::check(
                    "composite-original",
                    &format!("{mode_name} {alpha_label} op={opacity} cpu-orig"),
                    &expected,
                    &actual_cpu,
                );

                // Drawing::Held original (GPU chain)
                let mut held_sp = space(Affine::IDENTITY);
                held_sp.original = Some(Drawing::Held(Arc::clone(&held_orig)));
                let mut held = gpu.upload(&curr).expect("uploaded curr");
                gpu.effect(&mut held, &comp, &held_sp)
                    .expect("ran held orig");
                let actual_held = gpu.download(&held).expect("downloaded");
                super::check(
                    "composite-original",
                    &format!("{mode_name} {alpha_label} op={opacity} held-orig"),
                    &expected,
                    &actual_held,
                );
            }
        }
    }

    // `space.original = None` uses current pixels as original.
    let comp = Effect::new(
        "composite-original",
        &[
            ("opacity", ParamValue::Number(0.75)),
            ("mode", ParamValue::Choice(4)),
            ("rgb-only", ParamValue::Choice(0)),
        ],
    )
    .expect("a composite-original");
    let sp_none = Space::default();
    effect_matches("composite-original", "none-orig", &comp, &curr, &sp_none);
}
