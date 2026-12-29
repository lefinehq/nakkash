// The generators of `generate.rs` but fractal noise (`noise.wgsl`): the
// ramp, four colours, the grid, the venetian blinds, the linear and iris
// wipes, and the beam. Each kernel ports the CPU function named beside it,
// reading its plan from the parameters and `lines`.
//
// Where a pixel's result jumps (a stripe's edge, a wipe's hard edge, the
// edge of the layer's box), the steps that place it are rounded as the
// CPU rounds them: each product on its own (`product`), sums in the CPU's
// order (`then`), divisions to the nearest (`divided`). Left to itself the
// GPU fuses a product into the addition after it and divides by a
// reciprocal, each a bit apart.
//
// The operations (`operation.wgsl`) and the layer's points (`layer.wgsl`)
// are written in front of this source.

struct Params {
    // How many pixels, how many invocations one row of workgroups covers,
    // and the grid's size.
    count: u32,
    row: u32,
    width: u32,
    height: u32,
    // The operation and its blend mode, for the generators that combine
    // with the layer by one.
    op: u32,
    mode: u32,
    // Whether `lines` holds the layer's point at every pixel, x then y,
    // rather than the layer's lines; where a kernel's own values start in
    // it.
    points: u32,
    extra: u32,
    // A count and a choice, named by each kernel.
    n: u32,
    flag: u32,
    // 0 and 1, which the kernel cannot see through and so cannot fold
    // into the steps they keep apart.
    unit: vec4<f32>,
    // Points, two to a vector, colours and numbers, named by each kernel.
    spots: array<vec4<f32>, 2>,
    colours: array<vec4<f32>, 4>,
    k: vec4<f32>,
    k2: vec4<f32>,
    // The pixels a kernel reaches, columns from x up to z and rows from y
    // up to w.
    range: vec4<f32>,
}

@group(0) @binding(0) var<uniform> params: Params;

// `a * b` rounded on its own, as the CPU rounds a product before adding
// it to anything.
fn product(a: f32, b: f32) -> f32 {
    return fma(a, b, params.unit.x);
}

// `a + b`, rounded, before anything is added to it.
fn then(a: f32, b: f32) -> f32 {
    return fma(a, params.unit.y, b);
}

// `f32::rem_euclid` by `by` above 0: the remainder, which is exact, made
// positive.
fn rem_euclid(a: f32, by: f32) -> f32 {
    let r = a % by;
    if r < 0.0 {
        return r + by;
    }
    return r;
}

// A pixel the layer covers, as `each_in_layer` sees it.
struct Place {
    // Its index, whether the layer covers it, how much, its straight
    // colour and its centre's point in the layer.
    i: u32,
    covered: bool,
    coverage: f32,
    under: vec4<f32>,
    at: vec2<f32>,
}

fn place(gid: vec3<u32>) -> Place {
    var place: Place;
    place.i = gid.y * params.row + gid.x;
    place.covered = false;
    if place.i >= params.count {
        return place;
    }
    let pixel = dst[place.i];
    place.coverage = pixel.a;
    if place.coverage <= 0.0 {
        return place;
    }
    place.covered = true;
    place.under = straight_of(pixel, place.coverage);
    let w = max(params.width, 1u);
    if params.points != 0u {
        place.at = vec2(lines[2u * place.i], lines[2u * place.i + 1u]);
    } else {
        place.at = layer_point(place.i % w, place.i / w, params.width, params.height);
    }
    return place;
}

