//! Solids ([D161]): a 3D `rect`, `shapes` or `text` layer whose `extrude` row is
//! above 0 is its outline pushed back that deep into a solid with walls,
//! its front edge rounded or cut off by `bevel`. The profiles a bevel may
//! follow are the rows of [`BEVEL_SHAPES`]; the drawing side keeps a table
//! of the same rows, in the same order, with the function each follows
//! (`nakkash_raster::solid`); a test keeps the two in step.
//!
//! ```text
//! {"id":"tier","rect":"900x120 r24","3d":true,"rotate-x":-90,"extrude":60,"bevel":6,"bevel-shape":"round","side":"#1A1D58"}
//! ```
//!
//! [D161]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D161-a-3d-layer-may-be-extruded-into-a-lit-solid.md

use std::fmt;

use crate::table::{self, Named};

/// One profile a solid's bevel may follow, from the front face to the
/// wall.
pub struct BevelShape {
    /// The name scenes write as the value of `bevel-shape`.
    pub name: &'static str,
    /// The profile, for people and agents.
    pub doc: &'static str,
}

impl fmt::Debug for BevelShape {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name)
    }
}

impl PartialEq for BevelShape {
    fn eq(&self, other: &BevelShape) -> bool {
        self.name == other.name
    }
}

impl Eq for BevelShape {}

impl Named for BevelShape {
    fn name(&self) -> &str {
        self.name
    }
}

/// Every bevel profile, in the order the drawing side's table follows;
/// the first, `round`, is a solid's unless it says otherwise.
pub static BEVEL_SHAPES: [BevelShape; 2] = [
    BevelShape {
        name: "round",
        doc: "a quarter circle of radius `bevel` from the front face to the wall, meeting \
              both without a crease",
    },
    BevelShape {
        name: "flat",
        doc: "one band at 45° from the front face, `bevel` in from the outline, to the wall, \
              `bevel` deep",
    },
];

/// The bevel profile called `name`, if there is one.
pub fn bevel_shape(name: &str) -> Option<&'static BevelShape> {
    table::lookup(&BEVEL_SHAPES, name)
}

/// The names of every bevel profile, in order.
pub fn bevel_shape_names() -> impl Iterator<Item = &'static str> + Clone {
    BEVEL_SHAPES.iter().map(|shape| shape.name)
}
