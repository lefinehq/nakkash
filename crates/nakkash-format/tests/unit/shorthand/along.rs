//! Unit tests for `src/shorthand/along.rs`.

use super::*;
use crate::Kind;
use proptest::prelude::*;
use rstest::rstest;

#[test]
fn a_ride_names_a_layer_and_its_item() {
    assert_eq!(
        " orbit/ring ".parse::<Along>().unwrap(),
        Along {
            layer: "orbit".into(),
            item: "ring".into()
        }
    );
}

#[rstest]
#[case::no_item("orbit")]
#[case::empty_item("orbit/")]
#[case::empty_layer("/ring")]
#[case::two_slashes("orbit/ring/x")]
#[case::spaced("orbit / ring")]
#[case::empty("")]
fn a_ride_that_is_not_a_layer_and_an_item_is_a_syntax_error(#[case] text: &str) {
    let e = text.parse::<Along>().unwrap_err();
    assert_eq!(e.kind, Kind::Syntax);
    assert_eq!(e.expected.as_deref(), Some(EXPECTED));
}

proptest! {
    #[test]
    fn parsing_never_panics(text in "\\PC*") {
        let _ = text.parse::<Along>();
    }

    #[test]
    fn a_written_ride_reads_back(layer in "[a-z][a-z0-9-]{0,8}", item in "[a-z][a-z0-9-]{0,8}") {
        let along: Along = format!("{layer}/{item}").parse().unwrap();
        prop_assert_eq!(along, Along { layer, item });
    }
}
