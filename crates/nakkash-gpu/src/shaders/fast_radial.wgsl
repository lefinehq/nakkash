// Fast radial blur (`radial.rs`, `RadialFastBlur`): carries pixels outward
// along rays from a centre with exponential decay (`Standard`, `Brightest`,
// `Darkest`), each pixel bilinearly interpolated between its two nearest rays
// and nearest radial steps (`fast_radial_rays`, `fast_radial_pixels`).

struct Params {
    width: u32,
    height: u32,
    count: u32,
    row: u32,
    rays: u32,
    samples: u32,
    mode: u32,
    batch_first: u32,
    batch_lines: u32,
    centre_x: f32,
    centre_y: f32,
    view_from: f32,
    step: f32,
    first: f32,
}

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read_write> dst: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read> src: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read> ray_info: array<vec4<f32>>;
@group(0) @binding(4) var<storage, read> rays_buf: array<vec4<f32>>;

const FAST_MODE_STANDARD: u32 = 0u;
const FAST_MODE_BRIGHTEST: u32 = 1u;
const FAST_MODE_DARKEST: u32 = 2u;
const TAU: f32 = 6.2831855;

fn sample_repeating(sx: f32, sy: f32) -> vec4<f32> {
    let w = f32(params.width);
    let h = f32(params.height);
    let cx = clamp(sx, 0.5, w - 0.5) - 0.5;
    let cy = clamp(sy, 0.5, h - 0.5) - 0.5;
    let x0 = clamp(i32(floor(cx)), 0, i32(params.width) - 1);
    let y0 = clamp(i32(floor(cy)), 0, i32(params.height) - 1);
    let x1 = min(x0 + 1, i32(params.width) - 1);
    let y1 = min(y0 + 1, i32(params.height) - 1);
    let fx = cx - f32(x0);
    let fy = cy - f32(y0);
    let pw = params.width;
    let p00 = src[u32(y0) * pw + u32(x0)];
    let p10 = src[u32(y0) * pw + u32(x1)];
    let p01 = src[u32(y1) * pw + u32(x0)];
    let p11 = src[u32(y1) * pw + u32(x1)];
    let top = p00 + (p10 - p00) * fx;
    let bottom = p01 + (p11 - p01) * fx;
    return top + (bottom - top) * fy;
}

// Integrates exponential decay along each ray in the current batch.
@compute @workgroup_size(256)
fn fast_radial_rays(@builtin(global_invocation_id) gid: vec3<u32>) {
    let local_j = gid.y * params.row + gid.x;
    if local_j >= params.batch_lines {
        return;
    }
    let j = params.batch_first + local_j;
    let r0 = ray_info[2u * j];
    let dx = r0.x;
    let dy = r0.y;
    let start_x = r0.z;
    let start_y = r0.w;
    let alpha = ray_info[2u * j + 1u].x;

    var prev = vec4(0.0);
    var dark_prev = vec3(0.0);
    let base = local_j * params.samples;
    for (var k = 0u; k < params.samples; k++) {
        let fk = f32(k);
        let x = sample_repeating(start_x + dx * fk, start_y + dy * fk);
        var y = x;
        if k == 0u {
            if params.mode == FAST_MODE_DARKEST {
                dark_prev = max(vec3(x.a) - x.rgb, vec3(0.0));
            }
        } else {
            switch params.mode {
                case FAST_MODE_STANDARD: {
                    y = (1.0 - alpha) * x + alpha * prev;
                }
                case FAST_MODE_BRIGHTEST: {
                    y = max(x, alpha * prev);
                }
                default: {
                    let y_a = max(x.a, alpha * prev.a);
                    let d_in = max(vec3(x.a) - x.rgb, vec3(0.0));
                    let d_out = max(d_in, alpha * dark_prev);
                    dark_prev = d_out;
                    y = vec4(clamp(vec3(y_a) - d_out, vec3(0.0), vec3(y_a)), y_a);
                }
            }
        }
        prev = y;
        dst[base + k] = y;
    }
}

// Resamples each pixel covered by the current ray batch from its enclosing rays.
@compute @workgroup_size(256)
fn fast_radial_pixels(@builtin(global_invocation_id) gid: vec3<u32>) {
    let i = gid.y * params.row + gid.x;
    if i >= params.count {
        return;
    }
    let px = i % params.width;
    let py = i / params.width;
    let vx = f32(px) + 0.5 - params.centre_x;
    let vy = f32(py) + 0.5 - params.centre_y;
    let a = atan2(-vy, vx);
    let d = a - params.view_from;
    var unwound = d - TAU * floor(d / TAU);
    if unwound < 0.0 {
        unwound += TAU;
    } else if unwound >= TAU {
        unwound = 0.0;
    }
    let along = unwound / params.step;
    let j = min(u32(max(floor(along), 0.0)), params.rays - 1u);
    if j < params.batch_first || j >= params.batch_first + params.batch_lines - 1u {
        return;
    }
    let t = clamp(along - f32(j), 0.0, 1.0);
    let r = sqrt(vx * vx + vy * vy);
    let pos = max(r - params.first, 0.0);
    let k0 = min(u32(floor(pos)), params.samples - 2u);
    let rf = clamp(pos - f32(k0), 0.0, 1.0);

    let local_j = j - params.batch_first;
    let b0 = local_j * params.samples + k0;
    let b1 = (local_j + 1u) * params.samples + k0;
    let a0 = rays_buf[b0];
    let a1 = rays_buf[b0 + 1u];
    let n0 = rays_buf[b1];
    let n1 = rays_buf[b1 + 1u];
    let ray_a = a0 + (a1 - a0) * rf;
    let ray_b = n0 + (n1 - n0) * rf;
    dst[i] = ray_a + (ray_b - ray_a) * t;
}
