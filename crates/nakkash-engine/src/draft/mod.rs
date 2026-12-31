//! A scene written as a draft: the project folder of a video editor that
//! people cut on a timeline, `draft_info.json` and the media beside it.
//!
//! What the editor has too stays what it is, so it can be edited there: a
//! text is a text, a picture and a video are their own files, and motion is
//! keys. What it has not is drawn: a shape that keeps its form as one clear
//! picture that moves by keys, anything else as a clear clip. Every layer
//! is in the [`DraftReport`], with what the draft does not show of it
//! ([D495]).
//!
//! [D495]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D495-a-scene-is-written-as-a-draft-folder.md

mod blank;
mod draw;
mod files;
mod keys;
mod mask;
mod material;
mod model;
mod motion;
mod pictures;
mod report;
mod shots;
mod sound;
mod text;

use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};

use nakkash_format::{Diagnostic, Kind, Result};
use nakkash_raster::kurbo::Rect;
use nakkash_scene::{Node, NodeContent};
use nakkash_text::Face;
use serde_json::Value as Json;

use crate::Session;

use files::Files;
use model::{Draft, Lane};
use pictures::whole;
pub use report::{Became, DraftLayer, DraftReport};
use shots::{Sample, Sampled, SceneAt, Shot, poses, runs};

/// The file that holds the timeline, by the names the editor reads it by on
/// each system. Both are written, so the folder opens on either.
const TIMELINES: [&str; 2] = ["draft_info.json", "draft_content.json"];
/// The file that lists the project's media.
const PROJECT: &str = "draft_meta_info.json";

/// How a scene is written as a draft.
#[derive(Default)]
pub struct DraftOptions<'a> {
    /// The addresses of layers to draw instead of carrying them over to be
    /// edited: they look as in the scene.
    pub draw: Vec<String>,
    /// What writes the clear clips of what the draft cannot animate, on a
    /// system that can. Without it those layers are left out, and listed.
    pub clips: Option<&'a dyn ClipWriter>,
    /// The time the project says it was made, in µs since 1970.
    pub now: u64,
}

impl std::fmt::Debug for DraftOptions<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DraftOptions")
            .field("draw", &self.draw)
            .field("clips", &self.clips.is_some())
            .field("now", &self.now)
            .finish()
    }
}

/// What a clear clip is to be.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClipSpec {
    /// Its size in px.
    pub size: (u32, u32),
    /// Its frames a second.
    pub fps: f64,
    /// How many frames it holds.
    pub frames: u64,
}

/// Writes video files that keep alpha.
pub trait ClipWriter {
    /// The extension of the files it writes, such as `mov`.
    fn extension(&self) -> &str;

    /// Starts the file at `path`.
    ///
    /// # Errors
    /// The encoder's, or an I/O diagnostic.
    fn start(&self, path: &Path, spec: ClipSpec) -> Result<Box<dyn ClipFile + Send>>;
}

/// A video file being written.
pub trait ClipFile {
    /// Adds a frame of RGBA8 pixels, row by row.
    ///
    /// # Errors
    /// The encoder's, or an I/O diagnostic.
    fn push(&mut self, pixels: &[u8]) -> Result<()>;

    /// Ends the file.
    ///
    /// # Errors
    /// The encoder's, or an I/O diagnostic.
    fn finish(self: Box<Self>) -> Result<()>;
}

/// Writes the scene of `session` as a draft into the new folder `out`, and
/// says what became of each layer.
///
/// # Errors
/// A [`Kind::Conflict`] diagnostic when `out` exists; an unknown-name one
/// for a layer to draw that the scene does not draw; as drawing a frame, or
/// reading or writing a file. A folder half written is removed.
pub fn write_draft(
    session: &Session,
    out: &Path,
    options: &DraftOptions<'_>,
) -> Result<DraftReport> {
    if out.exists() {
        return Err(
            Diagnostic::new(Kind::Conflict, format!("`{}` exists", out.display()))
                .expected("a new folder for the draft: it may hold edits made since"),
        );
    }
    let name = out.file_name().unwrap_or_default().to_string_lossy();
    let part = out.with_file_name(format!(".{name}.part"));
    let part = Unfinished::new(part)?;
    let mut writer = Writer::new(session, &name, &part.0, options)?;
    writer.scene()?;
    let Writer {
        mut draft, layers, ..
    } = writer;
    let write = |file: &str, json: &Json| {
        let path = part.0.join(file);
        fs::write(&path, json.to_string()).map_err(|e| Diagnostic::io("write", &path, &e))
    };
    let timeline = draft.timeline();
    for file in TIMELINES {
        write(file, &timeline)?;
    }
    let folder = std::path::absolute(out).map_err(|e| Diagnostic::io("find", out, &e))?;
    write(PROJECT, &draft.project(&folder, options.now))?;
    fs::rename(&part.0, out).map_err(|e| Diagnostic::io("create", out, &e))?;
    Ok(DraftReport { layers })
}

