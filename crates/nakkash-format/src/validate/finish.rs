//! The rules of a layer's `finish` ([D99]) beyond its items' own: a finish
//! is laid where its layer lands, from what the layer draws, so a layer
//! that draws nothing of its own takes none. Its items are read through the
//! kinds' registries, as `fx` and `mask` are, by `super::item`.
//!
//! [D99]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D099-layer-finishes-draw-where-the-layer-lands.md

use crate::parse::key::FINISH;
use crate::{Content, Diagnostic, Kind, Layer, Result};

/// The layers a finish lands on, as the error's expected form says them.
const LANDS_ON: &str = "`finish` on a layer that draws: text, a rect, shapes, a composition, \
                        an image or a video";

/// Checks that `layer`, whose finish is not empty, draws something of its
/// own for its finish to land on.
///
/// # Errors
/// A [`Kind::Conflict`] diagnostic at `finish` naming why the layer draws
/// nothing: it adjusts what is below it (a filter layer always does), or
/// it is a pivot, a camera or a sound.
pub(super) fn lands(layer: &Layer) -> Result<()> {
    match (layer.finish.is_empty(), nothing_drawn(layer)) {
        (false, Some(why)) => Err(Diagnostic::new(
            Kind::Conflict,
            format!("{why}, so a finish has nowhere to land"),
        )
        .at(FINISH)
        .expected(LANDS_ON)),
        _ => Ok(()),
    }
}

/// Why `layer` draws nothing of its own, if it draws nothing.
fn nothing_drawn(layer: &Layer) -> Option<&'static str> {
    if layer.adjust {
        return Some("the layer applies its `fx` to what is below it and draws nothing itself");
    }
    match layer.content {
        Content::Pivot => Some("a pivot draws nothing"),
        Content::Bone(_) => Some("a bone draws nothing"),
        Content::Camera(_) => Some("a camera draws nothing"),
        Content::Light(_) => Some("a light draws nothing"),
        Content::Audio(_) => Some("an audio layer draws nothing"),
        // A filter layer always adjusts, so it was answered above.
        Content::Filter => Some("a filter layer draws nothing itself"),
        Content::Text(_)
        | Content::Rect(_)
        | Content::Shapes(_)
        | Content::Comp(_)
        | Content::Image(_)
        | Content::Video(_)
        | Content::Sphere => None,
    }
}

#[cfg(test)]
#[path = "../../tests/unit/validate/finish.rs"]
mod tests;
