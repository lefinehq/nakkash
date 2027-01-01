//! `sound_cut`, `overload` and `no_sound`: what the scene plays, against
//! the files it plays them from ([D534]).
//!
//! A sound that is still going when what plays it ends, without its layer
//! saying so, loses its last words; a mix above full scale is distorted in
//! the file it is written to; and a file that does not read plays nothing.
//! Nothing is drawn for any of them: the routes are asked where they stop
//! ([`nakkash_scene::Route`]), and the mix is made one frame at a time, so
//! no more than a frame of it is held.
//!
//! [D534]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D534-check-hears-the-sound.md

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use nakkash_audio::Sound;
use nakkash_format::address::SCENE;
use nakkash_format::{Address, Kind, Result};
use nakkash_query::{Code, Measure, NoSound, Report, Severity, Unit, Violation};
use nakkash_scene::{Playing, Route, SceneGraph, address_of, routes};

use crate::session::Session;

/// The least level of a sound that is heard, as a share of full scale:
/// -40 dBFS. What a file holds below it is its tail and its noise.
const HEARD: f64 = 0.01;

/// The longest a sound may go on past where it is cut, in seconds: less is
/// not noticed.
const LONGEST_CUT: f64 = 0.1;

/// How far above full scale a mix may peak, in dB: music mastered to full
/// scale decodes to peaks up to about this far above it, unheard.
const MOST_OVER: f64 = 1.0;

/// How many times the frame a route stops in is halved to find where.
const HALVINGS: u32 = 16;

/// The report of the three rules over `session`'s scene, whose graph is
/// `graph`.
///
/// # Errors
/// None of its own: a file that does not read is a finding.
pub(super) fn report(session: &Session, graph: &SceneGraph) -> Result<Report> {
    let mut report = Report::default();
    let frames = session.frames()?;
    let mut playing = Vec::new();
    for route in routes(graph) {
        let Some((first, last)) = heard(&route, graph, frames.end) else {
            continue;
        };
        let found = |code, frames: (u32, u32), measure| Violation {
            severity: Severity::Warning,
            code,
            address: address_of(&route.ids(graph)),
            first_frame: frames.0,
            last_frame: frames.1,
            measure,
            fix: None,
            with: None,
            copies: Vec::new(),
        };
        let sound = match session.sound(route.path()) {
            Ok(sound) => sound,
            Err(why) => {
                let why = match why.kind {
                    Kind::Io => NoSound::Missing,
                    _ => NoSound::Unread,
                };
                let measure = Measure::NoSound(why);
                report
                    .violations
                    .push(found(Code::NoSound, (first, last), measure));
                continue;
            }
        };
        match left(&route, graph, last, &sound) {
            Some(value) if value > LONGEST_CUT => {
                let measure = Measure::Above {
                    value,
                    limit: LONGEST_CUT,
                    unit: Unit::Seconds,
                };
                // What would go on for longer than the whole scene lasts
                // was never to be heard out: it is music laid under it.
                let bed = value > graph.root.duration_frames / graph.root.fps;
                report.violations.push(Violation {
                    severity: match bed {
                        true => Severity::Measured,
                        false => Severity::Warning,
                    },
                    ..found(Code::SoundCut, (last, last), measure)
                });
            }
            _ => report.passed += 1,
        }
        playing.push((route, sound));
    }
    if !playing.is_empty() {
        report.join(overload(session, graph, &playing)?);
    }
    Ok(report)
}

/// The first and the last of `frames` frames at which `route` plays;
/// `None` when it plays at none.
fn heard(route: &Route, graph: &SceneGraph, frames: u32) -> Option<(u32, u32)> {
    let plays = |frame: &u32| route.at(graph, f64::from(*frame)).is_some();
    let first = (0..frames).find(plays)?;
    let last = (first..frames).rev().find(plays)?;
    Some((first, last))
}

