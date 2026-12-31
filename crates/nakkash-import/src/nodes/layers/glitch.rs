//! Tools that break a picture up: colours thrown as a prism throws them,
//! blocks of one colour, and copies of the whole ([D460]).
//!
//! [D460]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D460-a-prism-and-blocks-of-a-size.md

use super::effect::{WIDTH, affect, blackness};
use super::matte::Taken;
use super::place::{Move, Spot, number, vector};
use super::{Lowering, Picture};
use crate::channel::{Channel, Kind};
use crate::model::{Group, Property, Stream, Value as Kept};
use crate::nodes::chance::Tausworthe;
use crate::nodes::graph::Id;

/// The model's thrown colours, and its blocks.
pub(super) const PRISM: &str = "PrismBlur";
pub(super) const MOSAIC: &str = "MosaicBlur";
/// Its rows that slide.
pub(super) const SLIP: &str = "RowSlip";
/// How many scan lines a television shows where the file states none.
const SCAN_LINES: f64 = 4.0;
/// How many waves there are down it where the file states none.
const WAVES: f64 = 8.0;
/// The standard deviation of a blur of strength 1 in widths of the picture:
/// it grows with the square of the strength.
const SOFTNESS: f64 = 40.0 / 1920.0;
/// The largest side of a block, in px.
const LARGEST_BLOCK: f64 = 30_000.0;
/// How many copies there are where the file states none.
const COPIES: f64 = 2.0;
/// The most copies that are drawn.
const MOST_COPIES: f64 = 200.0;
/// The model's alpha of another picture.
const ALPHA_OF: &str = "AlphaOf";
/// How far what is computed at each frame may stray.
const CLOSE: f64 = 1e-5;
/// What a plugin's filter states of how it is run, which changes nothing at
/// rest.
const PANEL: [&str; 15] = [
    "refreshTrigger",
    "Source",
    "CenterXPos",
    "CenterYPos",
    "isUseLegacyPosition",
    "blendGroup",
    "blendIn",
    "ignoreContentShape",
    "legacyIsProcessRGBOnly",
    "IsNoTemporalFramesReqd",
    "srcProcessingAlphaMode",
    "dstProcessingAlphaMode",
    "resolvefxVersion",
    "advancedControlsGroup",
    "BorderType",
];

