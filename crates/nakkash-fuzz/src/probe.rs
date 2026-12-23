//! A probe: one nakkash process observing one candidate ([D103]).
//!
//! `nakkash probe` reads a [`Request`] (`nakkash.Probe.1`) on stdin and
//! writes what it [`Observed`] (`nakkash.Observed.1`) on stdout: for each
//! of the request's [`Ask`]s, an [`Answer`] of a few numbers or digests,
//! never pixels, and nothing on disk. A panic while observing is caught at
//! the top and reported with its file, line and message, so a crash a
//! candidate causes is one more observation; what cannot unwind (an abort,
//! a signal, a stack overflow) ends the process, which its caller sees
//! ([`crate::exec`]).
//!
//! [`observe`] is what the command runs; the library's own tests and the
//! in-process runner call it directly.
//!
//! [D103]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D103-bugs-are-shrunk-to-minimal-scenes-by-delta-debugging-and.md

use std::any::Any;
use std::panic::{self, AssertUnwindSafe, PanicHookInfo};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use std::str::FromStr;

use nakkash_engine::{Diagnostic, Image, Kind, Quality, RenderOptions, Result, Session};
use nakkash_format::Address;
use nakkash_format::key;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::compare::{Distance, View, distance as how_far, distance_premultiplied};
use crate::tree::layer_pointer;

/// The schema a request names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RequestSchema {
    /// The first.
    #[serde(rename = "nakkash.Probe.1")]
    V1,
}

/// The schema an answer names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ObservedSchema {
    /// The first.
    #[serde(rename = "nakkash.Observed.1")]
    V1,
}

/// What a probe is asked.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    /// `nakkash.Probe.1`.
    pub schema: RequestSchema,
    /// The scene, as written.
    pub scene: Value,
    /// The scene file the scene is read as: its files and its font lock
    /// are found beside it, as that file's are.
    pub path: PathBuf,
    /// What to observe, in order.
    pub asks: Vec<Ask>,
}

/// One thing to observe of a scene.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub enum Ask {
    /// The check's findings.
    Check,
    /// Each frame's digest: the SHA-256 of its RGBA bytes, as `render
    /// --digest` prints it.
    Digests {
        /// The frames.
        frames: Vec<u32>,
    },
    /// The digest of a region of a frame's RGBA bytes, row by row.
    Region {
        /// The frame.
        frame: u32,
        /// Left, top, width and height, in px, cut to the frame.
        rect: [u32; 4],
    },
    /// What each layer shows in a frame: the pixels that change when it is
    /// hidden, and how many of them every layer named shows.
    Ink {
        /// The frame.
        frame: u32,
        /// The layers, by address.
        layers: Vec<String>,
        /// Whether a pixel is also a layer's when hiding it changes the
        /// pixel with the first two layers named trading places: a layer
        /// the other covers, or one drawn in the colour behind it, changes
        /// nothing when hidden in one order, yet meets the other (D220).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        traded: bool,
    },
    /// How far a region of a frame is from the same region of a stored
    /// PNG frame.
    Error {
        /// The frame.
        frame: u32,
        /// Left, top, width and height, in px, cut to both frames.
        rect: [u32; 4],
        /// The stored frame.
        reference: PathBuf,
    },
    /// How far each frame is from the same frame of another scene, seen
    /// through a view: the farthest over the frames.
    Compare {
        /// The other scene, read as the same file.
        other: Value,
        /// The frames.
        frames: Vec<u32>,
        /// How the other's pixels line up with ours.
        view: View,
        /// Whether the other is drawn `fast` rather than `precise`.
        fast: bool,
        /// The level channels are counted past.
        level: u8,
    },
    /// An edit line and its inverse, made in turn: whether the scene's
    /// text and frames are as they were.
    EditInverse {
        /// The edit.
        line: String,
        /// The edit that writes the old value back.
        inverse: String,
        /// The frames.
        frames: Vec<u32>,
    },
    /// Each fix line the check prints, applied on its own: what it left.
    FixClears,
}

