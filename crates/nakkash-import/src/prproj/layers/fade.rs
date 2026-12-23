//! Transitions as fades. A dissolve shows the clip that comes in over the
//! one that goes out, more and more of it, each clip as long as the
//! transition needs it; a dip lays its colour over both, all of it at the
//! cut. Any other is a cut, and noted.

use super::{Lowering, MOTION, OPACITY, applied};
use crate::model::{BlendMode, ItemKind, Layer, Span};
use crate::prproj::model::{
    Clip, Component, MediaKind, Source as Shown, Stream as Param, Track, Transition,
    Value as Stored,
};
use crate::timeline::{self, Curve, Dip, Fade, Fades};

/// What a transition does.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    /// The one picture into the other. What of it is not carried over.
    Dissolve(Option<&'static str>),
    /// Through a level of grey.
    Dip(f64),
}

/// The transitions drawn as fades, by match name.
const KINDS: [(&str, Kind); 7] = [
    ("ADBE Cross Dissolve New", Kind::Dissolve(None)),
    ("ADBE Cross Dissolve", Kind::Dissolve(None)),
    (
        "ADBE Film Dissolve",
        Kind::Dissolve(Some("a dissolve in linear light (in the stored values)")),
    ),
    (
        "ADBE Additive Dissolve",
        Kind::Dissolve(Some("a dissolve that adds the pictures (a plain one)")),
    ),
    (
        "AE_Impact_Dissolve",
        Kind::Dissolve(Some("the ease and look of a dissolve (an even, plain one)")),
    ),
    ("ADBE Dip To Black", Kind::Dip(0.0)),
    ("ADBE Dip To White", Kind::Dip(1.0)),
];

/// What of a dissolve between two adjustment clips is not carried over.
const BOTH_ADJUST: &str = "a dissolve between two adjustment clips (each fades by itself, so what is \
                           below shows through at half way)";

/// The smaller scale of a clip's `motion`, as a factor, when it keeps the
/// clip in the middle of the frame, upright, and none of that changes.
fn middling(motion: &Component) -> Option<f64> {
    // The width's own scale is unused while both sides scale as one.
    let apart = !matches!(
        motion.param(4).map(|param| &param.value),
        None | Some(Param::Still(Stored::Switch(true)))
    );
    motion
        .params
        .iter()
        .try_fold(f64::INFINITY, |scale, param| {
            match (param.id, &param.value) {
                (1 | 6, Param::Still(Stored::Point([0.5, 0.5])))
                | (5, Param::Still(Stored::Number(0.0))) => Some(scale),
                (2, Param::Still(Stored::Number(n))) => Some(scale.min(n / 100.0)),
                (3, Param::Still(Stored::Number(n))) if apart => Some(scale.min(n / 100.0)),
                (3, _) if !apart => Some(scale),
                (1 | 2 | 3 | 5 | 6, _) => None,
                _ => Some(scale),
            }
        })
        .map(|scale| if scale.is_finite() { scale } else { 1.0 })
}

impl Track {
    /// The clips `transition` joins, by their places on the track: the one
    /// that ends in it and the one that starts in it.
    pub(super) fn joined(&self, transition: &Transition) -> (Option<usize>, Option<usize>) {
        let span = |clip: &Clip| Span {
            start: clip.start,
            end: clip.end,
        };
        let spans: Vec<Span> = self.clips.iter().map(span).collect();
        timeline::joined(&spans, [transition.start, transition.end])
    }
}