// `ramp`: spots[0] = start, direction; colours[0], colours[1] = the
// colours and alphas at its ends; k = length², blend, spread; k2.x = the
// scatter seed's bits; flag = radial.
@compute @workgroup_size(256)
fn ramp(@builtin(global_invocation_id) gid: vec3<u32>) {
    let p = place(gid);
    if !p.covered {
        return;
    }
    let start = params.spots[0].xy;
    let d = params.spots[0].zw;
    let length2 = params.k.x;
    let blend = params.k.y;
    let spread = params.k.z;
    let v = p.at - start;
    var t = 1.0;
    if length2 > 0.0 {
        if params.flag == 0u {
            t = (v.x * d.x + v.y * d.y) / length2;
        } else {
            t = sqrt((v.x * v.x + v.y * v.y) / length2);
        }
    }
    if spread > 0.0 {
        let cell = vec3<i32>(i32(floor(p.at.x)), i32(floor(p.at.y)), 0);
        let draw = 2.0 * lattice(cell, bitcast<u32>(params.k2.x)) - 1.0;
        t = t + draw * spread;
    }
    t = clamp(t, 0.0, 1.0);
    let start_colour = params.colours[0];
    let end_colour = params.colours[1];
    let c = start_colour.rgb + (end_colour.rgb - start_colour.rgb) * t;
    let a = start_colour.a + (end_colour.a - start_colour.a) * t;
    let mixed = c + (p.under.rgb - c) * blend;
    dst[p.i] = painted(vec4(mixed, a + (1.0 - a) * blend), p.coverage);
}

// `four_color`: spots = the four points; colours = their colours; k =
// the power, the opacity, the softness squared added to every squared
// distance. The weights are taken against the nearest
// point's, the inverse of the distances' ratio to the power: the same
// mean, without the tiny floats the GPU would flush to zero where the CPU
// keeps them, and without the large logarithms its power would round.
@compute @workgroup_size(256)
fn four_color(@builtin(global_invocation_id) gid: vec3<u32>) {
    let p = place(gid);
    if !p.covered {
        return;
    }
    let points = array(params.spots[0].xy, params.spots[0].zw, params.spots[1].xy, params.spots[1].zw);
    let exponent = -params.k.x / 2.0;
    var d2: array<f32, 4>;
    var nearest = 3.4e38;
    for (var j = 0u; j < 4u; j++) {
        let d = p.at - points[j];
        d2[j] = d.x * d.x + d.y * d.y + params.k.z;
        nearest = min(nearest, d2[j]);
    }
    nearest = max(nearest, 1e-12);
    var total = 0.0;
    var sum = vec3(0.0);
    for (var j = 0u; j < 4u; j++) {
        let w = pow(d2[j] / nearest, exponent);
        total += w;
        sum += w * params.colours[j].rgb;
    }
    let c = sum / total;
    let w = max(params.width, 1u);
    dst[p.i] = painted(composite(params.op, params.mode, w, p.under, c, params.k.y, p.i), p.coverage);
}

// `grid`'s share of a pixel `px` wide at `at` covered by lines `width`
// wide repeating every `step`, averaged over the pixel's interval.
fn line(at: f32, step: f32, width: f32, px: f32) -> f32 {
    let w = min(width, step);
    if w <= 0.0 {
        return 0.0;
    }
    if w >= step {
        return 1.0;
    }
    let periods = floor(divided(px, step));
    let rem = max(px - product(periods, step), 0.0);
    let a = rem_euclid(then(at + product(0.5, w), -product(0.5, rem)), step);
    let b = a + rem;
    let o1 = max(min(b, w) - a, 0.0);
    let o2 = max(min(b, step + w) - max(a, step), 0.0);
    return clamp(divided(product(periods, w) + o1 + o2, px), 0.0, 1.0);
}

// `grid`: spots[0] = anchor, cell; colours[0] = the lines' colour; k =
// line width, opacity, pixel step x, pixel step y; flag = the cells
// rather than the lines.
@compute @workgroup_size(256)
fn grid(@builtin(global_invocation_id) gid: vec3<u32>) {
    let p = place(gid);
    if !p.covered {
        return;
    }
    let anchor = params.spots[0].xy;
    let cell = params.spots[0].zw;
    let width = params.k.x;
    let px = params.k.zw;
    let lx = line((p.at.x - 0.5) - anchor.x, cell.x, width, px.x);
    let ly = line((p.at.y - 0.5) - anchor.y, cell.y, width, px.y);
    var on = then(lx + ly, -product(lx, ly));
    if params.flag != 0u {
        on = 1.0 - on;
    }
    let w = max(params.width, 1u);
    let c = params.colours[0].rgb;
    dst[p.i] = painted(composite(params.op, params.mode, w, p.under, c, on * params.k.y, p.i), p.coverage);
}