/// What one ask observed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub enum Answer {
    /// The check's findings, in its order.
    Check {
        /// The findings.
        findings: Vec<Finding>,
    },
    /// One digest per frame asked, in order.
    Digests {
        /// The digests, `sha256:` and hex.
        digests: Vec<String>,
    },
    /// A region's digest.
    Region {
        /// `sha256:` and hex.
        digest: String,
    },
    /// What each layer shows.
    Ink {
        /// For each layer, the pixels that change when it is hidden.
        pixels: Vec<usize>,
        /// The pixels that change whichever of them is hidden.
        shared: usize,
    },
    /// A region's distance from the stored frame, over its RGBA channels.
    Error {
        /// The mean absolute channel difference, in 8-bit levels.
        mean: f64,
        /// The largest channel difference.
        largest: u8,
        /// The channels compared.
        channels: usize,
    },
    /// How far the other scene's frames are.
    Compare {
        /// The farthest over the frames.
        distance: Distance,
    },
    /// What an edit and its inverse left.
    EditInverse {
        /// Whether the scene's text is as it was.
        text: bool,
        /// Whether every frame is as it was.
        frames: bool,
    },
    /// What the fix lines left: each one the edit refused or that left its
    /// finding, as `<rule> <layer>`.
    FixClears {
        /// The fix lines applied.
        applied: usize,
        /// The fixes the edit refused.
        refused: Vec<String>,
        /// The fixes that left their finding.
        kept: Vec<String>,
    },
    /// The ask could not be answered: the scene did not open or draw, with
    /// the diagnostic's text.
    Failed {
        /// The diagnostic.
        message: String,
    },
}

/// One finding of the check, as a predicate matches it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Finding {
    /// The rule's short name: `offscreen`.
    pub rule: String,
    /// `E` or `W`.
    pub severity: String,
    /// The layer's address, as the check prints it.
    pub layer: String,
    /// The first and last frame it holds over.
    pub frames: [u32; 2],
    /// The fix line it prints, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fix: Option<String>,
}

/// A panic caught while observing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Panic {
    /// The source file it was raised in.
    pub file: String,
    /// Its line there.
    pub line: u32,
    /// Its message.
    pub message: String,
}

/// What a probe observed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Observed {
    /// `nakkash.Observed.1`.
    pub schema: ObservedSchema,
    /// One answer per ask, in order, up to a panic.
    pub answers: Vec<Answer>,
    /// The panic that stopped it, if one did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub panic: Option<Panic>,
}

/// The first panic raised while [`observe`] runs, from any thread.
static RAISED: Mutex<Option<Panic>> = Mutex::new(None);

/// Observes what `request` asks, catching a panic at the top: the answers
/// before it are kept, and the panic is reported.
pub fn observe(request: &Request) -> Observed {
    *RAISED.lock().unwrap_or_else(PoisonError::into_inner) = None;
    let previous = panic::take_hook();
    panic::set_hook(Box::new(record));
    let mut answers = Vec::new();
    let run = panic::catch_unwind(AssertUnwindSafe(|| answer_all(request, &mut answers)));
    panic::set_hook(previous);
    let raised = RAISED.lock().unwrap_or_else(PoisonError::into_inner).take();
    let panic = run
        .err()
        .map(|payload| raised.unwrap_or_else(|| unlocated(payload.as_ref())));
    Observed {
        schema: ObservedSchema::V1,
        answers,
        panic,
    }
}

/// Answers every ask in turn, pushing each answer as it is made, so a
/// panic keeps those before it.
fn answer_all(request: &Request, answers: &mut Vec<Answer>) {
    let opened = open(&request.scene, &request.path);
    for ask in &request.asks {
        let answer = opened
            .as_ref()
            .map_err(Clone::clone)
            .and_then(|session| answer(request, session, ask));
        answers.push(answer.unwrap_or_else(|d| Answer::Failed {
            message: d.to_string(),
        }));
    }
}

/// A session on `scene`, as read from the file `path`.
fn open(scene: &Value, path: &Path) -> Result<Session> {
    Session::open_text(path, scene.to_string())
}

