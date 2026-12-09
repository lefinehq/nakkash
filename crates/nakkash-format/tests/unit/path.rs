//! Unit tests for `src/path.rs`.

use super::*;
use crate::Kind;
use proptest::prelude::*;
use rstest::rstest;

fn vertex(point: [f64; 2], arriving: [f64; 2], leaving: [f64; 2]) -> Vertex {
    Vertex {
        point,
        arriving,
        leaving,
    }
}

fn corner(x: f64, y: f64) -> Vertex {
    vertex([x, y], [0.0; 2], [0.0; 2])
}

#[test]
fn lines_make_corner_vertices() {
    let path: Path = "M0,0 L10,0 L10,10".parse().unwrap();
    assert!(!path.closed());
    assert_eq!(
        path.vertices().collect::<Vec<_>>(),
        [corner(0.0, 0.0), corner(10.0, 0.0), corner(10.0, 10.0)]
    );
}

#[test]
fn a_cubic_sets_the_handles_either_side_of_it() {
    let path: Path = "M0,0 C5,0 10,5 10,10".parse().unwrap();
    assert_eq!(
        path.vertices().collect::<Vec<_>>(),
        [
            vertex([0.0, 0.0], [0.0; 2], [5.0, 0.0]),
            vertex([10.0, 10.0], [0.0, -5.0], [0.0; 2]),
        ]
    );
}

#[test]
fn a_closed_path_back_at_its_start_joins_its_last_vertex_to_the_first() {
    let path: Path = "M0,0 C5,0 10,5 10,10 C10,5 5,0 0,0 Z".parse().unwrap();
    assert!(path.closed());
    assert_eq!(path.len(), 2);
    let first = path.vertices().next().unwrap();
    assert_eq!(first.arriving, [5.0, 0.0]);
}

#[test]
fn a_closed_path_that_ends_elsewhere_keeps_every_vertex() {
    let path: Path = "M0,0 L10,0 L10,10 Z".parse().unwrap();
    assert!(path.closed());
    assert_eq!(path.len(), 3);
}

#[test]
fn spaces_or_commas_separate_coordinates() {
    let a: Path = "M 0 0 L 10 0 C 1 2 3 4 5 6".parse().unwrap();
    let b: Path = "M0,0 L10,0 C1,2 3,4 5,6".parse().unwrap();
    assert_eq!(a, b);
}

#[test]
fn writing_gives_cubics_that_read_back_the_same() {
    for text in [
        "M0,0 L10,0 L10,10",
        "M0,0 C5,0 10,5 10,10 C10,5 5,0 0,0 Z",
        "M0,0 L10,0 L10,10 Z",
        "M3.5,-2",
    ] {
        let path: Path = text.parse().unwrap();
        let written = path.to_string();
        assert_eq!(
            written.parse::<Path>().unwrap(),
            path,
            "{text} -> {written}"
        );
    }
    let square: Path = "M0,0 L10,0 L10,10 Z".parse().unwrap();
    assert_eq!(
        square.to_string(),
        "M0,0 C0,0 10,0 10,0 C10,0 10,10 10,10 C10,10 0,0 0,0 Z"
    );
}

#[test]
fn an_empty_path_writes_nothing_and_reads_back() {
    let path = Path::new(false, []);
    assert!(path.is_empty());
    assert_eq!(path.to_string(), "");
    // As SVG's empty path data: the path with no vertex.
    for text in ["", "  "] {
        assert_eq!(text.parse::<Path>().unwrap(), Path::EMPTY, "{text:?}");
    }
}

