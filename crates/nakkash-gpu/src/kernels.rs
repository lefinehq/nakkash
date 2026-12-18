//! The compute kernels and how they are dispatched. Each WGSL file is one
//! family of kernels that share a binding layout: a uniform block of
//! parameters at binding 0, the buffer written at 1, and the buffers read
//! after it.

use std::collections::HashMap;
use std::fmt::Write as _;

use nakkash_raster::BLEND_MODES;

use crate::record::Batch;

/// The invocations of one workgroup of the per-pixel kernels.
pub(crate) const PIXEL_GROUP: u32 = 256;
/// The invocations of one workgroup of the box pass, one line each.
pub(crate) const LINE_GROUP: u32 = 64;
/// The most workgroups one dimension of a dispatch may have.
const MAX_GROUPS: u32 = 65535;

/// The blend modes' functions, written in front of every family that lays
/// a pixel by a mode.
pub(crate) const BLEND: &str = include_str!("shaders/blend.wgsl");

/// The operations inside effects, written in front of every family that
/// combines an effect's result with a layer by one, after [`BLEND`].
pub(crate) const OPERATION: &str = include_str!("shaders/operation.wgsl");

/// Drawing in a layer's own coordinates, written in front of every family
/// of generators, after [`OPERATION`].
pub(crate) const LAYER: &str = include_str!("shaders/layer.wgsl");

/// The families, and the entry points of each.
pub(crate) const PIXEL: FamilySpec = FamilySpec {
    source: include_str!("shaders/pixel.wgsl"),
    reads: 2,
    entries: &[
        "lay",
        "mix_towards",
        "cut",
        "scale",
        "glow_threshold",
        "shadow_colour",
        "shadow_under",
    ],
};
pub(crate) const AMOUNT: FamilySpec = FamilySpec {
    source: include_str!("shaders/amount.wgsl"),
    reads: 2,
    entries: &["share_values", "share_alpha", "share_matte"],
};
pub(crate) const UNPACK: FamilySpec = FamilySpec {
    source: include_str!("shaders/unpack.wgsl"),
    reads: 2,
    entries: &["unpack"],
};
pub(crate) const OPERATE: FamilySpec = FamilySpec {
    source: include_str!("shaders/operate.wgsl"),
    reads: 1,
    entries: &["operate", "light", "solid_composite", "composite_original"],
};
pub(crate) const HALVE: FamilySpec = FamilySpec {
    source: include_str!("shaders/halve.wgsl"),
    reads: 0,
    entries: &["halve"],
};
pub(crate) const PROJECT: FamilySpec = FamilySpec {
    source: include_str!("shaders/project.wgsl"),
    reads: 3,
    entries: &["project"],
};
pub(crate) const PACK: FamilySpec = FamilySpec {
    source: include_str!("shaders/pack.wgsl"),
    reads: 1,
    entries: &["pack", "pack_levels"],
};
pub(crate) const TRANSFORM: FamilySpec = FamilySpec {
    source: include_str!("shaders/transform.wgsl"),
    reads: 1,
    entries: &["transformed"],
};
pub(crate) const MASK: FamilySpec = FamilySpec {
    source: include_str!("shaders/mask.wgsl"),
    reads: 1,
    entries: &["spread", "combine"],
};
pub(crate) const DISTORT: FamilySpec = FamilySpec {
    source: include_str!("shaders/distort.wgsl"),
    reads: 4,
    entries: &[
        "motion_tile",
        "wrap",
        "mirror",
        "spherize",
        "polar_coordinates",
        "lens_distortion",
        "repeat_tile",
        "turbulent_displace",
        "displacement_map",
        "bezier_warp",
        "wave_warp",
    ],
};
pub(crate) const COVER: FamilySpec = FamilySpec {
    source: include_str!("shaders/cover.wgsl"),
    reads: 0,
    entries: &["warp_cover"],
};
pub(crate) const NOISE: FamilySpec = FamilySpec {
    source: include_str!("shaders/noise.wgsl"),
    reads: 2,
    entries: &["fractal_noise", "roughen_edges", "add_noise"],
};
pub(crate) const GENERATE: FamilySpec = FamilySpec {
    source: include_str!("shaders/generate.wgsl"),
    reads: 1,
    entries: &[
        "ramp",
        "four_color",
        "grid",
        "venetian_blinds",
        "block_dissolve",
        "linear_wipe",
        "iris_wipe",
        "beam",
    ],
};
pub(crate) const BOX_PASS: FamilySpec = FamilySpec {
    source: include_str!("shaders/boxpass.wgsl"),
    reads: 1,
    entries: &["box_pass"],
};
pub(crate) const COLOUR: FamilySpec = FamilySpec {
    source: include_str!("shaders/colour.wgsl"),
    reads: 1,
    entries: &[
        "curves",
        "tint",
        "tritone",
        "hue_saturation",
        "exposure",
        "brightness_contrast",
        "levels",
        "invert",
        "black_white",
        "fill",
        "color_key",
    ],
};
pub(crate) const CHANNEL: FamilySpec = FamilySpec {
    source: include_str!("shaders/channel.wgsl"),
    reads: 2,
    entries: &["set_matte", "shift_channels", "color_cycle", "extract"],
};
pub(crate) const NEIGHBOURS: FamilySpec = FamilySpec {
    source: include_str!("shaders/neighbours.wgsl"),
    reads: 1,
    entries: &["sharpen", "find_edges", "emboss"],
};

