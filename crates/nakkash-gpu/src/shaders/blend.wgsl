// The blend modes, as `blend.rs` works them out: the W3C compositing and
// blending module. Written in front of every family that lays a pixel by a
// mode, after the `MODE_*` constants.

fn screen_one(b: f32, s: f32) -> f32 {
    return b + s - b * s;
}

fn hard_light_one(b: f32, s: f32) -> f32 {
    if s <= 0.5 {
        return b * 2.0 * s;
    }
    return screen_one(b, 2.0 * s - 1.0);
}

fn color_dodge_one(b: f32, s: f32) -> f32 {
    if b <= 0.0 {
        return 0.0;
    }
    if s >= 1.0 {
        return 1.0;
    }
    return min(b / (1.0 - s), 1.0);
}

fn color_burn_one(b: f32, s: f32) -> f32 {
    if b >= 1.0 {
        return 1.0;
    }
    if s <= 0.0 {
        return 0.0;
    }
    return 1.0 - min((1.0 - b) / s, 1.0);
}

fn soft_light_one(b: f32, s: f32) -> f32 {
    if s <= 0.5 {
        return b - (1.0 - 2.0 * s) * b * (1.0 - b);
    }
    var d = sqrt(b);
    if b <= 0.25 {
        d = ((16.0 * b - 12.0) * b + 4.0) * b;
    }
    return b + (2.0 * s - 1.0) * (d - b);
}

fn divide_one(b: f32, s: f32) -> f32 {
    if s > 0.0 {
        return min(b / s, 1.0);
    }
    // Nothing divided by nothing is still nothing.
    if b <= 0.0 {
        return 0.0;
    }
    return 1.0;
}

// Less than a level of 16 bits: sums this close are the same.
const LEVEL: f32 = 1e-5;

fn separable(mode: u32, b: f32, s: f32) -> f32 {
    switch mode {
        case MODE_MULTIPLY: { return b * s; }
        case MODE_SCREEN: { return screen_one(b, s); }
        case MODE_OVERLAY: { return hard_light_one(s, b); }
        case MODE_DARKEN: { return min(b, s); }
        case MODE_LIGHTEN: { return max(b, s); }
        case MODE_COLOR_DODGE: { return color_dodge_one(b, s); }
        case MODE_COLOR_BURN: { return color_burn_one(b, s); }
        case MODE_HARD_LIGHT: { return hard_light_one(b, s); }
        case MODE_SOFT_LIGHT: { return soft_light_one(b, s); }
        case MODE_DIFFERENCE: { return abs(b - s); }
        case MODE_EXCLUSION: { return b + s - 2.0 * b * s; }
        case MODE_LINEAR_LIGHT: { return clamp(b + 2.0 * s - 1.0, 0.0, 1.0); }
        case MODE_SUBTRACT: { return max(b - s, 0.0); }
        case MODE_DIVIDE: { return divide_one(b, s); }
        case MODE_LINEAR_BURN: { return max(b + s - 1.0, 0.0); }
        case MODE_VIVID_LIGHT: {
            if s <= 0.5 {
                return color_burn_one(b, 2.0 * s);
            }
            return color_dodge_one(b, 2.0 * s - 1.0);
        }
        case MODE_PIN_LIGHT: {
            if s <= 0.5 {
                return min(b, 2.0 * s);
            }
            return max(b, 2.0 * s - 1.0);
        }
        case MODE_HARD_MIX: { return select(0.0, 1.0, b + s >= 1.0 - LEVEL); }
        default: { return s; }
    }
}

fn lum(c: vec3<f32>) -> f32 {
    return 0.3 * c.r + 0.59 * c.g + 0.11 * c.b;
}

fn clip_color(color: vec3<f32>) -> vec3<f32> {
    let l = lum(color);
    let n = min(min(color.r, color.g), color.b);
    let x = max(max(color.r, color.g), color.b);
    var c = color;
    if n < 0.0 {
        c = vec3(l) + (c - vec3(l)) * l / (l - n);
    }
    if x > 1.0 {
        c = vec3(l) + (c - vec3(l)) * (1.0 - l) / (x - l);
    }
    return c;
}

fn set_lum(c: vec3<f32>, l: f32) -> vec3<f32> {
    let d = l - lum(c);
    return clip_color(c + vec3(d));
}

fn sat(c: vec3<f32>) -> f32 {
    return max(max(c.r, c.g), c.b) - min(min(c.r, c.g), c.b);
}

fn set_sat(c: vec3<f32>, s: f32) -> vec3<f32> {
    let n = min(min(c.r, c.g), c.b);
    let x = max(max(c.r, c.g), c.b);
    if x > n {
        return (c - vec3(n)) * s / (x - n);
    }
    return vec3(0.0);
}

