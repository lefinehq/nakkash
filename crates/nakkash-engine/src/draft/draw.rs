//! What nakkash draws for a draft: a layer by itself, on nothing.

use std::ops::Range;
use std::path::Path;

use nakkash_format::property::Prop;
use nakkash_format::{Result, Value};
use nakkash_raster::kurbo::{Affine, Rect, Vec2};
use nakkash_raster::{Image, RenderOptions, frame_identity};
use nakkash_scene::{CompGraph, NodeContent, SceneGraph, evaluate};

use super::shots::{Sampled, SceneAt, Shot, draws_nothing};
use super::{ClipSpec, ClipWriter};
use crate::Session;
use crate::render::Moments;

/// The longest side of a picture, in px.
const LONGEST: f64 = 4096.0;

/// Leaves `keep` the only node of `canvas` that draws, on nothing. The
/// others still carry it, matte it and light it.
fn only(canvas: &mut CompGraph, keep: usize) {
    canvas.background = [0.0; 4];
    for (i, node) in canvas.nodes.iter_mut().enumerate() {
        if i == keep {
            node.blend = "normal";
        } else if !draws_nothing(&node.content) {
            node.hidden = true;
        }
    }
}

/// The layer `shot` drawn in its own coordinates, `scale` times as large,
/// and the box the drawing covers there; `None` when it covers nothing.
/// It must draw the same at every frame it shows in.
///
/// # Errors
/// As drawing a frame.
pub(super) fn alone(
    session: &Session,
    scene: SceneAt<'_>,
    shot: &Shot,
    sampled: &Sampled,
    scale: f64,
) -> Result<Option<(Image, Rect)>> {
    let Some(shown) = sampled.samples.iter().flatten().next() else {
        return Ok(None);
    };
    let bounds = shown.bounds;
    if bounds.width() <= 0.0 && bounds.height() <= 0.0 {
        return Ok(None);
    }
    let (&keep, above) = shot.steps.split_last().expect("a shot has steps");
    let mut root = scene.canvas(above).clone();
    only(&mut root, keep);
    root.nodes[keep].mblur = false;
    let graph = SceneGraph {
        root,
        comps: scene.0.comps.clone(),
    };
    let longest = bounds.width().max(bounds.height());
    let scale = scale.min((LONGEST - 2.0) / longest);
    // A px of room on each side, for soft edges.
    let px = |at: f64| at * scale;
    let (x0, y0) = (px(bounds.x0).floor() - 1.0, px(bounds.y0).floor() - 1.0);
    let (x1, y1) = (px(bounds.x1).ceil() + 1.0, px(bounds.y1).ceil() + 1.0);
    let mut state = evaluate(&graph, shown.frame);
    let node = &mut state.nodes[keep];
    node.transform = Affine::translate(Vec2::new(-x0, -y0)) * Affine::scale(scale);
    node.values[Prop::OPACITY.index()] = Value::Number(1.0);
    let list = session.list_in(&graph, &state, &Moments::new(&graph))?;
    let image = session.draw_sized(&list, ((x1 - x0) as u32, (y1 - y0) as u32))?;
    let on = Rect::new(x0 / scale, y0 / scale, x1 / scale, y1 / scale);
    Ok(Some((image, on)))
}

/// A layer by itself where it lands, on the scene's whole canvas.
pub(super) struct Alone {
    session: Session,
}

impl Alone {
    pub(super) fn new(session: &Session, scene: SceneAt<'_>, shot: &Shot) -> Alone {
        let mut graph = scene.0.clone();
        // Each composition on the way is a copy, so that others that show it
        // too, such as a matte, still show all of it.
        let mut copy: Option<usize> = None;
        for (depth, &step) in shot.steps.iter().enumerate() {
            let index = graph.comps.len();
            let canvas = match copy {
                None => &mut graph.root,
                Some(copy) => &mut graph.comps[copy],
            };
            only(canvas, step);
            // The last step's composition is what is drawn: it stays whole.
            if depth + 1 == shot.steps.len() {
                break;
            }
            if let NodeContent::Comp(inner) = canvas.nodes[step].content {
                canvas.nodes[step].content = NodeContent::Comp(index);
                graph.comps.push(graph.comps[inner].clone());
                copy = Some(index);
            }
        }
        Alone {
            session: session.on_graph(graph),
        }
    }

    /// Whether it draws the same at every frame of `run`.
    ///
    /// # Errors
    /// As making a display list.
    pub(super) fn rests(&self, run: &Range<usize>) -> Result<bool> {
        let (width, height) = self.session.canvas()?;
        let identity = |frame: usize| {
            let list = self.session.display_list(frame as f64)?;
            Ok(frame_identity(
                &list,
                width,
                height,
                RenderOptions::default(),
            ))
        };
        let first = identity(run.start)?;
        for frame in run.clone().skip(1) {
            if identity(frame)? != first {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Its drawing at `frame`.
    ///
    /// # Errors
    /// As drawing a frame.
    pub(super) fn draw(&self, frame: usize) -> Result<Image> {
        self.session.render(frame as f64)
    }

    /// Writes the frames of `run` as a clip at `path`, its colours times its
    /// alpha: the editor lays a clip's colours over what is below as they
    /// are.
    ///
    /// # Errors
    /// As drawing a frame, or the writer's.
    pub(super) fn write(
        &self,
        writer: &dyn ClipWriter,
        path: &Path,
        run: &Range<usize>,
    ) -> Result<ClipSpec> {
        let spec = ClipSpec {
            size: self.session.canvas()?,
            fps: self.session.graph()?.root.fps,
            frames: run.len() as u64,
        };
        let mut file = writer.start(path, spec)?;
        let frames: Vec<u32> = run.clone().map(|frame| frame as u32).collect();
        self.session.render_in_order_list(
            &frames,
            None,
            RenderOptions::default(),
            |_, image| file.push(&premultiplied(image.pixels())),
        )?;
        file.finish()?;
        Ok(spec)
    }
}

/// Straight RGBA8 `pixels` with each colour times its alpha.
fn premultiplied(pixels: &[u8]) -> Vec<u8> {
    let mut pixels = pixels.to_vec();
    for pixel in pixels.chunks_exact_mut(4) {
        let alpha = u32::from(pixel[3]);
        for channel in &mut pixel[..3] {
            *channel = ((u32::from(*channel) * alpha + 127) / 255) as u8;
        }
    }
    pixels
}
