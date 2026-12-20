//! Unit tests for `src/map/hue.rs`.

use pretty_assertions::assert_eq;

use super::*;

/// The bounds of the six colour ranges `.aep` projects start every
/// Hue/Saturation effect with: reds, yellows, greens, cyans, blues and
/// magentas.
const BOUNDS: [[i32; 4]; 6] = [
    [315, 345, 15, 45],
    [15, 45, 75, 105],
    [75, 105, 135, 165],
    [135, 165, 195, 225],
    [195, 225, 255, 285],
    [255, 285, 315, 345],
];

/// Channel range data with `master` (hue, saturation, lightness) and each
/// range's own three numbers from `ranges`.
pub(crate) fn data(master: [i32; 3], ranges: [[i32; 3]; 6]) -> Vec<u8> {
    let mut numbers = master.to_vec();
    for (bounds, own) in BOUNDS.iter().zip(ranges) {
        numbers.extend(bounds);
        numbers.extend(own);
    }
    numbers.iter().flat_map(|n| n.to_be_bytes()).collect()
}

#[test]
fn reads_the_master_with_its_whole_turns() {
    // m760's `HUE` layer: two turns and 19°, as the project keeps it.
    let read = read(&data([739, 0, 0], [[0; 3]; 6])).unwrap();
    assert_eq!(
        read,
        Channels {
            master: [739.0, 0.0, 0.0],
            ranges_change: false
        }
    );
}

#[test]
fn reads_negative_saturation_and_lightness() {
    let read = read(&data([-113, -58, 2], [[0; 3]; 6])).unwrap();
    assert_eq!(read.master, [-113.0, -58.0, 2.0]);
}

#[test]
fn the_data_is_180_bytes_of_45_numbers() {
    assert_eq!(data([0; 3], [[0; 3]; 6]).len(), 180);
    assert_eq!(NUMBERS, 45);
}

#[test]
fn a_range_of_its_own_is_told_apart_from_the_master() {
    let mut ranges = [[0; 3]; 6];
    ranges[4] = [30, 0, 0];
    let read = read(&data([0, 0, 0], ranges)).unwrap();
    assert_eq!(read.master, [0.0, 0.0, 0.0]);
    assert!(read.ranges_change);
}

#[test]
fn data_laid_out_otherwise_reads_as_nothing() {
    let whole = data([10, 0, 0], [[0; 3]; 6]);
    assert_eq!(read(&whole[..whole.len() - 4]), None);
    assert_eq!(read(&[whole.clone(), vec![0; 4]].concat()), None);
    // A range bound past two turns is not a hue the panel sets.
    let mut stray = whole.clone();
    stray[12..16].copy_from_slice(&5000_i32.to_be_bytes());
    assert_eq!(read(&stray), None);
}

#[test]
fn only_data_values_are_read() {
    assert_eq!(read_value(&Value::Number(20.0)), None);
    assert_eq!(
        read_value(&Value::Data(data([20, 0, 0], [[0; 3]; 6]))).map(|c| c.master),
        Some([20.0, 0.0, 0.0])
    );
}

#[test]
fn the_master_rows_write_degrees_and_percent() {
    let targets: Vec<_> = MASTER
        .iter()
        .map(|row| match row.to {
            To::Prop(target) => (target, row.convert),
            _ => unreachable!("the master rows write props"),
        })
        .collect();
    assert_eq!(
        targets,
        [
            ("hue", Convert::Number),
            ("saturation", Convert::Percent),
            ("lightness", Convert::Percent)
        ]
    );
}