const BLINDS_MAX_PERIODS: f32 = 16777216.0;
const GAUSS_LEGENDRE_2: f32 = 0.28867513;

// Integral of the unit step `1_{t >= 0}` over the centred 2D box
// `[-ha, ha] × [-hb, hb]` with `ha >= hb >= 0.0`, unnormalised (max `4*ha*hb`).
fn step2d_unnorm(d: f32, ha: f32, hb: f32) -> f32 {
    let s = ha + hb;
    if d <= -s {
        return 0.0;
    }
    let m = ha - hb;
    if d < -m {
        let t = d + s;
        return product(product(0.5, t), t);
    }
    if d <= m {
        return product(product(2.0, hb), d + ha);
    }
    let full = product(product(4.0, ha), hb);
    if d < s {
        let t = s - d;
        return full - product(product(0.5, t), t);
    }
    return full;
}

// Average coverage of stripes of period `width` hidden on
// `[0, completion * width)` over the Minkowski sum of two centred intervals
// of widths `a0` and `b0`.
fn blinds_2box(along: f32, width: f32, completion: f32, a0: f32, b0: f32) -> f32 {
    var a = a0;
    var b = b0;
    if b > a {
        a = b0;
        b = a0;
    }
    a = max(a, 1e-6);
    let edge = product(completion, width);
    let show = width - edge;
    let mean = 1.0 - completion;
    let limit = product(width, BLINDS_MAX_PERIODS);
    if !(a < limit) || !(b < limit) {
        return mean;
    }
    let u = rem_euclid(along, width);
    if b <= product(a, 1e-5) {
        let periods = floor(divided(a, width));
        let rem = max(a - product(periods, width), 0.0);
        let lo = rem_euclid(u - product(0.5, rem), width);
        let hi = lo + rem;
        let o1 = max(min(hi, width) - max(lo, edge), 0.0);
        let o2 = max(min(hi, width + width) - max(lo, width + edge), 0.0);
        return clamp(divided(product(periods, show) + o1 + o2, a), 0.0, 1.0);
    }
    let area = product(a, b);
    if !(area > 0.0) || !(area < 3.4e38) {
        return mean;
    }
    let ma = floor(divided(a, width));
    let ra = max(a - product(ma, width), 0.0);
    let mb = floor(divided(b, width));
    let rb = max(b - product(mb, width), 0.0);
    let rem_area = product(ra, rb);
    var ha = product(0.5, ra);
    var hb = product(0.5, rb);
    if rb > ra {
        ha = product(0.5, rb);
        hb = product(0.5, ra);
    }
    var i2 = 0.0;
    for (var k = -1; k <= 1; k++) {
        let kw = product(f32(k), width);
        let d0 = u - (kw + edge);
        let d1 = u - (kw + width);
        i2 = i2 + (step2d_unnorm(d0, ha, hb) - step2d_unnorm(d1, ha, hb));
    }
    if ma == 0.0 && mb == 0.0 {
        return clamp(divided(i2, area), 0.0, 1.0);
    }
    return clamp(mean + divided(i2 - product(rem_area, mean), area), 0.0, 1.0);
}

// Average coverage of `venetian-blinds` over the Minkowski sum of the output
// pixel's projected edges (`sx`, `sy`) and the `feather` box (D451).
fn blinds_shown(along: f32, width: f32, completion: f32, sx: f32, sy: f32, feather: f32) -> f32 {
    let c = clamp(completion, 0.0, 1.0);
    if c <= 0.0 {
        return 1.0;
    }
    if c >= 1.0 {
        return 0.0;
    }
    var w0 = max(sx, 0.0);
    var w1 = max(sy, 0.0);
    var w2 = max(feather, 0.0);
    if w1 > w0 {
        let t = w0;
        w0 = w1;
        w1 = t;
    }
    if w2 > w1 {
        let t = w1;
        w1 = w2;
        w2 = t;
    }
    if w1 > w0 {
        let t = w0;
        w0 = w1;
        w1 = t;
    }
    if w2 <= product(w0, 1e-5) {
        return blinds_2box(along, width, c, w0, w1);
    }
    let limit = product(width, BLINDS_MAX_PERIODS);
    if !(w2 < limit) {
        return 1.0 - c;
    }
    let m2 = floor(divided(w2, width));
    let r2 = max(w2 - product(m2, width), 0.0);
    let off = product(GAUSS_LEGENDRE_2, r2);
    let rem = product(
        0.5,
        blinds_2box(along - off, width, c, w0, w1) + blinds_2box(along + off, width, c, w0, w1),
    );
    if m2 == 0.0 {
        return rem;
    }
    let mean = 1.0 - c;
    return clamp(mean + product(rem - mean, divided(r2, w2)), 0.0, 1.0);
}