impl Lowering<'_> {
    /// The picture of `id` with its colours thrown away from a point. They
    /// may be more than its alpha: it lies over what is below as its alpha
    /// says, and its colours are added.
    pub(super) fn thrown(&mut self, id: Id) -> Option<Picture> {
        let picture = self.taken(id)?;
        self.seen(id, &PANEL);
        self.unless(id, &[("BlendAmount", 0.0), ("blend", 0.0)]);
        if self.fixed(id, "VignetteSize", 0.0) > 0.0 {
            self.seen(id, &["VignetteSharpness"]);
            self.note(id, "a vignette in the corners of its picture (left out)");
        }
        let far = self.number(id, "AberrationDistance", 0.0);
        let strength = self.number(id, "AberrationStrength", 0.0);
        let soft = self.number(id, "BlurStrength", 0.0);
        let size = picture.size;
        let centre = self.spot(id, "xyPosition", [0.5, 0.5]);
        let [x, y] = self.sides_of(centre, size);
        if [&far, &strength]
            .iter()
            .any(|channel| channel.still() == Some(0.0))
            && soft.still() == Some(0.0)
        {
            return Some(picture);
        }
        let none = Channel::Still(0.0);
        let centre = [x.scaled(size[0], 0.0), y.scaled(-size[1], size[1])];
        let part = |channel: &Channel, times: f64| {
            let channel = channel.scaled(times, 0.0);
            move |lowering: &mut Self| {
                lowering.stream(&[&channel], Kind::Numbers, |v| {
                    number(&[v[0].clamp(0.0, times)])
                })
            }
        };
        let parts = [
            ("Distance", part(&far, 100.0)(self)),
            ("Strength", part(&strength, 1.0)(self)),
            (
                "Center",
                self.stream(&[&centre[0], &centre[1], &none], Kind::Along, vector),
            ),
            (
                "Softness",
                self.stream(&[&soft], Kind::Bent, |v| {
                    number(&[SOFTNESS * size[0] * v[0].max(0.0).powi(2)])
                }),
            ),
        ];
        let effect = Group::new(PRISM, parameters(PRISM, parts));
        // Its rays run in the frame, so what it draws has not moved in it.
        let picture = self.single(id, picture);
        let mut colours = self.twin(&picture);
        affect(&mut colours, effect);
        let mut own = picture;
        affect(&mut own, blackness());
        Some(self.strong(id, own, colours))
    }

    /// The picture of `id` as a television without hold shows it: its rows
    /// slid by a slant and a wave down it, and all of it rolled down
    /// ([D464]).
    ///
    /// [D464]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D464-rows-slip-as-a-television-shows-them.md
    pub(super) fn slipped(&mut self, id: Id) -> Option<Picture> {
        let picture = self.taken(id)?;
        if self.fixed(id, "ScanLines", SCAN_LINES) != 0.0 {
            self.note(id, "the scan lines of a television (left out)");
        }
        if self.fixed(id, "Power", 0.0) != 0.0 {
            self.seen(id, &["BarSize", "BarOffset"]);
            self.note(id, "the bars of a television (left out)");
        }
        self.unless(id, &[("Noise", 0.0), ("Blend", 1.0)]);
        let [width, height] = picture.size;
        let sides = [
            ("Across", "Horizontal", 0.0, width),
            ("Drop", "Vertical", 0.0, height),
            ("Skew", "Skew", 0.0, 2.0 * width),
            ("Amplitude", "Amplitude", 0.0, width / 100.0),
            ("Waves", "Frequency", WAVES, 1.0),
        ];
        let parts = sides.map(|(part, name, usual, times)| {
            let side = self.number(id, name, usual).scaled(times, 0.0);
            (part, self.stream(&[&side], Kind::Numbers, number))
        });
        // It counts its rows from the lowest.
        let [offset, waves] = [("Offset", 0.0), ("Frequency", WAVES)]
            .map(|(name, usual)| self.number(id, name, usual));
        let phase = self.stream(&[&offset, &waves], Kind::Straight, |v| {
            number(&[v[0] + v[1]])
        });
        let parts = parts.into_iter().chain([("Phase", phase)]);
        // Its rows are the frame's, so what it slides has not moved in it.
        let mut picture = self.single(id, picture);
        affect(&mut picture, Group::new(SLIP, parameters(SLIP, parts)));
        Some(self.masked_by(id, picture))
    }

    /// The picture of `id` in square blocks, as many across as it says, each
    /// of the mean of what lies in it.
    pub(super) fn blocks(&mut self, id: Id) -> Option<Picture> {
        // Of the way it was first made alone is it known where blocks lie.
        let first = self.fixed(id, "isLegacyMethod", 0.0) != 0.0;
        let square = self
            .choice(id, "cellShape")
            .is_none_or(|shape| shape == "CellShapeSquare");
        if !(first && square) {
            return self.unlike(id);
        }
        let picture = self.taken(id)?;
        self.seen(id, &PANEL);
        self.seen(id, &["isLegacyCentering", "xyPosition", "aliasing"]);
        self.unless(
            id,
            &[
                ("SmoothStrength", 0.0),
                ("xOffset", 0.0),
                ("yOffset", 0.0),
                ("aspect", 1.0),
                ("isAntiAlias", 0.0),
                ("isBlurAlpha", 1.0),
                ("isBinarizeAlpha", 0.0),
                ("BlendAmount", 0.0),
                ("blend", 0.0),
            ],
        );
        let across = self.number(id, "PixelFrequency", 0.0);
        if across.still() == Some(0.0) {
            return Some(picture);
        }
        let width = picture.size[0];
        let block = self.stream(&[&across], Kind::Bent, |v| {
            number(&[match v[0] > 0.0 {
                true => (width / v[0]).ceil().min(LARGEST_BLOCK),
                // Blocks of a px each leave the picture as it is.
                false => 1.0,
            }])
        });
        let mut picture = self.single(id, picture);
        let effect = Group::new(MOSAIC, parameters(MOSAIC, [("Block", block)]));
        affect(&mut picture, effect);
        Some(picture)
    }

    /// Copies of the picture of `id`, each moved, sized and turned one step
    /// further than the one below it. Of a number of copies that is not
    /// whole the last one shows as far as the rest of it says.
    pub(super) fn copied(&mut self, id: Id) -> Option<Picture> {
        let picture = self.taken(id)?;
        let copies = self.number(id, "Copies", COPIES);
        let most = copies
            .still()
            .into_iter()
            .chain(copies.keys().map(|(_, copies)| copies))
            .fold(0.0, f64::max);
        if most > MOST_COPIES {
            self.note(id, format!("more than {MOST_COPIES} copies (left out)"));
        }
        if copies.still() == Some(1.0) {
            return Some(picture);
        }
        let size = picture.size;
        let spot = self.spot(id, "Center", [0.5, 0.5]);
        let [x, y] = self.sides_of(spot, size);
        let pivot = self.spot(id, "Pivot", [0.5, 0.5]);
        let pivot = self.sides_of(pivot, size);
        let wide = self.number(id, "XSize", 1.0);
        let high = match self.fixed(id, "LockXY", 1.0) != 0.0 {
            true => wide.clone(),
            false => self.number(id, "YSize", 1.0),
        };
        let turn = self.number(id, "Angle", 0.0);
        let fade = self.number(id, "LayerBlend", 1.0);
        self.seen(id, &["Polyline"]);
        let jitter = self.jitter(id);
        let later = self.number(id, "TimeOffset", 0.0);
        let picture = self.single(id, picture);
        let mut layers = Vec::new();
        let drawn = most.min(MOST_COPIES).ceil() as i32;
        for k in 0..drawn {
            let step = f64::from(k);
            let clock = self.clock;
            let powered = |side: &Channel| match side.still() {
                Some(side) => Channel::Still(side.powi(k)),
                None if k == 1 => side.clone(),
                None => Channel::each_frame(clock, CLOSE, |frame| side.at(frame).powi(k)),
            };
            let shown = match (copies.still(), fade.still()) {
                (Some(copies), Some(fade)) => {
                    Channel::Still((copies - step).clamp(0.0, 1.0) * fade.powi(k))
                }
                _ => Channel::each_frame(clock, CLOSE, |frame| {
                    (copies.at(frame) - step).clamp(0.0, 1.0) * fade.at(frame).powi(k)
                }),
            };
            // The first is no copy, and stays as it is.
            let stray = match (k, &jitter) {
                (1.., Some(jitter)) => jitter.of(k as usize - 1, drawn as usize - 1),
                _ => Stray::NONE,
            };
            let shown = match stray.shown == 0.0 {
                true => shown,
                false => Channel::each_frame(clock, CLOSE, |frame| {
                    (shown.at(frame) * (1.0 + stray.shown)).clamp(0.0, 1.0)
                }),
            };
            let by = Move {
                pivot: pivot.clone(),
                spot: Spot::Sides(
                    x.scaled(step, 0.5 - 0.5 * step + stray.across),
                    y.scaled(step, 0.5 - 0.5 * step + stray.up),
                ),
                size: [
                    powered(&wide).scaled(1.0 + stray.wide, 0.0),
                    powered(&high).scaled(1.0 + stray.high, 0.0),
                ],
                turn: turn.scaled(step, stray.turn),
            };
            let copy = self.twin(&picture);
            let copy = self.later(id, copy, &later, step);
            let copy = self.moved(id, copy, &by, size);
            let copy = self.softer(id, copy, stray.soft);
            let copy = self.faded(id, copy, &shown, "Copies");
            layers.splice(0..0, copy.layers);
        }
        let all = Picture {
            size,
            layers,
            single: None,
        };
        Some(self.of_channels(id, all, picture))
    }

    /// `picture`, a copy of what `id` takes `step` steps on, as that is
    /// `later` frames further on for each step.
    pub(super) fn later(
        &mut self,
        id: Id,
        picture: Picture,
        later: &Channel,
        step: f64,
    ) -> Picture {
        let clock = self.clock;
        let source = match later.still() {
            Some(later) if later * step == 0.0 => return picture,
            Some(later) => {
                let ends = [clock.start, clock.end];
                Channel::through(&ends.map(|at| (at, at + later * step)))
            }
            None if step == 0.0 => return picture,
            None => Channel::each_frame(clock, CLOSE, |frame| frame + later.at(frame) * step),
        };
        self.shown_at(id, picture, &source)
    }

    /// `picture` blurred along its rows and its columns by so many widths of
    /// it.
    fn softer(&mut self, id: Id, mut picture: Picture, soft: [f64; 2]) -> Picture {
        let width = picture.size[0];
        for (soft, along) in soft.into_iter().zip([2.0, 3.0]) {
            if soft > 0.0 {
                // Rows and columns are the frame's.
                picture = self.whole(id, picture, true);
                picture = self.settled(id, picture);
                let size = Channel::Still(soft * WIDTH);
                let blur = self.framed_blur(&size, width, along);
                affect(&mut picture, blur);
            }
        }
        picture
    }

    /// `new` with the colours that `id` says it leaves alone as they are in
    /// `old`: colours multiplied by their alpha, which is that of `new`.
    fn of_channels(&mut self, id: Id, new: Picture, old: Picture) -> Picture {
        let names = ["ProcessRed", "ProcessGreen", "ProcessBlue"];
        let made = names.map(|name| self.fixed(id, name, 1.0) != 0.0);
        self.unless(id, &[("ProcessAlpha", 1.0)]);
        if made == [true; 3] {
            return new;
        }
        let which = |own: bool| {
            [0, 1, 2].map(|at| match made[at] == own {
                true => Taken::Own(at),
                false => Taken::None,
            })
        };
        let new = self.single(id, new);
        let kept = self.picked(id, old, which(false));
        let mut own = self.twin(&new);
        let alpha = self.twin(&new);
        let new = self.picked(id, new, which(true));
        affect(&mut own, blackness());
        let own = self.strong(id, own, new);
        let all = self.strong(id, own, kept);
        self.lit_within(id, all, alpha)
    }

    /// `picture` with the alpha of `alpha` and no less light than it gave:
    /// parts that were added up cover an edge once for each of them
    /// ([D490]).
    ///
    /// [D490]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D490-a-matte-may-keep-the-light-of-a-layer.md
    fn lit_within(&mut self, id: Id, picture: Picture, alpha: Picture) -> Picture {
        let alpha = self.settled(id, alpha);
        let Some(mut matte) = self.single(id, alpha).layers.pop() else {
            return picture;
        };
        // It is only read.
        matte.switches.enabled = false;
        let mut picture = self.single(id, picture);
        let still = |n: f64| Stream::Static(Kept::Number(n));
        let parts = [
            ("Picture", Stream::Static(Kept::Layer(matte.id))),
            ("Times", still(0.0)),
            ("Keeps", still(1.0)),
        ];
        affect(
            &mut picture,
            Group::new(ALPHA_OF, parameters(ALPHA_OF, parts)),
        );
        picture.layers.insert(1.min(picture.layers.len()), matte);
        picture.single = None;
        self.whole(id, picture, true)
    }
}

