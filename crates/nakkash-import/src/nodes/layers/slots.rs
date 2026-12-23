//! What a macro publishes, as slots: each input it shows on its own panel
//! that one property of the scene follows. A property such an input gives
//! is marked where it is made, wherever its layer ends up, and the marks
//! are read back when every layer has its place.

use std::collections::{HashMap, HashSet};

use serde_json::Value as Json;

use super::{PICTURES, PLUGIN, UNSEEN, UNSEEN_ENDS};
use crate::model::{
    Child, ControlKind, ControlTarget, Group, Item, ItemKind, PanelControl, PathStep,
};
use crate::nodes::graph::{Graph, Id};
use crate::template::Control;

/// What starts the name of a marked property; no name of a file holds it.
const MARK: char = '\u{0}';

/// The published inputs, in the order of their panels.
#[derive(Debug, Default)]
pub(super) struct Slots {
    controls: Vec<Control>,
    /// Which control sets each input of a tool.
    set: HashMap<(Id, String), usize>,
}

impl Slots {
    pub(super) fn new(graph: &Graph<'_>) -> Slots {
        let mut published = Vec::new();
        for id in graph.ids().filter(|id| graph.groups(*id).next().is_none()) {
            let Some(group) = graph.group(id) else {
                continue;
            };
            for input in &group.published {
                if let Some(behind) = graph.behind(id, &input.tool, &input.input) {
                    published.push((id, input, behind));
                }
            }
        }
        let known: HashSet<(Id, String)> = published
            .iter()
            .map(|(_, _, behind)| behind.clone())
            .collect();
        let mut slots = Slots::default();
        for (id, input, behind) in published {
            let (tool, name) = &behind;
            // The three parts of a colour are one control, its red's.
            let part = ["Green", "Blue"].iter().any(|part| {
                name.contains(part) && known.contains(&(*tool, name.replacen(part, "Red", 1)))
            });
            let picture = PICTURES.contains(&name.as_str())
                || ["EffectMask", PLUGIN.1].contains(&name.as_str());
            let unseen = UNSEEN.contains(&name.as_str())
                || UNSEEN_ENDS.iter().any(|end| name.ends_with(end));
            if part || picture || unseen || slots.set.contains_key(&behind) {
                continue;
            }
            slots.controls.push(Control {
                id: format!("{}.{}", graph.tool(id).name, input.id),
                kind: kind(name),
                name: input.name.clone().unwrap_or_else(|| name.clone()),
                value: Json::Null,
                min: input.min,
                max: input.max,
            });
            slots.set.insert(behind, slots.controls.len() - 1);
        }
        slots
    }

    /// Whether the input `name` of `id` is published.
    pub(super) fn sets(&self, id: Id, name: &str) -> bool {
        self.set.contains_key(&(id, name.to_owned()))
    }

    /// What to name the property the input `name` of `id` gives.
    pub(super) fn mark(&self, id: Id, name: &str) -> Option<String> {
        let control = self.set.get(&(id, name.to_owned()))?;
        Some(format!("{MARK}{control}"))
    }

    /// The controls as the panel of the compositions `shown`, each with the
    /// properties marked for it, whose marks are taken away.
    pub(super) fn panel(self, items: &mut [Item], shown: &[u32]) -> Vec<Control> {
        if self.controls.is_empty() {
            return Vec::new();
        }
        let mut targets: Vec<Vec<ControlTarget>> = vec![Vec::new(); self.controls.len()];
        for item in &mut *items {
            let ItemKind::Composition(composition) = &mut item.kind else {
                continue;
            };
            for layer in &mut composition.layers {
                let at = (item.id, layer.id);
                collect(&mut layer.properties, at, &mut Vec::new(), &mut targets);
            }
        }
        let panel: Vec<PanelControl> = self
            .controls
            .iter()
            .zip(targets)
            .filter(|(_, targets)| !targets.is_empty())
            .map(|(control, targets)| PanelControl {
                id: control.id.clone(),
                kind: control.kind,
                targets,
            })
            .collect();
        for item in items {
            if let ItemKind::Composition(composition) = &mut item.kind
                && shown.contains(&item.id)
            {
                composition.panel.clone_from(&panel);
            }
        }
        self.controls
    }
}

/// Finds the marked properties below `group`, at `path` of the layer
/// `(composition, layer)`.
fn collect(
    group: &mut Group,
    (composition, layer): (u32, u32),
    path: &mut Vec<PathStep>,
    targets: &mut [Vec<ControlTarget>],
) {
    let mut groups = 0;
    for child in &mut group.children {
        match child {
            Child::Group(inner) => {
                path.push(PathStep {
                    match_name: inner.match_name.clone(),
                    index: Some(groups),
                });
                groups += 1;
                collect(inner, (composition, layer), path, targets);
                path.pop();
            }
            Child::Property(property) => {
                let marked = property
                    .name
                    .as_deref()
                    .and_then(|name| name.strip_prefix(MARK))
                    .and_then(|control| control.parse::<usize>().ok())
                    .and_then(|control| targets.get_mut(control));
                let Some(found) = marked else {
                    continue;
                };
                property.name = None;
                let mut path = path.clone();
                path.push(PathStep {
                    match_name: property.match_name.clone(),
                    index: None,
                });
                found.push(ControlTarget {
                    composition,
                    layer,
                    path,
                });
            }
        }
    }
}

/// The kind of control that sets the input `name`.
fn kind(name: &str) -> ControlKind {
    match name {
        "StyledText" => ControlKind::Text,
        "Center" | "Pivot" | "Start" | "End" => ControlKind::Point,
        "Angle" | "ZRotation" => ControlKind::Angle,
        "Size" => ControlKind::Scale,
        _ if name.contains("Red") => ControlKind::Color,
        _ => ControlKind::Slider,
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/nodes/layers/slots.rs"]
mod tests;
