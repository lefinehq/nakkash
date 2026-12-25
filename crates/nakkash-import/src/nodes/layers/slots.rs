//! What a macro publishes, as slots: each input it shows on its own panel
//! that one property of the scene follows.

use std::collections::HashSet;

use serde_json::Value as Json;

use super::{PICTURES, PLUGIN, UNSEEN, UNSEEN_ENDS};
use crate::marks::Marks;
use crate::model::ControlKind;
use crate::nodes::graph::{Graph, Id};
use crate::template::Control;

/// The published inputs, in the order of their panels, by the tool and the
/// input each sets.
pub(super) fn published(graph: &Graph<'_>) -> Marks<(Id, String)> {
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
    let mut slots = Marks::default();
    for (id, input, behind) in published {
        let (tool, name) = &behind;
        // The three parts of a colour are one control, its red's.
        let part = ["Green", "Blue"].iter().any(|part| {
            name.contains(part) && known.contains(&(*tool, name.replacen(part, "Red", 1)))
        });
        let picture =
            PICTURES.contains(&name.as_str()) || ["EffectMask", PLUGIN.1].contains(&name.as_str());
        let unseen =
            UNSEEN.contains(&name.as_str()) || UNSEEN_ENDS.iter().any(|end| name.ends_with(end));
        if part || picture || unseen {
            continue;
        }
        let control = Control {
            id: format!("{}.{}", graph.tool(id).name, input.id),
            kind: kind(name),
            name: input.name.clone().unwrap_or_else(|| name.clone()),
            value: Json::Null,
            min: input.min,
            max: input.max,
        };
        slots.offer(behind, control);
    }
    slots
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