/// A folder being written, removed when it is dropped under this name.
struct Unfinished(PathBuf);

impl Unfinished {
    fn new(path: PathBuf) -> Result<Unfinished> {
        fs::create_dir_all(path.parent().unwrap_or(Path::new("")))
            .and_then(|()| fs::create_dir(&path))
            .map_err(|e| Diagnostic::io("create", &path, &e))?;
        Ok(Unfinished(path))
    }
}

impl Drop for Unfinished {
    fn drop(&mut self) {
        // Renamed once it is whole: then there is nothing here.
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A scene on its way into a draft.
struct Writer<'a> {
    session: &'a Session,
    scene: SceneAt<'a>,
    options: &'a DraftOptions<'a>,
    faces: &'a [Face],
    frames: usize,
    draft: Draft,
    files: Files,
    layers: Vec<DraftLayer>,
    /// Where each picture laid shows, by the layer it is of, for the texts
    /// it should cover.
    covers: Vec<Cover>,
}

/// Where a layer laid shows, frame by frame, from the run's first.
struct Cover {
    /// Its index in the report.
    layer: usize,
    text: bool,
    frames: Range<usize>,
    boxes: Vec<Rect>,
}

impl<'a> Writer<'a> {
    fn new(
        session: &'a Session,
        name: &str,
        folder: &Path,
        options: &'a DraftOptions<'a>,
    ) -> Result<Writer<'a>> {
        let graph = session.graph()?;
        let frames = session.frames()?.end as usize;
        let root = &graph.root;
        Ok(Writer {
            session,
            scene: SceneAt(graph),
            options,
            faces: session.fonts()?.faces(),
            frames,
            draft: Draft::new(name, (root.width, root.height), root.fps, frames),
            files: Files::new(folder),
            layers: Vec::new(),
            covers: Vec::new(),
        })
    }

