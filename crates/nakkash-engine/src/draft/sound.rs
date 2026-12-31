//! The sounds of a scene, each the file itself, trimmed, at its speed, its
//! gain by keys.

use std::ops::Range;

use nakkash_format::Result;
use nakkash_format::key::AUDIO;
use nakkash_scene::{Playing, routes};
use serde_json::{Value as Json, json};

use super::keys::{Channel, fit};
use super::model::{Lane, Moving, Segment};
use super::pictures::speed;
use super::report::{Became, DraftLayer};
use super::{Writer, blank, files, material};

/// How far a fitted gain may lie from the scene's.
const NEAR_GAIN: f64 = 0.005;

/// How far the time a sound plays at may stray from a steady run and be
/// part of it, in seconds.
const NEAR_TIME: f64 = 1e-3;

/// The gain that brings a sound of one channel back to its level: the editor
/// shares its power between two speakers, 3 dB down on each, where a scene
/// plays it whole on both.
const ALONE: f64 = std::f64::consts::SQRT_2;

impl Writer<'_> {
    /// Lays every sound the scene plays.
    pub(super) fn sounds(&mut self) -> Result<()> {
        let graph = self.scene.0;
        for route in routes(graph) {
            let id = route.id(graph);
            self.layers.push(DraftLayer::new(id));
            let sound = self
                .session
                .sound(route.path())
                .map_err(|e| e.at(AUDIO).under(nakkash_format::Place::of_layer(id)))?;
            let length = sound.seconds();
            let level = match self.session.channels(route.path())? {
                1 => ALONE,
                _ => 1.0,
            };
            let playing: Vec<Option<Playing>> = (0..self.frames)
                .map(|frame| {
                    route
                        .at(graph, frame as f64)
                        .filter(|p| (0.0..length).contains(&p.seconds))
                })
                .collect();
            let runs = steady(&playing, graph.root.fps);
            if runs.is_empty() {
                self.report().lose("it is never heard");
                continue;
            }
            let path = self
                .files
                .copy(&self.session.file(route.path()), files::MEDIA)?;
            let material = self
                .draft
                .add("audios", music(&path, material::micros(length)));
            for run in runs {
                self.run(&material, &playing[run.clone()], run, level);
            }
        }
        Ok(())
    }

    /// Lays one steady run of a sound, `level` times as loud as it plays.
    fn run(&mut self, material: &str, playing: &[Option<Playing>], run: Range<usize>, level: f64) {
        let seconds: Vec<f64> = playing.iter().flatten().map(|p| p.seconds).collect();
        let gains: Vec<f64> = playing.iter().flatten().map(|p| p.gain * level).collect();
        let Some(speed) = speed(&seconds, self.scene.0.root.fps) else {
            self.report()
                .lose("the part that stands still or plays backwards");
            return;
        };
        let gain = Channel {
            values: gains.clone(),
            tolerance: NEAR_GAIN,
        };
        let keys = fit(&[gain], &[]);
        let report = self.report();
        report.became = Became::Sound;
        report.keys += keys.len();
        self.draft.lay(Segment {
            lane: Lane::Sound,
            material: material.to_owned(),
            frames: run,
            source: Some(material::micros(seconds[0])),
            speed,
            // Its keys hold the gain; a 0 here could be read as muted.
            volume: if keys.is_empty() { gains[0] } else { 1.0 },
            stand: None,
            moving: match keys.is_empty() {
                true => Vec::new(),
                false => vec![(Moving::Volume, keys, 0)],
            },
            extra: Vec::new(),
        });
    }
}

/// The runs of frames a sound plays in at one speed without a break.
fn steady(playing: &[Option<Playing>], fps: f64) -> Vec<Range<usize>> {
    let mut runs: Vec<Range<usize>> = Vec::new();
    for (i, now) in playing.iter().enumerate() {
        let Some(now) = now else { continue };
        let goes_on = i > 0
            && playing[i - 1].is_some_and(|before| {
                (now.speed - before.speed).abs() < 1e-6
                    && (before.seconds + before.speed / fps - now.seconds).abs() < NEAR_TIME
            });
        match runs.last_mut() {
            Some(run) if goes_on && run.end == i => run.end = i + 1,
            _ => runs.push(i..i + 1),
        }
    }
    runs
}

/// The material of the sound file at `path`, `length` µs long.
fn music(path: &str, length: i64) -> Json {
    let name = path.rsplit('/').next().unwrap_or(path);
    blank::over(
        "sound",
        json!({
        "name": name,
        "path": path,
        "duration": length,
        }),
    )
}
