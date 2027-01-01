//! Text animators at one frame: how much each selector chooses each part of
//! the text, and what that does to each glyph.
//!
//! A part is a character, a character other than a space, a word or a line.
//! Every glyph knows which part of each count it belongs to; selectors give
//! each part an amount, and an animator applies its values scaled by it.
//! An animator may also change which character a glyph shows
//! ([`crate::characters`]).

use kurbo::{Affine, Point, Rect, Vec2};
use nakkash_format::item::props;
use nakkash_format::property::Prop;
use nakkash_format::text::{Align, AnchorBy};

use std::collections::HashMap;

use nakkash_format::Curve;
use nakkash_format::text::Caps;

use crate::along::{self, Along};
use crate::characters::{self, Changed};
use crate::curve::Ease;
use crate::random::SplitMix64;
use crate::state::ItemState;
use crate::text::TextNode;

/// The counts a selector can choose from, in the order of its `by` choices.
pub const COUNTS: [&str; 4] = ["char", "char-no-space", "word", "line"];

/// Which part of each count one glyph belongs to; `None` where a count
/// leaves the glyph out, as `word` does spaces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlyphParts {
    /// Its index in each of [`COUNTS`].
    pub index: [Option<usize>; 4],
}

/// Every glyph's parts, in the layout's run order, and how many parts each count has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parts {
    /// One per glyph, run by run.
    pub glyphs: Vec<GlyphParts>,
    /// How many parts each of [`COUNTS`] has.
    pub counts: [usize; 4],
}

impl Parts {
    /// The parts of every glyph of `node`.
    pub fn of(node: &TextNode) -> Parts {
        let text = &node.content.text;
        // For every byte that starts a character: its character, its
        // character other than spaces and its word, each counted from 0.
        let mut at_byte = vec![[None; 3]; text.len() + 1];
        let (mut chars, mut solid, mut words) = (0, 0, 0);
        let mut in_word = false;
        for (byte, c) in text.char_indices() {
            if c == '\n' || c == '\u{2028}' {
                in_word = false;
                continue;
            }
            let space = c.is_whitespace();
            if !space && !in_word {
                words += 1;
            }
            in_word = !space;
            at_byte[byte] = [
                Some(chars),
                (!space).then_some(solid),
                (!space).then(|| words - 1),
            ];
            chars += 1;
            solid += usize::from(!space);
        }
        let glyphs = node
            .layout
            .runs
            .iter()
            .flat_map(|run| {
                let at_byte = &at_byte;
                run.glyphs.iter().map(move |g| {
                    let [c, s, w] = at_byte[g.cluster.start];
                    GlyphParts {
                        index: [c, s, w, Some(run.line)],
                    }
                })
            })
            .collect();
        Parts {
            glyphs,
            counts: [chars, solid, words, node.layout.lines.len()],
        }
    }
}

/// One glyph at one frame.
#[derive(Debug, Clone, PartialEq)]
pub struct GlyphState {
    /// From the glyph as laid out to where it is drawn, in the layer's coordinates.
    pub transform: Affine,
    /// How far the animators' tracking moves it across its line, in px,
    /// with its line realigned: the share of `transform` that sets the
    /// line wider or narrower, which its rectangle counts
    /// ([`crate::NodeState::content_rect`], [D237]). 0 without tracking.
    ///
    /// [D237]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D237-animator-tracking-widens-a-texts-rectangle.md
    pub tracked: f64,
    /// How opaque it is, 0 to 1.
    pub opacity: f64,
    /// Its fill colour, straight RGBA from 0 to 1.
    pub fill: [f64; 4],
    /// Its stroke colour.
    pub stroke: [f64; 4],
    /// Its stroke width in px.
    pub stroke_width: f64,
    /// How much it blurs across and down, in px of blurriness.
    pub blur: [f64; 2],
    /// How far it moves in depth, in px, away from the viewer as it grows
    /// (per-character 3D): on a 3D layer, the glyph is drawn on a plane of
    /// its own, parallel to the layer's, this far along the layer's own z.
    /// 0 keeps it in the layer's plane, and a flat layer has no depth.
    pub depth: f64,
    /// Per-character pitch about the glyph's anchor x axis, in degrees ([D276]).
    ///
    /// [D276]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D276-text-animator-rotate-x-and-rotate-y-turn-glyphs-in-3d.md
    pub rotate_x: f64,
    /// Per-character yaw about the glyph's anchor y axis, in degrees ([D276]).
    ///
    /// [D276]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D276-text-animator-rotate-x-and-rotate-y-turn-glyphs-in-3d.md
    pub rotate_y: f64,
    /// The glyph's 3D rotation anchor in layer coordinates after 2D placement.
    pub pivot: Point,
    /// The glyph of its run's font drawn in place of the laid-out one, for
    /// a character an animator changed; `None` draws the laid-out glyph. A
    /// changed character the font has no glyph for is not drawn: its
    /// opacity is 0.
    pub glyph: Option<u32>,
}