impl Lowering<'_> {
    /// The fades of each clip of `track`, in a frame of `size` px, and what
    /// is laid over them.
    pub(super) fn fades(
        &mut self,
        track: &Track,
        at: &str,
        size: [f64; 2],
    ) -> (Vec<Fades>, Vec<Dip>) {
        let mut fades = vec![Fades::default(); track.clips.len()];
        let mut dips = Vec::new();
        for transition in &track.transitions {
            let Transition {
                match_name,
                start,
                end,
                progress,
                ..
            } = transition;
            let name = transition.name.as_deref().unwrap_or(match_name);
            let (out, into) = track.joined(transition);
            let kind = KINDS
                .iter()
                .find(|(known, _)| known == match_name)
                .map(|(_, kind)| *kind);
            let Some(kind) = kind.filter(|_| out.is_some() || into.is_some()) else {
                self.note(
                    at,
                    format!("the transition `{match_name}` (a cut in its place)"),
                );
                continue;
            };
            match kind {
                Kind::Dissolve(lost) => {
                    if let Some(lost) = lost {
                        self.note(&format!("{at}/{name}"), lost);
                    }
                    let covers = |clip: Option<usize>| {
                        clip.is_some_and(|clip| self.covers(&track.clips[clip], size))
                    };
                    let adjusts =
                        |clip: Option<usize>| clip.is_some_and(|clip| track.clips[clip].adjustment);
                    // An adjustment clip works on what is below it, so the
                    // clip it comes in over must not be: it is whole at once,
                    // under that one as it goes.
                    let under = adjusts(into) && covers(out);
                    // Under a picture that covers the frame a clip stays
                    // whole; under one that does not, it has to go.
                    let covered = covers(into);
                    let whole = |stays: bool, shown: [f64; 2]| Fade {
                        start: *start,
                        end: *end,
                        shown: if stays { [1.0; 2] } else { shown },
                        curve: Curve::Even,
                    };
                    if let Some(into) = into {
                        fades[into].into = Some(whole(under, *progress));
                        fades[into].under = under;
                    }
                    if let Some(out) = out {
                        let going = progress.map(|share| 1.0 - share);
                        fades[out].out = Some(whole(covered, going));
                    }
                    if adjusts(into) && adjusts(out) {
                        self.note(&format!("{at}/{name}"), BOTH_ADJUST);
                    }
                }
                Kind::Dip(level) => {
                    let cut = match (out, into) {
                        (Some(out), Some(_)) => track.clips[out].end.clamp(*start, *end),
                        (Some(_), None) => *end,
                        (None, _) => *start,
                    };
                    dips.push(Dip::new(name, level, [*start, cut, *end]));
                }
            }
        }
        (fades, dips)
    }

    /// Whether the picture of `clip` leaves nothing of a frame of `size` px
    /// uncovered, as far as the project shows: it is no graphic and no
    /// adjustment, and nothing makes it smaller than the frame, moves it, or
    /// lets it be seen through.
    fn covers(&self, clip: &Clip, size: [f64; 2]) -> bool {
        if clip.adjustment {
            return false;
        }
        let Shown::Media(id) = &clip.source else {
            return false;
        };
        let Some(media) = self.project.media.get(id) else {
            return false;
        };
        let seen_through = applied(clip, OPACITY).is_some_and(|opacity| {
            !opacity.masks.is_empty()
                || !matches!(super::blend(opacity), Ok(BlendMode::Normal))
                || opacity.param(1).is_some_and(
                    |param| !matches!(param.value, Param::Still(Stored::Number(n)) if n >= 100.0),
                )
        });
        let Some(scale) = applied(clip, MOTION).map_or(Some(1.0), middling) else {
            return false;
        };
        let fills = match &media.kind {
            MediaKind::Graphic => false,
            MediaKind::File { .. } => {
                let [width, height] = [0, 1].map(|i| f64::from(media.size[i]) / size[i]);
                let fit = match clip.fitted {
                    true => 1.0 / width.max(height),
                    false => 1.0,
                };
                width.min(height) * fit * scale >= 1.0 - 1e-9
            }
            MediaKind::Matte { .. } | MediaKind::Generated { .. } => scale >= 1.0,
        };
        fills && !seen_through
    }

    /// The layer of a colour laid over a track, in a frame of `size` px.
    pub(super) fn dip(&mut self, dip: &Dip, size: [f64; 2]) -> Layer {
        let item = self.item(dip.name(), ItemKind::Footage(dip.footage(size)));
        dip.layer(self.numbers.next(), item, size)
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/prproj/layers/fade.rs"]
mod tests;
