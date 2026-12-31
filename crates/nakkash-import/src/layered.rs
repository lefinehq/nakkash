//! Building the layered project from another format's model ([D350]): what
//! an `.aep` file spells out for every property, layer and composition,
//! given its usual value, so a reader states only what its file says.
//!
//! [D350]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D350-every-format-reads-into-its-own-model-and-maps-through-one.md

use std::collections::BTreeMap;

use crate::model::{
    BaselineOption, BlendMode, Caps, CharacterStyle, Child, Color, Composer, Composition,
    ExpressionEngine, Group, Item, Justification, Kerning, Layer, LayerKind, LeadingType, LineJoin,
    MotionBlur, ParagraphStyle, Platform, Project, Property, Span, Stream, Switches, TrackMatte,
    Version,
};

/// What makes a solid of a layer in space, which only a scene's layer is.
pub(crate) mod own_solid {
    /// The group they are in.
    pub(crate) const SOLID: &str = "nakkash Solid";
    pub(crate) const EXTRUDE: &str = "nakkash Extrude";
    /// How far its walls stand out from its outline, how deep the bevel out
    /// to them is, and the colour of both.
    pub(crate) const OUT: &str = "nakkash Bevel Out";
    pub(crate) const BEVEL_DEPTH: &str = "nakkash Bevel Depth";
    /// How deep the bevel of its back edge is.
    pub(crate) const BEVEL_BACK: &str = "nakkash Bevel Back";
    pub(crate) const SIDE: &str = "nakkash Side";
    /// The colour of the highlights on both, and how tight they are.
    pub(crate) const SIDE_SHINE: &str = "nakkash Side Specular Color";
    pub(crate) const SIDE_SHARP: &str = "nakkash Side Shininess";
    /// How many degrees round a cylinder its width goes.
    pub(crate) const ROLL: &str = "nakkash Roll";
}

/// What makes a layer without a source a ball in space, which only a scene's
/// is.
pub(crate) mod own_ball {
    /// The group they are in.
    pub(crate) const BALL: &str = "nakkash Ball";
    /// How far its surface is from its middle, at all times.
    pub(crate) const RADIUS: &str = "nakkash Ball Radius";
    pub(crate) const COLOR: &str = "nakkash Ball Color";
    /// From where to where round its height there is any of it, in degrees.
    pub(crate) const START: &str = "nakkash Ball Start";
    pub(crate) const END: &str = "nakkash Ball End";
}

/// Which depths before a camera show, which only a scene's camera says.
pub(crate) mod own_camera {
    /// Where they start to, where all is whole and where it is gone.
    pub(crate) const NEAR: &str = "nakkash Camera Near";
    pub(crate) const OPAQUE: &str = "nakkash Camera Opaque At";
    pub(crate) const CLEAR: &str = "nakkash Camera Clear At";
}

/// The properties of a light and of what it lights that only a scene's have.
pub(crate) mod own_light {
    /// How many degrees past its cone's edge it fades out over.
    pub(crate) const SPILL: &str = "nakkash Light Cone Spill";
    /// How much of its light its shadows take, how wide their soft edge is
    /// and how far a surface is let off its own, both as shares of how wide it
    /// shines.
    pub(crate) const SHADOW: &str = "nakkash Light Shadow";
    pub(crate) const SOFTNESS: &str = "nakkash Light Shadow Softness";
    pub(crate) const BIAS: &str = "nakkash Light Shadow Bias";
    /// How far what it lights is lit from behind as from before, 0 to 1.
    pub(crate) const TWO_SIDED: &str = "nakkash Two-Sided";
    /// The colour of the highlights of what it lights.
    pub(crate) const SHINE: &str = "nakkash Specular Color";
    /// The falloffs only a scene has, as the original numbers its own.
    pub(crate) const FALLOFFS: [(f64, &str); 2] = [(101.0, "inverse"), (102.0, "square-law")];
}

/// The property only a scene's gradients have.
pub(crate) mod own_gradient {
    /// What shows past its ends: 1 their colours, 2 the gradient again, 3
    /// again and every other time backwards.
    pub(crate) const PAST_ENDS: &str = "nakkash Gradient Past Ends";
}

/// What moving an outline out has beside the properties of a project's.
pub(crate) mod own_offset {
    /// What becomes of the loops it makes: 1 they stay, 2 they are cut.
    pub(crate) const LOOPS: &str = "nakkash Offset Loops";
}