// `venetian_blinds`: spots[0].xy = projected pixel edge widths along `across`;
// k = completion, then the unit vector across the stripes (cosine, sine of the
// direction), width; k2.x = feather, k2.yz = the centre of the layer's box the
// stripes are counted from (aligned to integer pixel centres, D451).
@compute @workgroup_size(256)
fn venetian_blinds(@builtin(global_invocation_id) gid: vec3<u32>) {
    let p = place(gid);
    if !p.covered {
        return;
    }
    let along = then(
        product((p.at.x - 0.5) - params.k2.y, params.k.y),
        product((p.at.y - 0.5) - params.k2.z, params.k.z),
    );
    let shown = blinds_shown(
        along,
        params.k.w,
        params.k.x,
        params.spots[0].x,
        params.spots[0].y,
        params.k2.x,
    );
    dst[p.i] = painted(vec4(p.under.rgb, shown), p.coverage);
}

// `lattice`: a lattice point's value, 0 to 1, hashed from its coordinates
// and seed, as the CPU's.
fn lattice(at: vec3<i32>, seed: u32) -> f32 {
    var h = (seed * 0x9E3779B9u)
        ^ (bitcast<u32>(at.x) * 0x85EBCA6Bu)
        ^ (bitcast<u32>(at.y) * 0xC2B2AE35u)
        ^ (bitcast<u32>(at.z) * 0x27D4EB2Fu);
    h ^= h >> 15u;
    h *= 0x2C1B3C6Du;
    h ^= h >> 12u;
    h *= 0x297A2D39u;
    h ^= h >> 15u;
    return f32(h >> 8u) / 16777216.0;
}

// `block_dissolve`: k = completion, block width, block height; k2.x = the
// seed's bits. A block shows while its hashed share is at least the
// completion.
@compute @workgroup_size(256)
fn block_dissolve(@builtin(global_invocation_id) gid: vec3<u32>) {
    let p = place(gid);
    if !p.covered {
        return;
    }
    let block = vec2(
        i32(floor(divided(p.at.x, params.k.y))),
        i32(floor(divided(p.at.y, params.k.z))),
    );
    let share = lattice(vec3(block.x, block.y, 0), bitcast<u32>(params.k2.x));
    let shown = select(0.0, 1.0, share >= params.k.x);
    dst[p.i] = painted(vec4(p.under.rgb, shown), p.coverage);
}

// `linear_wipe`: k = sine, cosine, the edge, the feather.
@compute @workgroup_size(256)
fn linear_wipe(@builtin(global_invocation_id) gid: vec3<u32>) {
    let p = place(gid);
    if !p.covered {
        return;
    }
    let along = product(p.at.x, params.k.x) - product(p.at.y, params.k.y);
    let beyond = then(along, -params.k.z);
    let shown = clamp(divided(beyond, max(params.k.w, 1.0)) + 0.5, 0.0, 1.0);
    dst[p.i] = painted(vec4(p.under.rgb, shown), p.coverage);
}