/// An animator at one frame: its values, which of them it applies, and its selectors.
#[derive(Debug, Clone, PartialEq)]
pub struct AnimatorState {
    /// Its values, one per row of its registry, and its selectors as items.
    pub item: ItemState,
    /// The properties it sets or animates; only these apply.
    pub applies: Vec<Prop>,
    /// When it staggers, the animator as each part sees it in its turn.
    pub turns: Option<Turns>,
    /// The layer's own time it is seen at, in seconds, which a `wiggly`
    /// selector wanders by.
    pub time: f64,
}

/// A staggered animator, as each part of one count sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct Turns {
    /// The count whose parts take turns, an index into [`COUNTS`].
    pub by: usize,
    /// The animator, selectors included, as part `k` sees it: as it was
    /// its wait earlier.
    pub parts: Vec<ItemState>,
    /// The layer's own time part `k` sees it at, in seconds: its wait
    /// earlier.
    pub times: Vec<f64>,
}

impl AnimatorState {
    /// The animator as the part `glyph` belongs to sees it: in its turn when
    /// it staggers, else as it is. A glyph in no part of the count, such as a
    /// space under `word`, sees it as it is.
    fn seen_by(&self, glyph: &GlyphParts) -> (&ItemState, f64) {
        self.turns
            .as_ref()
            .and_then(|turns| {
                let k = glyph.index[turns.by]?;
                Some((turns.parts.get(k)?, *turns.times.get(k)?))
            })
            .unwrap_or((&self.item, self.time))
    }
}

/// How many turns each of `n` parts waits in `order`: `first` waits `k`
/// turns for part `k`, `last` the reverse, `center` the distance from the
/// middle part (half a turn for the two middle parts of an even count),
/// `edges` the distance from the nearer end, `random` a shuffle of the
/// reading order picked by `seed`, and `drawn` and `scattered` what the
/// numbers of [`DRAWS`] make of it.
///
/// # Panics
/// If `order` is not one of [`ORDERS`], the `order` choices of an animator
/// and of a repeater, whose copies take their turns by the same rule.
///
/// [`ORDERS`]: nakkash_format::item::ORDERS
pub fn waits(order: &str, seed: f64, n: usize) -> Vec<f64> {
    let middle = (n as f64 - 1.0) / 2.0;
    let index = (0..n).map(|k| k as f64);
    match order {
        "first" => index.collect(),
        "last" => index.map(|k| n as f64 - 1.0 - k).collect(),
        "center" => index.map(|k| (k - middle).abs()).collect(),
        "edges" => index.map(|k| middle - (k - middle).abs()).collect(),
        "random" => shuffled(n, seed).into_iter().map(|k| k as f64).collect(),
        "drawn" => {
            let mut left: Vec<usize> = (0..n).collect();
            let mut waits = vec![0.0; n];
            for turn in 0..n {
                let from = usize::from(DRAWS[turn % DRAWS.len()]) % n;
                waits[left.remove(from % left.len())] = turn as f64;
            }
            waits
        }
        "scattered" => (0..n)
            .map(|k| {
                let share = f64::from(DRAWS[k % DRAWS.len()]) / f64::from(HIGHEST_DRAW);
                share * (n as f64 - 1.0)
            })
            .collect(),
        order => unreachable!("no order `{order}`"),
    }
}

/// The numbers the orders `drawn` and `scattered` go by, from 0 to
/// [`HIGHEST_DRAW`], read from the frames of the original of a composition of
/// nodes whose letters take turns so ([D456]). They are part of the format:
/// changing one moves every scene with such an order.
///
/// [D456]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D456-texts-of-a-composition-of-nodes-stand-in-space.md
const DRAWS: [u16; 64] = [
    27439, 25299, 1318, 23605, 27852, 23924, 17048, 22521, 32399, 23217, 8471, 9449, 23706, 8222,
    32427, 1182, 7916, 8060, 7962, 13686, 27066, 26744, 14192, 7644, 27973, 27984, 9161, 18815,
    16630, 2558, 3503, 5682, 3824, 22267, 21580, 14629, 30498, 12198, 17914, 13507, 10943, 23691,
    6784, 21225, 12063, 10486, 16387, 17619, 17683, 27434, 14273, 6603, 4467, 3402, 14330, 13356,
    11222, 2896, 26817, 28348, 8582, 23147, 3902, 23145,
];
/// The highest number of [`DRAWS`] there may be.
const HIGHEST_DRAW: u16 = 32767;

/// `0..n` in an order picked by `seed`: Fisher-Yates from the last place
/// down, driven by SplitMix64 seeded with the seed's bits, so every
/// platform and every render agree. `-0` is the seed `0`.
///
/// This is nakkash's own shuffle, not the reference renderer's randomize order,
/// whose generator could not be recovered ([D163]). It is part of the
/// format: changing it moves every scene with a random order.
///
/// [D163]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D163-a-random-range-order-is-nakkash-own-seeded-shuffle.md
fn shuffled(n: usize, seed: f64) -> Vec<usize> {
    // `-0 + 0` is `+0`; every other seed keeps its bits.
    let mut random = SplitMix64::new((seed + 0.0).to_bits());
    let mut order: Vec<usize> = (0..n).collect();
    for i in (1..n).rev() {
        // `i + 1` is at most `n`, so the remainder fits a `usize`.
        let j = usize::try_from(random.next() % (i as u64 + 1)).expect("below n");
        order.swap(i, j);
    }
    order
}

