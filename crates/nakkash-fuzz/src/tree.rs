//! The scene as a tree, read from the format's own tables: what each place
//! in a scene's JSON is, what it holds, and which of its keys a reduction
//! may take out.
//!
//! A scene holds compositions, layers and named entries (presets, styles,
//! eases, labels, fonts, slots, roles, locks and looks); a composition its
//! layers, labels and slots; a layer the items of its item lists, as
//! [`ITEM_LISTS`] pairs each list's key with its kinds' table, its `anim`
//! tracks and its text runs and paragraphs; an item the items its kind's
//! `primary` key holds, when it holds items, and its own tracks; a track
//! its keys. Each is a [`Node`], at the level of its depth, which is what
//! hierarchical delta debugging walks level by level.
//!
//! The keys of a scene, a composition, a layer or an item other than the
//! ones that hold nodes are its [`Field`]s, all but those that say what the
//! object is or that it may not leave out: the scene's and compositions'
//! required keys ([`SCENE_REQUIRED`], [`COMP_REQUIRED`]), a layer's id and
//! content key ([`CONTENT_KEYS`]), an item's kind key.

use nakkash_format::item::{ANIMATORS, EFFECTS, FINISH, MASKS, SHAPES};
use nakkash_format::{COMP_REQUIRED, CONTENT_KEYS, ItemKind, SCENE_REQUIRED, key};
use serde_json::{Map, Value};

use crate::pointer::Pointer;

/// What a node of the tree is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeKind {
    /// An entry of the scene's `comps`.
    Comp,
    /// A layer of a list.
    Layer,
    /// An item of a list of items of this kind.
    Item(&'static ItemKind),
    /// One property's keys under an `anim`.
    Track,
    /// One key of a track.
    Key,
    /// A text run or paragraph.
    Run,
    /// An entry of one of the scene's or a composition's named tables.
    Entry,
}

impl NodeKind {
    /// The name a node is shown by: its item kind, else its kind's.
    pub fn name(self) -> &'static str {
        match self {
            NodeKind::Comp => "comp",
            NodeKind::Layer => "layer",
            NodeKind::Item(kind) => kind.name,
            NodeKind::Track => "track",
            NodeKind::Key => "key",
            NodeKind::Run => "run",
            NodeKind::Entry => "entry",
        }
    }
}

/// A place in the scene a reduction may take out whole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    /// Where it is.
    pub at: Pointer,
    /// What it is.
    pub kind: NodeKind,
    /// How deep it lies: 0 for what the scene holds directly.
    pub level: usize,
}

/// A key of an object of the tree that a reduction may take out, so the
/// object reads its rest or its default instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    /// The key's place: the object's, and the key.
    pub at: Pointer,
    /// What owns it.
    pub owner: Owner,
}

/// The kind of object a [`Field`] belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    /// The scene itself.
    Scene,
    /// A composition.
    Comp,
    /// A layer.
    Layer,
    /// An item of this kind.
    Item(&'static ItemKind),
}

/// The layer keys that hold item lists, each with its kinds' table: the
/// format's validation reads each key against the same table.
pub const ITEM_LISTS: [(&str, &[ItemKind]); 5] = [
    (key::SHAPES, &SHAPES),
    (key::FX, &EFFECTS),
    (key::MASK, &MASKS),
    (key::FINISH, &FINISH),
    (key::ANIMATE, &ANIMATORS),
];

