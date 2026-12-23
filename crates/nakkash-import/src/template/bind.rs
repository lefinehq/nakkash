//! What the controls of a panel drive in a project that does not say
//! ([D352]). A template made in an editing app lists its controls with
//! their names and values, and its project holds texts, colours and
//! outlines without a word about them. So a control is bound by its value:
//! the text or colour of the project that is the same, where as many
//! controls have it as there are places that do. Where the value does not
//! tell, the control is left out, and the report says so.
//!
//! [D352]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D352-a-control-the-project-does-not-keep-is-bound-by-its-value.md

use std::collections::BTreeMap;

use serde_json::Value as Json;

use super::Control;
use crate::model::{
    Child, Color, ControlKind, ControlTarget, Footage, Group, ItemKind, PanelControl, PathStep,
    Project, Property, Source, Stream, Value,
};

/// What a control sets and a property holds, alike when equal.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Told {
    /// A text, its line breaks as `\n`.
    Text(String),
    /// A colour, by its 8-bit levels.
    Color([u8; 3]),
}

impl Told {
    /// What `control` sets, when it is a text or a colour.
    fn set_by(control: &Control) -> Option<Told> {
        match control.kind {
            ControlKind::Text => {
                let text = control.value.pointer("/strDB/0/str")?.as_str()?;
                Some(Told::Text(
                    text.replace("\r\n", "\n").replace(['\r', '\u{3}'], "\n"),
                ))
            }
            ControlKind::Color => {
                let levels: Vec<f64> = control
                    .value
                    .as_array()?
                    .iter()
                    .filter_map(Json::as_f64)
                    .collect();
                let [r, g, b, ..] = levels.as_slice() else {
                    return None;
                };
                Some(Told::Color([*r, *g, *b].map(level)))
            }
            _ => None,
        }
    }

    fn color(color: Color) -> Told {
        Told::Color([color.r, color.g, color.b].map(level))
    }

    /// What `property` holds that no control's slot can set: the colours of
    /// a text's characters, and a text or colour that changes over time.
    fn kept_by(property: &Property) -> Vec<Told> {
        let (values, moves): (Vec<&Value>, bool) = match &property.value {
            Stream::Static(value) => (vec![value], false),
            Stream::Animated(keys) => (keys.iter().map(|key| &key.value).collect(), true),
        };
        let mut kept: Vec<Told> = Vec::new();
        for value in values {
            match value {
                Value::Text(document) => {
                    kept.extend(
                        document
                            .characters
                            .iter()
                            .flat_map(|run| [run.style.fill, run.style.stroke])
                            .flatten()
                            .map(Told::color),
                    );
                    kept.extend(moves.then(|| Told::Text(document.text.clone())));
                }
                Value::Color(color) if moves => kept.push(Told::color(*color)),
                _ => {}
            }
        }
        kept.sort_unstable();
        kept.dedup();
        kept
    }

    /// What `property` holds that a control's slot can set.
    fn held_by(property: &Property) -> Option<Told> {
        match &property.value {
            Stream::Static(Value::Text(document)) => Some(Told::Text(document.text.clone())),
            Stream::Static(Value::Color(color)) => Some(Told::color(*color)),
            _ => None,
        }
    }
}

/// `part` of a colour as its 8-bit level.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to what a byte holds"
)]
fn level(part: f64) -> u8 {
    (part.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// The controls of `panel` with what they drive in `project`, those whose
/// value tells. Of several controls with one value the first drives what is
/// on top.
pub(super) fn bind(project: &Project, panel: &[Control]) -> Vec<PanelControl> {
    // Each place that holds a value, none where no slot can set it.
    let mut places: BTreeMap<Told, Vec<Option<ControlTarget>>> = BTreeMap::new();
    for item in &project.items {
        let composition = match &item.kind {
            ItemKind::Composition(composition) => composition,
            ItemKind::Footage(Footage {
                source: Source::Solid { color },
                ..
            }) => {
                places.entry(Told::color(*color)).or_default().push(None);
                continue;
            }
            _ => continue,
        };
        for layer in &composition.layers {
            let mut path = Vec::new();
            walk(&layer.properties, &mut path, &mut |path, property| {
                for told in Told::kept_by(property) {
                    places.entry(told).or_default().push(None);
                }
                if let Some(told) = Told::held_by(property) {
                    places.entry(told).or_default().push(Some(ControlTarget {
                        composition: item.id,
                        layer: layer.id,
                        path: path.to_vec(),
                    }));
                }
            });
        }
    }
    let mut wanted: BTreeMap<Told, Vec<&Control>> = BTreeMap::new();
    for control in panel {
        if let Some(told) = Told::set_by(control) {
            wanted.entry(told).or_default().push(control);
        }
    }
    wanted
        .into_iter()
        .filter_map(|(told, controls)| {
            let targets = places.remove(&told)?;
            (targets.len() == controls.len()).then(|| controls.into_iter().zip(targets))
        })
        .flatten()
        .filter_map(|(control, target)| {
            Some(PanelControl {
                id: control.id.clone(),
                kind: control.kind,
                targets: vec![target?],
            })
        })
        .collect()
}

/// Gives `found` each property under `group`, with its path from the layer,
/// `path` being that of the group.
fn walk(group: &Group, path: &mut Vec<PathStep>, found: &mut impl FnMut(&[PathStep], &Property)) {
    let mut groups = 0;
    for child in &group.children {
        match child {
            Child::Property(property) => {
                path.push(PathStep {
                    match_name: property.match_name.clone(),
                    index: None,
                });
                found(path, property);
                path.pop();
            }
            Child::Group(inner) => {
                path.push(PathStep {
                    match_name: inner.match_name.clone(),
                    index: Some(groups),
                });
                groups += 1;
                walk(inner, path, found);
                path.pop();
            }
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/template/bind.rs"]
mod tests;
