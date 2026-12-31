//! A grid of boxes finds what looking at each of them finds.

use super::*;

/// A row of numbers from 0 to 1 that repeats itself, from `seed`.
fn numbers(mut seed: u64) -> impl FnMut() -> f64 {
    move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % 10_007) as f64 / 10_006.0
    }
}

fn boxes(count: usize, seed: u64) -> Vec<Rect> {
    let mut next = numbers(seed);
    (0..count)
        .map(|_| {
            let (x, y) = (next() * 300.0, next() * 80.0);
            Rect::new(x, y, x + next() * 12.0, y + next() * 30.0)
        })
        .collect()
}

/// How far `p` is from `b`.
fn far(b: Rect, p: [f64; 2]) -> f64 {
    let x = (b.x0 - p[0]).max(p[0] - b.x1).max(0.0);
    let y = (b.y0 - p[1]).max(p[1] - b.y1).max(0.0);
    x.hypot(y)
}

#[test]
fn the_nearest_box_is_found_from_inside_and_outside() {
    for count in [1, 2, 40, 700] {
        let boxes = boxes(count, 7 + count as u64);
        let cells = Cells::of(&boxes, false);
        let mut next = numbers(91);
        for _ in 0..400 {
            let p = [next() * 500.0 - 100.0, next() * 280.0 - 100.0];
            let mut near = f64::INFINITY;
            cells.around(p, |k| {
                near = near.min(far(boxes[k], p));
                near
            });
            let truth = boxes
                .iter()
                .map(|b| far(*b, p))
                .fold(f64::INFINITY, f64::min);
            assert_eq!(near, truth, "{count} boxes at {p:?}");
        }
    }
}

#[test]
fn every_box_that_holds_a_point_is_in_its_cell() {
    let boxes = boxes(300, 3);
    let mut next = numbers(5);
    for in_rows in [false, true] {
        let cells = Cells::of(&boxes, in_rows);
        for _ in 0..400 {
            let p = [next() * 320.0, next() * 110.0];
            let found = cells.at(p);
            assert!(found.is_sorted());
            for (k, b) in boxes.iter().enumerate() {
                let holds = far(*b, p) == 0.0;
                assert!(!holds || found.contains(&(k as u32)), "box {k} at {p:?}");
            }
        }
    }
}

#[test]
fn every_box_on_a_way_is_found_once() {
    let boxes = boxes(300, 11);
    let cells = Cells::of(&boxes, false);
    let mut next = numbers(17);
    let mut found = Vec::new();
    for _ in 0..200 {
        let mut end = || [next() * 400.0 - 50.0, next() * 180.0 - 50.0];
        let (a, b) = (end(), end());
        cells.along(a, b, &mut found);
        assert!(found.windows(2).all(|two| two[0] < two[1]));
        for step in 0..=500 {
            let share = f64::from(step) / 500.0;
            let p = [a[0] + share * (b[0] - a[0]), a[1] + share * (b[1] - a[1])];
            for (k, _) in boxes.iter().enumerate().filter(|(_, b)| far(**b, p) == 0.0) {
                assert!(found.contains(&(k as u32)), "box {k} from {a:?} to {b:?}");
            }
        }
    }
}

#[test]
fn a_grid_of_nothing_holds_nothing() {
    let cells = Cells::of(&[], false);
    assert!(cells.at([3.0, 4.0]).is_empty());
    cells.around([3.0, 4.0], |_| unreachable!());
}