/// The shuffles of one frame's range selectors in `random` order, by seed
/// and count, each made once however many glyphs read it.
#[derive(Debug, Default)]
struct Shuffles(HashMap<(u64, usize), Vec<usize>>);

impl Shuffles {
    /// Where part `i` of `n` falls in the shuffle `seed` picks: its turn in
    /// an animator's `random` order of the same seed ([`waits`]).
    fn place(&mut self, seed: f64, n: usize, i: usize) -> usize {
        self.0
            .entry((seed.to_bits(), n))
            .or_insert_with(|| shuffled(n, seed))[i]
    }
}

/// What one glyph accumulates from the animators before it is placed.
struct Effect {
    offset: Vec2,
    /// How it stands about each anchor of [`ABOUT`], the first applied
    /// first.
    stands: [Stand; 4],
    /// The tracking it adds after itself, before itself, and on each side
    /// of itself where it has a neighbour on its line, in px.
    tracking: Tracks,
    /// Of that, the tracking of animators with a `line-anchor`, and the
    /// same tracking each times its animator's anchor: the share of the
    /// line's growth those animators hold still where they say, apart
    /// from the paragraph's alignment.
    anchored: Tracks,
    anchored_at: Tracks,
    /// Extra offset between this glyph's line and the line before it, in px.
    line_spacing: Vec2,
    /// Its run's size, in px: an em, which tracking counts thousandths of
    /// unless its animator counts px.
    size: f64,
    /// The character it was laid out to show, and what the animators have
    /// changed it to, if any has.
    source: char,
    changed: Option<Changed>,
    /// How far its changed glyph sits into its old glyph's room, in px.
    room: f64,
    /// How opaque its fill and its stroke are, apart from each other and
    /// from their colours: an animator's `fill` or `stroke` colour turns
    /// the colour but leaves these, which scale the colours' own alpha
    /// once every animator has applied.
    fill_opacity: f64,
    stroke_opacity: f64,
    state: GlyphState,
}

/// Tracking a glyph adds after itself, before itself, and on each side of
/// itself where it has a neighbour on its line, in px.
#[derive(Clone, Copy, Debug, Default)]
struct Tracks {
    after: f64,
    before: f64,
    around: f64,
}

impl Tracks {
    /// Adds `tracking` where an animator's `track` puts it; around a glyph
    /// half goes to each side.
    fn add(&mut self, track: &str, tracking: f64) {
        match track {
            "around" => self.around += tracking / 2.0,
            "before" => self.before += tracking,
            _ => self.after += tracking,
        }
    }

    /// The space this puts before the glyph and after it on its line, the
    /// glyph its line's `first` or `last`: none goes beyond the line's ends.
    fn sides(self, first: bool, last: bool) -> (f64, f64) {
        let around = |end: bool| if end { 0.0 } else { self.around };
        (self.before + around(first), self.after + around(last))
    }
}

/// Every glyph of `node`, in the layout's run order, under `animators`.
pub(crate) fn glyph_states(
    node: &TextNode,
    parts: &Parts,
    animators: &[AnimatorState],
    along: Option<&Along>,
) -> Vec<GlyphState> {
    let mut effects: Vec<Effect> = node
        .layout
        .runs
        .iter()
        .enumerate()
        .flat_map(|(r, run)| {
            let style = node.style_of(r);
            let text = &node.content.text;
            run.glyphs.iter().map(move |g| Effect {
                offset: Vec2::ZERO,
                stands: [Stand::default(); 4],
                tracking: Tracks::default(),
                anchored: Tracks::default(),
                anchored_at: Tracks::default(),
                line_spacing: Vec2::ZERO,
                size: run.size,
                // A cluster of several characters, such as a ligature,
                // shows its first.
                source: text[g.cluster.start..].chars().next().unwrap_or(' '),
                changed: None,
                room: 0.0,
                fill_opacity: 1.0,
                stroke_opacity: 1.0,
                state: GlyphState {
                    transform: Affine::IDENTITY,
                    tracked: 0.0,
                    opacity: 1.0,
                    fill: style.fill,
                    stroke: style.stroke,
                    stroke_width: style.stroke_width,
                    blur: [0.0, 0.0],
                    depth: 0.0,
                    rotate_x: 0.0,
                    rotate_y: 0.0,
                    pivot: Point::ZERO,
                    glyph: None,
                },
            })
        })
        .collect();
    let mut shuffles = Shuffles::default();
    for animator in animators {
        let changes = (
            animator.applies.contains(&props::ANIMATOR_CHAR_VALUE),
            animator.applies.contains(&props::ANIMATOR_CHAR_OFFSET),
        );
        for (effect, glyph) in effects.iter_mut().zip(&parts.glyphs) {
            let (item, time) = animator.seen_by(glyph);
            let amount = chosen(&item.items, glyph, &parts.counts, time, &mut shuffles);
            if amount != Vec2::ZERO {
                apply(item, &animator.applies, amount, effect);
                effect.changed =
                    characters::change(item, changes, amount.x, effect.changed, effect.source);
            }
        }
    }
    swap(node, &mut effects);
    place(node, parts, &mut effects, along);
    effects
        .into_iter()
        .map(|e| {
            let mut state = e.state;
            state.fill[3] *= e.fill_opacity;
            state.stroke[3] *= e.stroke_opacity;
            state
        })
        .collect()
}

