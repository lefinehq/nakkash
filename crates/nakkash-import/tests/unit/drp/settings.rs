//! Unit tests for `src/drp/settings.rs`, on messages written by hand.

use pretty_assertions::assert_eq;
use proptest::prelude::*;

use super::super::test_support::{Set, filters, plain};
use super::*;

const LEFT: Left = Left {
    bytes: 1 << 20,
    values: 0,
};

fn settings(of: &[(u64, &[(u64, Set<'_>)])]) -> Settings {
    read(&plain(&filters(of)), &mut { LEFT }).expect("reads")
}

#[test]
fn what_is_known_is_read_and_what_is_usual_says_nothing() {
    let read = settings(&[
        (2, &[(0, Set::Choice(5)), (1, Set::Usual)]),
        (
            4,
            &[
                (40, Set::Real(0.25)),
                (41, Set::Real(-0.5)),
                (42, Set::Real(2.0)),
                (43, Set::Real(3.0)),
                (44, Set::Usual),
            ],
        ),
        (6, &[(55, Set::Real(0.37))]),
    ]);
    assert_eq!(
        read,
        Settings {
            zoom: [2.0, 3.0],
            position: [0.25, -0.5],
            crop: [0.0, 0.0, 0.37, 0.0],
            composite: 5,
            ..Settings::default()
        }
    );
    let read = settings(&[
        (2, &[(1, Set::Real(40.0))]),
        (
            4,
            &[
                (44, Set::Switch(false)),
                (45, Set::Real(0.2)),
                (46, Set::Real(-0.3)),
                (47, Set::Real(30.0)),
                (48, Set::Pair([0.1, -0.2])),
                (50, Set::Switch(true)),
            ],
        ),
        (
            6,
            &[
                (54, Set::Real(0.1)),
                (56, Set::Real(0.2)),
                (57, Set::Real(0.3)),
                (58, Set::Real(-20.0)),
            ],
        ),
        (44, &[(92, Set::Choice(3))]),
        (72, &[(137, Set::Real(4.0)), (138, Set::Real(6.0))]),
    ]);
    assert_eq!(
        read,
        Settings {
            opacity: 0.4,
            lean: [-0.3, 0.2],
            rotation: 30.0,
            anchor: [0.1, -0.2],
            flip: [true, false],
            crop: [0.1, 0.2, 0.0, 0.3],
            softness: -20.0,
            scaling: Scaling::Fill,
            fades: [4.0, 6.0],
            ..Settings::default()
        }
    );
    assert_eq!(settings(&[]), Settings::default());
}

#[test]
fn what_is_not_known_is_named_with_its_value() {
    let read = settings(&[
        (2, &[(1, Set::Real(150.0))]),
        (4, &[(40, Set::Keys), (42, Set::Real(-1.0))]),
        (6, &[(55, Set::Real(7.0))]),
        (44, &[(92, Set::Choice(9))]),
        (50, &[(109, Set::Plugin("com.maker.fx.Blur"))]),
        (148, &[(5, Set::Text("Shake"))]),
        (72, &[(137, Set::Text("x"))]),
    ]);
    let left_out = std::mem::take(&mut { read.clone() }.left_out);
    assert_eq!(
        left_out,
        [
            "the parameter 1 of how it is composited, 150",
            "the parameter 40 of its transform, which is keyed",
            "the parameter 42 of its transform, -1",
            "the parameter 55 of its crop, 7",
            "the parameter 92 of the setting 44, choice 9",
            "the effect `Blur`",
            "the effect `Shake`",
            "the parameter 137 of the setting 72, `x`",
        ]
    );
    let left_out = Vec::new();
    assert_eq!(Settings { left_out, ..read }, Settings::default());
}

#[test]
fn a_clip_with_very_many_names_so_many() {
    let many: Vec<(u64, Set<'_>)> = (0..150).map(|at| (at, Set::Real(1.0))).collect();
    let left_out = settings(&[(99, &many)]).left_out;
    assert_eq!(left_out.len(), 101);
    assert_eq!(left_out[100], "50 more settings");
}

#[test]
fn what_is_no_message_is_damaged() {
    let damaged = Err(Unread::Damaged(
        "its settings are no message of fields".to_owned(),
    ));
    assert_eq!(read(&plain(&[0x0B]), &mut { LEFT }), damaged);
    assert_eq!(read(&plain(&[0x08, 1]), &mut { LEFT }), damaged);
    assert_eq!(read(&plain(&[0x0A, 1, 0x0B]), &mut { LEFT }), damaged);
}

#[test]
fn a_transition_says_its_kind_and_what_is_changed_of_it() {
    let read = |of: &[(u64, &[(u64, Set<'_>)])]| {
        passing(&plain(&filters(of)), &mut { LEFT }).expect("reads")
    };
    assert_eq!(read(&[(24, &[(1, Set::Usual)])]), (Some(24), Vec::new()));
    assert_eq!(
        read(&[(24, &[(7, Set::Real(45.0)), (139, Set::Keys)])]),
        (
            Some(24),
            vec![
                "the parameter 7 of the transition, 45".to_owned(),
                "the parameter 139 of the transition, which is keyed".to_owned(),
            ]
        )
    );
    assert_eq!(read(&[]), (None, Vec::new()));
}

proptest! {
    #[test]
    fn any_change_ends(at in 0_usize..80, byte: u8) {
        let mut bytes = plain(&filters(&[
            (4, &[(40, Set::Real(0.25)), (41, Set::Keys)]),
            (50, &[(109, Set::Plugin("a.b"))]),
        ]));
        if let Some(place) = bytes.get_mut(at) {
            *place = byte;
        }
        if let Ok(read) = read(&bytes, &mut { LEFT }) {
            prop_assert!(read.zoom.iter().all(|zoom| zoom.is_finite() && *zoom > 0.0));
            prop_assert!(read.position.iter().all(|at| at.is_finite()));
            prop_assert!(read.crop.iter().all(|cut| (0.0..=1.0).contains(cut)));
        }
    }
}
