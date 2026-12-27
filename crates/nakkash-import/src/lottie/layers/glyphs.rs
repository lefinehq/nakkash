//! The outlines of characters a file keeps, as fonts its texts are set in.
//!
//! A player draws a text by these outlines and advances whatever fonts a
//! machine has. A font made of them sets the same text the same way, and the
//! words stay words: another text of the same characters is set in it too.
//! The font is TrueType, the plainest format there is to write: an outline
//! is lines and quadratic curves, laid on a grid fine enough that no px shows
//! the difference.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use kurbo::{BezPath, CubicBez, ParamCurve, Point, Shape as _};

use crate::format::Embedded;
use crate::lottie::model::{Animation, AssetKind, Content, Font, Glyph};
use crate::model::Path;

/// The size the file keeps outlines at, in px.
const KEPT: f64 = 100.0;
/// The most units an em is divided into.
const FINEST: f64 = 16_384.0;
/// The largest coordinate of an outline.
const LARGEST: f64 = 32_000.0;
/// How far a quadratic curve may lie from the cubic it stands for, in units.
const CLOSE: f64 = 0.5;
/// The most points of one outline.
const POINTS: usize = 60_000;
/// How far letters rise in a font that does not say, at the size kept.
const ASCENT: f64 = 75.0;

/// The fonts made for one animation.
#[derive(Debug, Default)]
pub(super) struct Fonts {
    /// The name of the font made for each the file names.
    names: HashMap<String, Name>,
    made: Vec<Embedded>,
}

/// A font made.
#[derive(Debug, Clone)]
struct Name {
    /// What texts call it.
    postscript: String,
    /// How far below the top of a box its first line stands, and how far
    /// below it the player's does, in ems.
    top: [f64; 2],
}

impl Fonts {
    /// The fonts of `animation`, the `place`th of its file.
    pub(super) fn of(animation: &Animation, place: usize) -> Fonts {
        let mut fonts = Fonts::default();
        if animation.glyphs.is_empty() {
            return fonts;
        }
        let used = used(animation);
        let nothing = BTreeSet::new();
        for font in &animation.fonts {
            let mut glyphs: BTreeMap<char, &Glyph> = BTreeMap::new();
            for glyph in &animation.glyphs {
                let mut characters = glyph.character.chars();
                if let (Some(one), None) = (characters.next(), characters.next())
                    && glyph.family == font.family
                    && glyph.style == font.style
                {
                    glyphs.entry(one).or_insert(glyph);
                }
            }
            if glyphs.is_empty() || fonts.names.contains_key(&font.name) {
                continue;
            }
            let clean = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
            let mut postscript: String = font.name.chars().filter(|c| clean(*c)).take(48).collect();
            postscript.push_str("-Outlines");
            if place > 0 {
                postscript.push_str(&format!("-{}", place + 1));
            }
            if fonts
                .names
                .values()
                .any(|name| name.postscript == postscript)
            {
                postscript.push_str(&format!("-{}", fonts.names.len() + 1));
            }
            let shown = used.get(font.name.as_str()).unwrap_or(&nothing);
            let ascent = font.ascent.filter(|a| *a > 0.0).unwrap_or(ASCENT) / KEPT;
            let bytes = write(font, &postscript, ascent, &glyphs, shown);
            let d = glyphs.get(&'d').map(|glyph| rise(glyph) / KEPT);
            // The rule of the scene's own text: a box starts a `d` above
            // the first baseline, where the font has one that can be read.
            let top = d
                .filter(|d| *d < 4.0 && *d >= ascent * 0.3)
                .unwrap_or(ascent);
            fonts.made.push(Embedded {
                name: format!("{postscript}.ttf"),
                bytes,
                font: true,
            });
            let name = Name {
                postscript,
                top: [top, ascent],
            };
            fonts.names.insert(font.name.clone(), name);
        }
        fonts
    }

    /// The name of the font a text in `font` is set in.
    pub(super) fn name(&self, font: &str) -> String {
        match self.names.get(font) {
            Some(name) => name.postscript.clone(),
            None => font.to_owned(),
        }
    }

    /// How far lower than the scene the player stands the first line of a
    /// box in `font`, in ems.
    pub(super) fn lower(&self, font: &str) -> f64 {
        self.names
            .get(font)
            .map_or(0.0, |name| name.top[1] - name.top[0])
    }

    /// The files of the fonts.
    pub(super) fn made(self) -> Vec<Embedded> {
        self.made
    }
}