/// What a selector reads to choose one part.
struct Choosing<'a> {
    /// The part's index in the selector's count.
    index: usize,
    /// How many parts the count has.
    count: usize,
    /// The layer's own time, in seconds.
    time: f64,
    /// The frame's shuffles, for a range in `random` order.
    shuffles: &'a mut Shuffles,
}

/// How a selector of one kind chooses a part, across and down.
type Choose = fn(&ItemState, &mut Choosing) -> [f64; 2];

/// How each kind of selector chooses a part, by the kind's name: a `range`
/// by its shape, the same both ways; a `parts` selector by its item for
/// that part, none past its last; a `wiggly` one by its noise.
const CHOOSE: [(&str, Choose); 3] = [
    ("range", |selector, part| [range(selector, part); 2]),
    ("parts", |selector, part| {
        selector
            .items
            .get(part.index)
            .map_or([0.0; 2], |item| item.point(props::PART_AMOUNT))
    }),
    ("wiggly", |selector, part| {
        crate::wiggle::choice(selector, part.index, part.time)
    }),
];

/// How much the selectors choose the part `glyph` belongs to, across and
/// down, at `time` seconds of the layer's own time, combined in order by
/// their modes, each from -1 to 1, each by its kind's rule ([`CHOOSE`]).
fn chosen(
    selectors: &[ItemState],
    glyph: &GlyphParts,
    counts: &[usize; 4],
    time: f64,
    shuffles: &mut Shuffles,
) -> Vec2 {
    let Some(first) = selectors.first() else {
        return Vec2::new(1.0, 1.0);
    };
    // Modes that remove from or narrow a choice start from everything chosen.
    let start = match first.setting("mode") {
        "subtract" | "intersect" | "min" => 1.0,
        _ => 0.0,
    };
    let mut amount = [start, start];
    for selector in selectors {
        let by = COUNTS
            .iter()
            .position(|c| *c == selector.setting("by"))
            .expect("every count has a row");
        let (_, choose) = CHOOSE
            .iter()
            .find(|(kind, _)| *kind == selector.kind.name)
            .expect("every kind of selector chooses");
        let v = match glyph.index[by] {
            Some(index) => choose(
                selector,
                &mut Choosing {
                    index,
                    count: counts[by],
                    time,
                    shuffles,
                },
            ),
            None => [0.0; 2],
        };
        for (a, v) in amount.iter_mut().zip(v) {
            *a = match selector.setting("mode") {
                "add" => *a + v,
                "subtract" => *a - v,
                "intersect" => *a * v,
                "min" => a.min(v),
                "max" => a.max(v),
                "difference" => (*a - v).abs(),
                "replace" => v,
                mode => unreachable!("no mode `{mode}`"),
            };
        }
    }
    Vec2::new(amount[0].clamp(-1.0, 1.0), amount[1].clamp(-1.0, 1.0))
}

/// How much a range selector chooses `part`, its amount included: in
/// `random` order, the range runs over the parts in the shuffle its seed
/// picks.
fn range(selector: &ItemState, part: &mut Choosing) -> f64 {
    let i = match selector.setting("order") {
        "random" => {
            let seed = selector.number(props::RANGE_SEED);
            part.shuffles.place(seed, part.count, part.index)
        }
        _ => part.index,
    };
    let n = part.count as f64;
    // In `index` units the range counts parts; as fractions, it is the same
    // range over `n` parts.
    let per = match selector.setting("units") {
        "index" => n,
        _ => 1.0,
    };
    let offset = selector.number(props::RANGE_OFFSET) / per;
    let a = selector.number(props::RANGE_START) / per + offset;
    let b = selector.number(props::RANGE_END) / per + offset;
    let (start, end) = (a.min(b), a.max(b));
    let (lo, hi) = (i as f64 / n, (i as f64 + 1.0) / n);
    let middle = (lo + hi) / 2.0;
    // Where the part's middle falls across the range, 0 at its start and 1 at its end.
    let across = match end - start {
        0.0 => f64::from(u8::from(middle >= end)),
        width => (middle - start) / width,
    };
    let inside = (0.0..=1.0).contains(&across) && end > start;
    let bell = |f: f64| if inside { f } else { 0.0 };
    let v = match selector.setting("shape") {
        "square" => {
            let cover = ((hi.min(end) - lo.max(start)) / (hi - lo)).max(0.0);
            match selector.number(props::RANGE_SMOOTH) {
                0.0 => f64::from(u8::from(middle >= start && middle < end)),
                smooth => (0.5 + (cover - 0.5) / smooth).clamp(0.0, 1.0),
            }
        }
        "ramp-up" => across.clamp(0.0, 1.0),
        "ramp-down" => 1.0 - across.clamp(0.0, 1.0),
        "triangle" => bell(1.0 - (2.0 * across - 1.0).abs()),
        "round" => bell((1.0 - (2.0 * across - 1.0).powi(2)).max(0.0).sqrt()),
        "smooth" => bell((1.0 - (std::f64::consts::TAU * across).cos()) / 2.0),
        shape => unreachable!("no shape `{shape}`"),
    };
    let high = selector.number(props::RANGE_EASE_HIGH);
    let low = selector.number(props::RANGE_EASE_LOW);
    eased(v, high, low) * selector.number(props::RANGE_AMOUNT)
}

