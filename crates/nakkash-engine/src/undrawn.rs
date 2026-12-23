//! What a scene holds that this build reads and keeps but does not draw
//! yet: the items of a layer's `finish` ([D99]) other than a `shadow`
//! ([D171]), an `outer-glow`, `inset-shadow`, `inner-glow` or `outline`
//! ([D226]), or a colour `overlay` laid by `normal`, which the renderer draws
//! as the layer's last effect. The format reads every finish, the scene
//! compiles and evaluates it, and the renderer leaves the others out. A
//! session says so once, when it opens, through the [`TARGET`] log target,
//! which the CLI shows whatever its log level, as it shows deprecations.
//!
//! [D99]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D099-layer-finishes-draw-where-the-layer-lands.md
//! [D171]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D171-layer-finish-shadows-render-where-the-layer-lands.md
//! [D226]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D226-outline-inner-shadow-and-glow-finishes.md

use std::fmt;

use nakkash_format::Scene;
use nakkash_format::item::Item;

/// The `tracing` target of the note, which the CLI shows whatever its log
/// level.
pub const TARGET: &str = "nakkash::undrawn";

/// How many layers the note names before it counts the rest.
const NAMED: usize = 5;

/// The layers of a scene whose finish this build does not draw yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Undrawn {
    /// The address of each such layer, in paint order, at every place it
    /// lands: a composition drawn twice is named twice.
    pub layers: Vec<String>,
}

impl Undrawn {
    /// The layers of `scene`, at any depth, with a finish item that is not
    /// hidden and that this build does not draw ([`drawn`]); `None` when
    /// there is none.
    pub fn of(scene: &Scene) -> Option<Undrawn> {
        let layers: Vec<String> = scene
            .addresses()
            .into_iter()
            .filter(|address| {
                scene.find(address).is_some_and(|layer| {
                    layer.finish.iter().any(|item| !item.hidden && !drawn(item))
                })
            })
            .map(|address| address.to_string())
            .collect();
        (!layers.is_empty()).then_some(Undrawn { layers })
    }

    /// Logs the note for `scene`, if it has one.
    pub(crate) fn warn(scene: &Scene) {
        if let Some(undrawn) = Undrawn::of(scene) {
            tracing::warn!(target: TARGET, "{undrawn}");
        }
    }
}

/// Whether this build draws the finish item `item`: a `shadow` ([D171]),
/// an `outer-glow`, `inset-shadow`, `inner-glow` or `outline` ([D226]), or
/// a colour `overlay` laid by `normal` ([D112]).
///
/// [D226]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D226-outline-inner-shadow-and-glow-finishes.md
/// [D112]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D112-a-colour-overlay-laid-by-normal-is-drawn-as-its-layer-last.md
/// [D171]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D171-layer-finish-shadows-render-where-the-layer-lands.md
pub fn drawn(item: &Item) -> bool {
    matches!(
        item.kind.name,
        "shadow"
            | "outer-glow"
            | "inset-shadow"
            | "inner-glow"
            | "outline"
            | "bevel-emboss"
            | "gradient-overlay"
    ) || (item.kind.name == "overlay" && item.setting("mode") == "normal")
}

impl fmt::Display for Undrawn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let count = self.layers.len();
        let (layers, has) = match count {
            1 => ("layer", "has"),
            _ => ("layers", "have"),
        };
        write!(
            f,
            "{count} {layers} {has} a `finish`, which this build reads and keeps but does not \
             draw yet (D99): {}",
            self.layers
                .iter()
                .take(NAMED)
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join(", ")
        )?;
        match count.saturating_sub(NAMED) {
            0 => Ok(()),
            rest => write!(f, " and {rest} more"),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/undrawn.rs"]
mod tests;