/// One ask's answer, of `request`'s scene open in `session`.
fn answer(request: &Request, session: &Session, ask: &Ask) -> Result<Answer> {
    match ask {
        Ask::Check => Ok(Answer::Check {
            findings: session
                .full_check()?
                .violations
                .iter()
                .map(|v| Finding {
                    rule: v.code.to_string(),
                    severity: v.severity.to_string(),
                    layer: v.address.to_string(),
                    frames: [v.first_frame, v.last_frame],
                    fix: v.fix.clone(),
                })
                .collect(),
        }),
        Ask::Digests { frames } => Ok(Answer::Digests {
            digests: frames
                .iter()
                .map(|f| {
                    session
                        .render(f64::from(*f))
                        .map(|image| digest(image.pixels()))
                })
                .collect::<Result<_>>()?,
        }),
        Ask::Region { frame, rect } => {
            let image = session.render(f64::from(*frame))?;
            Ok(Answer::Region {
                digest: digest(&region(&image, *rect)),
            })
        }
        Ask::Ink {
            frame,
            layers,
            traded,
        } => ink(request, session, *frame, layers, *traded),
        Ask::Error {
            frame,
            rect,
            reference,
        } => {
            let image = session.render(f64::from(*frame))?;
            let bytes =
                std::fs::read(reference).map_err(|e| Diagnostic::io("read", reference, &e))?;
            let stored = Image::from_png(&bytes)?;
            let rect = cut(*rect, &stored);
            let (ours, theirs) = (region(&image, rect), region(&stored, rect));
            Ok(distance(&ours, &theirs))
        }
        Ask::Compare {
            other,
            frames,
            view,
            fast,
            level,
        } => {
            let theirs = open(other, &request.path)?;
            let options = RenderOptions {
                quality: match fast {
                    true => Quality::Fast,
                    false => Quality::Precise,
                },
                ..RenderOptions::default()
            };
            let mut farthest: Option<Distance> = None;
            for frame in frames {
                let ours = session.render(f64::from(*frame))?;
                let drawn = theirs.render_with(f64::from(*frame), options)?;
                let d = match fast {
                    true => distance_premultiplied(&ours, &drawn, *view, *level),
                    false => how_far(&ours, &drawn, *view, *level),
                };
                farthest = Some(farthest.map_or(d, |f| f.worst(d)));
            }
            Ok(Answer::Compare {
                distance: farthest.unwrap_or_default(),
            })
        }
        Ask::EditInverse {
            line,
            inverse,
            frames,
        } => {
            let mut edited = session.variant();
            edited.edit(line)?;
            edited.edit(inverse)?;
            let written = |s: &Session| nakkash_format::write_document(s.document().raw());
            let digests = |s: &Session| -> Result<Vec<String>> {
                frames
                    .iter()
                    .map(|f| s.render(f64::from(*f)).map(|i| digest(i.pixels())))
                    .collect()
            };
            Ok(Answer::EditInverse {
                text: written(session) == written(&edited),
                frames: digests(session)? == digests(&edited)?,
            })
        }
        Ask::FixClears => fix_clears(session),
    }
}

/// Applies each fix line of the check's findings to a copy of the scene,
/// and keeps the fixes the edit refused and those whose finding is still
/// there after.
fn fix_clears(session: &Session) -> Result<Answer> {
    let report = session.full_check()?;
    let (mut applied, mut refused, mut kept) = (0, Vec::new(), Vec::new());
    for finding in &report.violations {
        let Some(fix) = &finding.fix else { continue };
        let name = format!("{} {}", finding.code, finding.address);
        let mut fixed = session.variant();
        applied += 1;
        if fixed.edit(fix).is_err() {
            refused.push(name);
            continue;
        }
        let after = fixed.full_check()?;
        let same = after
            .violations
            .iter()
            .any(|v| v.code == finding.code && v.address == finding.address);
        if same {
            kept.push(name);
        }
    }
    Ok(Answer::FixClears {
        applied,
        refused,
        kept,
    })
}

