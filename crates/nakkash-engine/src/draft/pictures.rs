//! The layers a draft shows as pictures and clips: their own files where the
//! editor reads them, and nakkash's drawings where it cannot do what the
//! layer does.

use std::fs;
use std::ops::Range;
use std::path::Path;

use nakkash_format::{Diagnostic, Result, Sequence};
use nakkash_raster::Image;
use nakkash_raster::kurbo::{Point, Rect, Size};
use nakkash_scene::{Node, NodeContent, NodeState};

use super::model::{Lane, STILL, Segment, Stand};
use super::motion::Laid;
use super::report::Became;
use super::shots::{Sample, Sampled, Shot, poses, runs};
use super::{Cover, Writer, draw, files, mask, material};

/// The speeds a clip may play at.
pub(super) const SPEEDS: Range<f64> = 0.1..100.0;

impl Writer<'_> {
    /// Lays the scene's background, a picture as long as the scene: the
    /// main track, which this fills, closes any gap between its clips.
    pub(super) fn backdrop(&mut self) -> Result<()> {
        let root = &self.scene.0.root;
        let [r, g, b, _] = root.background;
        let (material, _) = self.solid([r, g, b, 1.0], (root.width, root.height), "background")?;
        self.draft.lay(Segment {
            lane: Lane::Picture,
            material,
            frames: 0..self.frames,
            source: Some(0),
            speed: 1.0,
            volume: 1.0,
            stand: Some(Stand::WHOLE),
            moving: Vec::new(),
            extra: Vec::new(),
        });
        Ok(())
    }

    /// Lays the background of an opened composition.
    pub(super) fn canvas_colour(&mut self, shot: &Shot, sampled: &Sampled) -> Result<()> {
        let canvas = self.scene.canvas(&shot.steps);
        let (colour, on) = (canvas.background, canvas.canvas());
        let (material, size) = self.solid(colour, (on.width(), on.height()), &shot.address)?;
        self.report().became = Became::DrawnPicture;
        self.pictures(shot, sampled, &runs(&sampled.samples), &|_| Laid {
            material: material.clone(),
            size,
            on,
            source: 0,
            speed: 1.0,
            extra: Vec::new(),
        })
        .map(|_| ())
    }

    /// Lays a picture that keeps its form and only moves, as one drawing of
    /// it. `false` when it does not.
    pub(super) fn still(&mut self, shot: &Shot, node: &Node, sampled: &Sampled) -> Result<bool> {
        let shown: Vec<&Sample> = sampled.samples.iter().flatten().collect();
        let plain = sampled.still
            && !sampled.deep
            && node.fx.is_empty()
            && node.finish.is_empty()
            && node.matte.is_none()
            && !matches!(node.content, NodeContent::Comp(_) | NodeContent::Video(_));
        if !plain {
            return Ok(false);
        }
        let Some((all, _)) = poses(&shown, Point::ZERO) else {
            return Ok(false);
        };
        let largest = all
            .iter()
            .flat_map(|pose| pose.scale)
            .fold(1.0_f64, f64::max);
        let Some((image, on)) = draw::alone(self.session, self.scene, shot, sampled, largest)?
        else {
            self.report().lose("it draws nothing");
            return Ok(true);
        };
        let (material, size) = self.picture(&image, &shot.address)?;
        self.report().became = Became::DrawnPicture;
        self.lose_stacking(node);
        if node.mblur {
            self.report().lose("its motion blur");
        }
        self.pictures(shot, sampled, &runs(&sampled.samples), &|_| Laid {
            material: material.clone(),
            size,
            on,
            source: 0,
            speed: 1.0,
            extra: Vec::new(),
        })
    }

    /// Lays a layer as clear drawings of the whole canvas: one picture for a
    /// run that never changes, a clip for any other. `false` when it takes a
    /// clip and none can be written.
    pub(super) fn clip(&mut self, shot: &Shot, node: &Node, sampled: &Sampled) -> Result<bool> {
        let alone = draw::Alone::new(self.session, self.scene, shot);
        // Its words may change within a clip.
        let runs = shown(&sampled.samples);
        let mut moves = Vec::new();
        for run in &runs {
            moves.push(!alone.rests(run)?);
        }
        if moves.contains(&true) && self.options.clips.is_none() {
            return Ok(false);
        }
        self.report().became = match moves.contains(&true) {
            true => Became::DrawnClip,
            false => Became::DrawnPicture,
        };
        self.lose_stacking(node);
        for (run, moves) in runs.into_iter().zip(moves) {
            let material = match (moves, self.options.clips) {
                (true, Some(writer)) => {
                    let name = format!("{}.{}", plain(&shot.address), writer.extension());
                    let (to, path) = self.files.place(files::MEDIA, &name)?;
                    let spec = alone.write(writer, &to, &run)?;
                    let length = self.draft.time(run.end - run.start);
                    let import = self.draft.import(&path, "video", spec.size, length);
                    self.draft.add(
                        "videos",
                        material::video(&path, &import, spec.size, length, material::WHOLE),
                    )
                }
                _ => self.picture(&alone.draw(run.start)?, &shot.address)?.0,
            };
            self.covers.push(Cover {
                layer: self.layers.len() - 1,
                text: false,
                boxes: covered(&sampled.samples[run.clone()]),
                frames: run.clone(),
            });
            self.draft.lay(Segment {
                lane: Lane::Picture,
                material,
                frames: run,
                source: Some(0),
                speed: 1.0,
                volume: 1.0,
                stand: Some(Stand::WHOLE),
                moving: Vec::new(),
                extra: Vec::new(),
            });
        }
        Ok(true)
    }

    /// Lays an image layer as its own file. `false` when the editor may not
    /// read the file, or it stands as no flat picture does.
    pub(super) fn image(&mut self, shot: &Shot, node: &Node, sampled: &Sampled) -> Result<bool> {
        let NodeContent::Image(image) = &node.content else {
            return Ok(false);
        };
        let Some(path) = &image.path else {
            return Ok(false);
        };
        let file = self.session.file(path);
        let Some([width, height]) = self.session.picture_size(path) else {
            return Ok(false);
        };
        if sampled.deep || !stands(sampled) || !is_png_or_jpeg(&file)? {
            return Ok(false);
        }
        let all = Rect::new(0.0, 0.0, width, height);
        let fitted = image.fit.place(image.crop.unwrap_or(all), image.frame);
        // What is asked for past the picture's edge is clear.
        if fitted.shown.intersect(all) != fitted.shown {
            return Ok(false);
        }
        let size = (width as u32, height as u32);
        let path = self.files.copy(&file, files::MEDIA)?;
        let import = self.draft.import(&path, "photo", size, STILL);
        let part = material::part(fitted.shown, all.size());
        let material = self
            .draft
            .add("videos", material::photo(&path, &import, size, part));
        self.report().became = Became::Picture;
        self.lose_looks(node);
        self.pictures(shot, sampled, &runs(&sampled.samples), &|_| Laid {
            material: material.clone(),
            size: fitted.shown.size(),
            on: fitted.rect,
            source: 0,
            speed: 1.0,
            extra: Vec::new(),
        })
    }

    /// Lays a video layer as its own file. `false` when it plays as no clip
    /// on a timeline does, and a clip of it can be drawn instead.
    pub(super) fn video(
        &mut self,
        shot: &Shot,
        node: &Node,
        first: &NodeState,
        sampled: &Sampled,
    ) -> Result<bool> {
        let NodeContent::Video(video) = &node.content else {
            return Ok(false);
        };
        let Some(path) = &video.path else {
            return Ok(false);
        };
        if Sequence::parse(path).is_some() {
            return Ok(false);
        }
        let clip = self.session.clip(path)?;
        let (width, height) = clip.size();
        // Before its file starts and past its end it shows nothing.
        let mut samples = sampled.samples.clone();
        for sample in &mut samples {
            if sample
                .as_ref()
                .is_some_and(|s| clip.shown_at(s.seconds).is_none())
            {
                *sample = None;
            }
        }
        let flat = Sampled {
            samples,
            first: None,
            still: false,
            ..*sampled
        };
        let runs = shown(&flat.samples);
        let fps = self.scene.0.root.fps;
        let seconds = |run: &Range<usize>| -> Vec<f64> {
            flat.samples[run.clone()]
                .iter()
                .flatten()
                .map(|s| s.seconds)
                .collect()
        };
        let mut lost = Vec::new();
        if !runs.iter().all(|r| speed(&seconds(r), fps).is_some()) {
            lost.push("the way its time runs: it plays at one speed");
        }
        if video.cutout.is_some() {
            lost.push("its cutout: the whole frame shows");
        }
        if sampled.deep || !stands(&flat) {
            lost.push("its slant");
        }
        if !lost.is_empty() && self.options.clips.is_some() {
            return Ok(false);
        }
        let all = Rect::new(0.0, 0.0, f64::from(width), f64::from(height));
        let mut fitted = video.fit.place(all, video.frame);
        let (mut extra, mut masked) = (Vec::new(), node.mask.is_empty());
        if let Some(cut) = mask::read(&node.mask, &first.mask) {
            // A hard box is the clip's own crop.
            if let Some(kept) = cut.square() {
                let kept = kept.intersect(fitted.rect);
                fitted.shown = mask::same_part(kept, fitted.rect, fitted.shown);
                fitted.rect = kept;
                masked = true;
            } else if cut.fits(fitted.rect) {
                extra.push(self.draft.add("common_mask", cut.material(fitted.rect)));
                masked = true;
            }
        }
        if fitted.rect.area() <= 0.0 {
            return Ok(false);
        }
        let file = self.session.file(path);
        let path = self.files.copy(&file, files::MEDIA)?;
        let length = material::micros(clip.seconds());
        let import = self.draft.import(&path, "video", (width, height), length);
        let part = material::part(fitted.shown, all.size());
        let material = self.draft.add(
            "videos",
            material::video(&path, &import, (width, height), length, part),
        );
        let report = self.report();
        report.became = Became::Video;
        lost.into_iter().for_each(|what| report.lose(what));
        let known = ["mp4", "mov", "m4v"];
        if !file
            .extension()
            .is_some_and(|e| known.iter().any(|k| e.eq_ignore_ascii_case(k)))
        {
            report.check("whether the editor reads its file");
        }
        self.lose_looks(node);
        if !masked {
            self.report().lose("its mask");
        }
        self.pictures(shot, &flat, &runs, &|run| {
            let at = seconds(run);
            Laid {
                material: material.clone(),
                size: fitted.shown.size(),
                on: fitted.rect,
                source: material::micros(at[0]),
                speed: speed(&at, fps).unwrap_or(1.0),
                extra: extra.clone(),
            }
        })
    }

    /// Adds `image` to the draft's media, named after `name`, and returns
    /// its material and its size.
    pub(super) fn picture(&mut self, image: &Image, name: &str) -> Result<(String, Size)> {
        let size = (image.width(), image.height());
        let name = format!("{}.png", plain(name));
        let path = self.files.write(&image.to_png()?, files::MEDIA, &name)?;
        let import = self.draft.import(&path, "photo", size, STILL);
        let photo = material::photo(&path, &import, size, material::WHOLE);
        Ok((
            self.draft.add("videos", photo),
            Size::new(f64::from(size.0), f64::from(size.1)),
        ))
    }

    /// Adds a picture of one colour, straight RGBA, to the draft's media.
    pub(super) fn solid(
        &mut self,
        colour: [f64; 4],
        size: (f64, f64),
        name: &str,
    ) -> Result<(String, Size)> {
        let side = |px: f64| (px.round() as u32).max(1);
        let (width, height) = (side(size.0), side(size.1));
        let pixel = colour.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
        let pixels = pixel.repeat(width as usize * height as usize);
        self.picture(&Image::new(width, height, pixels)?, name)
    }
}