/// What a key of an object holds, when it holds nodes.
#[derive(Debug, Clone, Copy)]
enum Holds {
    /// A list of layers.
    Layers,
    /// An object of compositions by id.
    Comps,
    /// A named table, as an object of entries or a list of them.
    Entries,
    /// A list of items of these kinds.
    Items(&'static [ItemKind]),
    /// An object of tracks by property.
    Tracks,
    /// A list of text runs or paragraphs.
    Runs,
}

/// The keys a scene holds nodes under.
const SCENE_HOLDS: [(&str, Holds); 11] = [
    (key::LAYERS, Holds::Layers),
    (key::COMPS, Holds::Comps),
    (key::PRESETS, Holds::Entries),
    (key::STYLES, Holds::Entries),
    (key::EASES, Holds::Entries),
    (key::LABELS, Holds::Entries),
    (key::FONTS, Holds::Entries),
    (key::SLOTS, Holds::Entries),
    (key::ROLES, Holds::Entries),
    (key::LOCKS, Holds::Entries),
    (key::LOOKS, Holds::Entries),
];

/// The keys a composition holds nodes under.
const COMP_HOLDS: [(&str, Holds); 3] = [
    (key::LAYERS, Holds::Layers),
    (key::LABELS, Holds::Entries),
    (key::SLOTS, Holds::Entries),
];

/// The keys a layer holds nodes under besides its item lists.
const LAYER_HOLDS: [(&str, Holds); 3] = [
    (key::ANIM, Holds::Tracks),
    (key::RUNS, Holds::Runs),
    (key::PARAGRAPHS, Holds::Runs),
];

/// Every node of `scene`, parents before their children.
pub fn nodes(scene: &Value) -> Vec<Node> {
    let mut out = Vec::new();
    holds_of(scene, &Pointer::root(), &SCENE_HOLDS, 0, &mut out);
    out
}

/// The nodes of `scene` at `level`.
pub fn nodes_at(scene: &Value, level: usize) -> Vec<Node> {
    nodes(scene)
        .into_iter()
        .filter(|node| node.level == level)
        .collect()
}

/// Every key of `scene`'s objects that a reduction may take out.
pub fn fields(scene: &Value) -> Vec<Field> {
    let mut out = Vec::new();
    fields_of(scene, &Pointer::root(), Owner::Scene, &mut out);
    for node in nodes(scene) {
        let owner = match node.kind {
            NodeKind::Comp => Owner::Comp,
            NodeKind::Layer => Owner::Layer,
            NodeKind::Item(kind) => Owner::Item(kind),
            NodeKind::Track | NodeKind::Key | NodeKind::Run | NodeKind::Entry => continue,
        };
        if let Some(value) = node.at.get(scene) {
            fields_of(value, &node.at, owner, &mut out);
        }
    }
    out
}

/// The nodes under a layer at `at`: its items, tracks, keys and runs.
pub fn under_layer(layer: &Value, at: &Pointer) -> Vec<Node> {
    let mut out = Vec::new();
    layer_children(layer, at, 0, &mut out);
    out
}

/// Every value a reduction may step down: the [`fields`], the words of
/// text layers, whose content key stays, and the value an item's kind key
/// holds when it holds no items.
pub fn values(scene: &Value) -> Vec<Field> {
    let content = nodes(scene)
        .into_iter()
        .filter(|node| node.kind == NodeKind::Layer)
        .flat_map(|node| {
            let keys: Vec<Field> = node
                .at
                .get(scene)
                .and_then(Value::as_object)
                .into_iter()
                .flat_map(|layer| layer.iter())
                .filter(|(key, value)| key.as_str() == key::TEXT && value.is_string())
                .map(|(key, _)| Field {
                    at: node.at.key(key),
                    owner: Owner::Layer,
                })
                .collect();
            keys
        });
    // An item's kind key holds its primary property's value, when it is
    // one: a blur's amount.
    let primaries = nodes(scene).into_iter().filter_map(|node| match node.kind {
        NodeKind::Item(kind) if kind.items().is_none() => Some(Field {
            at: node.at.key(kind.name),
            owner: Owner::Item(kind),
        }),
        _ => None,
    });
    fields(scene)
        .into_iter()
        .chain(content)
        .chain(primaries)
        .collect()
}

/// Takes out every key that holds nodes but holds none, as an empty list
/// or object reads as one left out (`"fx": []`, `"comps": {}`), and every
/// track left without keys, to a fixed point. A list of layers and a
/// content key stay, as what they hold says what their object is. Returns
/// how many it took out.
pub fn tidy(scene: &mut Value) -> usize {
    let mut removed = 0;
    loop {
        let mut empty = empty_holders(scene);
        if empty.is_empty() {
            return removed;
        }
        empty.sort();
        for at in empty.iter().rev() {
            at.remove(scene);
        }
        removed += empty.len();
    }
}

/// The keys that hold nodes but hold none, and the tracks that hold no
/// keys, of `scene`.
fn empty_holders(scene: &Value) -> Vec<Pointer> {
    let tracks = nodes(scene)
        .into_iter()
        .filter(|node| node.kind == NodeKind::Track && node.at.get(scene).is_some_and(is_empty))
        .map(|node| node.at);
    std::iter::once((Pointer::root(), None))
        .chain(
            nodes(scene)
                .into_iter()
                .map(|node| (node.at, Some(node.kind))),
        )
        .filter_map(|(at, kind)| {
            let holds: Vec<&str> = match kind {
                None => SCENE_HOLDS.iter().map(|(k, _)| *k).collect(),
                Some(NodeKind::Comp) => COMP_HOLDS.iter().map(|(k, _)| *k).collect(),
                Some(NodeKind::Layer) => ITEM_LISTS
                    .iter()
                    .map(|(k, _)| *k)
                    .chain(LAYER_HOLDS.iter().map(|(k, _)| *k))
                    .collect(),
                Some(NodeKind::Item(item)) => std::iter::once(key::ANIM)
                    .chain(item.items().map(|_| item.name))
                    .collect(),
                Some(NodeKind::Track | NodeKind::Key | NodeKind::Run | NodeKind::Entry) => {
                    return None;
                }
            };
            let object = at.get(scene)?.as_object()?;
            let keys: Vec<Pointer> = holds
                .into_iter()
                .filter(|k| *k != key::LAYERS && !CONTENT_KEYS.contains(k))
                .filter(|k| {
                    kind.is_none_or(|kind| !matches!(kind, NodeKind::Item(item) if item.name == *k))
                })
                .filter(|k| object.get(*k).is_some_and(is_empty))
                .map(|k| at.key(k))
                .collect();
            Some(keys)
        })
        .flatten()
        .chain(tracks)
        .collect()
}

/// Whether a value is an empty list or object.
fn is_empty(value: &Value) -> bool {
    match value {
        Value::Array(items) => items.is_empty(),
        Value::Object(map) => map.is_empty(),
        _ => false,
    }
}

/// The place of the layer `ids` name: the first in the scene's list, each
/// next one in the composition the one before it shows.
pub fn layer_pointer(scene: &Value, ids: &[impl AsRef<str>]) -> Option<Pointer> {
    let (first, rest) = ids.split_first()?;
    let find = |list: &Pointer, id: &str| {
        let layers = list.get(scene)?.as_array()?;
        let index = layers
            .iter()
            .position(|l| l.get(key::ID).and_then(Value::as_str) == Some(id))?;
        Some(list.index(index))
    };
    let top = find(&Pointer::root().key(key::LAYERS), first.as_ref())?;
    rest.iter().try_fold(top, |at, id| {
        let comp = at.key(key::COMP).get(scene)?.as_str()?;
        find(
            &Pointer::root().key(key::COMPS).key(comp).key(key::LAYERS),
            id.as_ref(),
        )
    })
}

/// How big a scene is, by what a reduction counts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Size {
    /// Its nodes.
    pub nodes: usize,
    /// Its fields.
    pub fields: usize,
    /// The bytes of its compact JSON.
    pub bytes: usize,
}

