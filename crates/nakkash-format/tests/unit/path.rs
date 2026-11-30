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
fn same_shape_needs_the_count_and_the_closure_to_match() {
    let open: Path = "M0,0 L1,1".parse().unwrap();
    let other: Path = "M5,5 C1,1 2,2 3,3".parse().unwrap();
    let closed: Path = "M0,0 L1,1 Z".parse().unwrap();
    let longer: Path = "M0,0 L1,1 L2,2".parse().unwrap();
    assert!(open.same_shape(&other));
    assert!(!open.same_shape(&closed));
    assert!(!open.same_shape(&longer));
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
fn a_closing_vertex_ends_the_closing_side_at_the_start() {
    let path: Path = "M0,0 C5,0 10,5 10,10 C10,5 5,0 0,0 Z".parse().unwrap();
    let lined = path.with_closing_vertex().unwrap();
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

#[rstest]
#[case::curved_closing_side("M0,0 C5,0 10,5 10,10 C10,5 5,0 0,0 Z")]
#[case::straight_closing_side("M0,0 L10,0 L10,10 Z")]
#[case::one_vertex("M3,4 Z")]
fn a_closing_vertex_is_the_same_outline_written_the_other_way(#[case] text: &str) {
    let path: Path = text.parse().unwrap();
    let lined = path.with_closing_vertex().unwrap();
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
#[case::open("M0,0 L10,0")]
#[case::empty("")]
fn an_open_or_empty_path_has_no_closing_side(#[case] text: &str) {
    assert_eq!(text.parse::<Path>().unwrap().with_closing_vertex(), None);
}

#[rstest]
// The finding: one key's closing point rounds off its start, so it keeps
// a vertex the other, ending on its start, joins to its first.
#[case::rounding_off_the_start(
    &["M10,0 C20,0 20,10 10,10 C0,10 0,0.1 10,0.1 Z", "M240,0 C480,0 480,240 240,240 C0,240 0,0 240,0 Z"],
    &[3, 3]
)]
#[case::the_first_key_joined(
    &["M0,0 L10,0 L0,0 Z", "M0,0 L10,0 L0,0.1 Z", "M0,0 L20,0 L0,0 Z"],
    &[3, 3, 3]
)]
#[case::already_one_structure(&["M0,0 L10,0 L10,10 Z", "M0,0 L20,0 L20,20 Z"], &[3, 3])]
#[case::two_vertices_apart(&["M0,0 L10,0 Z", "M0,0 L10,0 L10,10 L0,10 Z"], &[2, 4])]
#[case::open_paths(&["M0,0 L10,0", "M0,0 L10,0 L10,10"], &[2, 3])]
#[case::open_and_closed(&["M0,0 L10,0", "M0,0 L10,0 L10,10 Z"], &[2, 3])]
#[case::one_key(&["M0,0 L10,0 Z"], &[2])]
fn keys_differing_only_by_a_closing_vertex_line_up(
    #[case] keys: &[&str],
    #[case] counts: &[usize],
) {
    let mut paths: Vec<Path> = keys.iter().map(|k| k.parse().unwrap()).collect();
    let before = paths.clone();
    line_up(paths.iter_mut());
    assert_eq!(paths.iter().map(Path::len).collect::<Vec<_>>(), counts);
    // A key that keeps its count is left as it was.
    for (path, was) in paths.iter().zip(&before) {
        if path.len() == was.len() {
            assert_eq!(path, was);
        }
    }
}

proptest! {
    /// Lined up, closed keys one vertex apart always share one structure,
    /// whichever comes first.
    #[test]
    fn lined_up_keys_share_one_shape(
        points in proptest::collection::vec((-100.0..100.0f64, -100.0..100.0f64), 2..6),
        fewer_first in any::<bool>(),
    ) {
        let corners = |n: usize| points[..n].iter().map(|&(x, y)| corner(x, y)).collect::<Vec<_>>();
        let more = Path::new(true, corners(points.len()));
        let fewer = Path::new(true, corners(points.len() - 1));
        let mut paths = match fewer_first {
            true => vec![fewer, more],
            false => vec![more, fewer],
        };
        line_up(paths.iter_mut());
        prop_assert!(paths[0].same_shape(&paths[1]));
    }
}