/// What a merge of outlines has beside the properties of a project's.
pub(crate) mod own_merge {
    /// Where its outlines start: 1 as they come, 2 at their foot.
    pub(crate) const START: &str = "nakkash Merge Start";
}

/// The properties of [`groups::OWN_TEXT`], and those an animator of a text
/// has beside the ones of a project.
pub(crate) mod own_text {
    /// How many frames each character sees an animator after the one before.
    pub(crate) const STAGGER: &str = "nakkash Text Stagger";
    /// What an animator turns the letters about: 0 what the text says, 1
    /// their word, 2 their line.
    pub(crate) const ABOUT: &str = "nakkash Text About";
    /// Which character is first: 0 the first, 1 the last, 2 the middle one,
    /// 3 those at the ends, 4 one drawn from those left, 5 any, at times
    /// several at once.
    pub(crate) const TURNS: &str = "nakkash Text Turns";
    /// The corners of the outline: 0 sharp, 1 round, 2 cut off.
    pub(crate) const JOIN: &str = "nakkash Text Join";
    /// What the width of its outline is measured in: 0 its own px, 1 those
    /// of the frame, 2 those of the composition it stands in.
    pub(crate) const SPACE: &str = "nakkash Text Stroke Space";
    /// What a box is around: 0 the text, 1 a line, 2 a word, 3 a character.
    pub(crate) const AROUND: &str = "nakkash Text Box Around";
    /// The colours of a gradient the letters are painted with, where it
    /// runs in degrees clockwise from across, how long it is in shares of
    /// the box it is laid over, what that is around, as `AROUND`, and
    /// whether it paints the outline.
    pub(crate) const GRADIENT: &str = "nakkash Text Gradient";
    /// Its colours as they move, in place of those.
    pub(crate) const GRADIENT_MOVES: &str = "nakkash Text Gradient Moves";
    pub(crate) const GRADIENT_ANGLE: &str = "nakkash Text Gradient Angle";
    pub(crate) const GRADIENT_SCALE: &str = "nakkash Text Gradient Scale";
    pub(crate) const GRADIENT_AROUND: &str = "nakkash Text Gradient Around";
    pub(crate) const GRADIENT_OF: &str = "nakkash Text Gradient Of";
    /// How far it goes past that, in px, across and down.
    pub(crate) const PAD: &str = "nakkash Text Box Pad";
    /// Where one px to the right and one px down go, two numbers each.
    pub(crate) const MATRIX: &str = "nakkash Text Box Matrix";
    /// The radius of its corners, in px.
    pub(crate) const ROUND: &str = "nakkash Text Box Round";
    /// Its colour.
    pub(crate) const FILL: &str = "nakkash Text Box Fill";
    /// The colour of its edge, and how wide that is, in px.
    pub(crate) const EDGE: &str = "nakkash Text Box Edge";
    pub(crate) const EDGE_WIDTH: &str = "nakkash Text Box Edge Width";
    /// The lengths of the dashes and gaps, in px and in turn, of the edge of
    /// a box, or of the outline where there is none; their ends are round.
    pub(crate) const DASH: &str = "nakkash Text Dash";
}

pub(crate) mod groups {
    /// Where the layer sits: anchor point, position, scale, rotation, opacity.
    pub(crate) const TRANSFORM: &str = "ADBE Transform Group";
    /// The effects, the first applied first.
    pub(crate) const EFFECTS: &str = "ADBE Effect Parade";
    /// The masks that cut the layer before its effects.
    pub(crate) const MASKS: &str = "ADBE Mask Parade";
    /// The content of a text layer.
    pub(crate) const TEXT: &str = "ADBE Text Properties";
    /// What a scene's text has that a project's text group does not: the
    /// corners of its outline and the boxes behind it.
    pub(crate) const OWN_TEXT: &str = "nakkash Text";
    /// How loud the layer plays.
    pub(crate) const AUDIO: &str = "ADBE Audio Group";
    /// The content of a shape layer.
    pub(crate) const VECTORS: &str = "ADBE Root Vectors Group";
}

/// The property that says which second of its source a layer shows.
pub(crate) const REMAP: &str = "ADBE Time Remapping";

