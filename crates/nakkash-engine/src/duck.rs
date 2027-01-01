//! Where a scene's sounds duck (step `duck`, [D536]): for each node with a
//! `duck`, when the sounds it comes down under are heard in its list, as
//! the mix plays them there but for any ducking of their own, so the order
//! of the layers does not matter and two may duck under each other.
//!
//! The levels are read from the files before anything is mixed, so a sound
//! is down by the first word and not a moment after it, and any moment of
//! the mix is made alone.
//!
//! [D536]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D536-a-sound-ducks-under-others.md

use std::sync::Arc;

use nakkash_audio::{MIX_RATE, Sound};
use nakkash_format::Result;
use nakkash_scene::{CompGraph, Dip, Route, SceneGraph};

use crate::mix::{Canvas, mix_in};

/// The least level that is heard: -40 dBFS, below speech and above the
/// noise of a room.
const HEARD: f64 = 0.01;
/// The window a level is measured over, in seconds.
const WINDOW: f64 = 0.02;
/// The longest pause that is bridged, in seconds: a breath between two
/// sentences does not bring the music up.
const PAUSE: f64 = 1.0;
/// How long it takes to come down, ending as the sound begins.
const DOWN: f64 = 0.2;
/// How long it takes to come back, from where the sound ends. With
/// [`DOWN`] it fits in any pause that is not bridged.
const BACK: f64 = 0.6;

/// The dips of each node that ducks: its list, its index there, the dips.
pub(crate) type Dips = Vec<(usize, usize, Vec<Dip>)>;

/// The lists of `graph`: the scene's, then each composition's.
fn lists(graph: &SceneGraph) -> impl Iterator<Item = &CompGraph> {
    std::iter::once(&graph.root).chain(&graph.comps)
}

/// Whether any sound of `graph` ducks.
pub(crate) fn any(graph: &SceneGraph) -> bool {
    lists(graph).any(|list| list.nodes.iter().any(|node| node.duck.is_some()))
}

/// The dips of every node of `graph` that ducks, reading each route's file
/// through `sound`. A file that does not read is silent here: the mix says
/// what is wrong with it.
///
/// # Errors
/// As [`mix_in`].
pub(crate) fn dips(
    graph: &SceneGraph,
    sound: impl Fn(&Route) -> Result<Arc<Sound>>,
) -> Result<Dips> {
    let mut dips = Dips::new();
    for (at, list) in lists(graph).enumerate() {
        for (index, node) in list.nodes.iter().enumerate() {
            let Some(duck) = &node.duck else { continue };
            let routes: Vec<Route> = duck
                .under
                .iter()
                .flat_map(|&under| nakkash_scene::routes_from(graph, &list.nodes, under))
                .filter(|route| sound(route).is_ok())
                .collect();
            let canvas = Canvas {
                nodes: &list.nodes,
                fps: list.fps,
            };
            let mixed = mix_in(graph, canvas, &routes, 0.0..list.duration_frames, &sound)?;
            dips.push((at, index, heard(&mixed, list.fps)));
        }
    }
    Ok(dips)
}

/// Gives the nodes of `graph` that duck their `dips`.
pub(crate) fn apply(graph: &mut SceneGraph, dips: &Dips) {
    for (at, index, dips) in dips {
        let list = match at {
            0 => &mut graph.root,
            at => &mut graph.comps[at - 1],
        };
        if let Some(duck) = &mut list.nodes[*index].duck {
            duck.dips.clone_from(dips);
        }
    }
}

/// A dip around each stretch `mixed` is heard in, pauses bridged, in
/// frames of a clock at `fps`.
fn heard(mixed: &Sound, fps: f64) -> Vec<Dip> {
    let window = (WINDOW * f64::from(MIX_RATE)) as usize;
    let level = |at: usize| {
        let loudest = mixed.channels().iter().map(|channel| {
            let run = &channel[at..(at + window).min(channel.len())];
            run.iter().map(|s| f64::from(*s).powi(2)).sum::<f64>() / run.len() as f64
        });
        loudest.fold(0.0, f64::max).sqrt()
    };
    let mut stretches: Vec<(f64, f64)> = Vec::new();
    for at in (0..mixed.frames()).step_by(window) {
        if level(at) < HEARD {
            continue;
        }
        let from = at as f64 / f64::from(MIX_RATE);
        match stretches.last_mut() {
            Some((_, to)) if from - *to <= PAUSE => *to = from + WINDOW,
            _ => stretches.push((from, from + WINDOW)),
        }
    }
    stretches
        .into_iter()
        .map(|(from, to)| Dip {
            falls: (from - DOWN) * fps,
            down: from * fps,
            rises: to * fps,
            back: (to + BACK) * fps,
        })
        .collect()
}

#[cfg(test)]
#[path = "../tests/unit/duck.rs"]
mod tests;
