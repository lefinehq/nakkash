//! `relation NAME`: the relation's test made of the candidate, observed by
//! probes, and judged by its rule. A violation holds with the signature
//! `relation <name>`; a test that cannot be made of the candidate, or a
//! side the format refuses, leaves it unresolved.

use nakkash_format::Document;

use super::Oracle;
use crate::compare::Distance;
use crate::predicate::{Candidate, Signature, Verdict};
use crate::probe::{Answer, Ask};
use crate::relation::{self, Other, Relation, Test, transform};

/// The verdict of the relation `name` on what its test observed: it holds,
/// as a bug does, when the rule was broken.
pub(crate) fn verdict(name: &str, judged: Result<Judged, Verdict>) -> Verdict {
    match judged {
        Ok(Judged { kept: true, .. }) => Verdict::Fails,
        Ok(Judged { kept: false, .. }) => Verdict::Holds(Signature(format!("relation {name}"))),
        Err(verdict) => verdict,
    }
}

/// What a relation's test observed of a candidate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Judged {
    /// Whether the relation's rule was kept.
    pub kept: bool,
    /// How far the two sides were, for a test that draws both.
    pub distance: Option<Distance>,
}

impl Judged {
    /// A judgement with no distance.
    fn of(kept: bool) -> Judged {
        Judged {
            kept,
            distance: None,
        }
    }
}

impl Oracle {
    /// Holds when the relation called `name` is violated on the candidate.
    pub(super) fn relation(&self, c: Candidate<'_>, name: &str) -> Verdict {
        let Some(relation) = relation::named(name) else {
            return Verdict::Unresolved(format!("no relation `{name}`"));
        };
        verdict(name, self.judge(c, relation))
    }

    /// What `relation`'s test observes of the candidate, or the verdict
    /// that leaves it unresolved.
    pub fn judge(&self, c: Candidate<'_>, relation: &Relation) -> Result<Judged, Verdict> {
        let name = relation.name;
        match relation.test {
            Test::Threads(counts) => match self.threads(c, counts) {
                Verdict::Holds(_) => Ok(Judged::of(false)),
                Verdict::Fails => Ok(Judged::of(true)),
                unresolved @ Verdict::Unresolved(_) => Err(unresolved),
            },
            Test::Split => self.split(c).map(Judged::of),
            Test::Pixels(make) => match make(c.scene) {
                Some(other) => self.compare(c, relation, &other, false),
                None => Err(Verdict::Unresolved(format!(
                    "`{name}` cannot be made of the scene"
                ))),
            },
            Test::Reorder => self.reorder(c, relation),
            Test::Fast => match transform::fast(c.scene) {
                Some(other) => self.compare(c, relation, &other, true),
                None => Err(Verdict::Unresolved(format!(
                    "`{name}` leaves out an effect past its most gain"
                ))),
            },
            Test::EditInverse => self.edit_inverse(c).map(Judged::of),
            Test::FixClears => self.fix_clears(c).map(Judged::of),
        }
    }

    /// Whether the candidate's frames drawn as two ranges, each by a probe
    /// of its own, are those one probe draws.
    fn split(&self, c: Candidate<'_>) -> Result<bool, Verdict> {
        let digests = |frames: &[u32]| -> Result<Vec<Answer>, Verdict> {
            self.answers(
                &self.runner,
                c.scene,
                vec![Ask::Digests {
                    frames: frames.to_vec(),
                }],
            )
        };
        let frames = self.all_frames(c)?;
        let (first, second) = frames.split_at(frames.len() / 2);
        let whole = digests(&frames)?;
        let parts = [digests(first)?, digests(second)?];
        let joined: Vec<String> = parts
            .iter()
            .flatten()
            .flat_map(|answer| match answer {
                Answer::Digests { digests } => digests.clone(),
                _ => Vec::new(),
            })
            .collect();
        Ok(matches!(whole.as_slice(), [Answer::Digests { digests }] if *digests == joined))
    }

