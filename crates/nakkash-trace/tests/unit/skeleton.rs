//! Unit tests for `src/skeleton.rs`: thinning, the graph, pruning.

use super::*;

/// The skeleton graph of a mask drawn by `inside`.
fn graph_of_mask(
    width: usize,
    height: usize,
    inside: impl Fn(f64, f64) -> bool,
) -> (Grid<bool>, Graph) {
    let mask = Grid::from_fn(width, height, |x, y| inside(x as f64 + 0.5, y as f64 + 0.5));
    let depth = nearest(&mask.map(|is| !is)).distance_squared;
    let graph = graph_of(&mask, &depth);
    (mask, graph)
}

fn live(graph: &Graph) -> Vec<&Edge> {
    graph.edges.iter().filter(|e| e.alive).collect()
}

#[test]
fn a_band_thins_to_one_line_along_its_middle() {
    let (_, graph) = graph_of_mask(60, 20, |x, y| {
        (5.0..55.0).contains(&x) && (7.0..12.0).contains(&y)
    });
    let edges = live(&graph);
    assert_eq!(edges.len(), 1, "{edges:?}");
    assert!(
        edges[0].pixels.iter().all(|p| p[1] == 9),
        "{:?}",
        edges[0].pixels
    );
    assert!(edges[0].pixels.len() >= 40, "it runs most of the band");
}

#[test]
fn a_cross_has_one_junction_of_four() {
    let (mask, graph) = graph_of_mask(41, 41, |x, y| {
        (x - 20.5).abs() < 2.0 || (y - 20.5).abs() < 2.0
    });
    let edges = live(&graph);
    assert_eq!(edges.len(), 4, "{edges:?}");
    let junctions = junctions(&mask);
    assert_eq!(junctions.len(), 1, "{junctions:?}");
    assert!((junctions[0][0] - 20.5).abs() <= 1.0 && (junctions[0][1] - 20.5).abs() <= 1.0);
}

#[test]
fn a_ring_stays_a_ring() {
    let (_, graph) = graph_of_mask(40, 40, |x, y| {
        let r = (x - 20.0).hypot(y - 20.0);
        (10.0..13.0).contains(&r)
    });
    let edges = live(&graph);
    assert_eq!(edges.len(), 1, "{edges:?}");
    assert_eq!(edges[0].from, NONE, "a ring has no node");
}

#[test]
fn a_bump_leaves_no_spur() {
    let (_, graph) = graph_of_mask(60, 20, |x, y| {
        let band = (5.0..55.0).contains(&x) && (7.0..12.0).contains(&y);
        let bump = (30.0..31.0).contains(&x) && (12.0..13.0).contains(&y);
        band || bump
    });
    // The spur goes; the line runs on through where it was.
    let degree = degrees(&graph);
    assert!(degree.iter().all(|d| *d <= 2), "{degree:?}");
    assert!(
        live(&graph)
            .iter()
            .all(|e| e.pixels.iter().all(|p| (8..=10).contains(&p[1])))
    );
}

#[test]
fn a_simple_pixel_has_one_piece_around_it() {
    // A line through: removing the middle splits it.
    let line = [true, false, false, false, true, false, false, false];
    assert_eq!(yokoi(&line), 2);
    // An end of a line.
    let end = [true, false, false, false, false, false, false, false];
    assert_eq!(yokoi(&end), 1);
}