/// Whether nothing is done to the drawing of `node` that its file, moved,
/// would not show.
pub(super) fn whole(node: &Node) -> bool {
    node.mask.is_empty() && node.fx.is_empty() && node.finish.is_empty() && node.matte.is_none()
}

/// Whether the layer stands as a flat picture in every frame it shows in.
fn stands(sampled: &Sampled) -> bool {
    let shown: Vec<&Sample> = sampled.samples.iter().flatten().collect();
    poses(&shown, Point::ZERO).is_some()
}

/// The runs of frames `samples` show in without a break.
fn shown(samples: &[Option<Sample>]) -> Vec<Range<usize>> {
    let mut runs: Vec<Range<usize>> = Vec::new();
    for i in (0..samples.len()).filter(|&i| samples[i].is_some()) {
        match runs.last_mut() {
            Some(run) if run.end == i => run.end = i + 1,
            _ => runs.push(i..i + 1),
        }
    }
    runs
}

/// The box each of `samples` covers on the canvas.
fn covered(samples: &[Option<Sample>]) -> Vec<Rect> {
    samples
        .iter()
        .flatten()
        .map(|s| s.place.transform_rect_bbox(s.bounds))
        .collect()
}

/// The one speed a file at `seconds`, one a frame, plays at, or `None` when
/// it has none a timeline takes: it stops, turns back or changes its speed.
pub(super) fn speed(seconds: &[f64], fps: f64) -> Option<f64> {
    let [first, .., last] = seconds else {
        return Some(1.0);
    };
    let step = (last - first) / (seconds.len() - 1) as f64;
    let steady = seconds
        .iter()
        .enumerate()
        .all(|(i, s)| (s - first - step * i as f64).abs() * fps < 0.5);
    let speed = step * fps;
    let near = speed.round();
    let speed = if (speed - near).abs() < 1e-6 {
        near
    } else {
        speed
    };
    (steady && SPEEDS.contains(&speed)).then_some(speed)
}

/// `address` as the name of a file.
fn plain(address: &str) -> String {
    address
        .chars()
        .map(|c| match c.is_alphanumeric() || c == '-' {
            true => c,
            false => '_',
        })
        .collect()
}

/// Whether the file at `path` starts as a PNG or a JPEG file does: the
/// pictures every version of the editor reads.
fn is_png_or_jpeg(path: &Path) -> Result<bool> {
    use std::io::Read;
    let mut start = Vec::new();
    fs::File::open(path)
        .and_then(|file| file.take(8).read_to_end(&mut start))
        .map_err(|e| Diagnostic::io("read", path, &e))?;
    Ok(start.starts_with(b"\x89PNG") || start.starts_with(&[0xff, 0xd8, 0xff]))
}

#[cfg(test)]
#[path = "../../tests/unit/draft/pictures.rs"]
mod tests;
