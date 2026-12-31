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

/// The match names of the groups a layer's properties are in.
pub(crate) mod groups {
    /// Where the layer sits: anchor point, position, scale, rotation, opacity.
    pub(crate) const TRANSFORM: &str = "ADBE Transform Group";
    /// The effects, the first applied first.
    pub(crate) const EFFECTS: &str = "ADBE Effect Parade";
    /// The masks that cut the layer before its effects.
    pub(crate) const MASKS: &str = "ADBE Mask Parade";
    /// The content of a text layer.
    pub(crate) const TEXT: &str = "ADBE Text Properties";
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
