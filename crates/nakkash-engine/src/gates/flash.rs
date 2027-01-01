//! `flash`: a quarter or more of the frame flashing more than three times
//! in a second, as WCAG 2's general and red flash thresholds count flashes
//! ([D530]).
//!
//! Every frame is drawn whole, in the one pass over the frames
//! ([`super::gates`]), and read as the mean colour of each cell of a fine
//! grid, so what flashes is measured by the area it covers, and two halves
//! of the frame that flash against each other are not averaged into a calm
//! one. A cell's change counts where a quarter of the frame changes the same
//! way on the same frame, which flashing does and words or a texture
//! running past do not ([`Together`]). Each cell is followed frame by frame as the frames come in, so no
//! frame's cells are kept once the frames before it have been read. A scene
//! of one frame cannot flash, and is not drawn for it.
//!
//! [D530]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D530-flashing-is-measured-by-its-area-and-red-counts.md

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Mutex, PoisonError};

use nakkash_format::Address;
use nakkash_format::address::SCENE;
use nakkash_query::{Code, Measure, Report, Severity, Unit, Violation};
use nakkash_raster::Image;

use super::{LINEAR, over_black};

/// Cells along the frame's longer side.
const COLUMNS: usize = 64;
/// A flash counts where at least one in this many of the frame's px flash.
const QUARTER: u64 = 4;
/// The least change of a cell's relative luminance that counts.
const CHANGE: f32 = 0.1;
/// A change counts only when its darker side is darker than this.
const DARK: f32 = 0.8;
/// The least share of red in the light of a saturated red.
const SATURATED: f32 = 0.8;
/// The least red a saturated red has over its green and blue: below it, a
/// red is too dim to be told from black.
const RED: f32 = 1.0 / 16.0;
/// The least distance between two colours of a red flash, on the CIE 1976
/// chromaticity diagram.
const APART: f32 = 0.2;
/// The chromaticity of white, which black is given too: it has none.
const WHITE: [f32; 2] = [0.1978, 0.4683];
/// The most flashes a second.
const MOST: f64 = 3.0;

/// The mean colour of a cell over black, in linear light.
type Colour = [f32; 3];

/// The cells a frame is read in: squares, but where the frame ends.
struct Grid {
    /// The side of a cell, in px of the frame as the gates draw it.
    side: usize,
    columns: usize,
    /// How many px each cell has, row by row.
    sizes: Vec<u32>,
}

impl Grid {
    fn of(width: usize, height: usize) -> Grid {
        let side = width.max(height).div_ceil(COLUMNS).max(1);
        let columns = width.div_ceil(side);
        let along = |cell: usize, length: usize| (length - cell * side).min(side);
        let sizes = (0..height.div_ceil(side))
            .flat_map(|row| {
                (0..columns).map(move |column| (along(column, width) * along(row, height)) as u32)
            })
            .collect();
        Grid {
            side,
            columns,
            sizes,
        }
    }

    /// The mean colour of each cell of `image`, a frame of the grid's size.
    fn read(&self, image: &Image) -> Vec<Colour> {
        let mut sums = vec![[0.0_f64; 3]; self.sizes.len()];
        let row = image.width() as usize * 4;
        for (y, line) in image.pixels().chunks_exact(row).enumerate() {
            let sums = &mut sums[y / self.side * self.columns..];
            for (cell, run) in sums.iter_mut().zip(line.chunks(self.side * 4)) {
                for px in run.chunks_exact(4) {
                    for (sum, level) in cell.iter_mut().zip(over_black(px)) {
                        *sum += LINEAR[usize::from(level)];
                    }
                }
            }
        }
        sums.iter()
            .zip(&self.sizes)
            .map(|(sum, &size)| sum.map(|s| (s / f64::from(size)) as f32))
            .collect()
    }
}

/// The relative luminance of a colour in linear light.
fn light([r, g, b]: Colour) -> f32 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// Whether a colour in linear light is a saturated red.
fn saturated([r, g, b]: Colour) -> bool {
    r >= SATURATED * (r + g + b) && r - g - b > RED
}

/// Where a colour in linear light is on the CIE 1976 chromaticity diagram.
fn chromaticity([r, g, b]: Colour) -> [f32; 2] {
    let x = 0.412_456_4 * r + 0.357_576_1 * g + 0.180_437_5 * b;
    let y = 0.212_672_9 * r + 0.715_152_2 * g + 0.072_175 * b;
    let z = 0.019_333_9 * r + 0.119_192 * g + 0.950_304_1 * b;
    let sum = x + 15.0 * y + 3.0 * z;
    match sum > 1e-6 {
        true => [4.0 * x / sum, 9.0 * y / sum],
        false => WHITE,
    }
}