/// The characters the texts of `animation` show, by the font each names.
fn used(animation: &Animation) -> HashMap<&str, BTreeSet<char>> {
    let mut used: HashMap<&str, BTreeSet<char>> = HashMap::new();
    let inner = animation.assets.iter().flat_map(|asset| match &asset.kind {
        AssetKind::Layers(layers) => layers.as_slice(),
        AssetKind::File { .. } => &[],
    });
    for layer in animation.layers.iter().chain(inner) {
        let Content::Text(text) = &layer.content else {
            continue;
        };
        for (_, document) in &text.documents {
            let of = used.entry(&document.font).or_default();
            of.extend(document.words.chars().filter(|c| !c.is_control()));
            if document.capitals == 1 {
                of.extend(document.words.to_uppercase().chars());
            }
        }
    }
    used
}

/// How far `glyph` rises above its baseline, at the size kept.
fn rise(glyph: &Glyph) -> f64 {
    let points = glyph
        .paths
        .iter()
        .map(|path| cubics(path).bounding_box().y0);
    -points.fold(0.0, f64::min)
}

/// `path` as curves.
fn cubics(path: &Path) -> BezPath {
    let mut made = BezPath::new();
    let at = |[x, y]: [f64; 2], [dx, dy]: [f64; 2]| Point::new(x + dx, y + dy);
    let Some(first) = path.vertices.first() else {
        return made;
    };
    made.move_to(at(first.point, [0.0; 2]));
    let next = path.vertices.iter().skip(1).chain([first]);
    for (from, to) in path.vertices.iter().zip(next) {
        made.curve_to(
            at(from.point, from.out_tangent),
            at(to.point, to.in_tangent),
            at(to.point, [0.0; 2]),
        );
    }
    made.close_path();
    made
}

/// A contour: each point, and whether the outline passes through it.
type Contour = Vec<([i16; 2], bool)>;

/// The contours of `glyph`, `scale` units to a px of the size kept, y up.
fn contours(glyph: &Glyph, scale: f64) -> Vec<Contour> {
    let unit =
        |p: Point| [p.x * scale, -p.y * scale].map(|n| n.round().clamp(-LARGEST, LARGEST) as i16);
    let mut made = Vec::new();
    let mut count = 0;
    for path in &glyph.paths {
        let mut contour: Contour = Vec::new();
        for segment in cubics(path).segments() {
            let curve: CubicBez = segment.to_cubic();
            contour.push((unit(curve.p0), true));
            let straight = curve.p0.distance(curve.p1) + curve.p2.distance(curve.p3) < 1e-9;
            if straight {
                continue;
            }
            for (i, (_, _, quad)) in curve.to_quads(CLOSE / scale).enumerate() {
                if i > 0 {
                    contour.push((unit(quad.eval(0.0)), true));
                }
                contour.push((unit(quad.p1), false));
            }
        }
        contour.dedup();
        count += contour.len();
        if contour.len() > 2 && count <= POINTS {
            made.push(contour);
        }
    }
    made
}

/// Big-endian bytes.
#[derive(Debug, Default)]
struct Bytes(Vec<u8>);

impl Bytes {
    fn u16(&mut self, n: u16) -> &mut Bytes {
        self.0.extend(n.to_be_bytes());
        self
    }

    fn i16(&mut self, n: i16) -> &mut Bytes {
        self.0.extend(n.to_be_bytes());
        self
    }

    fn u32(&mut self, n: u32) -> &mut Bytes {
        self.0.extend(n.to_be_bytes());
        self
    }

    fn all16(&mut self, numbers: &[u16]) -> &mut Bytes {
        numbers.iter().for_each(|n| {
            self.u16(*n);
        });
        self
    }
}

/// `n` as a coordinate.
fn short(n: f64) -> i16 {
    n.round().clamp(-LARGEST, LARGEST) as i16
}

/// `n` as a count of what a font can hold.
fn count(n: usize) -> u16 {
    u16::try_from(n).unwrap_or(u16::MAX)
}