#[test]
fn components_hold_six_numbers_per_vertex() {
    let path = Path::new(true, [vertex([1.0, 2.0], [3.0, 4.0], [5.0, 6.0])]);
    assert_eq!(path.components(), [1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
    let moved = path.with_components(&[0.0; 6]);
    assert!(moved.closed());
    assert_eq!(moved.vertices().next().unwrap(), corner(0.0, 0.0));
}

#[test]
#[should_panic(expected = "six numbers per vertex")]
fn with_components_rejects_a_different_count() {
    Path::new(false, [corner(0.0, 0.0)]).with_components(&[0.0; 12]);
}

#[test]
fn errors_say_what_went_wrong() {
    for (text, says) in [
        ("L0,0", "must start with `M x,y`"),
        ("M0", "must start with `M x,y`"),
        ("M0,0 Q1,1 2,2", "a command other than"),
        ("M0,0 L1", "without its points"),
        ("M0,0 C1,1 2,2", "without its points"),
        ("M0,0 Z L1,1", "a command other than"),
    ] {
        let error = text.parse::<Path>().unwrap_err();
        assert_eq!(error.kind, Kind::Syntax, "{text}");
        assert!(error.message.contains(says), "{text}: {}", error.message);
        assert_eq!(error.expected.as_deref(), Some(PATH_FORM));
    }
}

fn coordinate() -> impl Strategy<Value = f64> {
    (-10_000i32..10_000).prop_map(|n| f64::from(n) / 4.0)
}

fn any_vertex() -> impl Strategy<Value = Vertex> {
    prop::array::uniform6(coordinate())
        .prop_map(|n| vertex([n[0], n[1]], [n[2], n[3]], [n[4], n[5]]))
}

proptest! {
    #[test]
    fn reading_never_panics(text in "\\PC{0,40}") {
        let _ = text.parse::<Path>();
    }

    #[test]
    fn reading_command_soup_never_panics(text in "[MLCZ0-9., -]{0,40}") {
        let _ = text.parse::<Path>();
    }

    #[test]
    fn any_open_path_round_trips(vertices in prop::collection::vec(any_vertex(), 0..6)) {
        // An open path's first arriving and last leaving handle draw nothing,
        // so they are not written.
        let mut vertices = vertices;
        if let Some(first) = vertices.first_mut() {
            first.arriving = [0.0; 2];
        }
        if let Some(last) = vertices.last_mut() {
            last.leaving = [0.0; 2];
        }
        let path = Path::new(false, vertices);
        prop_assert_eq!(path.to_string().parse::<Path>().unwrap(), path);
    }

    #[test]
    fn any_closed_path_round_trips(vertices in prop::collection::vec(any_vertex(), 2..6)) {
        let path = Path::new(true, vertices);
        prop_assert_eq!(path.to_string().parse::<Path>().unwrap(), path);
    }
}

/// The numbers of `path`'s vertices, point and handles, for comparing.
fn numbers(path: &Path) -> Vec<Vertex> {
    path.vertices().collect()
}

#[test]
fn a_closed_path_gains_a_closing_vertex_at_the_start() {
    let path: Path = "M0,0 C5,0 10,5 10,10 C10,5 5,0 0,0 Z".parse().unwrap();
    let lined = path.with_vertices(3);
    assert!(lined.closed());
    assert_eq!(
        numbers(&lined),
        [
            // The first arrives without a handle; the closing side's
            // handle arrives at the new vertex on the same point.
            vertex([0.0, 0.0], [0.0; 2], [5.0, 0.0]),
            vertex([10.0, 10.0], [0.0, -5.0], [0.0, -5.0]),
            vertex([0.0, 0.0], [5.0, 0.0], [0.0; 2]),
        ]
    );
}

#[test]
fn a_closed_path_gains_more_vertices_of_no_length_at_the_start() {
    let path: Path = "M0,0 L10,0 L10,10 Z".parse().unwrap();
    let grown = path.with_vertices(6);
    assert_eq!(grown.len(), 6);
    assert_eq!(numbers(&grown)[3..], [corner(0.0, 0.0); 3]);
}

#[test]
fn an_open_path_gains_vertices_of_no_length_on_its_end() {
    let path = Path::new(
        false,
        [
            vertex([0.0, 0.0], [0.0; 2], [10.0, 0.0]),
            // A leaving handle on the last vertex, which no side uses.
            vertex([100.0, 0.0], [-10.0, 0.0], [30.0, 30.0]),
        ],
    );
    let grown = path.with_vertices(4);
    assert!(!grown.closed());
    assert_eq!(
        numbers(&grown)[1..],
        [
            vertex([100.0, 0.0], [-10.0, 0.0], [0.0; 2]),
            corner(100.0, 0.0),
            corner(100.0, 0.0),
        ]
    );
}

#[rstest]
#[case::curved_closing_side("M0,0 C5,0 10,5 10,10 C10,5 5,0 0,0 Z")]
#[case::straight_closing_side("M0,0 L10,0 L10,10 Z")]
#[case::one_vertex("M3,4 Z")]
fn a_closing_vertex_is_the_same_outline_written_the_other_way(#[case] text: &str) {
    let path: Path = text.parse().unwrap();
    let lined = path.with_vertices(path.len() + 1);
    assert_eq!(lined.len(), path.len() + 1);
    // Written, it is the same sides with one of no length at the start
    // before the close, and read back it keeps its vertices.
    let written = lined.to_string();
    let start = text[1..].split(' ').next().unwrap();
    let still = format!(" C{start} {start} {start} Z");
    assert_eq!(written, path.to_string().replace(" Z", &still));
    assert_eq!(written.parse::<Path>().unwrap(), lined, "{written}");
}

#[rstest]
#[case::enough("M0,0 L10,0 L10,10 Z", 3)]
#[case::more_than_enough("M0,0 L10,0 L10,10", 2)]
#[case::empty("", 4)]
fn a_path_with_enough_vertices_or_none_is_left_as_it_is(#[case] text: &str, #[case] count: usize) {
    let path: Path = text.parse().unwrap();
    assert_eq!(path.with_vertices(count), path);
}

proptest! {
    /// Every vertex a path had keeps its index and point, and the added
    /// ones sit where the outline ends: on the start of a closed path, on
    /// the last vertex of an open one.
    #[test]
    fn added_vertices_keep_the_old_ones_and_sit_on_the_end(
        points in proptest::collection::vec((-100.0..100.0f64, -100.0..100.0f64), 1..6),
        closed in any::<bool>(),
        extra in 0usize..4,
    ) {
        let path = Path::new(closed, points.iter().map(|&(x, y)| corner(x, y)));
        let grown = path.with_vertices(path.len() + extra);
        prop_assert_eq!(grown.len(), path.len() + extra);
        prop_assert_eq!(grown.closed(), closed);
        let point = |v: Vertex| v.point;
        let had: Vec<_> = path.vertices().map(point).collect();
        let now: Vec<_> = grown.vertices().map(point).collect();
        prop_assert_eq!(&now[..had.len()], &had[..]);
        let end = match closed {
            true => had[0],
            false => had[had.len() - 1],
        };
        prop_assert!(now[had.len()..].iter().all(|&p| p == end));
    }
}
