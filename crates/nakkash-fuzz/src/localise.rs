//! Localising a fidelity difference ([D103]): a reference render cannot be
//! drawn again for a reduced scene, so instead of reducing against it, this
//! answers what in nakkash's own frame makes a region what it is.
//!
//! 1. **The influence cone**, exact: delta debugging over the scene's
//!    layers, items and compositions ([`STRUCTURE_PASSES`]) keeping the
//!    region of nakkash's frame bit for bit what the whole scene draws
//!    there. Nothing taken out reaches those pixels in that frame.
//! 2. **Attribution**, by ablation: for each layer and item of the cone,
//!    the region's distance from the reference without it, beside the
//!    whole cone's. A node whose removal lowers the distance draws more
//!    there than the reference shows; one whose removal raises it draws
//!    something the reference has.
//!
//! [`LIMITS`] are reported with every result.
//!
//! [D103]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d103-bugs-are-shrunk-to-minimal-scenes-by-delta-debugging-and-found-by-scenes-generated-from-the-formats-tables-and-judged-by-metamorphic-relations

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use nakkash_format::{Diagnostic, Kind, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::exec::{Run, Runner};
use crate::predicate::{Candidate, Signature, Verdict};
use crate::probe::{Answer, Ask, Request, RequestSchema};
use crate::reduce::edit::{Edit, apply_except};
use crate::reduce::{Options, STRUCTURE_PASSES, Stats, reduce};
use crate::tree::{NodeKind, nodes};

/// What localising cannot tell, said with every result.
pub const LIMITS: [&str; 5] = [
    "it finds where nakkash's frame comes from, never what the reference was drawn from",
    "something the reference draws that the scene does not hold (an effect the import dropped or could not read) leaves no node to blame, and shows only as distance no removal lowers",
    "two nodes that err only together are seen only if removing each lowers the distance",
    "a node drawn too weakly raises the distance when removed, as a correct node does",
    "the reference's own codec floor is distance no node explains",
];

/// The schema a localisation names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Schema {
    /// The first.
    #[serde(rename = "nakkash.Localised.1")]
    V1,
}

/// Where to look.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Region {
    /// The frame.
    pub frame: u32,
    /// Left, top, width and height, in px.
    pub rect: [u32; 4],
    /// The reference frame, a PNG file.
    pub reference: PathBuf,
}

/// A region's distance from the reference.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Distance {
    /// The mean absolute channel difference, in 8-bit levels.
    pub mean: f64,
    /// The largest.
    pub largest: u8,
}

/// One node of the cone, and the distance without it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ablation {
    /// Where it is in the cone's scene.
    pub at: String,
    /// What it is: `layer`, or its item kind.
    pub kind: String,
    /// The distance without it.
    pub without: Distance,
    /// How much its removal lowers the mean distance: positive when the
    /// region is nearer the reference without it.
    pub lowers: f64,
}

/// A localisation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Localised {
    /// `nakkash.Localised.1`.
    pub schema: Schema,
    /// The frame.
    pub frame: u32,
    /// The region.
    pub rect: [u32; 4],
    /// The whole scene's distance in it.
    pub whole: Distance,
    /// What the cone's reduction did.
    pub cone: Stats,
    /// Each layer and item of the cone, the most lowering first.
    pub nodes: Vec<Ablation>,
    /// What it cannot tell.
    pub limits: Vec<String>,
}

/// Localises `region` of `scene`, read as the file `path`,
/// running probes through `runner`. Returns the localisation and the
/// cone's scene.
///
/// # Errors
/// An invalid diagnostic when a probe of the whole scene does not answer,
/// and the format's when `scene` is not a scene.
pub fn localise(
    scene: Value,
    path: &Path,
    runner: &Runner,
    region: &Region,
) -> Result<(Localised, Value)> {
    let ask = |scene: &Value, ask: Ask| -> Option<Answer> {
        let request = Request {
            schema: RequestSchema::V1,
            scene: scene.clone(),
            path: path.to_owned(),
            asks: vec![ask],
        };
        match runner.probe(&request) {
            Run::Observed(observed) if observed.panic.is_none() => {
                observed.answers.into_iter().next()
            }
            _ => None,
        }
    };
    let digest_of = |scene: &Value| match ask(
        scene,
        Ask::Region {
            frame: region.frame,
            rect: region.rect,
        },
    ) {
        Some(Answer::Region { digest }) => Some(digest),
        _ => None,
    };
    let distance_of = |scene: &Value| match ask(
        scene,
        Ask::Error {
            frame: region.frame,
            rect: region.rect,
            reference: region.reference.clone(),
        },
    ) {
        Some(Answer::Error { mean, largest, .. }) => Some(Distance { mean, largest }),
        _ => None,
    };
    let refused = |what: &str| {
        Diagnostic::new(
            Kind::Invalid,
            format!("the whole scene's {what} could not be drawn"),
        )
        .expected("a scene that draws its frame, and a PNG reference")
    };
    let whole_digest = digest_of(&scene).ok_or_else(|| refused("region"))?;
    let whole = distance_of(&scene).ok_or_else(|| refused("distance from the reference"))?;
    let mut same = |c: Candidate<'_>| match digest_of(c.scene) {
        Some(digest) if digest == whole_digest => Verdict::Holds(Signature("region".into())),
        Some(_) => Verdict::Fails,
        None => Verdict::Unresolved("the region could not be drawn".into()),
    };
    let options = Options {
        passes: &STRUCTURE_PASSES,
        ..Options::default()
    };
    let reduced = reduce(scene, vec![region.frame], &mut same, options)?;
    let cone = reduced.scene;
    let mut ablations: Vec<Ablation> = nodes(&cone)
        .into_iter()
        .filter(|node| matches!(node.kind, NodeKind::Layer | NodeKind::Item(_)))
        .filter_map(|node| {
            let without = apply_except(&cone, &[Edit::Remove(node.at.clone())], &BTreeSet::new());
            let distance = distance_of(&without)?;
            Some(Ablation {
                at: node.at.to_string(),
                kind: node.kind.name().to_owned(),
                without: distance,
                lowers: whole.mean - distance.mean,
            })
        })
        .collect();
    ablations.sort_by(|a, b| b.lowers.total_cmp(&a.lowers));
    let localised = Localised {
        schema: Schema::V1,
        frame: region.frame,
        rect: region.rect,
        whole,
        cone: reduced.stats,
        nodes: ablations,
        limits: LIMITS.iter().map(|l| (*l).to_owned()).collect(),
    };
    Ok((localised, cone))
}

#[cfg(test)]
#[path = "../tests/unit/localise.rs"]
mod tests;