pub(crate) const RADIAL: FamilySpec = FamilySpec {
    source: include_str!("shaders/radial.wgsl"),
    reads: 5,
    entries: &[
        "read_lines",
        "sums",
        "prefix",
        "zoom_keys",
        "zoom_pixels",
        "spin_keys",
        "spin_pixels",
    ],
};
pub(crate) const FAST_RADIAL: FamilySpec = FamilySpec {
    source: include_str!("shaders/fast_radial.wgsl"),
    reads: 3,
    entries: &["fast_radial_rays", "fast_radial_pixels"],
};

pub(crate) const VECTOR: FamilySpec = FamilySpec {
    source: include_str!("shaders/vector.wgsl"),
    reads: 3,
    entries: &["slopes", "steepest", "most_of", "smear"],
};

pub(crate) const LENS: FamilySpec = FamilySpec {
    source: include_str!("shaders/lens.wgsl"),
    reads: 5,
    entries: &["row_chunks", "row_scan", "row_sums", "spread"],
};

pub(crate) const BEVEL: FamilySpec = FamilySpec {
    source: include_str!("shaders/bevel.wgsl"),
    reads: 2,
    entries: &["columns", "rows", "light"],
};

pub(crate) const SHADE: FamilySpec = FamilySpec {
    source: include_str!("shaders/shade.wgsl"),
    reads: 2,
    entries: &["shade"],
};

pub(crate) const MOSAIC: FamilySpec = FamilySpec {
    source: include_str!("shaders/mosaic.wgsl"),
    reads: 3,
    entries: &["means", "centers", "paint"],
};

/// A WGSL source, how many buffers its kernels read, and its entry points.
pub(crate) struct FamilySpec {
    pub(crate) source: &'static str,
    pub(crate) reads: usize,
    pub(crate) entries: &'static [&'static str],
}

/// One family, compiled.
pub(crate) struct Family {
    layout: wgpu::BindGroupLayout,
    pipelines: HashMap<&'static str, wgpu::ComputePipeline>,
    reads: usize,
}

/// Every family, compiled for one device.
pub(crate) struct Kernels {
    pub(crate) pixel: Family,
    pub(crate) amount: Family,
    pub(crate) unpack: Family,
    pub(crate) pack: Family,
    pub(crate) operate: Family,
    pub(crate) halve: Family,
    pub(crate) project: Family,
    pub(crate) transform: Family,
    pub(crate) box_pass: Family,
    pub(crate) mask: Family,
    pub(crate) colour: Family,
    pub(crate) channel: Family,
    pub(crate) neighbours: Family,
    pub(crate) distort: Family,
    pub(crate) cover: Family,
    pub(crate) noise: Family,
    pub(crate) generate: Family,
    pub(crate) radial: Family,
    pub(crate) fast_radial: Family,
    pub(crate) vector: Family,
    pub(crate) lens: Family,
    pub(crate) bevel: Family,
    pub(crate) mosaic: Family,
    pub(crate) shade: Family,
}

