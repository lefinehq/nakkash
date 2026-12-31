//! The codes of shapes: for each, the group of the layered project it
//! becomes, and for each of its keys what kind of value it is and the
//! property that takes it. The reader reads by this table and the lowering
//! writes by it, so a new key is a new row.

/// What kind of value a key has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum As {
    /// One number.
    Number,
    /// Two numbers.
    Point,
    /// Red, green and blue.
    Color,
    /// A path.
    Path,
    /// A number no key moves, a choice between codes.
    Choice,
}

/// One key of a shape.
#[derive(Debug, Clone, Copy)]
pub(super) struct Field {
    /// The key.
    pub key: &'static str,
    /// The match name of the property that takes its value.
    pub to: &'static str,
    /// What kind of value it is.
    pub kind: As,
}

/// One code of a shape.
#[derive(Debug)]
pub(super) struct Kind {
    /// The code.
    pub code: &'static str,
    /// What people call it.
    pub name: &'static str,
    /// The match name of the group it becomes.
    pub to: &'static str,
    /// Its keys.
    pub fields: &'static [Field],
}

/// A row for `key`.
const fn field(key: &'static str, to: &'static str, kind: As) -> Field {
    Field { key, to, kind }
}

/// The code of a group.
pub(super) const GROUP: &str = "gr";
/// The code of the transform in a group.
pub(super) const TRANSFORM: &str = "tr";
/// The code of a path.
pub(super) const PATH: &str = "sh";
/// The code of a repeater.
pub(super) const REPEATER: &str = "rp";
/// The code of a star.
pub(super) const STAR: &str = "sr";
/// The code of a trim.
pub(super) const TRIM: &str = "tm";
/// The code of what merges paths.
pub(super) const MERGE: &str = "mm";

/// What says a path runs backwards.
pub(super) const DIRECTION: &str = "ADBE Vector Shape Direction";

/// The transform of a group, in the order expressions number its properties.
pub(super) const GROUP_TRANSFORM: &[Field] = &[
    field("a", "ADBE Vector Anchor", As::Point),
    field("p", "ADBE Vector Position", As::Point),
    field("s", "ADBE Vector Scale", As::Point),
    field("sk", "ADBE Vector Skew", As::Number),
    field("sa", "ADBE Vector Skew Axis", As::Number),
    field("r", "ADBE Vector Rotation", As::Number),
    field("o", "ADBE Vector Group Opacity", As::Number),
];

/// The transform between the copies of a repeater.
pub(super) const COPY_TRANSFORM: &[Field] = &[
    field("a", "ADBE Vector Repeater Anchor", As::Point),
    field("p", "ADBE Vector Repeater Position", As::Point),
    field("s", "ADBE Vector Repeater Scale", As::Point),
    field("r", "ADBE Vector Repeater Rotation", As::Number),
    field("so", "ADBE Vector Repeater Opacity 1", As::Number),
    field("eo", "ADBE Vector Repeater Opacity 2", As::Number),
];

/// How a stroke is drawn, whatever paints it.
const STROKED: [Field; 5] = [
    field("o", "ADBE Vector Stroke Opacity", As::Number),
    field("w", "ADBE Vector Stroke Width", As::Number),
    field("lc", "ADBE Vector Stroke Line Cap", As::Choice),
    field("lj", "ADBE Vector Stroke Line Join", As::Choice),
    field("ml", "ADBE Vector Stroke Miter Limit", As::Choice),
];

/// Where a gradient runs, whatever it paints.
const GRADIENT: [Field; 5] = [
    field("t", "ADBE Vector Grad Type", As::Choice),
    field("s", "ADBE Vector Grad Start Pt", As::Point),
    field("e", "ADBE Vector Grad End Pt", As::Point),
    field("h", "ADBE Vector Grad HiLite Length", As::Number),
    field("a", "ADBE Vector Grad HiLite Angle", As::Number),
];

