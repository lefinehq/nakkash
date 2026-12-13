//! The `along` shorthand, `"orbit/ring"`: the outline a layer rides, an
//! item of another layer's shapes or one of its masks, by the layer's id
//! and the item's ([D158]).
//!
//! [D158]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D158-a-layer-may-ride-an-outline-by-arc-length.md

use std::str::FromStr;

use crate::grammar::{Parsed, blank0, parse_whole};
use crate::{Diagnostic, Result};
use winnow::combinator::{delimited, separated_pair};
use winnow::prelude::*;
use winnow::token::take_till;

use crate::doc::Form;

pub(crate) const EXPECTED: &str =
    "`<layer id>/<item id>`, the id of a shape item or a mask of that layer, e.g. `orbit/ring`";

/// The outline a layer rides: the item `item` of the layer `layer` of the
/// same list, a shape item that draws an outline (`rect`, `ellipse`,
/// `star`, `path`) or one of the layer's masks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Along {
    /// The id of the layer that holds the outline.
    pub layer: String,
    /// The id of the item that is the outline.
    pub item: String,
}

impl FromStr for Along {
    type Err = Diagnostic;

    /// Parses `<layer id>/<item id>`.
    fn from_str(text: &str) -> Result<Along> {
        let (layer, item) = parse_whole(text, along, "ride", EXPECTED)?;
        Ok(Along {
            layer: layer.to_owned(),
            item: item.to_owned(),
        })
    }
}

impl Form for Along {
    const FORM: &str = EXPECTED;
}

fn along<'s>(input: &mut &'s str) -> Parsed<(&'s str, &'s str)> {
    delimited(blank0, separated_pair(id, '/', id), blank0).parse_next(input)
}

/// An id: one or more characters, none a `/` or a space.
fn id<'s>(input: &mut &'s str) -> Parsed<&'s str> {
    take_till(1.., |c: char| c == '/' || c.is_whitespace()).parse_next(input)
}

#[cfg(test)]
#[path = "../../tests/unit/shorthand/along.rs"]
mod tests;