/// A shape's choice `v`, 0 to 1, eased by `high` and `low`, each -1 to 1: a
/// cubic from 0 to 1 whose first handle lies `low` along the bottom when
/// positive and `-low` up the start when negative, and whose second lies
/// `high` back along the top or `-high` down the end. Positive values slow
/// the choice where it leaves 0 (`low`) or nears 1 (`high`); negative values
/// speed it there.
fn eased(v: f64, high: f64, low: f64) -> f64 {
    if high == 0.0 && low == 0.0 {
        return v;
    }
    let (x1, y1) = if low >= 0.0 { (low, 0.0) } else { (0.0, -low) };
    let (x2, y2) = if high >= 0.0 {
        (1.0 - high, 1.0)
    } else {
        (1.0, 1.0 + high)
    };
    Ease::from_curve(Curve::Bezier(x1, y1, x2, y2), 1.0, 1.0).sample(0.0, 1.0, v)
}

/// Applies the properties of the animator `item` that `applies` lists to
/// one glyph, chosen by `amounts` across and down: offsets and scales take
/// each axis its own, every other value the first.
fn apply(item: &ItemState, applies: &[Prop], amounts: Vec2, effect: &mut Effect) {
    let amount = amounts.x;
    let about = item.setting("about");
    let about = ABOUT.iter().position(|(name, _)| *name == about);
    let about = about.expect("every anchor has a row");
    let toward = |from: f64, to: f64, amount: f64| from + (to - from) * amount;
    // Colours and widths blend, so a negative choice cannot overshoot them.
    let blend = amount.clamp(0.0, 1.0);
    let mix =
        |from: [f64; 4], to: [f64; 4]| std::array::from_fn(|c| from[c] + (to[c] - from[c]) * blend);
    for &prop in applies {
        let vec = || {
            let [x, y] = item.point(prop);
            Vec2::new(x, y)
        };
        match prop {
            p if p == props::ANIMATOR_POSITION => effect.offset += across(vec(), amounts),
            p if p == props::ANIMATOR_ANCHOR => {
                effect.stands[about].anchor += across(vec(), amounts)
            }
            p if p == props::ANIMATOR_SCALE => {
                let s = vec();
                let scale = &mut effect.stands[about].scale;
                scale.x *= toward(1.0, s.x, amounts.x);
                scale.y *= toward(1.0, s.y, amounts.y);
            }
            p if p == props::ANIMATOR_ROTATE => {
                effect.stands[about].rotate += item.number(prop) * amount;
            }
            p if p == props::ANIMATOR_SKEW => {
                effect.stands[about].skew += item.number(prop) * amount;
            }
            p if p == props::ANIMATOR_SKEW_AXIS => {
                effect.stands[about].skew_axis += item.number(prop) * amount;
            }
            // Opacities move from the glyph's current value toward each
            // animator's value in order (D510), so a later animator can reveal
            // a glyph an earlier one hid.
            p if p == props::ANIMATOR_OPACITY => {
                effect.state.opacity =
                    toward(effect.state.opacity, item.number(prop), amount).clamp(0.0, 1.0);
            }
            // Each ink fades as the part's opacity does, apart from the other.
            p if p == props::ANIMATOR_FILL_OPACITY => {
                effect.fill_opacity =
                    toward(effect.fill_opacity, item.number(prop), amount).clamp(0.0, 1.0);
            }
            p if p == props::ANIMATOR_STROKE_OPACITY => {
                effect.stroke_opacity =
                    toward(effect.stroke_opacity, item.number(prop), amount).clamp(0.0, 1.0);
            }
            p if p == props::ANIMATOR_FILL => {
                effect.state.fill = mix(effect.state.fill, item.color(prop))
            }
            p if p == props::ANIMATOR_STROKE => {
                effect.state.stroke = mix(effect.state.stroke, item.color(prop))
            }
            p if p == props::ANIMATOR_STROKE_WIDTH => {
                let w = effect.state.stroke_width;
                effect.state.stroke_width = w + (item.number(prop) - w) * blend;
            }
            p if p == props::ANIMATOR_BLUR => {
                let b = across(vec(), amounts);
                effect.state.blur = [effect.state.blur[0] + b.x, effect.state.blur[1] + b.y];
            }
            p if p == props::ANIMATOR_TRACKING => {
                let unit = match item.setting("tracking-units") {
                    "px" => 1.0,
                    _ => effect.size / 1000.0,
                };
                let tracking = item.number(prop) * amount * unit;
                let track = item.setting("track");
                effect.tracking.add(track, tracking);
                if applies.contains(&props::ANIMATOR_LINE_ANCHOR) {
                    let at = item.number(props::ANIMATOR_LINE_ANCHOR);
                    effect.anchored.add(track, tracking);
                    effect.anchored_at.add(track, tracking * at);
                }
            }
            // Where the line holds the animator's tracking, read with it.
            p if p == props::ANIMATOR_LINE_ANCHOR => {}
            p if p == props::ANIMATOR_LINE_SPACING => {
                effect.line_spacing += across(vec(), amounts);
            }
            // Depth is a single number, chosen as every other value is.
            p if p == props::ANIMATOR_Z => effect.state.depth += item.number(prop) * amount,
            p if p == props::ANIMATOR_ROTATE_X => {
                effect.stands[about].rotate_x += item.number(prop) * amount;
            }
            p if p == props::ANIMATOR_ROTATE_Y => {
                effect.stands[about].rotate_y += item.number(prop) * amount;
            }
            // When each part moves, not what it does.
            p if p == props::ANIMATOR_STAGGER || p == props::ANIMATOR_SEED => {}
            // Which character it shows, changed once its properties are
            // all applied ([`characters::change`]).
            p if p == props::ANIMATOR_CHAR_OFFSET || p == props::ANIMATOR_CHAR_VALUE => {}
            p => unreachable!("`{}` is not an animator property", p.name()),
        }
    }
}