/// For how many seconds of the scene `sound` would still be heard where
/// `route` stops playing it, in or after the frame `last`. `None` when the
/// audio layer ends there itself, by its own `span`, or when it does not
/// run forwards there.
fn left(route: &Route, graph: &SceneGraph, last: u32, sound: &Sound) -> Option<f64> {
    let (mut on, mut off) = (f64::from(last), f64::from(last) + 1.0);
    let mut end = route.at(graph, on)?;
    for _ in 0..HALVINGS {
        let middle = f64::midpoint(on, off);
        // Past the scene's last frame there is nothing to play it.
        match route
            .at(graph, middle)
            .filter(|_| middle < graph.root.duration_frames)
        {
            Some(playing) => (on, end) = (middle, playing),
            None => off = middle,
        }
    }
    let Playing {
        seconds,
        gain,
        speed,
    } = end;
    if speed <= 0.0 || ends_itself(route, graph, seconds) {
        return None;
    }
    let rate = f64::from(sound.rate());
    let from = (seconds.max(0.0) * rate) as usize;
    let audible = |sample: &f32| f64::from(sample.abs()) * gain >= HEARD;
    let after = sound
        .channels()
        .iter()
        .filter_map(|channel| channel.get(from..)?.iter().rposition(audible))
        .max()?;
    Some((after + 1) as f64 / rate / speed)
}

/// Whether the audio layer of `route` ends by its own `span` when it has
/// played `seconds` of its time.
fn ends_itself(route: &Route, graph: &SceneGraph, seconds: f64) -> bool {
    let (node, fps) = route.node(graph);
    let frame = node.timing.offset + seconds * fps * node.timing.stretch;
    node.timing.span.is_some_and(|(_, end)| end - frame <= 1.0)
}

/// The report of `overload` on the mix of `playing`, each route with its
/// sound: one line on `scene`, or one pass. It names the run of frames that
/// peaks farthest past [`MOST_OVER`] above full scale: a mix that much
/// lower is within it everywhere.
fn overload(
    session: &Session,
    graph: &SceneGraph,
    playing: &[(Route, Arc<Sound>)],
) -> Result<Report> {
    let routes: Vec<Route> = playing.iter().map(|(route, _)| route.clone()).collect();
    let sound = |route: &Route| {
        let (_, sound) = playing
            .iter()
            .find(|(r, _)| r == route)
            .expect("each route has its sound");
        Ok(Arc::clone(sound))
    };
    let over = Mutex::new(BTreeMap::new());
    session.on_threads(session.frames()?, |frame| {
        let range = f64::from(frame)..f64::from(frame) + 1.0;
        let mix = crate::mix::mix(graph, &routes, range, sound).map_err(|d| (frame, d))?;
        let level = decibels(peak(&mix));
        if level > MOST_OVER {
            over.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(frame, level);
        }
        Ok(())
    })?;
    let over = over.into_inner().unwrap_or_else(PoisonError::into_inner);
    let scene: Address = SCENE.parse().expect("the scene's address");
    Ok(Report {
        passed: usize::from(over.is_empty()),
        violations: super::footage::runs(&over)
            .max_by(|a, b| a.2.total_cmp(&b.2))
            .into_iter()
            .map(|(first_frame, last_frame, value)| Violation {
                severity: Severity::Warning,
                code: Code::Overload,
                address: scene.clone(),
                first_frame,
                last_frame,
                measure: Measure::Above {
                    value,
                    limit: MOST_OVER,
                    unit: Unit::Decibels,
                },
                fix: None,
                with: None,
                copies: Vec::new(),
            })
            .collect(),
    })
}

/// The farthest `sound` goes from silence.
fn peak(sound: &Sound) -> f32 {
    sound
        .channels()
        .iter()
        .flatten()
        .fold(0.0, |peak, sample| peak.max(sample.abs()))
}

/// A level as dB of full scale.
fn decibels(level: f32) -> f64 {
    20.0 * f64::from(level).log10()
}

#[cfg(test)]
#[path = "../../tests/unit/gates/sound.rs"]
mod tests;