// The weights of the colours in the luma of HD video, and of SD video.
const HD: vec3<f32> = vec3(0.2126, 0.7152, 0.0722);
const SD: vec3<f32> = vec3(0.299, 0.587, 0.114);

// `c` moved to the luma `other` has by `weights`, each channel stopped at 0
// and 1.
fn stopped(c: vec3<f32>, other: vec3<f32>, weights: vec3<f32>) -> vec3<f32> {
    let d = dot(other, weights) - dot(c, weights);
    return clamp(c + vec3(d), vec3(0.0), vec3(1.0));
}

// As `set_sat`, with a grey taken as a red.
fn stretched(c: vec3<f32>, s: f32) -> vec3<f32> {
    if sat(c) > 0.0 {
        return set_sat(c, s);
    }
    return vec3(s, 0.0, 0.0);
}

fn total(c: vec3<f32>) -> f32 {
    return c.r + c.g + c.b;
}

fn mixed(mode: u32, b: vec3<f32>, s: vec3<f32>) -> vec3<f32> {
    switch mode {
        case MODE_NORMAL: { return s; }
        case MODE_HUE: { return set_lum(set_sat(s, sat(b)), lum(b)); }
        case MODE_SATURATION: { return set_lum(set_sat(b, sat(s)), lum(b)); }
        case MODE_COLOR: { return set_lum(s, lum(b)); }
        case MODE_LUMINOSITY: { return set_lum(b, lum(s)); }
        case MODE_LIGHTER_COLOR: { return select(b, s, total(s) >= total(b) - LEVEL); }
        case MODE_DARKER_COLOR: { return select(b, s, total(s) <= total(b) + LEVEL); }
        case MODE_LIGHTER_LUMA: { return select(b, s, dot(s, HD) >= dot(b, HD) - LEVEL); }
        case MODE_HUE_CLAMPED: { return stopped(stretched(s, sat(b)), b, HD); }
        case MODE_SATURATION_CLAMPED: { return stopped(stretched(b, sat(s)), b, HD); }
        case MODE_COLOR_CLAMPED: { return stopped(s, b, SD); }
        case MODE_LUMINOSITY_CLAMPED: { return stopped(b, s, SD); }
        default: {
            return vec3(separable(mode, b.r, s.r), separable(mode, b.g, s.g), separable(mode, b.b, s.b));
        }
    }
}

fn unmultiplied(p: vec4<f32>, a: f32) -> vec3<f32> {
    if a > 0.0 {
        return clamp(p.rgb / a, vec3(0.0), vec3(1.0));
    }
    return vec3(0.0);
}

// Whether `mode` is a stencil or a silhouette: it keeps what is below by a
// share of the source, also where the source is clear.
fn keeps_below(mode: u32) -> bool {
    return mode == MODE_STENCIL_ALPHA || mode == MODE_STENCIL_LUMA
        || mode == MODE_SILHOUETTE_ALPHA || mode == MODE_SILHOUETTE_LUMA;
}

// The share of `below` a stencil or silhouette keeps for `source`,
// premultiplied: its alpha or its luma, by the effects' weights (`LUMA`).
fn kept_share(mode: u32, p: vec4<f32>) -> f32 {
    let source = p;
    let bright = p.r * 0.299 + p.g * 0.587 + p.b * 0.114;
    switch mode {
        case MODE_STENCIL_ALPHA: { return source.a; }
        case MODE_STENCIL_LUMA: { return bright; }
        case MODE_SILHOUETTE_ALPHA: { return 1.0 - source.a; }
        default: { return 1.0 - bright; }
    }
}

// `BlendMode::lay`: `source` laid on `below`, both premultiplied.
fn lay_one(mode: u32, below: vec4<f32>, source: vec4<f32>) -> vec4<f32> {
    let source_alpha = source.a;
    let below_alpha = below.a;
    if mode == MODE_ADD {
        return min(below + source, vec4(1.0));
    }
    if keeps_below(mode) {
        return below * clamp(kept_share(mode, source), 0.0, 1.0);
    }
    if mode == MODE_NORMAL {
        return source + below * (1.0 - source_alpha);
    }
    if source_alpha <= 0.0 {
        return below;
    }
    let m = mixed(mode, unmultiplied(below, below_alpha), unmultiplied(source, source_alpha));
    let rgb = source.rgb * (1.0 - below_alpha) + below.rgb * (1.0 - source_alpha) + source_alpha * below_alpha * m;
    return vec4(rgb, source_alpha + below_alpha * (1.0 - source_alpha));
}