/// `v` with each axis scaled by its own amount.
fn across(v: Vec2, amounts: Vec2) -> Vec2 {
    Vec2::new(v.x * amounts.x, v.y * amounts.y)
}

/// Gives each glyph whose character the animators changed the glyph its
/// run's font draws for the new one, capitalised as its style capitalises
/// ([`Caps::All`] and [`Caps::AllSmall`]), and sits it in its old glyph's
/// room by the `char-align` of the animator that last changed it: a
/// fraction of the room the new glyph leaves, or, for `kerning`, a room of
/// its own advance, which moves the glyphs after it on its line as
/// tracking does. A glyph changed back to its own character stays as laid
/// out; one the font has no glyph for, or a code point that is no
/// character, is not drawn and takes no room.
fn swap(node: &TextNode, effects: &mut [Effect]) {
    let mut at = 0;
    for (r, run) in node.layout.runs.iter().enumerate() {
        let style = node.style_of(r);
        let capital = |c: char| match style.caps {
            Caps::All | Caps::AllSmall => {
                let mut upper = nakkash_text::upper(c, style.lang.as_deref());
                match (upper.next(), upper.next()) {
                    (Some(one), None) => one,
                    _ => c,
                }
            }
            Caps::Normal | Caps::Small => c,
        };
        let mut glyphs = None;
        for g in &run.glyphs {
            let effect = &mut effects[at];
            at += 1;
            let Some(changed) = effect.changed else {
                continue;
            };
            let shown = changed.code.and_then(char::from_u32).map(capital);
            if shown == Some(capital(effect.source)) {
                continue;
            }
            let Some(font) = glyphs.get_or_insert_with(|| run.glyphs()) else {
                continue;
            };
            let id = shown.and_then(|c| font.of(c));
            let (old, new) = (font.advance(g.id), id.map_or(0.0, |id| font.advance(id)));
            match characters::room(changed.align) {
                Some(fraction) => effect.room = fraction * (old - new),
                None => effect.tracking.after += new - old,
            }
            match id {
                Some(id) => effect.state.glyph = Some(id),
                None => effect.state.opacity = 0.0,
            }
        }
    }
}

/// What an animator turns the glyphs it chooses about, by the names of its
/// `about`: what the text says (`anchor-by`), or their word, their line or
/// the whole text, of which each turns as one ([D456]).
///
/// [D456]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D456-texts-of-a-composition-of-nodes-stand-in-space.md
const ABOUT: [(&str, Option<AnchorBy>); 4] = [
    ("own", None),
    ("word", Some(AnchorBy::Word)),
    ("line", Some(AnchorBy::Line)),
    ("all", Some(AnchorBy::All)),
];

/// How large, how slanted and how turned a glyph stands about one anchor.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Stand {
    /// How far the anchor is moved.
    anchor: Vec2,
    scale: Vec2,
    rotate: f64,
    skew: f64,
    skew_axis: f64,
    rotate_x: f64,
    rotate_y: f64,
}

impl Default for Stand {
    fn default() -> Stand {
        Stand {
            anchor: Vec2::ZERO,
            scale: Vec2::new(1.0, 1.0),
            rotate: 0.0,
            skew: 0.0,
            skew_axis: 0.0,
            rotate_x: 0.0,
            rotate_y: 0.0,
        }
    }
}

impl Stand {
    /// Whether it leaves a glyph as it is.
    fn is_rest(&self) -> bool {
        let rest = Stand::default();
        Stand {
            anchor: rest.anchor,
            skew_axis: rest.skew_axis,
            ..*self
        } == rest
    }

    /// Scales, slants and turns about `pivot`, in that order.
    fn about(&self, pivot: Vec2) -> Affine {
        Affine::translate(pivot)
            * Affine::rotate(self.rotate.to_radians())
            * slant(self.skew, self.skew_axis)
            * Affine::scale_non_uniform(self.scale.x, self.scale.y)
            * Affine::translate(-pivot)
    }
}

