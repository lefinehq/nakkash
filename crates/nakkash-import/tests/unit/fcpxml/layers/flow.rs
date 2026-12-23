//! Unit tests for `src/fcpxml/layers/flow.rs`: one clock read through
//! another.

use pretty_assertions::assert_eq;

use super::*;
use crate::model::LayerKind;

fn points(points: &[[f64; 2]]) -> Vec<TimePoint> {
    points
        .iter()
        .map(|&[time, value]| TimePoint {
            time,
            value,
            smooth: false,
        })
        .collect()
}

#[test]
fn points_on_one_line_are_one_speed() {
    let flow = Flow::from(10.0, 2.0).retimed(&points(&[[0.0, 5.0], [1.0, 4.0], [3.0, 2.0]]));
    assert_eq!(
        flow,
        Flow::Even {
            at: 8.0,
            shows: 5.0,
            rate: -1.0
        }
    );
    assert_eq!(flow.at(10.0), 3.0);
    assert_eq!(
        flow.over(Span {
            start: 9.0,
            end: 11.0
        }),
        [2.0, 4.0]
    );
}

#[test]
fn a_speed_goes_on_past_the_last_point() {
    let flow = Flow::from(0.0, 0.0).retimed(&points(&[[0.0, 0.0], [1.0, 1.0], [2.0, 5.0]]));
    let at = [-1.0, 0.5, 1.5, 2.0, 3.0].map(|time| flow.at(time));
    assert_eq!(at, [-1.0, 0.5, 3.0, 5.0, 9.0]);
    assert_eq!(
        flow.over(Span {
            start: 0.5,
            end: 1.5
        }),
        [0.5, 3.0]
    );
}

/// One point, two at one time, or none say nothing of a speed.
#[test]
fn points_that_are_no_speed_leave_the_clock_as_it_is() {
    let own = Flow::from(1.0, 2.0);
    for stated in [&[][..], &[[0.0, 5.0]], &[[1.0, 5.0], [1.0, 7.0]]] {
        assert_eq!(own.clone().retimed(&points(stated)), own);
    }
}

#[test]
fn a_held_frame_is_held_by_its_keys() {
    let mut layer = Layer::new(
        1,
        "held",
        LayerKind::Av,
        Span {
            start: 1.0,
            end: 3.0,
        },
    );
    let flow = Flow::from(1.0, 0.0).retimed(&points(&[[0.0, 4.0], [9.0, 4.0]]));
    flow.drive(&mut layer);
    let Some(Child::Property(remap)) = layer.properties.children.first() else {
        panic!("{layer:?}");
    };
    let Stream::Animated(keys) = &remap.value else {
        panic!("{remap:?}");
    };
    let keys: Vec<_> = keys
        .iter()
        .map(|key| (key.time, key.value.clone()))
        .collect();
    assert_eq!(keys, [(1.0, Value::Number(4.0)), (3.0, Value::Number(4.0))]);
}