/// The constants the per-pixel kernels name blend modes by, one per row of
/// the rasteriser's table, numbered by the row: `MODE_COLOR_DODGE` for
/// `color-dodge`.
pub(crate) fn mode_constants() -> String {
    let mut constants = String::new();
    for (i, spec) in BLEND_MODES.iter().enumerate() {
        let name = spec.name.to_uppercase().replace('-', "_");
        writeln!(constants, "const MODE_{name}: u32 = {i}u;").expect("a string takes writes");
    }
    constants
}

/// The constants the shading kernel names kinds of light and falloffs by,
/// one per row of the rasteriser's tables, numbered by the row:
/// `LIGHT_SPOT` for `spot`, `FALLOFF_INVERSE_SQUARE` for `inverse-square`.
pub(crate) fn light_constants() -> String {
    use nakkash_raster::shade::{FALLOFFS, LIGHTS};
    let tables = [
        (
            "LIGHT",
            LIGHTS.iter().map(|row| row.name).collect::<Vec<_>>(),
        ),
        ("FALLOFF", FALLOFFS.iter().map(|row| row.name).collect()),
    ];
    let mut constants = String::new();
    for (table, names) in tables {
        for (i, name) in names.iter().enumerate() {
            let name = name.to_uppercase().replace('-', "_");
            writeln!(constants, "const {table}_{name}: u32 = {i}u;")
                .expect("a string takes writes");
        }
    }
    constants
}

/// `source` with the blend modes' constants and functions in front.
pub(crate) fn with_blend_modes(source: &str) -> String {
    format!("{}\n{BLEND}\n{source}", mode_constants())
}

/// `source` with the blend modes and the operations in front.
pub(crate) fn with_operations(source: &str) -> String {
    with_blend_modes(&format!("{OPERATION}\n{source}"))
}

/// `source` with the blend modes, the operations and the layer's points
/// in front.
pub(crate) fn with_layer(source: &str) -> String {
    with_operations(&format!("{LAYER}\n{source}"))
}

/// The row of `mode` in the rasteriser's table of blend modes.
pub(crate) fn mode_row(mode: nakkash_raster::BlendMode) -> u32 {
    let row = BLEND_MODES
        .iter()
        .position(|spec| spec.mode == mode)
        .expect("every blend mode has a row");
    u32::try_from(row).expect("a short table")
}

impl Kernels {
    /// Compiles every family on `device`.
    pub(crate) fn new(device: &wgpu::Device) -> Kernels {
        let pixel_source = with_blend_modes(PIXEL.source);
        Kernels {
            pixel: Family::new(device, &pixel_source, &PIXEL),
            amount: Family::new(device, AMOUNT.source, &AMOUNT),
            unpack: Family::new(device, UNPACK.source, &UNPACK),
            pack: Family::new(device, PACK.source, &PACK),
            operate: Family::new(device, &with_operations(OPERATE.source), &OPERATE),
            halve: Family::new(device, HALVE.source, &HALVE),
            project: Family::new(device, PROJECT.source, &PROJECT),
            transform: Family::new(device, TRANSFORM.source, &TRANSFORM),
            box_pass: Family::new(device, BOX_PASS.source, &BOX_PASS),
            mask: Family::new(device, MASK.source, &MASK),
            colour: Family::new(device, COLOUR.source, &COLOUR),
            channel: Family::new(device, CHANNEL.source, &CHANNEL),
            neighbours: Family::new(device, NEIGHBOURS.source, &NEIGHBOURS),
            distort: Family::new(device, DISTORT.source, &DISTORT),
            cover: Family::new(device, COVER.source, &COVER),
            noise: Family::new(device, &with_layer(NOISE.source), &NOISE),
            generate: Family::new(device, &with_layer(GENERATE.source), &GENERATE),
            radial: Family::new(device, RADIAL.source, &RADIAL),
            fast_radial: Family::new(device, FAST_RADIAL.source, &FAST_RADIAL),
            vector: Family::new(device, VECTOR.source, &VECTOR),
            lens: Family::new(device, LENS.source, &LENS),
            bevel: Family::new(device, BEVEL.source, &BEVEL),
            mosaic: Family::new(device, MOSAIC.source, &MOSAIC),
            shade: Family::new(
                device,
                &format!("{}\n{}", light_constants(), SHADE.source),
                &SHADE,
            ),
        }
    }
}