/// The font file of `font` called `postscript`, with `glyphs`, and a glyph
/// that draws nothing and takes no room for each character of `shown` the
/// file keeps no outline of, as the player sets those.
fn write(
    font: &Font,
    postscript: &str,
    ascent: f64,
    glyphs: &BTreeMap<char, &Glyph>,
    shown: &BTreeSet<char>,
) -> Vec<u8> {
    let far = glyphs
        .values()
        .flat_map(|glyph| &glyph.paths)
        .flat_map(|path| &path.vertices)
        .flat_map(|v| {
            [[0.0; 2], v.in_tangent, v.out_tangent]
                .map(|t| (v.point[0] + t[0]).abs().max((v.point[1] + t[1]).abs()))
        })
        .chain(glyphs.values().map(|glyph| glyph.advance / 2.0))
        .fold(KEPT, f64::max);
    let em = (LARGEST * KEPT / far).floor().clamp(16.0, FINEST);
    let scale = em / KEPT;

    // The glyphs, after the one for what is not there.
    let mut characters: Vec<(char, Option<&Glyph>)> =
        glyphs.iter().map(|(c, glyph)| (*c, Some(*glyph))).collect();
    let missing = shown.iter().filter(|c| !glyphs.contains_key(c));
    characters.extend(missing.map(|c| (*c, None)));
    characters.sort_by_key(|(c, _)| *c);
    characters.truncate(usize::from(u16::MAX) - 1);

    let mut glyf = Bytes::default();
    let mut loca = Bytes::default();
    let mut hmtx = Bytes::default();
    loca.u32(0).u32(0);
    hmtx.u16(0).i16(0);
    let (mut most_points, mut most_contours, mut widest) = (0, 0, 0);
    let mut bounds = [0_i16; 4];
    for (_, glyph) in &characters {
        let contours = glyph.map(|g| contours(g, scale)).unwrap_or_default();
        let advance = glyph.map_or(0.0, |g| g.advance * scale);
        let advance = advance.round().clamp(0.0, f64::from(u16::MAX)) as u16;
        widest = advance.max(widest);
        let points = || contours.iter().flatten().map(|(p, _)| *p);
        let side = |axis: usize| {
            let along = points().map(move |p| p[axis]);
            [along.clone().min().unwrap_or(0), along.max().unwrap_or(0)]
        };
        let ([left, right], [bottom, top]) = (side(0), side(1));
        hmtx.u16(advance).i16(left);
        if !contours.is_empty() {
            bounds = [
                bounds[0].min(left),
                bounds[1].min(bottom),
                bounds[2].max(right),
                bounds[3].max(top),
            ];
            let total: usize = contours.iter().map(Vec::len).sum();
            most_points = total.max(most_points);
            most_contours = contours.len().max(most_contours);
            glyf.i16(count(contours.len()) as i16);
            glyf.i16(left).i16(bottom).i16(right).i16(top);
            let mut last = 0;
            for contour in &contours {
                last += contour.len();
                glyf.u16(count(last - 1));
            }
            glyf.u16(0);
            for (_, on) in contours.iter().flatten() {
                glyf.0.push(u8::from(*on));
            }
            for axis in 0..2 {
                let mut at = 0_i16;
                for point in points() {
                    // Two points lie at most twice the largest apart.
                    glyf.i16(point[axis].saturating_sub(at));
                    at = point[axis];
                }
            }
            while glyf.0.len() % 4 != 0 {
                glyf.0.push(0);
            }
        }
        loca.u32(u32::try_from(glyf.0.len()).unwrap_or(u32::MAX));
    }

    let number = count(characters.len() + 1);
    let rise = short(ascent * em);
    let fall = short((1.0 - ascent).max(0.0) * em);
    let mut head = Bytes::default();
    head.u32(0x0001_0000)
        .u32(0x0001_0000)
        .u32(0)
        .u32(0x5F0F_3CF5);
    head.u16(0b11).u16(em as u16).u32(0).u32(0).u32(0).u32(0);
    bounds.iter().for_each(|side| {
        head.i16(*side);
    });
    head.u16(0).u16(8).i16(2).i16(1).i16(0);

    let mut hhea = Bytes::default();
    hhea.u32(0x0001_0000)
        .i16(rise)
        .i16(-fall)
        .i16(0)
        .u16(widest);
    hhea.i16(bounds[0]).i16(0).i16(bounds[2]).i16(1);
    hhea.all16(&[0; 7]).u16(number);

    let mut maxp = Bytes::default();
    maxp.u32(0x0001_0000).u16(number);
    maxp.u16(count(most_points)).u16(count(most_contours));
    maxp.all16(&[0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0]);

    let mut os2 = Bytes::default();
    os2.u16(4).i16(short(em / 2.0)).u16(400).u16(5).u16(0);
    // The sizes and places of small letters and of a line through.
    os2.all16(&[0; 10]);
    os2.u16(0);
    os2.0.extend([0; 10]);
    os2.all16(&[0; 8]);
    os2.0.extend(b"NONE");
    let end = |c: Option<&(char, Option<&Glyph>)>| {
        c.map_or(0, |(c, _)| u16::try_from(u32::from(*c)).unwrap_or(u16::MAX))
    };
    os2.u16(0x40)
        .u16(end(characters.first()))
        .u16(end(characters.last()));
    os2.i16(rise)
        .i16(-fall)
        .i16(0)
        .u16(rise.unsigned_abs())
        .u16(fall.unsigned_abs());
    os2.u32(1).u32(0);
    os2.i16(0).i16(0).u16(0).u16(0x20).u16(1);

    let mut post = Bytes::default();
    post.u32(0x0003_0000).u32(0).u32(0).u32(0);
    post.u32(0).u32(0).u32(0).u32(0);

    let style = match font.style.is_empty() {
        true => "Regular",
        false => font.style.as_str(),
    };
    let family = match font.family.is_empty() {
        true => postscript.to_owned(),
        false => format!("{} Outlines", font.family),
    };
    let full = format!("{family} {style}");
    let tables: [(&[u8; 4], Vec<u8>); 10] = [
        (b"OS/2", os2.0),
        (b"cmap", cmap(&characters)),
        (b"glyf", glyf.0),
        (b"head", head.0),
        (b"hhea", hhea.0),
        (b"hmtx", hmtx.0),
        (b"loca", loca.0),
        (b"maxp", maxp.0),
        (
            b"name",
            names(&[
                (1, &family),
                (2, style),
                (3, postscript),
                (4, &full),
                (6, postscript),
            ]),
        ),
        (b"post", post.0),
    ];
    file(&tables)
}

