//! Compositing inside effects: an effect's result combined with the
//! layer's pixels by any of the operations ([`nakkash_raster::OPERATIONS`]),
//! and the solid composite.

use nakkash_raster::{BlendMode, CompositeOriginal, Drawing, Operation, SolidComposite, Space};

use crate::Gpu;
use crate::grid::{Grid, grid as held_grid};
use crate::kernels::{OperateParams, mode_row, pixel_groups};
use crate::record::Batch;

/// The number and blend mode the kernels read `operation` by.
pub(crate) fn operation_row(operation: Operation) -> (u32, u32) {
    match operation {
        Operation::Replace => (0, 0),
        Operation::Blend(mode) => (1, mode_row(mode)),
        Operation::Dissolve => (2, 0),
        Operation::PremultipliedOver => (7, 0),
        Operation::AlphaAdd => (8, 0),
    }
}

impl Gpu {
    /// Records the operate family's `entry` on `written`, reading `read`,
    /// with the parameters `params` sets on the grid's own.
    pub(crate) fn operate_kernel(
        &self,
        batch: &mut Batch<'_>,
        entry: &str,
        written: &Grid,
        read: Option<&Grid>,
        params: impl FnOnce(OperateParams) -> OperateParams,
    ) {
        let count = written.count();
        let (groups, row) = pixel_groups(count);
        let params = params(OperateParams::new(count, row, u32::from(written.width)));
        self.kernels.operate.dispatch(
            &self.device,
            batch,
            entry,
            &params.params(),
            written.buffer(),
            &[read.map_or(&self.empty, Grid::buffer)],
            groups,
        );
    }

    /// Records `over` combined with the pixels `under` by `operation`, in
    /// place, as `Operation::pixels` does.
    pub(crate) fn operate(
        &self,
        batch: &mut Batch<'_>,
        under: &Grid,
        over: &Grid,
        operation: Operation,
    ) {
        self.operate_kernel(batch, "operate", under, Some(over), |p| {
            p.operation(operation)
        });
    }

    /// Records `solid` on `grid`.
    pub(crate) fn solid_composite(
        &self,
        batch: &mut Batch<'_>,
        grid: &Grid,
        solid: &SolidComposite,
    ) {
        self.operate_kernel(batch, "solid_composite", grid, None, |p| {
            p.operation(solid.operation)
                .source(solid.source)
                .solid(solid.color, solid.opacity)
                .cover(solid.cover.as_ref())
        });
    }

    /// Records `comp` (`composite-original`) on `grid`, reading the layer's
    /// pre-effect drawing in `space.original` (or a copy of `grid` when `None`).
    pub(crate) fn composite_original(
        &self,
        batch: &mut Batch<'_>,
        grid: &Grid,
        comp: &CompositeOriginal,
        space: &Space,
    ) {
        if comp.opacity <= 0.0 {
            return;
        }
        let temp_orig;
        let orig_grid: &Grid = match &space.original {
            Some(Drawing::Held(held)) => held_grid(held),
            Some(Drawing::Cpu(pixels)) => {
                let uploaded = self.grid(pixels.width(), pixels.height());
                let bytes: &[u8] = bytemuck::cast_slice(pixels.data());
                batch.stage(uploaded.buffer(), bytes);
                self.counts.upload(bytes.len() as u64);
                temp_orig = uploaded;
                &temp_orig
            }
            None => {
                temp_orig = self.duplicate_grid(batch, grid);
                &temp_orig
            }
        };
        let (kind, op) = match comp.mode {
            "copy" => (0u32, Operation::Blend(BlendMode::Normal)),
            "in-front" => (1, Operation::Blend(BlendMode::Normal)),
            "behind" => (2, Operation::Blend(BlendMode::Normal)),
            "linear-burn" => (3, Operation::Blend(BlendMode::Normal)),
            "vivid-light" => (4, Operation::Blend(BlendMode::Normal)),
            "pin-light" => (5, Operation::Blend(BlendMode::Normal)),
            "hard-mix" => (6, Operation::Blend(BlendMode::Normal)),
            "stencil-alpha" | "stencil-luma" | "silhouette-alpha" | "silhouette-luma" => (
                7,
                Operation::named(comp.mode).expect("composite mode is a known operation"),
            ),
            "alpha-add" | "premultiplied-over" => (
                8,
                Operation::named(comp.mode).expect("composite mode is a known operation"),
            ),
            other => (
                9,
                Operation::named(other).expect("composite mode is a known operation"),
            ),
        };
        self.operate_kernel(batch, "composite_original", grid, Some(orig_grid), |p| {
            p.operation(op)
                .solid([0.0; 3], comp.opacity)
                .composite_kind(kind, comp.rgb_only)
        });
    }
}