/// What each of `layers` shows in `frame`: the pixels that change when it
/// alone is hidden, and those every one of them changes. With `traded`,
/// also with the first two trading places, a pixel a layer's when hiding it
/// changes the pixel in either order: where two orders draw a pixel
/// differently, both layers change it in one of them (D220).
fn ink(
    request: &Request,
    session: &Session,
    frame: u32,
    layers: &[String],
    traded: bool,
) -> Result<Answer> {
    let time = f64::from(frame);
    let ids: Vec<Vec<nakkash_format::Id>> = layers
        .iter()
        .map(|address| Ok(Address::from_str(address)?.layers))
        .collect::<Result<_>>()?;
    let at = |scene: &Value, i: usize| {
        layer_pointer(scene, &ids[i])
            .ok_or_else(|| Diagnostic::new(Kind::UnknownName, format!("no layer `{}`", layers[i])))
    };
    let mut orders = vec![(request.scene.clone(), session.render(time)?)];
    if traded && ids.len() >= 2 {
        let (first, second) = (at(&request.scene, 0)?, at(&request.scene, 1)?);
        let mut other = request.scene.clone();
        let (a, b) = (first.get(&request.scene), second.get(&request.scene));
        if let (Some(a), Some(b)) = (a.cloned(), b.cloned()) {
            first.replace(&mut other, b);
            second.replace(&mut other, a);
            let image = open(&other, &request.path)?.render(time)?;
            orders.push((other, image));
        }
    }
    let mut masks: Vec<Vec<bool>> = vec![vec![false; orders[0].1.pixels().len() / 4]; ids.len()];
    for (scene, whole) in &orders {
        for (i, mask) in masks.iter_mut().enumerate() {
            let mut hidden = scene.clone();
            if let Some(Value::Object(layer)) = at(scene, i)?.get_mut(&mut hidden) {
                layer.insert(key::HIDDEN.to_owned(), Value::Bool(true));
            }
            let image = open(&hidden, &request.path)?.render(time)?;
            let changed = whole
                .pixels()
                .chunks_exact(4)
                .zip(image.pixels().chunks_exact(4))
                .map(|(a, b)| a != b);
            mask.iter_mut().zip(changed).for_each(|(m, c)| *m |= c);
        }
    }
    let shared = (0..masks.first().map_or(0, Vec::len))
        .filter(|&i| masks.iter().all(|m| m[i]))
        .count();
    let pixels = masks
        .iter()
        .map(|m| m.iter().filter(|&&x| x).count())
        .collect();
    Ok(Answer::Ink { pixels, shared })
}

/// The SHA-256 of `bytes`, as `render --digest` prints it.
pub fn digest(bytes: &[u8]) -> String {
    let hash = Sha256::digest(bytes);
    let hex: String = hash.iter().map(|b| format!("{b:02x}")).collect();
    format!("sha256:{hex}")
}

/// `rect` cut to `image`.
fn cut([x, y, w, h]: [u32; 4], image: &Image) -> [u32; 4] {
    let (x, y) = (x.min(image.width()), y.min(image.height()));
    [x, y, w.min(image.width() - x), h.min(image.height() - y)]
}

/// The RGBA bytes of `rect` of `image`, cut to it, row by row.
fn region(image: &Image, rect: [u32; 4]) -> Vec<u8> {
    let [x, y, w, h] = cut(rect, image);
    let row = image.width() as usize * 4;
    (y..y + h)
        .flat_map(|r| {
            let start = r as usize * row + x as usize * 4;
            image.pixels()[start..start + w as usize * 4]
                .iter()
                .copied()
        })
        .collect()
}

/// The mean and largest channel difference of two regions; a region of
/// another length is as far as it can be.
fn distance(ours: &[u8], theirs: &[u8]) -> Answer {
    if ours.len() != theirs.len() || ours.is_empty() {
        return Answer::Error {
            mean: 255.0,
            largest: 255,
            channels: ours.len().min(theirs.len()),
        };
    }
    let (sum, largest) = ours
        .iter()
        .zip(theirs)
        .fold((0_u64, 0_u8), |(sum, most), (a, b)| {
            let d = a.abs_diff(*b);
            (sum + u64::from(d), most.max(d))
        });
    #[expect(
        clippy::cast_precision_loss,
        reason = "channel counts are far below 2^52"
    )]
    let mean = sum as f64 / ours.len() as f64;
    Answer::Error {
        mean,
        largest,
        channels: ours.len(),
    }
}

/// The panic hook while observing: keeps the first panic's place and
/// message, and prints nothing.
fn record(info: &PanicHookInfo<'_>) {
    let mut raised = RAISED.lock().unwrap_or_else(PoisonError::into_inner);
    if raised.is_none() {
        let (file, line) = info
            .location()
            .map_or((String::new(), 0), |l| (l.file().to_owned(), l.line()));
        *raised = Some(Panic {
            file,
            line,
            message: message(info.payload()),
        });
    }
}

/// A panic the hook did not see, by its payload alone.
fn unlocated(payload: &(dyn Any + Send)) -> Panic {
    Panic {
        file: String::new(),
        line: 0,
        message: message(payload),
    }
}

/// A panic's message: its text, or a note that it carries none.
fn message(payload: &(dyn Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|s| (*s).to_owned())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "a panic with no message".to_owned())
}

#[cfg(test)]
#[path = "../tests/unit/probe.rs"]
mod tests;