// `signed_distance`: how far `at` lies outside the polygon of `n` corners
// in `lines` from `extra`, negative inside, in the CPU's steps.
fn signed_distance(at: vec2<f32>) -> f32 {
    let n = params.n;
    var nearest = 3.4e38;
    var inside = false;
    for (var i = 0u; i < n; i++) {
        let j = (i + 1u) % n;
        let a = vec2(lines[params.extra + 2u * i], lines[params.extra + 2u * i + 1u]);
        let b = vec2(lines[params.extra + 2u * j], lines[params.extra + 2u * j + 1u]);
        let d = b - a;
        let along = product(at.x - a.x, d.x) + product(at.y - a.y, d.y);
        let t = clamp(divided(along, max(product(d.x, d.x) + product(d.y, d.y), 1e-12)), 0.0, 1.0);
        let q = vec2(then(a.x + product(t, d.x), -at.x), then(a.y + product(t, d.y), -at.y));
        nearest = min(nearest, product(q.x, q.x) + product(q.y, q.y));
        // Even-odd crossings of the ray to the right.
        if (a.y > at.y) != (b.y > at.y) && at.x < a.x + product(divided(at.y - a.y, b.y - a.y), d.x) {
            inside = !inside;
        }
    }
    let distance = sqrt(nearest);
    if inside {
        return -distance;
    }
    return distance;
}

// `iris_wipe`: n corners in `lines` from `extra`; k.x = the feather.
@compute @workgroup_size(256)
fn iris_wipe(@builtin(global_invocation_id) gid: vec3<u32>) {
    let p = place(gid);
    if !p.covered {
        return;
    }
    let outside = signed_distance(p.at);
    let feather = params.k.x;
    var shown: f32;
    if feather > 0.0 {
        shown = clamp(outside / feather + 1.0, 0.0, 1.0);
    } else {
        shown = clamp(outside + 0.5, 0.0, 1.0);
    }
    dst[p.i] = painted(vec4(p.under.rgb, shown), p.coverage);
}

// Whether the beam may draw at pixel `i`, (`px`, `py`): inside the
// layer's box by `lines` from `extra`, a column's then a row's (n = 1) or
// every pixel's (n = 2) worked out on the CPU, or everywhere (n = 0).
fn in_box(i: u32, px: u32, py: u32) -> bool {
    switch params.n {
        case 1u: {
            return lines[params.extra + px] > 0.0 && lines[params.extra + params.width + py] > 0.0;
        }
        case 2u: {
            return lines[params.extra + i] > 0.0;
        }
        default: {
            return true;
        }
    }
}

// `Pen::tapered` for `beam`, flat at its ends: spots[0] = where it starts
// from the whole pixel `spots[1].xy`, and from there to its end, in
// pixels of the grid; k = length², length, its half thickness at its
// start and at its end; k2.x = softness; colours[0], colours[1] = its
// inside and outside colours; flag = in place of the layer.
@compute @workgroup_size(256)
fn beam(@builtin(global_invocation_id) gid: vec3<u32>) {
    let i = gid.y * params.row + gid.x;
    if i >= params.count {
        return;
    }
    var pixel = dst[i];
    if params.flag != 0u {
        pixel = vec4(0.0);
    }
    let w = max(params.width, 1u);
    let px = i % w;
    let py = i / w;
    let x = f32(px);
    let y = f32(py);
    let range = params.range;
    if x >= range.x && x < range.z && y >= range.y && y < range.w {
        let a = params.spots[0].xy;
        let ab = params.spots[0].zw;
        let length2 = params.k.x;
        let halves = params.k.zw;
        // From the beam's start, by way of the whole pixel near it, so the
        // floats stay small.
        let rel = vec2(x - params.spots[1].x + 0.5, y - params.spots[1].y + 0.5) - a;
        var t = 0.0;
        if length2 > 0.0 {
            t = clamp(dot(rel, ab) / length2, 0.0, 1.0);
        }
        let half = halves.x + (halves.y - halves.x) * t;
        let fade = max(half * params.k2.x * 2.0, 1.0);
        let distance = length(rel - ab * t);
        let cover = clamp((half - distance) / fade + 0.5, 0.0, 1.0);
        if cover > 0.0 && in_box(i, px, py) {
            let edge = half + fade / 2.0;
            let across = clamp(distance / edge, 0.0, 1.0);
            let inside = params.colours[0];
            let colour = inside + (params.colours[1] - inside) * across;
            let s = colour.a * cover;
            if s > 0.0 {
                pixel = vec4(colour.rgb * s + pixel.rgb * (1.0 - s), s + pixel.a * (1.0 - s));
            }
        }
    }
    dst[i] = pixel;
}
