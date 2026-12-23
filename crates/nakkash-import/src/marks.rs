//! The properties of a scene that follow the controls a file publishes, for
//! the formats that publish inputs rather than properties. A property that one
//! control alone gives is marked where it is made, wherever its layer ends up,
//! and the marks are read back when every layer has its place.

use std::collections::HashMap;
use std::hash::Hash;

use crate::model::{Child, ControlTarget, Group, Item, ItemKind, PanelControl, PathStep};
use crate::template::Control;

/// What starts the name of a marked property; no name of a file holds it.
const MARK: char = '\u{0}';

/// The published controls, in the order of their panel, by what in the file
/// each sets.
#[derive(Debug)]
pub(crate) struct Marks<K> {
    controls: Vec<Control>,
    set: HashMap<K, usize>,
}

impl<K> Default for Marks<K> {
    fn default() -> Marks<K> {
        Marks {
            controls: Vec::new(),
            set: HashMap::new(),
        }
    }
}

impl<K: Eq + Hash> Marks<K> {
    /// Adds `control`, which sets `what`; nothing when another does already.
    pub(crate) fn offer(&mut self, what: K, control: Control) {
        if !self.set.contains_key(&what) {
            self.controls.push(control);
            self.set.insert(what, self.controls.len() - 1);
        }
    }

    /// Whether a control sets `what`.
    pub(crate) fn sets(&self, what: &K) -> bool {
        self.set.contains_key(what)
    }

    /// The name of the control that sets `what`.
    pub(crate) fn name(&self, what: &K) -> Option<&str> {
        let control = self.set.get(what)?;
        Some(&self.controls[*control].name)
    }

    /// What to name the property `what` gives.
    pub(crate) fn mark(&self, what: &K) -> Option<String> {
        let control = self.set.get(what)?;
        Some(format!("{MARK}{control}"))
    }

    /// The controls as the panel of the compositions `shown`, each with the
    /// properties marked for it, whose marks are taken away.
    pub(crate) fn panel(self, items: &mut [Item], shown: &[u32]) -> Vec<Control> {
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
