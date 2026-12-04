//! Colours as the tracer compares them: sRGB bytes to CIE L\*a\*b\* (D65
//! white) and back, and the CIEDE2000 difference.
//!
//! Every power, root and angle goes through `libm`, so a colour converts
//! to the same bits on every platform and a trace is the same everywhere
//! ([D125]).
//!
//! [D125]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d125-a-raster-picture-is-traced-into-shared-boundary-colour-regions-under-its-ink

use std::sync::OnceLock;

/// A colour in CIE L\*a\*b\*, D65 white: `l` 0 to 100, `a` and `b` about
/// −128 to 127.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Lab {
    /// Lightness, 0 (black) to 100 (white).
    pub l: f32,
    /// Green (negative) to red (positive).
    pub a: f32,
    /// Blue (negative) to yellow (positive).
    pub b: f32,
}

/// The D65 white point, in XYZ with Y = 1.
const WHITE: [f64; 3] = [0.950_47, 1.0, 1.088_83];
/// CIE's ε: below it L\* is linear in Y.
const EPSILON: f64 = 216.0 / 24389.0;
/// CIE's κ.
const KAPPA: f64 = 24389.0 / 27.0;

/// sRGB byte to linear light, one entry a level.
fn linear_of() -> &'static [f64; 256] {
    static TABLE: OnceLock<[f64; 256]> = OnceLock::new();
    TABLE.get_or_init(|| {
        std::array::from_fn(|level| {
            let v = level as f64 / 255.0;
            match v <= 0.040_45 {
                true => v / 12.92,
                false => libm::pow((v + 0.055) / 1.055, 2.4),
            }
        })
    })
}

/// Linear light to an sRGB byte, rounded and held to 0–255.
fn encode(v: f64) -> u8 {
    let v = v.clamp(0.0, 1.0);
    let e = match v <= 0.003_130_8 {
        true => 12.92 * v,
        false => 1.055 * libm::pow(v, 1.0 / 2.4) - 0.055,
    };
    (e * 255.0).round().clamp(0.0, 255.0) as u8
}

impl Lab {
    /// The colour of an sRGB pixel.
    pub fn from_srgb(rgb: [u8; 3]) -> Lab {
        let table = linear_of();
        let [r, g, b] = rgb.map(|c| table[c as usize]);
        let x = (0.412_456_4 * r + 0.357_576_1 * g + 0.180_437_5 * b) / WHITE[0];
        let y = 0.212_672_9 * r + 0.715_152_2 * g + 0.072_175_0 * b;
        let z = (0.019_333_9 * r + 0.119_192_0 * g + 0.950_304_1 * b) / WHITE[2];
        let f = |t: f64| match t > EPSILON {
            true => libm::cbrt(t),
            false => (KAPPA * t + 16.0) / 116.0,
        };
        let (fx, fy, fz) = (f(x), f(y), f(z));
        Lab {
            l: (116.0 * fy - 16.0) as f32,
            a: (500.0 * (fx - fy)) as f32,
            b: (200.0 * (fy - fz)) as f32,
        }
    }

    /// The nearest sRGB pixel to this colour, each channel held to 0–255.
    pub fn to_srgb(self) -> [u8; 3] {
        let (l, a, b) = (f64::from(self.l), f64::from(self.a), f64::from(self.b));
        let fy = (l + 16.0) / 116.0;
        let fx = fy + a / 500.0;
        let fz = fy - b / 200.0;
        let inverse = |t: f64| {
            let cube = t * t * t;
            match cube > EPSILON {
                true => cube,
                false => (116.0 * t - 16.0) / KAPPA,
            }
        };
        let y = match l > KAPPA * EPSILON {
            true => fy * fy * fy,
            false => l / KAPPA,
        };
        let (x, z) = (inverse(fx) * WHITE[0], inverse(fz) * WHITE[2]);
        let r = 3.240_454_2 * x - 1.537_138_5 * y - 0.498_531_4 * z;
        let g = -0.969_266_0 * x + 1.876_010_8 * y + 0.041_556_0 * z;
        let b = 0.055_643_4 * x - 0.204_025_9 * y + 1.057_225_2 * z;
        [encode(r), encode(g), encode(b)]
    }

    /// Chroma: the distance from grey of the same lightness.
    pub fn chroma(self) -> f32 {
        libm::hypotf(self.a, self.b)
    }