/// Turns each glyph's accumulated effect into its transform: tracking
/// after a glyph shifts the glyphs after it on its line, tracking before
/// it shifts the glyph itself and those after it, tracking around it goes
/// half towards each neighbour it has on its line (none beyond the line's
/// ends), and the line keeps its alignment over the whole growth but the
/// share of animators with a `line-anchor`, which each hold still at their
/// anchor's fraction of it; and each glyph scales, slants and turns about
/// its anchor ([`anchors`]), in that order. Text set along an outline
/// ([D302]) then goes onto it: each glyph's middle, as far along its line
/// as all that moved it, to the point as far along the outline
/// ([`crate::along`]), so a move across slides it along the outline and a
/// move down lifts it off it.
///
/// [D302]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D302-text-may-be-set-along-one-of-its-layer-masks.md
fn place(node: &TextNode, parts: &Parts, effects: &mut [Effect], along: Option<&Along>) {
    // Each line's first and last glyph: tracking around a glyph goes only
    // towards its neighbours on the line.
    let mut ends: Vec<Option<(usize, usize)>> = vec![None; node.layout.lines.len()];
    let mut at = 0;
    for run in &node.layout.runs {
        for _ in &run.glyphs {
            let end = &mut ends[run.line];
            *end = Some(end.map_or((at, at), |(first, _)| (first, at)));
            at += 1;
        }
    }
    // Each glyph's shift from the tracking before it on its line, its own
    // before it included, and each line's total; and of that total, the
    // anchored animators' share and how far their anchors pull the line back.
    let lines = node.layout.lines.len();
    let mut tracked = vec![0.0; lines];
    let mut anchored = vec![0.0; lines];
    let mut pulled = vec![0.0; lines];
    let mut spacing_sum = vec![Vec2::ZERO; lines];
    let mut spacing_count = vec![0usize; lines];
    let mut shifts = Vec::with_capacity(effects.len());
    let mut at = 0;
    for run in &node.layout.runs {
        let (first, last) = ends[run.line].expect("a run's line has its glyphs");
        for _ in &run.glyphs {
            let effect = &effects[at];
            let (before, after) = effect.tracking.sides(at == first, at == last);
            tracked[run.line] += before;
            shifts.push(tracked[run.line]);
            tracked[run.line] += after;
            let (before, after) = effect.anchored.sides(at == first, at == last);
            anchored[run.line] += before + after;
            let (before, after) = effect.anchored_at.sides(at == first, at == last);
            pulled[run.line] += before + after;
            spacing_sum[run.line] += effect.line_spacing;
            spacing_count[run.line] += 1;
            at += 1;
        }
    }
    let mut line_offsets = vec![Vec2::ZERO; lines];
    for l in 1..lines {
        let gap = if spacing_count[l] > 0 {
            spacing_sum[l] / (spacing_count[l] as f64)
        } else {
            Vec2::ZERO
        };
        line_offsets[l] = line_offsets[l - 1] + gap;
    }
    // Every glyph's anchor of each kind any of them turns about.
    let anchors: Vec<Vec<Point>> = ABOUT
        .iter()
        .enumerate()
        .map(|(at, (_, by))| match by {
            None => anchors(node, parts),
            Some(by) if effects.iter().any(|e| !e.stands[at].is_rest()) => {
                anchors_by(node, parts, *by)
            }
            Some(_) => Vec::new(),
        })
        .collect();
    // Along an outline, each line's extent across and its glyphs, in order.
    let mut extents: Vec<Option<(f64, f64)>> = vec![None; lines];
    let mut counts = vec![0; lines];
    for run in &node.layout.runs {
        for g in &run.glyphs {
            let extent = &mut extents[run.line];
            *extent = Some(extent.map_or((g.x, g.x + g.advance), |(lo, hi)| {
                (lo.min(g.x), hi.max(g.x + g.advance))
            }));
        }
        counts[run.line] += run.glyphs.len();
    }
    let frame = node.content.frame.map(|f| (f.x0, f.x1));
    let mut nth = vec![0; lines];
    let mut at = 0;
    for run in &node.layout.runs {
        let line = &node.layout.lines[run.line];
        let align = node.content.paragraphs[line.paragraph].align;
        let held = match align {
            Align::Center | Align::JustifyCenter => 0.5,
            Align::Right | Align::JustifyRight => 1.0,
            _ => 0.0,
        };
        let realign = -(tracked[run.line] - anchored[run.line]) * held - pulled[run.line];
        let on_path = along.map(|along| {
            let extent = extents[run.line].expect("a run's line has its glyphs");
            let path = &node.content.whole.path;
            let line = along::line_on_path(along, path, align, extent, counts[run.line], frame);
            (along, line, path.perpendicular)
        });
        for g in &run.glyphs {
            let effect = &mut effects[at];
            let [own, wider @ ..] = effect.stands;
            let pivot = anchors[0][at].to_vec2() + own.anchor;
            effect.state.tracked = shifts[at] + realign;
            let line_shift = line_offsets[run.line];
            let moved = effect.offset.x + shifts[at] + realign + line_shift.x;
            effect.state.transform = Affine::translate(
                effect.offset + Vec2::new(shifts[at] + realign, 0.0) + line_shift,
            ) * own.about(pivot)
                * Affine::translate(Vec2::new(effect.room, 0.0));
            effect.state.rotate_x = own.rotate_x;
            effect.state.rotate_y = own.rotate_y;
            let mut hinge = effect.state.transform * pivot.to_point();
            for (stand, anchors) in wider.iter().zip(&anchors[1..]) {
                if stand.is_rest() {
                    continue;
                }
                let pivot = anchors[at].to_vec2() + stand.anchor;
                let turned = stand.about(pivot);
                effect.state.transform = turned * effect.state.transform;
                hinge = turned * hinge;
                if stand.rotate_x != 0.0 || stand.rotate_y != 0.0 {
                    // In depth a glyph turns about one point: the widest.
                    effect.state.rotate_x += stand.rotate_x;
                    effect.state.rotate_y += stand.rotate_y;
                    hinge = pivot.to_point();
                }
            }
            if let Some((along, line, perpendicular)) = on_path {
                let middle = g.x + g.advance / 2.0;
                let onto = along::onto(along, line, perpendicular, middle, moved, nth[run.line]);
                effect.state.transform = onto * effect.state.transform;
            }
            if effect.state.rotate_x != 0.0 || effect.state.rotate_y != 0.0 {
                effect.state.pivot =
                    on_path.map_or(hinge, |_| effect.state.transform * pivot.to_point());
            }
            nth[run.line] += 1;
            at += 1;
        }
    }
}

