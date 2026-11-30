//! Mutation: a scene of the corpus edited with the generator's own pieces
//! ([D103]). A [`Mutation`] inserts a drawn layer, item, track or key,
//! takes a node out, draws a value afresh, names another curve, copies a
//! layer from another scene, or parents, mattes or wraps a layer in a
//! composition. The edits read the same tables as the generator, so a new
//! property or effect is mutated as soon as it is a row.
//!
//! A mutant is repaired and tidied as a reduction's candidate is, then
//! validated; a refused one is counted in the [`Tally`] under
//! `mutate.<mutation>` and not returned.
//!
//! [D103]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d103-bugs-are-shrunk-to-minimal-scenes-by-delta-debugging-and-found-by-scenes-generated-from-the-formats-tables-and-judged-by-metamorphic-relations

use nakkash_format::item::{ItemKind, Primary};
use nakkash_format::property::LAYER as REGISTRY;
use nakkash_format::{CONTENT_KEYS, Document, key};
use serde_json::{Map, Value, json};
use strum::IntoEnumIterator;

use super::draw::{self, Place};
use super::forms::{self, COMP, LAYER, SCENE, Use};
use super::rng::Rng;
use super::{Build, Config, Tally, fits, fresh, items, tracks, values};
use crate::pointer::{Pointer, Step};
use crate::refs;
use crate::tree::{self, ITEM_LISTS, NodeKind, Owner};

/// One way to edit a scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, strum::Display, strum::EnumIter)]
#[strum(serialize_all = "kebab-case")]
pub enum Mutation {
    /// Draws a layer onto the scene's list.
    Layer,
    /// Draws an item onto a list of items, of the list's kinds.
    Item,
    /// Draws tracks onto a layer.
    Track,
    /// Adds a key to a track, at a frame it has no key at.
    Key,
    /// Takes a node out, then repairs what referred to it.
    Remove,
    /// Draws a property, setting or layer key afresh.
    Redraw,
    /// Names another curve on a key.
    Curve,
    /// Copies a layer from another scene of the corpus.
    Copy,
    /// Parents a layer to one before it.
    Parent,
    /// Mattes a layer with one before it.
    Matte,
    /// Moves a layer into a composition of its own, and shows it there.
    Wrap,
}

/// `scene` edited once by a mutation drawn from `rng`, or none when the
/// mutation found nothing to edit or the validation refused the mutant.
pub fn mutate(
    rng: &mut Rng,
    scene: &Value,
    corpus: &[Value],
    config: &Config,
    tally: &mut Tally,
) -> Option<(Mutation, Value)> {
    let all: Vec<Mutation> = Mutation::iter().collect();
    let mutation = *rng.pick(&all)?;
    let place = Space::of(scene)?;
    let mut mutant = scene.clone();
    let edited = match mutation {
        Mutation::Layer => {
            let mut build = Build {
                scene: mutant,
                tally,
                clean: true,
            };
            let ids = ids(&build.scene);
            let comps = comp_ids(&build.scene);
            let drawn = build.layer(
                rng,
                &Pointer::root().key(key::LAYERS),
                place.pair(),
                &ids,
                &comps,
                config,
            );
            return drawn.then_some((mutation, build.scene));
        }
        Mutation::Item => item(rng, &mut mutant, &place),
        Mutation::Track => track(rng, &mut mutant, &place),
        Mutation::Key => add_key(rng, &mut mutant, &place),
        Mutation::Remove => remove(rng, &mut mutant),
        Mutation::Redraw => redraw(rng, &mut mutant, &place),
        Mutation::Curve => recurve(rng, &mut mutant),
        Mutation::Copy => copy(rng, &mut mutant, corpus),
        Mutation::Parent => refer(rng, &mut mutant, key::PARENT, |id, _| json!(id)),
        Mutation::Matte => refer(rng, &mut mutant, key::MATTE, |id, rng| {
            json!(format!(
                "{id} {}",
                rng.pick(&forms::matte_modes()).unwrap_or(&"alpha")
            ))
        }),
        Mutation::Wrap => wrap(rng, &mut mutant, &place),
    };
    edited?;
    refs::repair(&mut mutant);
    tree::tidy(&mut mutant);
    let label = format!("mutate.{mutation}");
    tally.keys += 1;
    match Document::from_value(mutant.clone()) {
        Ok(_) => Some((mutation, mutant)),
        Err(refused) => {
            let refusal = tally.refused.entry(label).or_default();
            refusal.count += 1;
            if refusal.message.is_empty() {
                refusal.message = refused.to_string();
            }
            None
        }
    }
}

/// The scene's canvas and frames, read back through the format.
struct Space {
    /// Its size in px.
    extent: (f64, f64),
    /// Its frames.
    frames: i64,
}

impl Space {
    /// The space of `scene`, or none of a scene the format does not read.
    fn of(scene: &Value) -> Option<Space> {
        let document = Document::from_value(scene.clone()).ok()?;
        let root = &document.scene().root;
        Some(Space {
            extent: (f64::from(root.size.width), f64::from(root.size.height)),
            frames: root.duration.to_frames(root.fps).round() as i64,
        })
    }