    /// The squared Euclidean distance in Lab: CIE76's ΔE, squared.
    pub fn distance_squared(self, other: Lab) -> f32 {
        let (dl, da, db) = (self.l - other.l, self.a - other.a, self.b - other.b);
        dl * dl + da * da + db * db
    }
}

/// `#RRGGBB` of an sRGB colour.
pub fn hex(rgb: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2])
}

/// The CIEDE2000 difference between two colours (Sharma, Wu and Dalal's
/// formulation, with kL = kC = kH = 1): about 1 is a difference just seen,
/// and it weighs hue and chroma as eyes do, unlike a distance in Lab.
pub fn delta_e_2000(one: Lab, two: Lab) -> f64 {
    delta_e_2000_weighted(one, two, 1.0)
}

/// CIEDE2000 with the lightness difference divided by `kl`, the formula's
/// parametric factor: 2 is the textile industry's weighting, under which a
/// difference in lightness alone (grain, shading) counts half as much.
pub fn delta_e_2000_weighted(one: Lab, two: Lab, kl: f64) -> f64 {
    let (l1, a1, b1) = (f64::from(one.l), f64::from(one.a), f64::from(one.b));
    let (l2, a2, b2) = (f64::from(two.l), f64::from(two.a), f64::from(two.b));
    let pow7 = |v: f64| {
        let sq = v * v;
        sq * sq * sq * v
    };
    const TWENTY_FIVE_7: f64 = 6_103_515_625.0;
    let c_bar = (libm::hypot(a1, b1) + libm::hypot(a2, b2)) / 2.0;
    let g = 0.5 * (1.0 - libm::sqrt(pow7(c_bar) / (pow7(c_bar) + TWENTY_FIVE_7)));
    let (a1p, a2p) = ((1.0 + g) * a1, (1.0 + g) * a2);
    let (c1p, c2p) = (libm::hypot(a1p, b1), libm::hypot(a2p, b2));
    let hue = |b: f64, a: f64| match b == 0.0 && a == 0.0 {
        true => 0.0,
        false => {
            let h = libm::atan2(b, a).to_degrees();
            if h < 0.0 { h + 360.0 } else { h }
        }
    };
    let (h1p, h2p) = (hue(b1, a1p), hue(b2, a2p));
    let neutral = c1p * c2p == 0.0;
    let dl = l2 - l1;
    let dc = c2p - c1p;
    let dh_angle = match neutral {
        true => 0.0,
        false => match h2p - h1p {
            d if d > 180.0 => d - 360.0,
            d if d < -180.0 => d + 360.0,
            d => d,
        },
    };
    let dh = 2.0 * libm::sqrt(c1p * c2p) * libm::sin((dh_angle / 2.0).to_radians());
    let l_bar = (l1 + l2) / 2.0;
    let c_bar_p = (c1p + c2p) / 2.0;
    let h_bar = match neutral {
        true => h1p + h2p,
        false if (h1p - h2p).abs() <= 180.0 => (h1p + h2p) / 2.0,
        false if h1p + h2p < 360.0 => (h1p + h2p + 360.0) / 2.0,
        false => (h1p + h2p - 360.0) / 2.0,
    };
    let cos = |deg: f64| libm::cos(deg.to_radians());
    let t =
        1.0 - 0.17 * cos(h_bar - 30.0) + 0.24 * cos(2.0 * h_bar) + 0.32 * cos(3.0 * h_bar + 6.0)
            - 0.20 * cos(4.0 * h_bar - 63.0);
    let d_theta = 30.0 * libm::exp(-((h_bar - 275.0) / 25.0) * ((h_bar - 275.0) / 25.0));
    let rc = 2.0 * libm::sqrt(pow7(c_bar_p) / (pow7(c_bar_p) + TWENTY_FIVE_7));
    let l50 = (l_bar - 50.0) * (l_bar - 50.0);
    let sl = 1.0 + 0.015 * l50 / libm::sqrt(20.0 + l50);
    let sc = 1.0 + 0.045 * c_bar_p;
    let sh = 1.0 + 0.015 * c_bar_p * t;
    let rt = -libm::sin((2.0 * d_theta).to_radians()) * rc;
    let (l, c, h) = (dl / (kl * sl), dc / sc, dh / sh);
    libm::sqrt((l * l + c * c + h * h + rt * c * h).max(0.0))
}

#[cfg(test)]
#[path = "../tests/unit/colour.rs"]
mod tests;