    /// Lays the whole scene.
    fn scene(&mut self) -> Result<()> {
        self.backdrop()?;
        let shots = self.scene.shots(&self.options.draw);
        for address in &self.options.draw {
            if !shots.iter().any(|s| !s.backdrop && s.address == *address) {
                return Err(Diagnostic::new(
                    Kind::Missing,
                    format!("no layer `{address}` to draw"),
                )
                .expected(format!(
                    "one of: {}",
                    shots
                        .iter()
                        .map(|s| s.address.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                )));
            }
        }
        let mut sampled: Vec<Sampled> = shots.iter().map(|_| Sampled::default()).collect();
        for frame in 0..self.frames {
            let state = self.session.frame(frame as f64)?;
            for (shot, into) in shots.iter().zip(&mut sampled) {
                self.scene.sample(shot, &state, into);
            }
        }
        for (shot, sampled) in shots.iter().zip(&sampled) {
            self.layers.push(DraftLayer::new(&shot.address));
            self.shot(shot, sampled)
                .map_err(|e| e.under(nakkash_format::Place::of_layer(&shot.address)))?;
        }
        self.covered_texts();
        self.sounds()
    }

    /// The report of the layer being laid.
    fn report(&mut self) -> &mut DraftLayer {
        self.layers.last_mut().expect("a layer is being laid")
    }

    /// Lays one layer.
    fn shot(&mut self, shot: &Shot, sampled: &Sampled) -> Result<()> {
        let scene = self.scene;
        let node = scene.node(shot);
        let Some(first) = &sampled.first else {
            self.report().lose("it never shows");
            return Ok(());
        };
        if shot.backdrop {
            return self.canvas_colour(shot, sampled);
        }
        if node.adjust || matches!(node.content, NodeContent::Filter) {
            let effects = names(&node.fx);
            self.report()
                .lose(format!("its effects on what lies below it: {effects}"));
            return Ok(());
        }
        let drawn = self.options.draw.contains(&shot.address);
        if !drawn {
            match &node.content {
                NodeContent::Text { .. } => return self.text(shot, node, sampled),
                NodeContent::Video(video) if video.path.is_none() => {
                    self.report().lose("it has no file yet");
                    return Ok(());
                }
                NodeContent::Image(image) if image.path.is_none() => {
                    self.report().lose("it has no file yet");
                    return Ok(());
                }
                NodeContent::Image(_) if whole(node) && self.image(shot, node, sampled)? => {
                    return Ok(());
                }
                NodeContent::Video(_) if self.video(shot, node, first, sampled)? => return Ok(()),
                _ => {}
            }
        }
        if self.still(shot, node, sampled)? || self.clip(shot, node, sampled)? {
            return Ok(());
        }
        // No clip can be written here: a picture is still better than none.
        if matches!(node.content, NodeContent::Image(_)) && self.image(shot, node, sampled)? {
            return Ok(());
        }
        self.report().lose(
            "all of it: it moves as only a drawn clip with alpha shows, and those are written on macOS only",
        );
        Ok(())
    }

    /// Lays a text layer, one text for each set of words it shows.
    fn text(&mut self, shot: &Shot, node: &Node, sampled: &Sampled) -> Result<()> {
        self.report().became = Became::Text;
        self.lose_around(shot, sampled);
        self.lose_looks(node);
        if !node.mask.is_empty() {
            self.report().lose("its mask");
        }
        if let NodeContent::Text {
            animators, path, ..
        } = &node.content
        {
            if !animators.is_empty() {
                let count = animators.len();
                let noun = if count == 1 { "animator" } else { "animators" };
                self.report()
                    .lose(format!("its {count} {noun}: its letters move as one"));
            }
            if path.is_some() {
                self.report().lose("the path it stands along");
            }
        }
        if sampled.deep {
            self.report().lose("its place in 3D: it lies flat");
        }
        for run in runs(&sampled.samples) {
            let samples: Vec<&Sample> = sampled.samples[run.clone()].iter().flatten().collect();
            let Some(words) = &samples[0].words else {
                continue;
            };
            let Some(on) = text::block(words) else {
                continue;
            };
            let Some((poses, mirrored)) = poses(&samples, on.center()) else {
                self.report().lose("its slant, and with it all of it");
                self.report().became = Became::LeftOut;
                return Ok(());
            };
            let report = self.layers.last_mut().expect("a layer is being laid");
            let material = text::material(
                words,
                self.faces,
                motion::still_opacity(&samples),
                &mut self.draft,
                &mut self.files,
                report,
            )?;
            if mirrored {
                self.report().check("it is mirrored");
            }
            let (stand, moving) =
                self.motion(shot, &run, &samples, &poses, mirrored, on.size(), [1.0; 2]);
            self.lay(
                Lane::Text,
                run,
                material,
                None,
                1.0,
                stand,
                moving,
                Vec::new(),
            );
            self.cover(&poses, on.size());
        }
        Ok(())
    }

    /// Notes the texts that show above a picture that covers them in the
    /// scene: a draft draws its texts above every picture.
    fn covered_texts(&mut self) {
        for (i, text) in self.covers.iter().enumerate().filter(|(_, c)| c.text) {
            for over in self.covers[i + 1..].iter().filter(|c| !c.text) {
                let from = text.frames.start.max(over.frames.start);
                let to = text.frames.end.min(over.frames.end);
                let meets = (from..to).any(|frame| {
                    let own = text.boxes[frame - text.frames.start];
                    let other = over.boxes[frame - over.frames.start];
                    own.intersect(other).area() > 0.0
                });
                if meets {
                    let name = self.layers[over.layer].layer.clone();
                    self.layers[text.layer].lose(format!(
                        "its place below `{name}`: a draft draws texts above every picture"
                    ));
                }
            }
        }
    }

    /// Notes what the compositions around a layer that stands by itself do
    /// to it in the scene, and here do not.
    fn lose_around(&mut self, shot: &Shot, sampled: &Sampled) {
        if sampled.cut {
            self.report()
                .lose("the edge of its composition, which cuts it in the scene");
        }
        let scene = self.scene;
        let blurred = (1..shot.steps.len()).any(|depth| {
            let (step, above) = shot.steps[..depth].split_last().expect("a depth above 0");
            scene.canvas(above).nodes[*step].mblur
        });
        if blurred {
            self.report().lose("the motion blur of its composition");
        }
    }

    /// Notes what a layer carried over to be edited loses of how it looks.
    fn lose_looks(&mut self, node: &Node) {
        let report = self.report();
        if !node.fx.is_empty() {
            report.lose(format!("its effects: {}", names(&node.fx)));
        }
        if !node.finish.is_empty() {
            report.lose(format!("its finish: {}", names(&node.finish)));
        }
        if node.matte.is_some() {
            report.lose("its matte: all of it shows");
        }
        if node.mblur {
            report.lose("its motion blur");
        }
        self.lose_stacking(node);
    }

    /// Notes what any layer loses of how it lies on those below it.
    fn lose_stacking(&mut self, node: &Node) {
        if node.blend != "normal" {
            self.report()
                .lose(format!("its blend mode, {}", node.blend));
        }
    }
}

/// The names of `items`, each once.
fn names(items: &[nakkash_scene::ItemNode]) -> String {
    let mut names: Vec<&str> = Vec::new();
    for item in items {
        if !names.contains(&item.kind.name) {
            names.push(item.kind.name);
        }
    }
    names.join(", ")
}

#[cfg(test)]
#[path = "../../tests/unit/draft/mod.rs"]
mod tests;