impl Property {
    /// A property that applies, with `value` and no expression.
    pub(crate) fn new(match_name: impl Into<String>, value: Stream) -> Property {
        Property {
            match_name: match_name.into(),
            name: None,
            enabled: true,
            hidden: false,
            separated: false,
            value,
            expression: None,
            min: None,
            max: None,
            origin: None,
        }
    }
}

impl Group {
    /// A group that applies, of `children`.
    pub(crate) fn new(match_name: impl Into<String>, children: Vec<Child>) -> Group {
        Group {
            match_name: match_name.into(),
            name: None,
            enabled: true,
            hidden: false,
            children,
            mask: None,
            number: None,
        }
    }
}

impl From<Group> for Child {
    fn from(group: Group) -> Child {
        Child::Group(group)
    }
}

impl From<Property> for Child {
    fn from(property: Property) -> Child {
        Child::Property(property)
    }
}

impl Layer {
    /// A layer that shows over `span`, in its composition's seconds, its own
    /// time starting where it does, with nothing in it yet.
    pub(crate) fn new(id: u32, name: impl Into<String>, kind: LayerKind, span: Span) -> Layer {
        Layer {
            id,
            name: name.into(),
            kind,
            light_type: None,
            source: None,
            parent: None,
            in_point: span.start,
            out_point: span.end,
            start_time: span.start,
            stretch: 1.0,
            switches: Switches {
                enabled: true,
                audio: true,
                ..Switches::default()
            },
            blend_mode: BlendMode::Normal,
            track_matte: TrackMatte::None,
            matte_layer: None,
            properties: Group::new("", Vec::new()),
        }
    }
}

impl Composition {
    /// A composition of square pixels on black, `size` in px.
    pub(crate) fn new(size: [u16; 2], frame_rate: f64, duration: f64) -> Composition {
        Composition {
            width: size[0],
            height: size[1],
            pixel_aspect: 1.0,
            frame_rate,
            duration,
            background: Color {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            },
            work_area: Span {
                start: 0.0,
                end: duration,
            },
            motion_blur: MotionBlur::default(),
            renderer: None,
            layers: Vec::new(),
            markers: Vec::new(),
            panel: Vec::new(),
            part_of: None,
        }
    }
}

impl Project {
    /// A project of `items`, whose effects store every parameter, so none
    /// needs a definition for its default.
    pub(crate) fn of(items: Vec<Item>) -> Project {
        Project {
            version: Version { major: 0, minor: 0 },
            bits_per_channel: None,
            // These formats do not say which platform saved them.
            platform: Platform::Other(0),
            items,
            effects: BTreeMap::new(),
            expression_engine: ExpressionEngine::JavaScript,
            skipped: BTreeMap::new(),
        }
    }
}

impl CharacterStyle {
    /// Plain characters in `font`, a PostScript name, at `size` px, neither
    /// filled nor stroked.
    pub(crate) fn plain(font: impl Into<String>, size: f64) -> CharacterStyle {
        CharacterStyle {
            font: font.into(),
            outlines: None,
            size,
            faux_bold: false,
            faux_italic: false,
            auto_leading: true,
            leading: 0.0,
            horizontal_scale: 1.0,
            vertical_scale: 1.0,
            tracking: 0.0,
            baseline_shift: 0.0,
            kerning: Kerning::Metrics,
            caps: Caps::Normal,
            baseline_option: BaselineOption::Normal,
            ligatures: true,
            tsume: 0.0,
            no_break: false,
            fill: None,
            stroke: None,
            stroke_over_fill: false,
            stroke_width: 0.0,
            line_join: LineJoin::Miter,
        }
    }
}

impl ParagraphStyle {
    /// A paragraph aligned by `justification`, without indents or spacing.
    pub(crate) fn plain(justification: Justification) -> ParagraphStyle {
        ParagraphStyle {
            justification,
            first_line_indent: 0.0,
            start_indent: 0.0,
            end_indent: 0.0,
            space_before: 0.0,
            space_after: 0.0,
            leading_type: LeadingType::Roman,
            auto_hyphenate: false,
            every_line_composer: false,
            composer: Composer::Latin,
        }
    }
}

/// Gives out the ids items and layers share, none twice.
#[derive(Debug, Default)]
pub(crate) struct Numbers(u32);

impl Numbers {
    /// The next id, from 1.
    pub(crate) fn next(&mut self) -> u32 {
        self.0 = self.0.saturating_add(1);
        self.0
    }
}
