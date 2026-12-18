//! [`Host`]: what an expression may read, given by the importer.

/// A comp, layer, property group or property the host knows, by a number
/// it chooses.
pub type NodeId = u32;

/// What a node is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeKind {
    /// The project: comps are its children.
    Project,
    /// A composition: layers are its children, from 1 at the top.
    Comp,
    /// A layer: its property groups are its children.
    Layer,
    /// A property group, such as an effect or the transform.
    Group,
    /// A property with a value.
    Property,
}

/// How an expression names a child.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Select<'a> {
    /// By its index, from 1.
    Index(i64),
    /// By its name or match name: `layer("Title")`, `effect("Slider")`.
    Name(&'a str),
    /// By the attribute the language gives it: `transform`, `position`,
    /// `sourceText`.
    Attribute(&'a str),
}

/// A value an expression reads or gives.
#[derive(Debug, Clone, PartialEq)]
pub enum Val {
    /// A number.
    Number(f64),
    /// An array of numbers: a position, a colour.
    Vector(Vec<f64>),
    /// Text.
    Text(String),
    /// A marker, as a marker key reads beside its time.
    Marker(Box<Marker>),
    /// A path, as `createPath` gives it.
    Path(Box<Shape>),
}

/// A path's vertices and their tangents, as `createPath(points,
/// inTangents, outTangents, isClosed)` takes them: in the pixels of the
/// property's group, each tangent an offset from its vertex.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Shape {
    /// The vertices, in order.
    pub points: Vec<[f64; 2]>,
    /// Each vertex's incoming control point, from the vertex.
    pub in_tangents: Vec<[f64; 2]>,
    /// Each vertex's outgoing control point, from the vertex.
    pub out_tangents: Vec<[f64; 2]>,
    /// Whether the last vertex joins the first.
    pub closed: bool,
}

/// What a marker key reads beside its time and index: `comment`,
/// `duration` and the rest.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Marker {
    /// Its comment.
    pub comment: String,
    /// How long it lasts, in seconds.
    pub duration: f64,
    /// Its chapter.
    pub chapter: String,
    /// Its web link.
    pub url: String,
    /// The frame target of its web link.
    pub frame_target: String,
    /// Its cue point's name.
    pub cue_point_name: String,
    /// Its cue point's parameters, key and value, in order.
    pub parameters: Vec<(String, String)>,
    /// Whether it is an event cue point, not a navigation one.
    pub event_cue_point: bool,
    /// Whether it marks a protected region.
    pub protected_region: bool,
}

/// Why a value cannot be read now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Missing {
    /// The value comes from another expression, not baked yet.
    Pending(NodeId),
    /// The value is something the import cannot know, with why.
    Unknown(String),
    /// The rectangle a layer's content covers, which the host has not
    /// measured yet but will: the import measures it from the scene it
    /// writes and bakes again ([`Host::rect_at`]).
    Unmeasured,
}

/// What an expression may read: the importer's view of a project. Every
/// method is a pure read; values that depend on other expressions are
/// [`Missing::Pending`] until those are baked.
pub trait Host {
    /// The project node.
    fn project(&self) -> NodeId;
    /// What `node` is.
    fn kind(&self, node: NodeId) -> NodeKind;
    /// What holds `node`: a property's group, a group's layer, a layer's
    /// comp, a comp's project; none for the project.
    fn up(&self, node: NodeId) -> Option<NodeId>;
    /// A child of `node`.
    fn child(&self, node: NodeId, select: Select<'_>) -> Option<NodeId>;
    /// Another node `node` links to by `name`, such as a layer's `parent`.
    fn link(&self, node: NodeId, name: &str) -> Option<NodeId>;
    /// An attribute of `node`: a comp's `width`, `height`, `duration`,
    /// `frameDuration`, `displayStartTime`, `numLayers` or `name`; a layer's
    /// `index`, `inPoint`, `outPoint`, `startTime`, `width`, `height` or
    /// `name`; a property's `propertyIndex` or `name`.
    fn attribute(&self, node: NodeId, name: &str) -> Option<Val>;
    /// The value of the property `node` at `time`, in its comp's seconds.
    /// With `own`, the value under the property's expression: what `value`
    /// reads in the expression being baked.
    ///
    /// # Errors
    /// [`Missing`] when it comes from an expression not baked yet, or from
    /// something the import cannot know.
    fn value_at(&self, node: NodeId, time: f64, own: bool) -> Result<Val, Missing>;
    /// Whether the property `node` holds one value at every time; with
    /// `own`, the value under its expression. A run that reads only such
    /// values at the time it runs gives one value at every time, so its
    /// expression need run once. A host that cannot tell says no, which
    /// costs only that shortcut.
    fn constant(&self, node: NodeId, own: bool) -> bool {
        let _ = (node, own);
        false
    }
    /// How many keys the property `node` has.
    fn key_count(&self, node: NodeId) -> usize;
    /// Key `n` of `node`, from 1: its time and value.
    fn key(&self, node: NodeId, n: usize) -> Option<(f64, Val)>;
    /// The rectangle a layer's content covers at `time`, `[left, top, width,
    /// height]` in its own space: what `sourceRectAtTime(time, extents)`
    /// reads. With `extents`, a shape's strokes and a text box's frame
    /// count.
    ///
    /// # Errors
    /// [`Missing::Unmeasured`] when the host will measure it later, or
    /// [`Missing::Unknown`] when it cannot lay the layer out.
    fn rect_at(&self, layer: NodeId, time: f64, extents: bool) -> Result<[f64; 4], Missing> {
        let _ = (layer, time, extents);
        Err(Missing::Unknown("the size of a layer's content".into()))
    }
    /// What seeds the random numbers and the noise of the expression on
    /// `node`. Two properties' differ; nodes a host adds only so that
    /// expressions can read them must not change another's (D199). By
    /// default the node's id.
    fn seed(&self, node: NodeId) -> u64 {
        u64::from(node)
    }
}
