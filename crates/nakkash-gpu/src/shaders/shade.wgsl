// Lights on a plane's buffer (D159, D162): `shade::shade_pixels` of
// `nakkash-raster`, each px's straight colour shaded where it lies in
// space, alpha kept. Every place and light is measured from the eye
// (`ShadePlan`), so single precision works with short distances.
//
// The `LIGHT_*` and `FALLOFF_*` constants are written in front of this
// source from the rasteriser's own tables, so a kind's number is its row
// in `shade::LIGHTS` and a falloff's its row in `shade::FALLOFFS`.

struct Params {
    count: u32,
    row: u32,
    width: u32,
    // Whether the buffer was drawn in 8 bits: each channel goes back to a
    // whole level after it is shaded.
    bytes: u32,
    lights: u32,
    bands: u32,
    ambient: f32,
    diffuse: f32,
    specular: f32,
    shininess: f32,
    metal: f32,
    rim: f32,
    rim_power: f32,
    band_softness: f32,
    // The point a px centre (x, y) shows, less the eye:
    // x · across + y · down + offset.
    across: vec4<f32>,
    down: vec4<f32>,
    offset: vec4<f32>,
    normal: vec4<f32>,
    specular_colour: vec4<f32>,
    // The way the camera looks, and how near a surface starts to show.
    way: vec4<f32>,
    // Where it is whole, where it is gone, and whether depths count.
    shown: vec4<f32>,
}

// One light, placed less the eye: `shade::Light`.
struct Light {
    kind: u32,
    falloff: u32,
    intensity: f32,
    radius: f32,
    colour: vec3<f32>,
    cone: f32,
    position: vec3<f32>,
    cone_feather: f32,
    direction: vec3<f32>,
    cone_spill: f32,
}

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read_write> dst: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read> lights: array<Light>;
@group(0) @binding(3) var<storage, read> table: array<f32, 256>;

// `x` to the power `y` as Rust's `powf` gives it for `x` from 0 to 1:
// 1 for a power of 0, 0 for a base of 0.
fn power(x: f32, y: f32) -> f32 {
    if y == 0.0 {
        return 1.0;
    }
    if x <= 0.0 {
        return 0.0;
    }
    return pow(x, y);
}