    /// The candidate's frames and every frame between them, so a range is
    /// split, not a list.
    fn all_frames(&self, c: Candidate<'_>) -> Result<Vec<u32>, Verdict> {
        let first = c.frames.iter().min().copied().unwrap_or(0);
        let last = c.frames.iter().max().copied().unwrap_or(0).max(first + 1);
        Ok((first..=last).collect())
    }

    /// Whether `other`, drawn `fast` or not, keeps the relation's rule
    /// against the candidate over its frames.
    fn compare(
        &self,
        c: Candidate<'_>,
        relation: &Relation,
        other: &Other,
        fast: bool,
    ) -> Result<Judged, Verdict> {
        if let Err(refused) = Document::from_value(other.scene.clone()) {
            return Err(Verdict::Unresolved(format!(
                "`{}` made a scene the format refuses: {refused}",
                relation.name
            )));
        }
        let ask = Ask::Compare {
            other: other.scene.clone(),
            frames: c.frames.to_vec(),
            view: other.view,
            fast,
            level: relation.rule.level(),
        };
        match self.answers(&self.runner, c.scene, vec![ask])?.as_slice() {
            [Answer::Compare { distance }] => Ok(Judged {
                kept: relation.rule.keeps(distance),
                distance: Some(*distance),
            }),
            other => Err(Verdict::Unresolved(format!("a compare answered {other:?}"))),
        }
    }

    /// Trades the first two neighbours that may trade, once their drawings
    /// are seen to share no pixel on any of the candidate's frames, in
    /// either order (D220).
    fn reorder(&self, c: Candidate<'_>, relation: &Relation) -> Result<Judged, Verdict> {
        let unresolved = |why: &str| Verdict::Unresolved(format!("`reorder`: {why}"));
        let (first, a, b) =
            transform::neighbours(c.scene).ok_or_else(|| unresolved("no neighbours"))?;
        let asks = c.frames.iter().map(|&frame| Ask::Ink {
            frame,
            layers: vec![a.clone(), b.clone()],
            traded: true,
        });
        let inks = self.answers(&self.runner, c.scene, asks.collect())?;
        let apart = inks
            .iter()
            .all(|ink| matches!(ink, Answer::Ink { shared: 0, .. }));
        if !apart {
            return Err(unresolved("the neighbours' drawings meet"));
        }
        let other = transform::reorder_at(c.scene, first).ok_or_else(|| unresolved("no trade"))?;
        self.compare(c, relation, &other, false)
    }

    /// Whether an edit of a layer's key and its inverse leave the text and
    /// frames as they were.
    fn edit_inverse(&self, c: Candidate<'_>) -> Result<bool, Verdict> {
        let (line, inverse) = transform::edit_lines(c.scene)
            .ok_or_else(|| Verdict::Unresolved("`edit-inverse`: no layer to edit".to_owned()))?;
        let ask = Ask::EditInverse {
            line,
            inverse,
            frames: c.frames.to_vec(),
        };
        match self.answers(&self.runner, c.scene, vec![ask])?.as_slice() {
            [Answer::EditInverse { text, frames }] => Ok(*text && *frames),
            other => Err(Verdict::Unresolved(format!("an edit answered {other:?}"))),
        }
    }

    /// Whether every fix line applies and clears its finding.
    fn fix_clears(&self, c: Candidate<'_>) -> Result<bool, Verdict> {
        match self
            .answers(&self.runner, c.scene, vec![Ask::FixClears])?
            .as_slice()
        {
            [Answer::FixClears { applied: 0, .. }] => {
                Err(Verdict::Unresolved("`fix-clears`: no fix line".to_owned()))
            }
            [Answer::FixClears { refused, kept, .. }] => Ok(refused.is_empty() && kept.is_empty()),
            other => Err(Verdict::Unresolved(format!("the fixes answered {other:?}"))),
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/oracle/relation.rs"]
mod tests;