impl Family {
    fn new(device: &wgpu::Device, source: &str, spec: &FamilySpec) -> Family {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let storage = |binding: u32, read_only: bool| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let mut entries = vec![
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: wgpu::BufferSize::new(PARAMS_BYTES as u64),
                },
                count: None,
            },
            storage(1, false),
        ];
        for read in 0..spec.reads {
            entries.push(storage(2 + read as u32, true));
        }
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &entries,
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipelines = spec
            .entries
            .iter()
            .map(|&entry| {
                let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                    label: Some(entry),
                    layout: Some(&pipeline_layout),
                    module: &module,
                    entry_point: Some(entry),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    cache: None,
                });
                (entry, pipeline)
            })
            .collect();
        Family {
            layout,
            pipelines,
            reads: spec.reads,
        }
    }

    /// Records one dispatch of `entry` into `batch`: `params` at binding
    /// 0 (with a dynamic offset into the batched uniform ring), `written`
    /// at 1 and `read` after it, over `groups` workgroups.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn dispatch(
        &self,
        device: &wgpu::Device,
        batch: &mut Batch<'_>,
        entry: &str,
        params: &Params,
        written: &wgpu::Buffer,
        read: &[&wgpu::Buffer],
        groups: (u32, u32),
    ) {
        debug_assert_eq!(read.len(), self.reads, "every read binding is bound");
        debug_assert!(read.len() <= 5, "at most 5 read bindings fit on the stack");
        let (uniform, offset, encoder) = batch.uniform_and_encoder(params.bytes());
        let placeholder = written.as_entire_binding();
        let mut entries = [
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: uniform,
                    offset: 0,
                    size: wgpu::BufferSize::new(PARAMS_BYTES as u64),
                }),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: placeholder.clone(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: placeholder.clone(),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: placeholder.clone(),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: placeholder.clone(),
            },
            wgpu::BindGroupEntry {
                binding: 5,
                resource: placeholder.clone(),
            },
            wgpu::BindGroupEntry {
                binding: 6,
                resource: placeholder,
            },
        ];
        for (i, buffer) in read.iter().enumerate() {
            entries[2 + i] = wgpu::BindGroupEntry {
                binding: 2 + i as u32,
                resource: buffer.as_entire_binding(),
            };
        }
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.layout,
            entries: &entries[..2 + read.len()],
        });
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(
            self.pipelines
                .get(entry)
                .expect("every entry point is compiled"),
        );
        pass.set_bind_group(0, &group, &[offset]);
        pass.dispatch_workgroups(groups.0, groups.1, 1);
    }
}

/// The workgroups that cover `count` pixels, one invocation each, and how
/// many invocations one row of them covers.
pub(crate) fn pixel_groups(count: u32) -> ((u32, u32), u32) {
    let groups = count.div_ceil(PIXEL_GROUP).max(1);
    let x = groups.min(MAX_GROUPS);
    ((x, groups.div_ceil(x)), x * PIXEL_GROUP)
}

/// The bytes of every uniform block: more than the largest kernel's.
pub(crate) const PARAMS_BYTES: usize = 256;

/// A kernel's uniform block, written field by field on the stack as WGSL
/// lays out a struct of 32-bit scalars and `vec4<f32>`s.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Params {
    bytes: [u8; PARAMS_BYTES],
    len: usize,
}

impl Default for Params {
    fn default() -> Params {
        Params::new()
    }
}

impl Params {
    /// An empty block.
    pub(crate) fn new() -> Params {
        Params {
            bytes: [0u8; PARAMS_BYTES],
            len: 0,
        }
    }

    /// The block with an unsigned integer after what it holds.
    pub(crate) fn u32(mut self, value: u32) -> Params {
        debug_assert!(self.len + 4 <= PARAMS_BYTES, "a uniform block fits");
        self.bytes[self.len..self.len + 4].copy_from_slice(&value.to_le_bytes());
        self.len += 4;
        self
    }

    /// The block with a float after what it holds.
    pub(crate) fn f32(mut self, value: f32) -> Params {
        debug_assert!(self.len + 4 <= PARAMS_BYTES, "a uniform block fits");
        self.bytes[self.len..self.len + 4].copy_from_slice(&value.to_le_bytes());
        self.len += 4;
        self
    }