// `smoothstep`, written out: WGSL leaves an edge of no width undefined.
fn step_smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = clamp((x - a) / (b - a), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

// `shade::banded`.
fn banded(d: f32) -> f32 {
    let bands = params.bands;
    if bands == 0u {
        return d;
    }
    let n = f32(bands);
    let width = clamp(params.band_softness, 0.0, 1.0) / n;
    var steps = 0.0;
    for (var i = 0u; i < bands; i += 1u) {
        let edge = f32(i) / n;
        if width > 0.0 {
            steps += step_smooth(edge, edge + width, d);
        } else if d > edge {
            steps += 1.0;
        }
    }
    return steps / n;
}

// `shade::FALLOFFS`: the share of a light left at distance `d`.
fn fade(falloff: u32, d: f32, r: f32) -> f32 {
    if falloff == FALLOFF_SMOOTH {
        let t = d / r;
        if t < 1.0 {
            let s = 1.0 - t * t;
            return s * s;
        }
        return 0.0;
    }
    if falloff == FALLOFF_INVERSE_SQUARE {
        return r * r / (r * r + d * d);
    }
    if falloff == FALLOFF_INVERSE {
        return r / max(d, 1e-3);
    }
    if falloff == FALLOFF_SQUARE_LAW {
        let t = r / max(d, 1e-3);
        return t * t;
    }
    // FALLOFF_NONE
    return 1.0;
}

// What one light gives a point: the unit vector towards it (`w` 1), or
// none (`w` 0) for light that adds to the ambient term; and how much of it
// arrives. `shade::LIGHTS`.
struct Incident {
    towards: vec4<f32>,
    amount: f32,
}

fn incident(light: Light, point: vec3<f32>, normal: vec3<f32>) -> Incident {
    if light.kind == LIGHT_AMBIENT {
        return Incident(vec4(0.0), 1.0);
    }
    if light.kind == LIGHT_DIRECTIONAL {
        return Incident(vec4(-light.direction, 1.0), 1.0);
    }
    // LIGHT_POINT and LIGHT_SPOT: from its position, faded.
    let to = light.position - point;
    let distance = length(to);
    var towards = normal;
    if distance > 0.0 {
        towards = to / distance;
    }
    var amount = fade(light.falloff, distance, light.radius);
    if light.kind == LIGHT_SPOT {
        let angle = degrees(acos(clamp(dot(-towards, light.direction), -1.0, 1.0)));
        let cone_half = light.cone / 2.0;
        let feather = min(light.cone_feather, cone_half);
        var inside = 0.0;
        if angle > cone_half && light.cone_spill > 0.0 {
            let end = cos(radians(min(cone_half + light.cone_spill, 180.0)));
            let edge = cos(radians(cone_half));
            inside = max((cos(radians(angle)) - end) / (edge - end), 0.0);
        } else if feather > 0.0 {
            inside = 1.0 - step_smooth(cone_half - feather, cone_half, angle);
        } else if angle <= cone_half {
            inside = 1.0;
        }
        amount *= inside;
    }
    return Incident(vec4(towards, 1.0), amount);
}

// `v` scaled to length 1, or `fallback` for a vector of no length.
fn unit_or(v: vec3<f32>, fallback: vec3<f32>) -> vec3<f32> {
    let l = length(v);
    if l > 0.0 {
        return v / l;
    }
    return fallback;
}

// `shade::lit`, with the eye at the origin.
fn shade_colour(point: vec3<f32>, colour: vec3<f32>) -> vec3<f32> {
    if params.lights == 0u {
        return colour;
    }
    let normal = params.normal.xyz;
    let v = unit_or(-point, normal);
    var n = normal;
    if dot(normal, v) < 0.0 {
        n = -normal;
    }
    let facing = max(dot(n, v), 0.0);
    let grazing = power(1.0 - facing, params.rim_power);
    var ambient = vec3(0.0);
    var diffuse = vec3(0.0);
    var specular = vec3(0.0);
    var rim = vec3(0.0);
    for (var i = 0u; i < params.lights; i += 1u) {
        let light = lights[i];
        let arrives = incident(light, point, n);
        let k = light.intensity * arrives.amount;
        if arrives.towards.w == 0.0 {
            ambient += light.colour * k;
            continue;
        }
        let l = arrives.towards.xyz;
        let lit = dot(n, l);
        let d = banded(max(lit, 0.0));
        diffuse += light.colour * (k * d);
        let half_way = l + v;
        let hl = length(half_way);
        if lit > 0.0 && hl > 0.0 {
            let s = k * power(max(dot(n, half_way / hl), 0.0), params.shininess);
            let tint = light.colour * (1.0 - params.metal) + colour * light.colour * params.metal;
            specular += s * tint;
        }
        let behind = max(-dot(l, v), 0.0);
        rim += light.colour * (k * grazing * behind);
    }
    let out = colour * (params.ambient * ambient + params.diffuse * diffuse)
        + params.specular * params.specular_colour.xyz * specular
        + params.rim * rim;
    return max(out, vec3(0.0));
}

// `shade::Depths::share`: how much of a surface shows at `point`.
fn share(point: vec3<f32>) -> f32 {
    if params.shown.z == 0.0 {
        return 1.0;
    }
    let depth = dot(point, params.way.xyz);
    if depth <= params.way.w * (1.0 + 1e-6) {
        return 0.0;
    }
    if params.shown.x == params.shown.y {
        return 1.0;
    }
    return step_smooth(params.shown.y, params.shown.x, depth);
}

// A channel from 0 to 1 as the whole 8-bit level `Pixels::to_pixmap`
// rounds it to: half a level and up rounds up.
fn level(c: f32) -> u32 {
    let x = clamp(c, 0.0, 1.0) * 255.0;
    let f = floor(x);
    return u32(f) + u32(x - f >= 0.5);
}

@compute @workgroup_size(256)
fn shade(@builtin(global_invocation_id) gid: vec3<u32>) {
    let i = gid.y * params.row + gid.x;
    if i >= params.count {
        return;
    }
    var p = dst[i];
    let a = p.a;
    if a > 0.0 {
        let x = f32(i % params.width) + 0.5;
        let y = f32(i / params.width) + 0.5;
        let point = params.across.xyz * x + params.down.xyz * y + params.offset.xyz;
        // `shade::faded`: light brighter than white stays white as it fades.
        let shown = share(point);
        let left = min(shade_colour(point, p.rgb / a) * shown, vec3(1.0));
        p = vec4(left, max(shown, max(left.r, max(left.g, left.b)))) * a;
    }
    if params.bytes != 0u {
        // `Pixels::to_pixmap` then `from_pixmap`: each colour kept within
        // its alpha, widened through the CPU's own table.
        let alpha = level(p.a);
        p = vec4(
            table[min(level(p.r), alpha)],
            table[min(level(p.g), alpha)],
            table[min(level(p.b), alpha)],
            table[alpha],
        );
    }
    dst[i] = p;
}
