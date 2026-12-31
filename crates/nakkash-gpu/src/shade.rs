//! Lights on a plane's buffer on the GPU ([D162]): the rasteriser's
//! [`ShadePlan`] of the buffer, the lights in a storage buffer and the
//! rest in the kernel's uniform block, one invocation a px
//! (`shaders/shade.wgsl`).
//!
//! [D162]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D162-lights-shade-a-plane-on-the-gpu-where-its-buffer-is.md

use nakkash_raster::Resident;
use nakkash_raster::shade::{Depths, Light, Material, ShadePlan, Vec3};

use crate::Gpu;
use crate::grid::grid;
use crate::kernels::{Params, pixel_groups};

/// The 32-bit words of one light as the kernel's `Light` struct lays them
/// out: two indices and two floats, then three `vec3<f32>`s each with a
/// float in its fourth place.
pub(crate) const LIGHT_WORDS: usize = 16;

/// `light`'s words for the kernel.
pub(crate) fn light_words(light: &Light) -> [u32; LIGHT_WORDS] {
    let f = |x: f64| (x as f32).to_bits();
    let index = |i: usize| u32::try_from(i).expect("a short table");
    let [r, g, b] = light.color;
    let [px, py, pz] = light.position;
    let [dx, dy, dz] = light.direction;
    [
        index(light.kind),
        index(light.falloff),
        f(light.intensity),
        f(light.radius),
        f(r),
        f(g),
        f(b),
        f(light.cone),
        f(px),
        f(py),
        f(pz),
        f(light.cone_feather),
        f(dx),
        f(dy),
        f(dz),
        f(light.cone_spill),
    ]
}

/// The kernel's uniform block for `plan` over a grid `width` wide of
/// `count` px, `row` invocations a row of workgroups.
pub(crate) fn params(plan: &ShadePlan, count: u32, row: u32, width: u16, bytes: bool) -> Params {
    let Material {
        ambient,
        diffuse,
        specular,
        shininess,
        metal,
        rim,
        rim_power,
        bands,
        band_softness,
        specular_color,
        // A plan is only made where it is 1.
        two_sided: _,
    } = plan.material;
    let vec = |[x, y, z]: Vec3| [x as f32, y as f32, z as f32, 0.0];
    let mut params = Params::new()
        .u32(count)
        .u32(row)
        .u32(u32::from(width))
        .u32(u32::from(bytes))
        .u32(u32::try_from(plan.lights.len()).unwrap_or(u32::MAX))
        .u32(bands);
    for x in [
        ambient,
        diffuse,
        specular,
        shininess,
        metal,
        rim,
        rim_power,
        band_softness,
    ] {
        params = params.f32(x as f32);
    }
    // One that shows at every depth is whole at all of them.
    let [way, shown] = match plan.depths {
        Some(Depths {
            way: [x, y, z],
            near,
            opaque,
            clear,
        }) => [[x, y, z, near], [opaque, clear, 1.0, 0.0]].map(|v| v.map(|x| x as f32)),
        None => [[0.0; 4]; 2],
    };
    params
        .vec4(vec(plan.across))
        .vec4(vec(plan.down))
        .vec4(vec(plan.offset))
        .vec4(vec(plan.normal))
        .vec4(vec(specular_color))
        .vec4(way)
        .vec4(shown)
}

impl Gpu {
    /// Shades `pixels` by `plan` in place, as the CPU's
    /// `shade::shade_pixels` does; with `bytes`, each channel then rounded
    /// to a whole 8-bit level and widened back through the CPU's table.
    pub(crate) fn shade_grid(&self, pixels: &Resident, plan: &ShadePlan, bytes: bool) {
        let grid = grid(pixels);
        let count = grid.count();
        let (groups, row) = pixel_groups(count);
        let mut words: Vec<u32> = plan.lights.iter().flat_map(light_words).collect();
        // A binding is never empty; with no light, none is read.
        words.resize(words.len().max(LIGHT_WORDS), 0);
        let mut batch = self.batch();
        let lights = self.words(&mut batch, &words);
        let params = params(plan, count, row, grid.width, bytes);
        self.kernels.shade.dispatch(
            &self.device,
            batch.encoder(),
            "shade",
            &params,
            grid.buffer(),
            &[lights.buffer(), &self.table],
            groups,
        );
        self.finish(batch);
        self.counts.operation();
    }
}