/// How far the copies of a picture stray from their places, by chance.
struct Jitter {
    /// The most each number of [`Stray`] may be, in its order.
    most: [f64; 6],
    /// The most a copy may be blurred across and up, in widths.
    soft: [f64; 2],
    /// Both sides stray as one.
    locked: bool,
    seed: f64,
}

/// How far one copy strays: across and up in shares of the picture, how
/// much larger it is, how far it is turned, how much more it shows and how
/// far it is blurred, in widths.
struct Stray {
    across: f64,
    up: f64,
    wide: f64,
    high: f64,
    turn: f64,
    shown: f64,
    soft: [f64; 2],
}

impl Stray {
    const NONE: Stray = Stray {
        across: 0.0,
        up: 0.0,
        wide: 0.0,
        high: 0.0,
        turn: 0.0,
        shown: 0.0,
        soft: [0.0; 2],
    };
}

impl Jitter {
    /// How many numbers are drawn for each copy.
    const EACH: usize = 12;

    /// How far the copy with `before` others before it, of `all`, strays
    /// ([D467]). How far each is blurred is drawn after all of the rest.
    ///
    /// [D467]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D467-what-a-composition-draws-by-chance-is-known.md
    fn of(&self, before: usize, all: usize) -> Stray {
        let mut chance = Tausworthe::new(self.seed);
        let soft = all * Jitter::EACH + before * 2;
        let chances: Vec<f64> = (0..soft + 2).map(|_| 2.0 * chance.draw() - 1.0).collect();
        let drawn = &chances[before * Jitter::EACH..][..Jitter::EACH];
        let [across, up, wide, high, turn, shown] = self.most;
        let wide = wide * drawn[4];
        Stray {
            across: across * drawn[0],
            up: up * drawn[1],
            wide,
            high: match self.locked {
                true => wide,
                false => high * drawn[5],
            },
            turn: turn * drawn[6],
            shown: shown * drawn[11],
            soft: [0, 1].map(|axis| (self.soft[axis] * chances[soft + axis]).max(0.0)),
        }
    }
}

