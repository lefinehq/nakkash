//! Where a layer stands on a draft's canvas and the keys it moves by.

use std::ops::Range;

use nakkash_format::Result;
use nakkash_raster::kurbo::{Rect, Size};

use super::keys::{Channel, Key, fit};
use super::model::{Lane, Moving, Segment, Stand};
use super::shots::{Pose, Sample, Sampled, Shot, poses};
use super::{Cover, Writer};

/// How far a fitted place, or the edge of a picture that grows or turns, may
/// lie from the scene's, in px of the canvas.
const NEAR: f64 = 0.25;
/// The same for opacity and for a sound's gain.
const NEAR_OPACITY: f64 = 0.002;
/// The least and the most a turn may be off, in degrees.
const NEAR_TURN: (f64, f64) = (0.02, 0.5);

/// A picture to lay on the timeline.
pub(super) struct Laid {
    pub(super) material: String,
    /// Its size in its file's px, as much of it as is shown.
    pub(super) size: Size,
    /// Where that lies, in the layer's own coordinates.
    pub(super) on: Rect,
    /// Where in its file it starts, in µs.
    pub(super) source: i64,
    pub(super) speed: f64,
    pub(super) extra: Vec<String>,
}

impl Writer<'_> {
    /// Lays the runs of a flat picture, `laid` for each. `false`, and
    /// nothing laid, when it stands as no flat picture does.
    pub(super) fn pictures(
        &mut self,
        shot: &Shot,
        sampled: &Sampled,
        runs: &[Range<usize>],
        laid: &dyn Fn(&Range<usize>) -> Laid,
    ) -> Result<bool> {
        self.lose_around(shot, sampled);
        let (width, height) = self.draft.size();
        for run in runs {
            let samples: Vec<&Sample> = sampled.samples[run.clone()].iter().flatten().collect();
            let Laid {
                material,
                size,
                on,
                source,
                speed,
                extra,
            } = laid(run);
            let Some((poses, mirrored)) = poses(&samples, on.center()) else {
                self.report().lose("its slant, and with it part of it");
                continue;
            };
            // At a scale of 1 a picture is as large as fits the canvas.
            let fits = (width / size.width).min(height / size.height);
            let own = [
                on.width() / (size.width * fits),
                on.height() / (size.height * fits),
            ];
            let (stand, moving) =
                self.motion(shot, run, &samples, &poses, mirrored, on.size(), own);
            self.lay(
                Lane::Picture,
                run.clone(),
                material,
                Some(source),
                speed,
                stand,
                moving,
                extra,
            );
            self.cover(&poses, on.size());
        }
        Ok(true)
    }

    #[expect(clippy::too_many_arguments, reason = "the parts of one segment")]
    pub(super) fn lay(
        &mut self,
        lane: Lane,
        frames: Range<usize>,
        material: String,
        source: Option<i64>,
        speed: f64,
        mut stand: Stand,
        mut moving: Vec<(Moving, Vec<Key>, usize)>,
        extra: Vec<String>,
    ) {
        if lane == Lane::Text {
            // The editor reads the opacity of a text from its material, or
            // from keys of its own, and not from its clip.
            stand.opacity = 1.0;
            for (what, ..) in &mut moving {
                if *what == Moving::Opacity {
                    *what = Moving::TextOpacity;
                }
            }
        }
        self.covers.push(Cover {
            layer: self.layers.len() - 1,
            text: lane == Lane::Text,
            frames: frames.clone(),
            boxes: Vec::new(),
        });
        self.draft.lay(Segment {
            lane,
            material,
            frames,
            source,
            speed,
            // A video layer plays no sound in a scene.
            volume: if lane == Lane::Picture { 0.0 } else { 1.0 },
            stand: Some(stand),
            moving,
            extra,
        });
    }

    /// Where the picture laid last shows, at `poses`.
    pub(super) fn cover(&mut self, poses: &[Pose], size: Size) {
        let cover = self.covers.last_mut().expect("a picture was laid");
        cover.boxes = poses
            .iter()
            .map(|pose| {
                let (sin, cos) = pose.turn.to_radians().sin_cos();
                let (w, h) = (size.width * pose.scale[0], size.height * pose.scale[1]);
                Rect::from_center_size(
                    pose.centre,
                    (
                        (w * cos).abs() + (h * sin).abs(),
                        (w * sin).abs() + (h * cos).abs(),
                    ),
                )
            })
            .collect();
    }

    /// Where a picture `size` large in its own coordinates stands at the
    /// first of `poses`, and the keys it moves by after it. `own` is the
    /// scale, in the draft's terms, of a pose whose scale is 1.
    #[expect(clippy::too_many_arguments, reason = "one picture's motion")]
    pub(super) fn motion(
        &mut self,
        shot: &Shot,
        run: &Range<usize>,
        samples: &[&Sample],
        poses: &[Pose],
        mirrored: bool,
        size: Size,
        own: [f64; 2],
    ) -> (Stand, Vec<(Moving, Vec<Key>, usize)>) {
        let (width, height) = self.draft.size();
        let hints: Vec<usize> = self
            .scene
            .hints(shot)
            .range(run.clone())
            .map(|frame| frame - run.start)
            .collect();
        let channel = |tolerance: f64, value: &dyn Fn(usize) -> f64| Channel {
            values: (0..poses.len()).map(value).collect(),
            tolerance,
        };
        let edge = |side: f64, own: f64| NEAR * own / (side / 2.0).max(1.0);
        let place = [
            channel(NEAR / (width / 2.0), &|i| {
                poses[i].centre.x / (width / 2.0) - 1.0
            }),
            channel(NEAR / (height / 2.0), &|i| {
                1.0 - poses[i].centre.y / (height / 2.0)
            }),
        ];
        let scale = [
            channel(edge(size.width, own[0]), &|i| poses[i].scale[0] * own[0]),
            channel(edge(size.height, own[1]), &|i| poses[i].scale[1] * own[1]),
        ];
        let uniform = scale[0]
            .values
            .iter()
            .zip(&scale[1].values)
            .all(|(x, y)| (x - y).abs() <= scale[0].tolerance.min(scale[1].tolerance));
        let reach = poses
            .iter()
            .map(|p| (size.width * p.scale[0]).hypot(size.height * p.scale[1]) / 2.0)
            .fold(1.0_f64, f64::max);
        let turn = [channel(
            (NEAR / reach).to_degrees().clamp(NEAR_TURN.0, NEAR_TURN.1),
            &|i| poses[i].turn,
        )];
        let opacity = [channel(NEAR_OPACITY, &|i| samples[i].opacity)];
        let stand = Stand {
            x: place[0].values[0],
            y: place[1].values[0],
            scale: [scale[0].values[0], scale[usize::from(!uniform)].values[0]],
            turn: turn[0].values[0],
            opacity: opacity[0].values[0],
            mirrored,
            uniform,
        };
        let mut moving = Vec::new();
        let mut count = 0;
        let sides: &[Moving] = match uniform {
            true => &[Moving::ScaleX],
            false => &[Moving::ScaleX, Moving::ScaleY],
        };
        let groups: [(&[Channel], &[Moving]); 4] = [
            (&place, &[Moving::X, Moving::Y]),
            (&scale[..sides.len()], sides),
            (&turn, &[Moving::Turn]),
            (&opacity, &[Moving::Opacity]),
        ];
        for (channels, names) in groups {
            let keys = fit(channels, &hints);
            if keys.is_empty() {
                continue;
            }
            count += keys.len();
            for (channel, &name) in names.iter().enumerate() {
                moving.push((name, keys.clone(), channel));
            }
        }
        self.report().keys += count;
        (stand, moving)
    }
}

/// The opacity `samples` rest at, or 1 when it moves: keys hold it then.
pub(super) fn still_opacity(samples: &[&Sample]) -> f64 {
    let opacity = Channel {
        values: samples.iter().map(|sample| sample.opacity).collect(),
        tolerance: NEAR_OPACITY,
    };
    match fit(std::slice::from_ref(&opacity), &[]).is_empty() {
        true => opacity.values.first().copied().unwrap_or(1.0),
        false => 1.0,
    }
}
