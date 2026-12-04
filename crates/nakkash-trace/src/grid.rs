//! A rectangle of cells, rows top to bottom.

/// `width` by `height` cells of `T`, row by row from the top.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Grid<T> {
    /// Cells across.
    pub width: usize,
    /// Cells down.
    pub height: usize,
    /// The cells, `width` to a row.
    pub cells: Vec<T>,
}

impl<T: Copy> Grid<T> {
    /// A grid with every cell `value`.
    pub fn filled(width: usize, height: usize, value: T) -> Grid<T> {
        Grid {
            width,
            height,
            cells: vec![value; width * height],
        }
    }

    /// A grid whose cell `(x, y)` is `cell(x, y)`.
    pub fn from_fn(
        width: usize,
        height: usize,
        mut cell: impl FnMut(usize, usize) -> T,
    ) -> Grid<T> {
        let mut cells = Vec::with_capacity(width * height);
        for y in 0..height {
            for x in 0..width {
                cells.push(cell(x, y));
            }
        }
        Grid {
            width,
            height,
            cells,
        }
    }

    /// The index of cell `(x, y)`.
    pub fn index(&self, x: usize, y: usize) -> usize {
        y * self.width + x
    }

    /// Cell `(x, y)`.
    pub fn at(&self, x: usize, y: usize) -> T {
        self.cells[y * self.width + x]
    }

    /// Cell `(x, y)`, or `None` outside the grid.
    pub fn get(&self, x: isize, y: isize) -> Option<T> {
        let inside = x >= 0 && y >= 0 && (x as usize) < self.width && (y as usize) < self.height;
        inside.then(|| self.at(x as usize, y as usize))
    }

    /// A grid of `f` of each cell.
    pub fn map<U: Copy>(&self, f: impl FnMut(T) -> U) -> Grid<U> {
        Grid {
            width: self.width,
            height: self.height,
            cells: self.cells.iter().copied().map(f).collect(),
        }
    }
}