/// Every code the lowering draws, but a group's.
pub(super) static KINDS: &[Kind] = &[
    Kind {
        code: "rc",
        name: "rectangle",
        to: "ADBE Vector Shape - Rect",
        fields: &[
            field("d", DIRECTION, As::Choice),
            field("s", "ADBE Vector Rect Size", As::Point),
            field("p", "ADBE Vector Rect Position", As::Point),
            field("r", "ADBE Vector Rect Roundness", As::Number),
        ],
    },
    Kind {
        code: "el",
        name: "ellipse",
        to: "ADBE Vector Shape - Ellipse",
        fields: &[
            field("d", DIRECTION, As::Choice),
            field("s", "ADBE Vector Ellipse Size", As::Point),
            field("p", "ADBE Vector Ellipse Position", As::Point),
        ],
    },
    Kind {
        code: STAR,
        name: "star",
        to: "ADBE Vector Shape - Star",
        fields: &[
            field("d", DIRECTION, As::Choice),
            field("sy", "ADBE Vector Star Type", As::Choice),
            field("pt", "ADBE Vector Star Points", As::Number),
            field("p", "ADBE Vector Star Position", As::Point),
            field("r", "ADBE Vector Star Rotation", As::Number),
            field("ir", "ADBE Vector Star Inner Radius", As::Number),
            field("or", "ADBE Vector Star Outer Radius", As::Number),
            field("is", "ADBE Vector Star Inner Roundess", As::Number),
            field("os", "ADBE Vector Star Outer Roundess", As::Number),
        ],
    },
    Kind {
        code: PATH,
        name: "path",
        to: "ADBE Vector Shape - Group",
        fields: &[
            field("d", DIRECTION, As::Choice),
            field("ks", "ADBE Vector Shape", As::Path),
        ],
    },
    Kind {
        code: "fl",
        name: "fill",
        to: "ADBE Vector Graphic - Fill",
        fields: &[
            field("c", "ADBE Vector Fill Color", As::Color),
            field("o", "ADBE Vector Fill Opacity", As::Number),
            field("r", "ADBE Vector Fill Rule", As::Choice),
        ],
    },
    Kind {
        code: "st",
        name: "stroke",
        to: "ADBE Vector Graphic - Stroke",
        fields: &[
            field("c", "ADBE Vector Stroke Color", As::Color),
            STROKED[0],
            STROKED[1],
            STROKED[2],
            STROKED[3],
            STROKED[4],
        ],
    },
    Kind {
        code: "gf",
        name: "gradient fill",
        to: "ADBE Vector Graphic - G-Fill",
        fields: &[
            GRADIENT[0],
            GRADIENT[1],
            GRADIENT[2],
            GRADIENT[3],
            GRADIENT[4],
            field("o", "ADBE Vector Fill Opacity", As::Number),
            field("r", "ADBE Vector Fill Rule", As::Choice),
        ],
    },
    Kind {
        code: "gs",
        name: "gradient stroke",
        to: "ADBE Vector Graphic - G-Stroke",
        fields: &[
            GRADIENT[0],
            GRADIENT[1],
            GRADIENT[2],
            GRADIENT[3],
            GRADIENT[4],
            STROKED[0],
            STROKED[1],
            STROKED[2],
            STROKED[3],
            STROKED[4],
        ],
    },
    Kind {
        code: TRIM,
        name: "trim",
        to: "ADBE Vector Filter - Trim",
        fields: &[
            field("s", "ADBE Vector Trim Start", As::Number),
            field("e", "ADBE Vector Trim End", As::Number),
            field("o", "ADBE Vector Trim Offset", As::Number),
            field("m", "ADBE Vector Trim Type", As::Choice),
        ],
    },
    Kind {
        code: REPEATER,
        name: "repeater",
        to: "ADBE Vector Filter - Repeater",
        fields: &[
            field("c", "ADBE Vector Repeater Copies", As::Number),
            field("o", "ADBE Vector Repeater Offset", As::Number),
            field("m", "ADBE Vector Repeater Order", As::Choice),
        ],
    },
    Kind {
        code: "rd",
        name: "round corners",
        to: "ADBE Vector Filter - RC",
        fields: &[field("r", "ADBE Vector RoundCorner Radius", As::Number)],
    },
    Kind {
        code: "zz",
        name: "zigzag",
        to: "ADBE Vector Filter - Zigzag",
        fields: &[
            field("s", "ADBE Vector Zigzag Size", As::Number),
            field("r", "ADBE Vector Zigzag Detail", As::Number),
            field("pt", "ADBE Vector Zigzag Points", As::Number),
        ],
    },
    Kind {
        code: "pb",
        name: "pucker or bloat",
        to: "ADBE Vector Filter - PB",
        fields: &[field("a", "ADBE Vector PuckerBloat Amount", As::Number)],
    },
    Kind {
        code: "op",
        name: "offset",
        to: "ADBE Vector Filter - Offset",
        fields: &[
            field("a", "ADBE Vector Offset Amount", As::Number),
            field("lj", "ADBE Vector Offset Line Join", As::Choice),
            field("ml", "ADBE Vector Offset Miter Limit", As::Number),
        ],
    },
];

/// The row of `code`.
pub(super) fn kind(code: &str) -> Option<&'static Kind> {
    KINDS.iter().find(|kind| kind.code == code)
}

/// The keys every shape may have that say nothing about how it is drawn:
/// names, numbers of the editor and what other exporters add.
pub(super) const SHAPE_ASIDES: &[&str] = &[
    "ty",
    "nm",
    "mn",
    "ix",
    "cix",
    "ind",
    "np",
    "cl",
    "ln",
    "hd",
    "closed",
    "fillEnabled",
    "bm",
    "ml2",
    "hix",
];