/// Every glyph's anchor, in the layout's run order: the middle of the
/// baseline of the part it takes its anchor from (`anchor-by`): itself,
/// its word, its line or the whole text, whose baseline is the first
/// glyph's. A glyph in no word, such as a space, takes its own. Each anchor
/// then moves by `anchor-align`: across by fractions of the part's width,
/// from its glyphs' first start to their last end, and down by fractions
/// of the size of the part's first glyph.
pub fn anchors(node: &TextNode, parts: &Parts) -> Vec<Point> {
    anchors_by(node, parts, node.content.whole.anchor_by)
}

/// [`anchors`], where each glyph takes its anchor from what `by` says.
fn anchors_by(node: &TextNode, parts: &Parts, by: AnchorBy) -> Vec<Point> {
    let whole = &node.content.whole;
    let glyphs: Vec<(&nakkash_text::Glyph, f64)> = node
        .layout
        .runs
        .iter()
        .flat_map(|run| run.glyphs.iter().map(move |g| (g, run.size)))
        .collect();
    // The part each glyph takes its anchor from, as a key shared by its glyphs.
    let part = |i: usize| -> (u8, usize) {
        let own = (0, i);
        match by {
            AnchorBy::Char => own,
            AnchorBy::Word => parts.glyphs[i].index[2].map_or(own, |w| (1, w)),
            AnchorBy::Line => parts.glyphs[i].index[3].map_or(own, |l| (2, l)),
            AnchorBy::All => (3, 0),
        }
    };
    // Each part's extent across, its first glyph's baseline and size.
    let mut extents: std::collections::HashMap<(u8, usize), (f64, f64, f64, f64)> =
        std::collections::HashMap::new();
    for (i, (glyph, size)) in glyphs.iter().enumerate() {
        extents
            .entry(part(i))
            .and_modify(|(lo, hi, _, _)| {
                *lo = lo.min(glyph.x);
                *hi = hi.max(glyph.x + glyph.advance);
            })
            .or_insert((glyph.x, glyph.x + glyph.advance, glyph.y, *size));
    }
    let [ax, ay] = whole.anchor_align;
    (0..glyphs.len())
        .map(|i| {
            let (lo, hi, baseline, size) = extents[&part(i)];
            Point::new((lo + hi) / 2.0 + ax * (hi - lo), baseline + ay * size)
        })
        .collect()
}

/// A slant of `skew` degrees along the direction `axis` degrees clockwise
/// from across, as a shape group's skew slants
/// ([`nakkash_format::property::slant`]).
fn slant(skew: f64, axis: f64) -> Affine {
    nakkash_format::property::slant(skew, axis)
}

/// The box the visible glyphs cover in the layer's coordinates: each glyph's
/// advance across and its line's ascent and descent, through its transform.
pub fn bounds(node: &TextNode, glyphs: &[GlyphState]) -> Rect {
    let mut states = glyphs.iter();
    node.layout
        .runs
        .iter()
        .flat_map(|run| {
            let line = &node.layout.lines[run.line];
            run.glyphs.iter().map(move |g| {
                Rect::new(g.x, g.y - line.ascent, g.x + g.advance, g.y + line.descent)
            })
        })
        .filter_map(|cell| {
            let state = states.next().expect("one state per glyph");
            (state.opacity > 0.0).then(|| state.transform.transform_rect_bbox(cell))
        })
        .reduce(|a, b| a.union(b))
        .unwrap_or(Rect::ZERO)
}

#[cfg(test)]
#[path = "../tests/unit/animate.rs"]
mod tests;