impl Size {
    /// The size of `scene`.
    pub fn of(scene: &Value) -> Size {
        Size {
            nodes: nodes(scene).len(),
            fields: fields(scene).len(),
            bytes: scene.to_string().len(),
        }
    }
}

/// The kind of `item` in `kinds`: the one key of it that names a kind.
pub fn kind_of(item: &Map<String, Value>, kinds: &'static [ItemKind]) -> Option<&'static ItemKind> {
    item.keys()
        .find_map(|key| kinds.iter().find(|kind| kind.name == key))
}

/// The nodes under the keys `holds` names of the object at `at`.
fn holds_of(
    value: &Value,
    at: &Pointer,
    holds: &[(&str, Holds)],
    level: usize,
    out: &mut Vec<Node>,
) {
    for (key, what) in holds {
        if let Some(held) = value.get(*key) {
            children(held, &at.key(key), *what, level, out);
        }
    }
}

/// The nodes `held`, at `at`, holds as `what` says, and theirs.
fn children(held: &Value, at: &Pointer, what: Holds, level: usize, out: &mut Vec<Node>) {
    match (what, held) {
        (Holds::Layers, Value::Array(layers)) => {
            for (i, layer) in layers.iter().enumerate() {
                let here = at.index(i);
                out.push(Node {
                    at: here.clone(),
                    kind: NodeKind::Layer,
                    level,
                });
                layer_children(layer, &here, level + 1, out);
            }
        }
        (Holds::Comps, Value::Object(comps)) => {
            for (id, comp) in comps {
                let here = at.key(id);
                out.push(Node {
                    at: here.clone(),
                    kind: NodeKind::Comp,
                    level,
                });
                holds_of(comp, &here, &COMP_HOLDS, level + 1, out);
            }
        }
        (Holds::Entries, Value::Object(entries)) => out.extend(entries.keys().map(|name| Node {
            at: at.key(name),
            kind: NodeKind::Entry,
            level,
        })),
        (Holds::Entries, Value::Array(entries)) => out.extend((0..entries.len()).map(|i| Node {
            at: at.index(i),
            kind: NodeKind::Entry,
            level,
        })),
        (Holds::Items(kinds), Value::Array(items)) => {
            for (i, item) in items.iter().enumerate() {
                let Some(kind) = item.as_object().and_then(|obj| kind_of(obj, kinds)) else {
                    continue;
                };
                let here = at.index(i);
                out.push(Node {
                    at: here.clone(),
                    kind: NodeKind::Item(kind),
                    level,
                });
                item_children(item, &here, kind, level + 1, out);
            }
        }
        (Holds::Tracks, Value::Object(tracks)) => {
            for (name, track) in tracks {
                let here = at.key(name);
                out.push(Node {
                    at: here.clone(),
                    kind: NodeKind::Track,
                    level,
                });
                if let Value::Array(keys) = track {
                    out.extend((0..keys.len()).map(|i| Node {
                        at: here.index(i),
                        kind: NodeKind::Key,
                        level: level + 1,
                    }));
                }
            }
        }
        (Holds::Runs, Value::Array(runs)) => out.extend((0..runs.len()).map(|i| Node {
            at: at.index(i),
            kind: NodeKind::Run,
            level,
        })),
        _ => {}
    }
}

/// A layer's nodes: its item lists, then its tracks, runs and paragraphs.
fn layer_children(layer: &Value, at: &Pointer, level: usize, out: &mut Vec<Node>) {
    for (key, kinds) in ITEM_LISTS {
        if let Some(items) = layer.get(key) {
            children(items, &at.key(key), Holds::Items(kinds), level, out);
        }
    }
    holds_of(layer, at, &LAYER_HOLDS, level, out);
}

/// An item's nodes: the items its kind key holds, then its tracks.
fn item_children(
    item: &Value,
    at: &Pointer,
    kind: &'static ItemKind,
    level: usize,
    out: &mut Vec<Node>,
) {
    if let (Some(kinds), Some(items)) = (kind.items(), item.get(kind.name)) {
        children(items, &at.key(kind.name), Holds::Items(kinds), level, out);
    }
    if let Some(tracks) = item.get(key::ANIM) {
        children(tracks, &at.key(key::ANIM), Holds::Tracks, level, out);
    }
}

/// The keys of the object at `at` that hold no nodes and do not say what
/// it is.
fn fields_of(value: &Value, at: &Pointer, owner: Owner, out: &mut Vec<Field>) {
    let Some(obj) = value.as_object() else {
        return;
    };
    out.extend(
        obj.keys()
            .filter(|key| !holds_nodes(owner, key) && !protected(owner, key))
            .map(|key| Field {
                at: at.key(key),
                owner,
            }),
    );
}

/// Whether `key` of an object owned as `owner` holds nodes.
fn holds_nodes(owner: Owner, key: &str) -> bool {
    let named = |holds: &[(&str, Holds)]| holds.iter().any(|(k, _)| *k == key);
    match owner {
        Owner::Scene => named(&SCENE_HOLDS),
        Owner::Comp => named(&COMP_HOLDS),
        Owner::Layer => named(&LAYER_HOLDS) || ITEM_LISTS.iter().any(|(k, _)| *k == key),
        Owner::Item(kind) => key == key::ANIM || (kind.items().is_some() && key == kind.name),
    }
}

/// Whether `key` says what its object is.
fn protected(owner: Owner, key: &str) -> bool {
    match owner {
        Owner::Scene => SCENE_REQUIRED.contains(&key) || key == key::MOTION,
        Owner::Comp => COMP_REQUIRED.contains(&key),
        Owner::Layer => key == key::ID || CONTENT_KEYS.contains(&key),
        Owner::Item(kind) => key == kind.name,
    }
}

#[cfg(test)]
#[path = "../tests/unit/tree.rs"]
mod tests;