    /// The extent and frames, as [`Build::layer`] takes them.
    fn pair(&self) -> ((f64, f64), i64) {
        (self.extent, self.frames)
    }
}

/// The ids of the scene's own layers.
fn ids(scene: &Value) -> Vec<String> {
    scene[key::LAYERS]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|layer| layer[key::ID].as_str().map(str::to_owned))
        .collect()
}

/// The ids of the scene's compositions.
fn comp_ids(scene: &Value) -> Vec<String> {
    scene[key::COMPS]
        .as_object()
        .map_or_else(Vec::new, |comps| comps.keys().cloned().collect())
}

/// A place on the scene's canvas, with `earlier` to name.
fn place<'a>(space: &Space, earlier: &'a [String], layer: &'a Map<String, Value>) -> Place<'a> {
    Place {
        extent: space.extent,
        frames: space.frames,
        earlier,
        comps: &[],
        content: "",
        layer,
        depth: 0,
    }
}

/// The nodes of `scene` of a kind `wanted` takes.
fn nodes_of(scene: &Value, wanted: impl Fn(NodeKind) -> bool) -> Vec<tree::Node> {
    tree::nodes(scene)
        .into_iter()
        .filter(|node| wanted(node.kind))
        .collect()
}

/// The kinds a list of items holds, by the key it is under: a layer's list
/// key, or the kind of the item that holds it.
fn kinds_under(key: &str) -> Option<&'static [ItemKind]> {
    fn find(kinds: &'static [ItemKind], key: &str) -> Option<&'static [ItemKind]> {
        kinds.iter().find_map(|kind| match kind.primary {
            Primary::Items(inner) if kind.name == key => Some(inner),
            // A group holds its own table again: look in it once.
            Primary::Items(inner) if !std::ptr::eq(inner, kinds) => find(inner, key),
            _ => None,
        })
    }
    ITEM_LISTS
        .iter()
        .find(|(list, _)| *list == key)
        .map(|(_, kinds)| *kinds)
        .or_else(|| ITEM_LISTS.iter().find_map(|(_, kinds)| find(kinds, key)))
}

/// Draws an item onto the list an item of the scene is in.
fn item(rng: &mut Rng, scene: &mut Value, space: &Space) -> Option<()> {
    let items = nodes_of(scene, |kind| matches!(kind, NodeKind::Item(_)));
    let node = rng.pick(&items)?;
    let (list, _) = node.at.split_last()?;
    let Some(Step::Key(under)) = list.0.last() else {
        return None;
    };
    let earlier = ids(scene);
    let empty = Map::new();
    let place = place(space, &earlier, &empty);
    let kinds: Vec<&'static ItemKind> = kinds_under(under)?
        .iter()
        .filter(|kind| items::usable(kind, &place))
        .collect();
    let kind = rng.pick(&kinds)?;
    let drawn = items::item(rng, kind, &place);
    list.get_mut(scene)?.as_array_mut()?.push(drawn);
    Some(())
}

/// Draws tracks of the layer registry onto a layer, of what fits it.
fn track(rng: &mut Rng, scene: &mut Value, space: &Space) -> Option<()> {
    let layers = nodes_of(scene, |kind| kind == NodeKind::Layer);
    let node = rng.pick(&layers)?;
    let layer = node.at.get(scene)?.as_object()?.clone();
    let content = CONTENT_KEYS
        .iter()
        .find(|key| layer.contains_key(**key))
        .copied()
        .unwrap_or("");
    let place = Place {
        content,
        ..place(space, &[], &layer)
    };
    let drawn = tracks::anim(rng, &REGISTRY, &place)?;
    let layer = node.at.get_mut(scene)?.as_object_mut()?;
    let anim = layer
        .entry(key::ANIM)
        .or_insert_with(|| json!({}))
        .as_object_mut()?;
    // A property is animated whole or by its components, so a drawn track
    // of one the layer animates already is dropped.
    let animated: Vec<_> = anim.keys().filter_map(|name| fits::prop_of(name)).collect();
    let fresh = drawn
        .into_iter()
        .filter(|(name, _)| fits::prop_of(name).is_none_or(|prop| !animated.contains(&prop)));
    anim.extend(fresh.collect::<Vec<_>>());
    Some(())
}

/// Adds a key to a track of keys, at a frame it has none at, keeping its
/// keys in time order.
fn add_key(rng: &mut Rng, scene: &mut Value, space: &Space) -> Option<()> {
    let found = nodes_of(scene, |kind| kind == NodeKind::Track);
    let node = rng.pick(&found)?;
    let keys = node.at.get_mut(scene)?.as_array_mut()?;
    let frames: Vec<i64> = keys.iter().filter_map(|k| k[0].as_i64()).collect();
    let frame = rng.int(0, space.frames);
    let index = match frames.len() == keys.len() && !frames.contains(&frame) {
        true => frames.iter().take_while(|f| **f < frame).count(),
        false => return None,
    };
    let mut key = keys.get(index.min(keys.len().saturating_sub(1)))?.clone();
    key[0] = json!(frame);
    keys.insert(index, key);
    Some(())
}