/// The table that finds the glyph of each of `characters`, in their order
/// after the first.
fn cmap(characters: &[(char, Option<&Glyph>)]) -> Vec<u8> {
    let mut groups: Vec<[u32; 3]> = Vec::new();
    for ((c, _), glyph) in characters.iter().zip(1_u32..) {
        let code = u32::from(*c);
        match groups.last_mut() {
            Some([_, last, _]) if *last + 1 == code => *last = code,
            _ => groups.push([code, code, glyph]),
        }
    }
    let number = u32::try_from(groups.len()).unwrap_or(0);
    let mut table = Bytes::default();
    table.u16(0).u16(1).u16(3).u16(10).u32(12);
    table
        .u16(12)
        .u16(0)
        .u32(16 + number * 12)
        .u32(0)
        .u32(number);
    for group in groups {
        group.iter().for_each(|n| {
            table.u32(*n);
        });
    }
    table.0
}

/// The table of `names`, each with the number of what it names.
fn names(names: &[(u16, &str)]) -> Vec<u8> {
    let mut table = Bytes::default();
    let mut text = Bytes::default();
    table.u16(0).u16(count(names.len()));
    table.u16(count(6 + names.len() * 12));
    for (number, name) in names {
        let at = text.0.len();
        name.encode_utf16().take(200).for_each(|unit| {
            text.u16(unit);
        });
        table.all16(&[3, 1, 0x409, *number, count(text.0.len() - at), count(at)]);
    }
    table.0.extend(text.0);
    table.0
}

/// The font file of `tables`, in the order of their names.
fn file(tables: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
    /// The place, in `head`, of what makes the file sum to [`WHOLE`].
    const ADJUST: usize = 8;
    /// What every font file sums to.
    const WHOLE: u32 = 0xB1B0_AFBA;
    let sum = |bytes: &[u8]| {
        bytes.chunks(4).fold(0_u32, |sum, word| {
            let mut four = [0; 4];
            four[..word.len()].copy_from_slice(word);
            sum.wrapping_add(u32::from_be_bytes(four))
        })
    };
    let number = count(tables.len());
    let power = number.max(1).ilog2();
    let near = 16 << power;
    let mut made = Bytes::default();
    made.u32(0x0001_0000).u16(number);
    made.u16(near).u16(power as u16).u16(number * 16 - near);
    let mut at = 12 + tables.len() * 16;
    let mut head = None;
    for (tag, table) in tables {
        if *tag == b"head" {
            head = Some(at);
        }
        made.0.extend(*tag);
        made.u32(sum(table));
        made.u32(u32::try_from(at).unwrap_or(u32::MAX));
        made.u32(u32::try_from(table.len()).unwrap_or(u32::MAX));
        at += table.len().next_multiple_of(4);
    }
    for (_, table) in tables {
        made.0.extend(table);
        while made.0.len() % 4 != 0 {
            made.0.push(0);
        }
    }
    let adjust = WHOLE.wrapping_sub(sum(&made.0));
    if let Some(place) = head.and_then(|head| made.0.get_mut(head + ADJUST..head + ADJUST + 4)) {
        place.copy_from_slice(&adjust.to_be_bytes());
    }
    made.0
}

#[cfg(test)]
#[path = "../../../tests/unit/lottie/layers/glyphs.rs"]
mod tests;