impl Lowering<'_> {
    /// How far the copies of `id` stray; `None` where they do not.
    fn jitter(&mut self, id: Id) -> Option<Jitter> {
        self.seen(id, &["JitterGainNest", "JitterBlurNest"]);
        let centre = self.spot(id, "JitterCenter", [0.0, 0.0]);
        let size = self.frame;
        let [across, up] = self
            .sides_of(centre, size)
            .map(|side| side.at(self.clock.start));
        let [wide, high, turn, shown] = [
            "JitterXSize",
            "JitterYSize",
            "JitterAngle",
            "JitterLayerBlend",
        ]
        .map(|name| self.fixed(id, name, 0.0));
        let locked = self.fixed(id, "JitterLockSize", 1.0) != 0.0;
        let seed = self.fixed(id, "RandomSeed", 0.0);
        let most = [across, up, wide, high, turn, shown];
        let soft = ["JitterXBlur", "JitterYBlur"].map(|name| self.fixed(id, name, 0.0));
        let any = most.iter().chain(&soft).any(|most| *most != 0.0);
        any.then_some(Jitter {
            most,
            soft,
            locked,
            seed,
        })
    }
}

/// The parameters of the effect `of`.
pub(super) fn parameters<'s>(
    of: &str,
    parts: impl IntoIterator<Item = (&'s str, Stream)>,
) -> Vec<crate::model::Child> {
    parts
        .into_iter()
        .map(|(name, value)| Property::new(format!("{of}-{name}"), value).into())
        .collect()
}

#[cfg(test)]
#[path = "../../../tests/unit/nodes/layers/glitch.rs"]
mod tests;