    /// The block with a `vec4<f32>` after what it holds, aligned to 16
    /// bytes as WGSL aligns one.
    pub(crate) fn vec4(mut self, value: [f32; 4]) -> Params {
        self.len = self.len.next_multiple_of(16);
        for v in value {
            self = self.f32(v);
        }
        self
    }

    /// Its bytes, zero-padded to [`PARAMS_BYTES`]: a kernel's fields that
    /// a caller leaves out read as zero.
    pub(crate) fn bytes(&self) -> &[u8; PARAMS_BYTES] {
        debug_assert!(self.len <= PARAMS_BYTES, "a uniform block fits");
        &self.bytes
    }
}

#[cfg(test)]
#[path = "../tests/unit/kernels.rs"]
mod tests;

/// The uniform block of the operate family (`operate.wgsl`), field by
/// field.
#[derive(Debug, Clone)]
pub(crate) struct OperateParams {
    count: u32,
    row: u32,
    width: u32,
    op: u32,
    mode: u32,
    boxed: u32,
    k: f32,
    source: f32,
    colour: [f32; 4],
    back: [f32; 4],
    back_shift: [f32; 4],
    bounds: [f32; 4],
    step: [f32; 4],
    opacity: f32,
    rgb_only: u32,
}

impl OperateParams {
    /// The block over `count` pixels of a grid `width` wide, `row`
    /// invocations a row of workgroups.
    pub(crate) fn new(count: u32, row: u32, width: u32) -> OperateParams {
        OperateParams {
            count,
            row,
            width,
            op: 0,
            mode: 0,
            boxed: 0,
            k: 1.0,
            source: 1.0,
            colour: [0.0; 4],
            back: [0.0; 4],
            back_shift: [0.0; 4],
            bounds: [0.0; 4],
            step: [1.0; 4],
            opacity: 1.0,
            rgb_only: 0,
        }
    }

    /// The operation combining the two sides.
    pub(crate) fn operation(mut self, operation: nakkash_raster::Operation) -> OperateParams {
        (self.op, self.mode) = crate::effects::operation_row(operation);
        self
    }

    /// Selects one composite variant and whether `composite_original` keeps alpha.
    pub(crate) fn composite_kind(mut self, kind: u32, rgb_only: bool) -> OperateParams {
        self.boxed = kind;
        self.rgb_only = u32::from(rgb_only);
        self
    }

    /// What a kernel multiplies by: the glow's intensity.
    pub(crate) fn k(mut self, k: f32) -> OperateParams {
        self.k = k;
        self
    }

    /// What the layer's pixels are multiplied by first.
    pub(crate) fn source(mut self, source: f32) -> OperateParams {
        self.source = source;
        self
    }

    /// A solid's straight colour and opacity.
    pub(crate) fn solid(mut self, [r, g, b]: [f32; 3], opacity: f32) -> OperateParams {
        self.colour = [r, g, b, 0.0];
        self.opacity = opacity;
        self
    }

    /// Where a solid is: a layer's box, or everywhere for `None`.
    pub(crate) fn cover(mut self, cover: Option<&nakkash_raster::BoxCover>) -> OperateParams {
        let Some(cover) = cover else {
            self.boxed = 0;
            return self;
        };
        let [a, b, c, d, ..] = cover.back.as_coeffs();
        let shift = cover.back * nakkash_raster::kurbo::Point::new(0.5, 0.5);
        let r = cover.bounds;
        self.boxed = 1;
        self.back = [a, b, c, d].map(|v| v as f32);
        self.back_shift = [shift.x as f32, shift.y as f32, 0.0, 0.0];
        self.bounds = [r.x0, r.y0, r.x1, r.y1].map(|v| v as f32);
        self.step = [cover.step[0] as f32, cover.step[1] as f32, 1.0, 1.0];
        self
    }

    /// The block's bytes.
    pub(crate) fn params(&self) -> Params {
        Params::new()
            .u32(self.count)
            .u32(self.row)
            .u32(self.width)
            .u32(self.op)
            .u32(self.mode)
            .u32(self.boxed)
            .f32(self.k)
            .f32(self.source)
            .vec4(self.colour)
            .vec4(self.back)
            .vec4(self.back_shift)
            .vec4(self.bounds)
            .vec4(self.step)
            .f32(self.opacity)
            .u32(self.rgb_only)
    }
}
