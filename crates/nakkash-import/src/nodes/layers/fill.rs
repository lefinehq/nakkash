//! Pictures that come from nothing else: colours, gradients and files.

use super::computed::Wants;
use super::{Lowering, Picture, Single, transform_of};
use crate::channel::{Channel, Kind};
use crate::layered::groups;
use crate::map::holds_one_picture;
use crate::model::{
    AlphaStop, Child, Color, ColorStop, Footage, GradientStops, Group, ItemKind, LayerKind,
    Property, Source as Media, Span, Stream, TrackMatte, Value as Kept,
};
use crate::nodes::graph::{Id, Source};
use crate::nodes::model::{Body, Clip, Stop, Value};

use super::place::{Spot, number, vector};

/// A corner of a background, whose colour's inputs start with its name, and
/// what they are by default.
const TOP_LEFT: (&str, f64) = ("TopLeft", 1.0);

impl Lowering<'_> {
    /// The colour or gradient the background `id` fills its picture with.
    pub(super) fn background(&mut self, id: Id) -> Picture {
        let size = self.size(id);
        let span = self.drawn_span(id);
        let kind = self.choice(id, "Type").unwrap_or("Solid".into());
        self.other_fills(id, &kind);
        match kind.as_ref() {
            "Gradient" => self.gradient(id, size, span),
            "Horizontal" | "Vertical" => {
                let far = match kind.as_ref() {
                    "Horizontal" => "TopRight",
                    _ => "BottomLeft",
                };
                let near = self.corner(id, TOP_LEFT.0);
                let far = self.corner(id, far);
                let ends = match kind.as_ref() {
                    "Horizontal" => [[0.0, 0.5], [1.0, 0.5]],
                    _ => [[0.5, 1.0], [0.5, 0.0]],
                };
                let stops = [(0.0, near), (1.0, far)];
                let stops: Vec<Stop> = stops
                    .into_iter()
                    .map(|(offset, color)| Stop { offset, color })
                    .collect();
                let [start, end] =
                    ends.map(|[x, y]| Spot::Sides(Channel::Still(x), Channel::Still(y)));
                self.graded_all(id, size, span, &stops, 1.0, [&start, &end])
            }
            "Corner" => self.colored_corners(id, size, span),
            "Solid" => self.solid(id, size, span),
            other => {
                self.note(id, format!("a `{other}` fill (its first colour alone)"));
                self.solid(id, size, span)
            }
        }
    }

    /// Marks what the background `id` states of other fills than the one of
    /// the type `kind` it has as read: the file keeps it, unused.
    fn other_fills(&mut self, id: Id, kind: &str) {
        const CORNERS: [&str; 4] = ["TopLeft", "TopRight", "BottomLeft", "BottomRight"];
        const GRADIENT: [&str; 7] = [
            "End",
            "Gradient",
            "GradientInterpolationMethod",
            "GradientType",
            "Offset",
            "Repeat",
            "Start",
        ];
        let corners: &[&str] = match kind {
            "Solid" => &["TopRight", "BottomLeft", "BottomRight"],
            "Horizontal" => &["BottomLeft", "BottomRight"],
            "Vertical" => &["TopRight", "BottomRight"],
            "Gradient" => &CORNERS,
            _ => &[],
        };
        for corner in corners {
            for side in ["Red", "Green", "Blue", "Alpha"] {
                self.seen(id, &[&format!("{corner}{side}")]);
            }
        }
        if ["Solid", "Horizontal", "Vertical"].contains(&kind) {
            self.seen(id, &GRADIENT);
        }
    }

    /// The background `id` of a colour in each corner, which keep their
    /// strength where they are see-through.
    fn colored_corners(&mut self, id: Id, size: [f64; 2], span: Span) -> Picture {
        let colors = [["TopLeft", "TopRight"], ["BottomLeft", "BottomRight"]]
            .map(|side| side.map(|corner| self.corner(id, corner)));
        let full = colors.map(|side| side.map(|[r, g, b, _]| [r, g, b, 1.0]));
        let picture = self.four_colors(id, size, span, full);
        let picture = self.masked_by(id, picture);
        if colors.iter().flatten().all(|color| color[3] >= 1.0) {
            return picture;
        }
        // How see-through it is, in greys: a matte on black.
        let greys = colors.map(|side| side.map(|[.., a]| [a, a, a, 1.0]));
        let greys = self.four_colors(id, size, span, greys);
        let greys = self.settled(id, greys);
        let black = Color {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 1.0,
        };
        let black = self.plain(id, size, black, span);
        let mut own = self.matted_with(id, black, greys, false);
        for layer in &mut own.layers {
            if layer.track_matte == TrackMatte::Alpha {
                layer.track_matte = TrackMatte::Luma;
            }
        }
        let own = self.masked_by(id, own);
        self.strong(id, own, picture)
    }

    /// A colour in each corner and all between them: the ramp between the
    /// two at the top, less and less of it down over the one at the foot
    /// ([D455]).
    ///
    /// [D455]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D455-what-the-originals-own-frames-of-a-drp-settle.md
    fn four_colors(
        &mut self,
        id: Id,
        size: [f64; 2],
        span: Span,
        [top, foot]: [[[f64; 4]; 2]; 2],
    ) -> Picture {
        const ACROSS: [[f64; 2]; 2] = [[0.0, 0.5], [1.0, 0.5]];
        const DOWN: [[f64; 2]; 2] = [[0.5, 1.0], [0.5, 0.0]];
        let fades = [[1.0; 4], [1.0, 1.0, 1.0, 0.0]];
        let [fades, top, foot] =
            [(fades, DOWN), (top, ACROSS), (foot, ACROSS)].map(|([near, far], ends)| {
                let stops = [(0.0, near), (1.0, far)];
                let stops = stops.map(|(offset, color)| Stop { offset, color });
                let [start, end] =
                    ends.map(|[x, y]| Spot::Sides(Channel::Still(x), Channel::Still(y)));
                self.filled(id, size, span, |lowering| {
                    lowering.ramp(&stops, 1.0, [&start, &end], size)
                })
            });
        let mut picture = self.matted_with(id, top, fades, false);
        picture.layers.extend(foot.layers);
        self.whole(id, picture, true)
    }

    /// The colour of a corner of `id` at the start.
    fn corner(&mut self, id: Id, corner: &str) -> [f64; 4] {
        let usual = [0.0, 0.0, 0.0, TOP_LEFT.1];
        let mut color = usual;
        for (channel, side) in color.iter_mut().zip(["Red", "Green", "Blue", "Alpha"]) {
            *channel = self.fixed(id, &format!("{corner}{side}"), *channel);
        }
        color
    }

    /// One colour over the whole picture.
    fn solid(&mut self, id: Id, size: [f64; 2], span: Span) -> Picture {
        let [red, green, blue] = ["Red", "Green", "Blue"]
            .map(|side| self.number(id, &format!("{}{side}", TOP_LEFT.0), 0.0));
        let alpha = self.number(id, &format!("{}Alpha", TOP_LEFT.0), TOP_LEFT.1);
        let red_name = format!("{}Red", TOP_LEFT.0);
        // A colour someone else sets is a paint, which a slot can hold.
        let set = self.slots.sets(&(id, red_name.clone()));
        let picture = match (red.still(), green.still(), blue.still()) {
            (Some(r), Some(g), Some(b)) if !set => {
                self.plain(id, size, Color { r, g, b, a: 1.0 }, span)
            }
            _ => self.filled(id, size, span, |lowering| {
                let color = lowering.stream(&[&red, &green, &blue], Kind::Straight, color);
                Group::new(
                    "ADBE Vector Graphic - Fill",
                    vec![lowering.colored(id, &red_name, "ADBE Vector Fill Color", color)],
                )
            }),
        };
        let black = [red, green, blue]
            .iter()
            .all(|channel| channel.still() == Some(0.0));
        let name = format!("{}Alpha", TOP_LEFT.0);
        let picture = self.masked_by(id, picture);
        self.thinned(id, picture, &alpha, &name, black)
    }

    /// A picture of `size` that is `color` all over, for as long as `span`.
    pub(super) fn plain(&mut self, id: Id, size: [f64; 2], color: Color, span: Span) -> Picture {
        let color = clamped(color);
        let item = self.footage(id, size, Media::Solid { color }, 0.0);
        let mut picture = self.showing(id, item, size);
        picture.layers[0].in_point = span.start;
        picture.layers[0].out_point = span.end;
        picture
    }

    /// The gradient `id` states, from its start to its end.
    fn gradient(&mut self, id: Id, size: [f64; 2], span: Span) -> Picture {
        let kind = self.choice(id, "GradientType").unwrap_or("Linear".into());
        let code = match kind.as_ref() {
            "Linear" => 1.0,
            "Radial" => 2.0,
            other => {
                self.note(id, format!("a `{other}` gradient (drawn as a linear one)"));
                1.0
            }
        };
        self.unless(id, &[("Offset", 0.0)]);
        let repeat = self.choice(id, "Repeat").filter(|repeat| repeat != "Once");
        let stops: Vec<Stop> = match self.read(id, "Gradient", Wants::Other) {
            Source::Value(Value::Gradient(stops)) if !stops.is_empty() => stops.clone(),
            Source::Nothing => ends(),
            _ => {
                self.note(id, "a gradient that moves (drawn from black to white)");
                ends()
            }
        };
        let start = self.spot(id, "Start", [0.0, 0.5]);
        let end = self.spot(id, "End", [1.0, 0.5]);
        let Some(repeat) = repeat else {
            return self.graded_all(id, size, span, &stops, code, [&start, &end]);
        };
        let turns = repeat == "Ping-Pong";
        match self.repeated_ramp(&stops, [&start, &end], size, code == 2.0, turns) {
            Some((stops, [start, end])) => {
                self.graded_all(id, size, span, &stops, code, [&start, &end])
            }
            None => {
                let what = format!("a gradient that repeats, `{repeat}` (drawn once)");
                self.note(id, what);
                self.graded_all(id, size, span, &stops, code, [&start, &end])
            }
        }
    }

    /// The gradient of `stops` between two still points, as often behind and
    /// before itself as a picture of `size` holds, each other one backwards
    /// where it `turns`: its stops and where they start and end. `None`
    /// where it moves or that is too often.
    fn repeated_ramp(
        &mut self,
        stops: &[Stop],
        ends: [&Spot<'_>; 2],
        size: [f64; 2],
        round: bool,
        turns: bool,
    ) -> Option<(Vec<Stop>, [Spot<'static>; 2])> {
        /// The most times it is drawn.
        const MOST: f64 = 2000.0;
        let mut at = |spot: &Spot<'_>| {
            let sides = self.sides_of(spot.clone(), size);
            Some([sides[0].still()?, sides[1].still()?])
        };
        let (start, end) = (at(ends[0])?, at(ends[1])?);
        // In px, since a gradient runs across them.
        let along = [0, 1].map(|axis| (end[axis] - start[axis]) * size[axis]);
        let long = along[0] * along[0] + along[1] * along[1];
        if long <= 0.0 {
            return None;
        }
        let corners = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]].map(|corner| {
            let to = [0, 1].map(|axis| (corner[axis] - start[axis]) * size[axis]);
            match round {
                true => ((to[0] * to[0] + to[1] * to[1]) / long).sqrt(),
                false => (to[0] * along[0] + to[1] * along[1]) / long,
            }
        });
        let first = match round {
            true => 0.0,
            false => corners.iter().fold(0.0_f64, |low, at| low.min(*at)).floor(),
        };
        let last = corners
            .iter()
            .fold(1.0_f64, |high, at| high.max(*at))
            .ceil();
        let times = last - first;
        if times > MOST {
            return None;
        }
        let mut repeated = Vec::new();
        for turn in 0..times as usize {
            let back = turns && (turn as f64 + first).rem_euclid(2.0) == 1.0;
            let own = stops.iter().map(|stop| Stop {
                offset: match back {
                    true => 1.0 - stop.offset,
                    false => stop.offset,
                },
                color: stop.color,
            });
            let mut own: Vec<Stop> = own.collect();
            if back {
                own.reverse();
            }
            for stop in own {
                repeated.push(Stop {
                    offset: (turn as f64 + stop.offset) / times,
                    color: stop.color,
                });
            }
        }
        let side = |share: f64| {
            let [x, y] = [0, 1].map(|axis| start[axis] + (end[axis] - start[axis]) * share);
            Spot::Sides(Channel::Still(x), Channel::Still(y))
        };
        Some((repeated, [side(first), side(last)]))
    }

    /// The background `id`, a gradient of `stops` as [`ramp`](Self::ramp)
    /// draws it: where it is see-through its colours keep their strength.
    fn graded_all(
        &mut self,
        id: Id,
        size: [f64; 2],
        span: Span,
        stops: &[Stop],
        code: f64,
        ends: [&Spot<'_>; 2],
    ) -> Picture {
        let mut paint = |stops: &[Stop]| {
            let picture = self.filled(id, size, span, |lowering| {
                lowering.ramp(stops, code, ends, size)
            });
            self.masked_by(id, picture)
        };
        if stops.iter().all(|stop| stop.color[3] >= 1.0) {
            return paint(stops);
        }
        let own = paint(&recolored(stops, |[.., a]| [0.0, 0.0, 0.0, a]));
        let added = paint(&recolored(stops, |[r, g, b, _]| [r, g, b, 1.0]));
        self.strong(id, own, added)
    }

    /// A gradient of `stops` between two points, of the type `code`.
    fn ramp(&mut self, stops: &[Stop], code: f64, ends: [&Spot<'_>; 2], size: [f64; 2]) -> Group {
        let [start, end] = ends.map(|spot| {
            let [x, y] = self.sides_of(spot.clone(), size);
            // From the middle of the picture, where the layer's origin is.
            let x = x.scaled(size[0], -size[0] / 2.0);
            let y = y.scaled(-size[1], size[1] / 2.0);
            self.stream(&[&x, &y], Kind::Numbers, |v| Kept::Vector2([v[0], v[1]]))
        });
        let colors = gradient_of(stops);
        Group::new(
            "ADBE Vector Graphic - G-Fill",
            vec![
                Property::new("ADBE Vector Grad Type", still(code)).into(),
                Property::new("ADBE Vector Grad Start Pt", start).into(),
                Property::new("ADBE Vector Grad End Pt", end).into(),
                Property::new(
                    "ADBE Vector Grad Colors",
                    Stream::Static(Kept::Gradient(Box::new(colors))),
                )
                .into(),
            ],
        )
    }

    /// A shape over the whole picture with the paint `paint` makes.
    fn filled(
        &mut self,
        id: Id,
        size: [f64; 2],
        span: Span,
        paint: impl FnOnce(&mut Self) -> Group,
    ) -> Picture {
        let whole = Group::new(
            "ADBE Vector Shape - Rect",
            vec![
                Property::new("ADBE Vector Rect Size", Stream::Static(Kept::Vector2(size))).into(),
            ],
        );
        let paint = paint(self);
        self.drawn(id, size, span, vec![whole.into(), paint.into()])
    }

    /// A shape layer named for `id` that draws `contents`, whose origin is
    /// the middle of the picture.
    pub(super) fn drawn(
        &mut self,
        id: Id,
        size: [f64; 2],
        span: Span,
        contents: Vec<Child>,
    ) -> Picture {
        let name = self.graph.tool(id).name.clone();
        let mut layer = self.layer(&name, LayerKind::Shape, span);
        transform_of(&mut layer);
        layer
            .properties
            .children
            .push(Group::new(groups::VECTORS, contents).into());
        Picture {
            size,
            layers: vec![layer],
            single: Some(Single {
                origin: [size[0] / 2.0, size[1] / 2.0],
                unit: None,
                free: true,
            }),
        }
    }

    /// The files the loader `id` reads, one after another.
    pub(super) fn loader(&mut self, id: Id) -> Option<Picture> {
        let tool = self.graph.tool(id);
        let Body::Clips(clips) = &tool.body else {
            return Some(self.placeholder(id, &tool.name));
        };
        if clips.iter().all(|clip| clip.path.is_empty()) {
            // Its file is still to be chosen.
            self.asked.remove(&id);
            return Some(self.placeholder(id, &tool.name));
        }
        let stills = clips.iter().all(|clip| lasts(clip) == 0.0);
        if stills {
            // A picture shows for as long as it is held, which is all along.
            self.seen(
                id,
                &["GlobalIn", "GlobalOut", "HoldFirstFrame", "HoldLastFrame"],
            );
        }
        if self
            .choice(id, "Layer")
            .is_none_or(|layer| layer.is_empty())
        {
            self.seen(id, &["Layer"]);
        }
        let whole = match stills {
            true => self.span(),
            false => self.drawn_span(id),
        };
        let size = self.frame;
        let mut layers = Vec::new();
        for clip in clips.iter().filter(|clip| !clip.path.is_empty()) {
            let frames = lasts(clip);
            // A still shows all along.
            let span = match (clip.start, clip.end) {
                (Some(start), Some(end)) if end >= start && frames > 0.0 => Span {
                    start: self.clock.seconds(start).clamp(whole.start, whole.end),
                    end: self.clock.seconds(end + 1.0).clamp(whole.start, whole.end),
                },
                _ => whole,
            };
            if span.end <= span.start {
                continue;
            }
            let seconds = frames / self.clock.rate;
            let path = Some(clip.path.clone());
            let item = self.footage(id, size, Media::File { path }, seconds);
            let mut picture = self.showing(id, item, size);
            let layer = &mut picture.layers[0];
            layer.in_point = span.start;
            layer.out_point = span.end;
            if frames > 0.0 {
                let first = clip.start.unwrap_or(self.clock.start) - clip.trim_in;
                layer.start_time = self.clock.seconds(first);
            }
            layers.append(&mut picture.layers);
        }
        self.stated_once("the size of its files, which it does not state (taken as its picture's)");
        let single = (layers.len() == 1).then_some(Single {
            origin: [0.0; 2],
            unit: Some(size),
            free: true,
        });
        let picture = Picture {
            size,
            layers,
            single,
        };
        Some(self.masked_by(id, picture))
    }

    /// Notes `what` once for the whole file.
    pub(super) fn stated_once(&mut self, what: &str) {
        if !self.stated.iter().any(|stated| stated == what) {
            self.stated.push(what.to_owned());
        }
    }

    /// A picture the file leaves for someone to give, called `name`.
    pub(super) fn placeholder(&mut self, id: Id, name: &str) -> Picture {
        let size = self.frame;
        let seconds = self.span().end;
        // Of a clip of several tracks it takes one.
        let track = match self.choice(id, "Layer") {
            Some(track) => track.parse().unwrap_or(0),
            None => 0,
        };
        let media = match track {
            0 => Media::Placeholder,
            track => Media::Track(track),
        };
        let item = self.footage(id, size, media, seconds);
        if let Some(item) = self.items.iter_mut().find(|kept| kept.id == item) {
            name.clone_into(&mut item.name);
        }
        self.showing(id, item, size)
    }

    /// The footage item of `source`, named for `id`, `seconds` long, 0 for
    /// a still.
    fn footage(&mut self, id: Id, size: [f64; 2], source: Media, seconds: f64) -> u32 {
        let name = self.graph.tool(id).name.clone();
        let rate = match seconds > 0.0 {
            true => self.clock.rate,
            false => 0.0,
        };
        self.add(
            &name,
            ItemKind::Footage(Footage {
                width: size[0] as u32,
                height: size[1] as u32,
                pixel_aspect: 1.0,
                frame_rate: rate,
                duration: seconds,
                source,
            }),
        )
    }
}

/// How many frames `clip` lasts; 0 for one picture.
fn lasts(clip: &Clip) -> f64 {
    let still = holds_one_picture(&clip.path);
    match clip.length {
        Some(length) if length > 1.0 => length,
        _ if still => 0.0,
        _ => match (clip.start, clip.end) {
            (Some(start), Some(end)) if end > start => end - start + 1.0,
            _ => 1.0,
        },
    }
}

/// The model's gradient of `stops`.
pub(super) fn gradient_of(stops: &[Stop]) -> GradientStops {
    let at = |stop: &Stop| stop.offset.clamp(0.0, 1.0);
    GradientStops {
        colors: stops
            .iter()
            .map(|stop| ColorStop {
                offset: at(stop),
                midpoint: 0.5,
                color: stop.color.map(|c| c.clamp(0.0, 1.0)),
            })
            .collect(),
        alphas: stops
            .iter()
            .map(|stop| AlphaStop {
                offset: at(stop),
                midpoint: 0.5,
                alpha: stop.color[3].clamp(0.0, 1.0),
            })
            .collect(),
    }
}

/// `stops` with each colour changed by `change`.
pub(super) fn recolored(stops: &[Stop], change: impl Fn([f64; 4]) -> [f64; 4]) -> Vec<Stop> {
    let stops = stops.iter().map(|stop| Stop {
        offset: stop.offset,
        color: change(stop.color),
    });
    stops.collect()
}

/// Black to white, what a gradient is by default.
pub(super) fn ends() -> Vec<Stop> {
    [0.0, 1.0]
        .map(|offset| Stop {
            offset,
            color: [offset, offset, offset, 1.0],
        })
        .into()
}

fn still(n: f64) -> Stream {
    Stream::Static(number(&[n]))
}

/// `color` with each channel in its range.
pub(super) fn clamped(color: Color) -> Color {
    Color {
        r: color.r.clamp(0.0, 1.0),
        g: color.g.clamp(0.0, 1.0),
        b: color.b.clamp(0.0, 1.0),
        a: color.a.clamp(0.0, 1.0),
    }
}

/// The colour three channels are.
pub(super) fn color(v: &[f64]) -> Kept {
    let Kept::Vector3([r, g, b]) = vector(v) else {
        return Kept::Color(clamped(Color {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 1.0,
        }));
    };
    Kept::Color(clamped(Color { r, g, b, a: 1.0 }))
}

#[cfg(test)]
#[path = "../../../tests/unit/nodes/layers/fill.rs"]
mod tests;
