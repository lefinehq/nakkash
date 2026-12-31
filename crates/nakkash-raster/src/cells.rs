//! What lies near a point: boxes sorted into the cells of an even grid, so
//! a solid's outline ([`crate::solid`]) is searched only where a ray meets
//! it. It never changes what is found, only how little is looked at.

use vello_cpu::kurbo::Rect;

/// The most cells along one side.
const MOST: usize = 128;

/// The most in a column of them, which holds no more cells than a grid.
const MOST_ROWS: usize = MOST * MOST;

/// Boxes in the cells of a grid they reach into, by their place in the
/// list they were made from.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Cells {
    from: [f64; 2],
    /// How wide and high a cell is.
    cell: [f64; 2],
    cols: usize,
    rows: usize,
    /// Where each cell's boxes start in `held`, and where the last ends.
    starts: Vec<u32>,
    held: Vec<u32>,
}

impl Cells {
    /// `boxes` in about as many cells as there are of them; in a column of
    /// cells with `in_rows`, where only how high they are matters.
    pub(crate) fn of(boxes: &[Rect], in_rows: bool) -> Cells {
        let all = boxes.iter().copied().reduce(|a, b| a.union(b));
        let all = all.unwrap_or(Rect::ZERO);
        let (wide, high) = (all.width().max(1e-9), all.height().max(1e-9));
        let count = boxes.len().max(1) as f64;
        let side = |share: f64| (share.ceil() as usize).clamp(1, MOST);
        let (cols, rows) = match in_rows {
            true => (1, boxes.len().clamp(1, MOST_ROWS)),
            false => (
                side((count * wide / high).sqrt()),
                side((count * high / wide).sqrt()),
            ),
        };
        let mut cells = Cells {
            from: [all.x0, all.y0],
            cell: [wide / cols as f64, high / rows as f64],
            cols,
            rows,
            starts: vec![0; cols * rows + 1],
            held: Vec::new(),
        };
        // Counted first, then each put where its cell's go.
        for b in boxes {
            cells.reached(*b, |cells, at| cells.starts[at + 1] += 1);
        }
        for at in 0..cols * rows {
            cells.starts[at + 1] += cells.starts[at];
        }
        cells.held = vec![0; cells.starts[cols * rows] as usize];
        let mut next = cells.starts.clone();
        for (k, b) in boxes.iter().enumerate() {
            cells.reached(*b, |cells, at| {
                cells.held[next[at] as usize] = k as u32;
                next[at] += 1;
            });
        }
        cells
    }

    /// Runs `each` on every cell `b` reaches into.
    fn reached(&mut self, b: Rect, mut each: impl FnMut(&mut Cells, usize)) {
        let ([c0, r0], [c1, r1]) = (self.cell_of([b.x0, b.y0]), self.cell_of([b.x1, b.y1]));
        for row in r0..=r1 {
            for col in c0..=c1 {
                each(self, row * self.cols + col);
            }
        }
    }

    /// The column and row of the cell `p` is in, or the nearest to it.
    fn cell_of(&self, p: [f64; 2]) -> [usize; 2] {
        let most = [self.cols - 1, self.rows - 1];
        std::array::from_fn(|c| {
            let at = ((p[c] - self.from[c]) / self.cell[c]).floor();
            (at.max(0.0) as usize).min(most[c])
        })
    }

    /// The boxes in one cell, in the order of their list.
    fn boxes(&self, col: usize, row: usize) -> &[u32] {
        let at = row * self.cols + col;
        &self.held[self.starts[at] as usize..self.starts[at + 1] as usize]
    }

    /// The boxes that may hold `p`, in the order of their list.
    pub(crate) fn at(&self, p: [f64; 2]) -> &[u32] {
        let [col, row] = self.cell_of(p);
        self.boxes(col, row)
    }

    /// Runs `each` on the boxes nearest to `p` first, a ring of cells after
    /// the other, until none left is as near as the distance it gives; on
    /// one that reaches into several cells more than once.
    pub(crate) fn around(&self, p: [f64; 2], mut each: impl FnMut(usize) -> f64) {
        let [col, row] = self.cell_of(p);
        let mut near = f64::INFINITY;
        for ring in 0..self.cols.max(self.rows) {
            let (c0, r0) = (col.saturating_sub(ring), row.saturating_sub(ring));
            let (c1, r1) = (
                (col + ring).min(self.cols - 1),
                (row + ring).min(self.rows - 1),
            );
            for r in r0..=r1 {
                let edge = r + ring == row || r == row + ring;
                for c in c0..=c1 {
                    if edge || c + ring == col || c == col + ring {
                        for &k in self.boxes(c, r) {
                            near = each(k as usize);
                        }
                    }
                }
            }
            // How near the cells past this ring come.
            let side = |c: usize, at: usize| self.from[c] + at as f64 * self.cell[c];
            let past = [
                (c0 > 0).then(|| p[0] - side(0, c0)),
                (c1 + 1 < self.cols).then(|| side(0, c1 + 1) - p[0]),
                (r0 > 0).then(|| p[1] - side(1, r0)),
                (r1 + 1 < self.rows).then(|| side(1, r1 + 1) - p[1]),
            ];
            let past = past.into_iter().flatten().fold(f64::INFINITY, f64::min);
            if near < past {
                return;
            }
        }
    }

    /// The boxes the way from `a` to `b` may meet, each once.
    pub(crate) fn along(&self, a: [f64; 2], b: [f64; 2], found: &mut Vec<u32>) {
        found.clear();
        let ([c0, r0], [c1, r1]) = (self.cell_of(a), self.cell_of(b));
        let (first, last) = (c0.min(c1), c0.max(c1));
        for col in first..=last {
            // How high the way is where it passes this column of cells.
            let (r0, r1) = match first == last {
                true => (r0.min(r1), r0.max(r1)),
                false => {
                    let high = |side: usize| {
                        let x = self.from[0] + side as f64 * self.cell[0];
                        let share = ((x - a[0]) / (b[0] - a[0])).clamp(0.0, 1.0);
                        a[1] + share * (b[1] - a[1])
                    };
                    let (y0, y1) = (high(col), high(col + 1));
                    // A little more, for what its sum rounds off.
                    let more = 1e-9 * self.cell[1];
                    let row = |y: f64| self.cell_of([a[0], y])[1];
                    (row(y0.min(y1) - more), row(y0.max(y1) + more))
                }
            };
            for row in r0..=r1 {
                found.extend_from_slice(self.boxes(col, row));
            }
        }
        found.sort_unstable();
        found.dedup();
    }
}

#[cfg(test)]
#[path = "../tests/unit/cells.rs"]
mod tests;