/// Takes out a node.
fn remove(rng: &mut Rng, scene: &mut Value) -> Option<()> {
    let all = tree::nodes(scene);
    let node = rng.pick(&all)?;
    node.at.remove(scene).map(|_| ())
}

/// Draws one value afresh: a property of its owner's registry, a setting
/// of its item's kind, or a key of the layer, composition or scene tables.
fn redraw(rng: &mut Rng, scene: &mut Value, space: &Space) -> Option<()> {
    let fields = tree::values(scene);
    let field = rng.pick(&fields)?;
    let (_, Step::Key(name)) = field.at.split_last()? else {
        return None;
    };
    let name = name.clone();
    let earlier = ids(scene);
    let empty = Map::new();
    let place = place(space, &earlier, &empty);
    let property = |registry: &'static nakkash_format::property::Registry| {
        registry.rows.iter().find(|spec| spec.name == name)
    };
    let drawn = match field.owner {
        Owner::Item(kind) => match property(kind.registry) {
            Some(spec) => Some(values::value(rng, spec, space.extent)),
            None => kind
                .settings
                .iter()
                .find(|s| s.name == name)
                .and_then(|s| rng.pick(s.choices))
                .map(|choice| json!(choice)),
        },
        Owner::Layer => match property(&REGISTRY) {
            Some(spec) => Some(values::value(rng, spec, space.extent)),
            None => table_form(rng, &LAYER, &name, &place),
        },
        Owner::Comp => table_form(rng, &COMP, &name, &place),
        Owner::Scene => table_form(rng, &SCENE, &name, &place),
    }?;
    field.at.replace(scene, drawn).map(|_| ())
}

/// A value of the form `table` draws `key` in, when it draws it.
fn table_form(rng: &mut Rng, table: &[forms::Row], key: &str, place: &Place) -> Option<Value> {
    match forms::row(table, key)?.use_ {
        Use::Draw(form, _) | Use::Content(form) => draw::form(rng, form, key, place),
        Use::Left(_) => None,
    }
}

/// Names another curve on a key of a track.
fn recurve(rng: &mut Rng, scene: &mut Value) -> Option<()> {
    let keys = nodes_of(scene, |kind| kind == NodeKind::Key);
    let node = rng.pick(&keys)?;
    let key = node.at.get_mut(scene)?.as_array_mut()?;
    key.truncate(2);
    key.push(json!(tracks::curve(rng)));
    Some(())
}

/// Copies a layer of another scene onto this one's list, under an id of
/// its own; what it named that this scene lacks is repaired after.
fn copy(rng: &mut Rng, scene: &mut Value, corpus: &[Value]) -> Option<()> {
    let other = rng.pick(corpus)?;
    let layers = other[key::LAYERS].as_array()?;
    let mut layer = rng.pick(layers)?.clone();
    let taken = ids(scene);
    layer[key::ID] = json!(fresh(&taken, "l"));
    scene[key::LAYERS].as_array_mut()?.push(layer);
    Some(())
}

/// Writes `key` on a layer of the scene's list, naming a layer before it
/// by the value `of` makes of its id.
fn refer(
    rng: &mut Rng,
    scene: &mut Value,
    key: &str,
    of: impl Fn(&str, &mut Rng) -> Value,
) -> Option<()> {
    let taken = ids(scene);
    let at = match taken.len() {
        0 | 1 => return None,
        n => 1 + rng.below(n - 1),
    };
    let named = rng.pick(&taken[..at])?.clone();
    let value = of(&named, rng);
    scene[key::LAYERS][at]
        .as_object_mut()?
        .insert(key.to_owned(), value);
    Some(())
}

/// Moves a layer of the scene's list into a new composition the size and
/// length of the scene, and shows it there by a layer of the same id.
fn wrap(rng: &mut Rng, scene: &mut Value, space: &Space) -> Option<()> {
    let taken = ids(scene);
    let at = rng.below(taken.len().max(1));
    let id = taken.get(at)?.clone();
    let comp = fresh(&comp_ids(scene), "w");
    let layer = scene[key::LAYERS].as_array_mut()?.get_mut(at)?;
    let inner = std::mem::replace(layer, json!({ key::ID: id, key::COMP: comp }));
    let (w, h) = space.extent;
    let body = json!({
        key::SIZE: format!("{w}x{h}"),
        key::DUR: format!("{}f", space.frames.max(1)),
        key::LAYERS: [inner],
    });
    let comps = scene
        .as_object_mut()?
        .entry(key::COMPS)
        .or_insert_with(|| json!({}));
    comps.as_object_mut()?.insert(comp, body);
    Some(())
}

#[cfg(test)]
#[path = "../../tests/unit/generate/mutate.rs"]
mod tests;