/// How far apart two places on the chromaticity diagram are.
fn apart(a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// A cell's luminance, followed from turn to turn.
struct Light {
    /// The farthest it has gone since its last turn.
    extreme: f32,
    /// Which way it has gone since: neither before its first change.
    rising: Option<bool>,
}

impl Light {
    /// Whether the cell, now at `now`, completes a change of at least
    /// [`CHANGE`] from its last turn, with the darker side darker than
    /// [`DARK`], and then whether it got lighter. A change that goes on the
    /// same way counts once, however long it takes.
    fn turns(&mut self, now: f32) -> Option<bool> {
        match self.rising {
            Some(true) if now >= self.extreme => self.extreme = now,
            Some(false) if now <= self.extreme => self.extreme = now,
            _ if (now - self.extreme).abs() >= CHANGE && now.min(self.extreme) < DARK => {
                self.rising = Some(now > self.extreme);
                self.extreme = now;
                return self.rising;
            }
            _ => {}
        }
        None
    }
}

/// A cell's colour, followed in and out of saturated red.
struct Red {
    /// Whether it is in red.
    on: bool,
    /// The chromaticity it has on this side of its last turn: the latest
    /// saturated red in red, and the farthest from red out of it.
    at: [f32; 2],
}

impl Red {
    /// Whether the cell, now `now`, goes into a saturated red or out of
    /// one, to a colour more than [`APART`] from it, and then whether into.
    fn turns(&mut self, now: Colour) -> Option<bool> {
        let (red, place) = (saturated(now), chromaticity(now));
        if red != self.on && apart(place, self.at) > APART {
            *self = Red { on: red, at: place };
            return Some(red);
        }
        // Chromaticity rises with red's share along its first axis.
        if red && self.on || !red && !self.on && place[0] < self.at[0] {
            self.at = place;
        }
        None
    }
}

/// How a cell turned at one frame: of luminance, `true` lighter, and of
/// red, `true` into it.
type Turn = [Option<bool>; 2];

/// What one cell has done so far.
struct Cell {
    light: Light,
    red: Red,
    /// The frames of the last second it turned at with a quarter of the
    /// frame, in order: of luminance, and in or out of red.
    turned: [VecDeque<u32>; 2],
}

impl Cell {
    /// A cell that starts as `colour`.
    fn new(colour: Colour) -> Cell {
        Cell {
            light: Light {
                extreme: light(colour),
                rising: None,
            },
            red: Red {
                on: saturated(colour),
                at: chromaticity(colour),
            },
            turned: Default::default(),
        }
    }

    /// Reads the cell as `colour`, its next frame's, and how it turned.
    fn read(&mut self, colour: Colour) -> Turn {
        [self.light.turns(light(colour)), self.red.turns(colour)]
    }

    /// Its flashes in the `window` frames up to `frame`, where it made
    /// `turn`, of which those `together` count: a change and its return are
    /// a flash, of luminance or of red, whichever are more.
    fn flashes(&mut self, frame: u32, turn: Turn, together: &Together, window: u32) -> usize {
        let mut most = 0;
        for (kind, turned) in self.turned.iter_mut().enumerate() {
            if turn[kind].is_some_and(|way| together.0[kind][usize::from(way)]) {
                turned.push_back(frame);
            }
            while turned.front().is_some_and(|&t| t + window <= frame) {
                turned.pop_front();
            }
            most = most.max(turned.len() / 2);
        }
        most
    }
}

/// Which turns of one frame a quarter of it makes at once: of each kind,
/// each way. A pattern that runs across the frame turns as many cells in a
/// second as a flash, but never many on the same frame the same way.
struct Together([[bool; 2]; 2]);

impl Together {
    /// Of `turns`, cell by cell, each cell of a size of `sizes` px.
    fn of(turns: &[Turn], sizes: &[u32]) -> Together {
        let mut px = [[0_u64; 2]; 2];
        for (turn, &size) in turns.iter().zip(sizes) {
            for (px, way) in px.iter_mut().zip(turn) {
                if let Some(way) = way {
                    px[usize::from(*way)] += u64::from(size);
                }
            }
        }
        let whole: u64 = sizes.iter().map(|&size| u64::from(size)).sum();
        Together(px.map(|ways| ways.map(|px| px * QUARTER >= whole)))
    }
}

/// The `flash` gate over one scene, which takes its frames as they are
/// drawn, in any order.
pub(super) struct Flash {
    grid: Grid,
    /// Frames in a second.
    window: u32,
    reel: Mutex<Reel>,
}

/// What has been read of the frames so far.
#[derive(Default)]
struct Reel {
    /// Frames drawn before one that comes before them: as many as are
    /// drawn side by side.
    early: BTreeMap<u32, Vec<Colour>>,
    /// The cells, once the first frame is read.
    cells: Vec<Cell>,
    /// For each frame read, in order, its flashes ([`Flash::take`]).
    rates: Vec<usize>,
}

impl Flash {
    /// The gate over frames of `width` by `height` px at `fps`.
    pub(super) fn new((width, height): (u32, u32), fps: f64) -> Flash {
        Flash {
            grid: Grid::of(width as usize, height as usize),
            window: (fps.round() as u32).max(1),
            reel: Mutex::default(),
        }
    }

    /// Takes `image`, frame `frame` drawn whole: once every frame before it
    /// has been taken too, its flashes are those in the second up to it
    /// that a quarter of the frame reaches.
    pub(super) fn take(&self, frame: u32, image: &Image) {
        self.follow(frame, self.grid.read(image));
    }

    fn follow(&self, frame: u32, colours: Vec<Colour>) {
        let mut reel = self.reel.lock().unwrap_or_else(PoisonError::into_inner);
        let reel = &mut *reel;
        reel.early.insert(frame, colours);
        while let Some(colours) = reel.early.remove(&(reel.rates.len() as u32)) {
            let frame = reel.rates.len() as u32;
            if reel.cells.is_empty() {
                reel.cells = colours.iter().map(|&colour| Cell::new(colour)).collect();
            }
            let turns: Vec<Turn> = (reel.cells.iter_mut().zip(colours))
                .map(|(cell, colour)| cell.read(colour))
                .collect();
            let together = Together::of(&turns, &self.grid.sizes);
            // How many px flash each number of times.
            let mut flashing = vec![0_u64; self.window as usize / 2 + 1];
            for ((cell, turn), &size) in reel.cells.iter_mut().zip(turns).zip(&self.grid.sizes) {
                let flashes = cell.flashes(frame, turn, &together, self.window);
                flashing[flashes] += u64::from(size);
            }
            reel.rates.push(reached(&flashing));
        }
    }

    /// The report once every frame has been taken: one error line per run
    /// of frames, on `scene`, or one pass.
    pub(super) fn report(self) -> Report {
        let reel = self
            .reel
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner);
        let runs = runs(&reel.rates);
        let scene: Address = SCENE.parse().expect("the scene's address");
        Report {
            passed: usize::from(runs.is_empty()),
            violations: runs
                .into_iter()
                .map(|(first, last, worst)| Violation {
                    copies: Vec::new(),
                    severity: Severity::Error,
                    code: Code::Flash,
                    address: scene.clone(),
                    first_frame: first,
                    last_frame: last,
                    measure: Measure::Above {
                        value: worst,
                        limit: MOST,
                        unit: Unit::PerSecond,
                    },
                    fix: None,
                    with: None,
                })
                .collect(),
        }
    }
}

/// The most flashes a quarter of the frame reaches, where `flashing` holds
/// how many of its px flash each number of times.
fn reached(flashing: &[u64]) -> usize {
    let whole: u64 = flashing.iter().sum();
    let mut px = 0;
    (0..flashing.len())
        .rev()
        .find(|&times| {
            px += flashing[times];
            px * QUARTER >= whole
        })
        .unwrap_or(0)
}

/// The runs of consecutive frames whose rate is above [`MOST`]: first and
/// last frame, and the highest rate.
fn runs(rates: &[usize]) -> Vec<(u32, u32, f64)> {
    let mut runs: Vec<(u32, u32, f64)> = Vec::new();
    for (frame, &rate) in (0_u32..).zip(rates) {
        let rate = rate as f64;
        if rate <= MOST {
            continue;
        }
        match runs.last_mut() {
            Some((_, last, worst)) if *last + 1 == frame => {
                *last = frame;
                *worst = worst.max(rate);
            }
            _ => runs.push((frame, frame, rate)),
        }
    }
    runs
}

#[cfg(test)]
#[path = "../../tests/unit/gates/flash.rs"]
mod tests;
