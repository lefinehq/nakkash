//! Native contact sheets and beat-range selection ([D367]): renders sparse
//! frames or beat midpoints in parallel inside one [`Session`] at thumbnail
//! scale, tiles them into one PNG, and stamps each tile with its frame number,
//! timestamp, and optional beat label — with no external tools or fonts.
//!
//! [D367]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D367-native-contact-sheets-scaled-previews-and-structured-check.md

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::sync::Mutex;

use nakkash_format::{Content, Diagnostic, Kind, Result};
use nakkash_raster::{Image, Quality, RenderOptions};

use crate::session::Session;

/// Spacing between tiles and around the outer edge, in px.
const GAP: u32 = 8;

/// Dark neutral canvas behind tiles (`#111318`).
const GROUND: [u8; 3] = [17, 19, 24];

/// Dark HUD pill background behind tile captions (`#0D0F14`).
const PILL_BG: [u8; 3] = [13, 15, 20];

/// Subtle HUD pill border (`#2B303C`).
const PILL_BORDER: [u8; 3] = [43, 48, 60];

/// Crisp light text colour inside HUD pills (`#F2F4F8`).
const PILL_FG: [u8; 3] = [242, 244, 248];

/// Default tile width when none is requested, in px.
pub const DEFAULT_TILE_WIDTH: u32 = 480;

/// Default frame count when sampling a scene with no labels or beats.
pub const DEFAULT_SAMPLE_COUNT: usize = 8;

/// One frame placed on a contact sheet, with an optional beat or section name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tile {
    /// Zero-based frame index in the scene.
    pub frame: u32,
    /// Optional beat or section label stamped beside the frame number.
    pub label: Option<String>,
}

/// Layout and rendering options for [`contact_sheet`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContactSheet {
    /// Tiles per row; `None` picks a balanced grid automatically.
    pub columns: Option<u32>,
    /// Target width of each tile in pixels (never upscaled past the canvas).
    pub tile_width: u32,
    /// Compositing quality (`Quality::Fast` by default for quick inspection).
    pub quality: Quality,
    /// Stamp frame number, timestamp, and optional beat name onto each tile.
    pub labels: bool,
}

impl Default for ContactSheet {
    fn default() -> Self {
        ContactSheet {
            columns: None,
            tile_width: DEFAULT_TILE_WIDTH,
            quality: Quality::Fast,
            labels: true,
        }
    }
}

/// Named beat ranges of a scene, in chronological order: root `labels` first,
/// else top-level `comp` layers.
fn beats(session: &Session) -> Result<Vec<(String, Range<u32>)>> {
    let scene_frames = session.frames()?;
    let end_frame = scene_frames.end;
    let root = &session.scene().root;
    let fps = root.fps.max(1e-6);

    if !root.labels.is_empty() {
        let mut points: Vec<(String, u32)> = root
            .labels
            .iter()
            .map(|(name, time)| {
                let f = time.to_frames(fps).round().max(0.0) as u32;
                (name.clone(), f.min(end_frame))
            })
            .collect();
        points.sort_by_key(|(_, f)| *f);

        let mut out = Vec::with_capacity(points.len());
        for (i, (name, start)) in points.iter().enumerate() {
            let next_start = points[i + 1..]
                .iter()
                .find(|(_, f)| *f > *start)
                .map_or(end_frame, |(_, f)| *f);
            let stop = next_start.max(start.saturating_add(1)).min(end_frame);
            if *start < end_frame {
                out.push((name.clone(), *start..stop));
            }
        }
        return Ok(out);
    }

    let mut comp_beats = Vec::new();
    for layer in &root.layers {
        let Content::Comp(_) = &layer.content else {
            continue;
        };
        let (start, stop) = match layer.span {
            Some(span) => (
                (span.start.to_frames(fps).round().max(0.0) as u32).min(end_frame),
                (span.end.to_frames(fps).ceil().max(0.0) as u32).min(end_frame),
            ),
            None => (0, end_frame),
        };
        if start < stop {
            comp_beats.push((layer.id.clone(), start..stop));
        }
    }
    comp_beats.sort_by_key(|(_, r)| (r.start, r.end));
    Ok(comp_beats)
}

/// Names of the beats available to [`beat_range`] (root labels, plus top-level
/// `comp` layer ids).
pub fn beat_names(session: &Session) -> Vec<String> {
    let root = &session.scene().root;
    let mut seen = BTreeSet::new();
    let mut names = Vec::new();
    for (name, _) in &root.labels {
        if seen.insert(name.clone()) {
            names.push(name.clone());
        }
    }
    for layer in &root.layers {
        if matches!(layer.content, Content::Comp(_)) && seen.insert(layer.id.clone()) {
            names.push(layer.id.clone());
        }
    }
    names
}

/// Resolves a beat or label `name` to its frame range in `session`.
///
/// Looks up `name` in the root composition's `labels` first (extending to the
/// next later label or scene end), then in top-level `comp` layer ids (using
/// the layer's `span`).
///
/// # Errors
/// An invalid-value diagnostic naming available beats when `name` is unknown,
/// or an out-of-range diagnostic when the beat lies outside the scene.
pub fn beat_range(session: &Session, name: &str) -> Result<Range<u32>> {
    let scene_frames = session.frames()?;
    let end_frame = scene_frames.end;
    let root = &session.scene().root;
    let fps = root.fps.max(1e-6);

    // 1. Check root labels.
    if root.labels.iter().any(|(n, _)| n == name) {
        let mut points: Vec<(String, u32)> = root
            .labels
            .iter()
            .map(|(n, t)| {
                (
                    n.clone(),
                    (t.to_frames(fps).round().max(0.0) as u32).min(end_frame),
                )
            })
            .collect();
        points.sort_by_key(|(_, f)| *f);
        if let Some((_, start)) = points.iter().find(|(n, _)| n == name) {
            let next = points
                .iter()
                .find(|(_, f)| *f > *start)
                .map_or(end_frame, |(_, f)| *f);
            let stop = next.max(start.saturating_add(1)).min(end_frame);
            if *start < stop {
                return Ok(*start..stop);
            }
            return Err(Diagnostic::new(
                Kind::OutOfRange,
                format!("beat `{name}` starts at frame {start}, past scene end {end_frame}"),
            ));
        }
    }

    // 2. Check top-level `comp` layers by layer id or referenced comp id.
    for layer in &root.layers {
        let Content::Comp(comp) = &layer.content else {
            continue;
        };
        if layer.id == name || comp.id == name {
            let (start, stop) = match layer.span {
                Some(span) => (
                    (span.start.to_frames(fps).round().max(0.0) as u32).min(end_frame),
                    (span.end.to_frames(fps).ceil().max(0.0) as u32).min(end_frame),
                ),
                None => (0, end_frame),
            };
            if start < stop {
                return Ok(start..stop);
            }
            return Err(Diagnostic::new(
                Kind::OutOfRange,
                format!("beat `{name}` has no frames within 0..{end_frame}"),
            ));
        }
    }

    let available = beat_names(session);
    let expected = match available.is_empty() {
        true => "a scene with root `labels` or top-level `comp` layers".to_owned(),
        false => format!("one of: {}", available.join(", ")),
    };
    Err(Diagnostic::new(Kind::Invalid, format!("unknown beat `{name}`")).expected(expected))
}

/// Picks milestone frames for a contact sheet automatically:
/// - when the scene has root `labels` or top-level `comp` beats, samples each
///   beat's settled midpoint (or two frames per beat when there are at most 4
///   beats and `count >= 2 * beats`);
/// - otherwise samples up to `count` frames evenly across the scene.
///
/// # Errors
/// As [`Session::frames`], or an out-of-range diagnostic for a zero-frame scene.
pub fn sample_tiles(session: &Session, count: usize) -> Result<Vec<Tile>> {
    let frames = session.frames()?;
    let total = frames.end.saturating_sub(frames.start);
    if total == 0 {
        return Err(Diagnostic::new(Kind::OutOfRange, "scene has no frames")
            .expected("a scene lasting at least one frame"));
    }

    let found = beats(session)?;
    if !found.is_empty() {
        let two_per_beat = found.len() <= 4 && count >= found.len() * 2;
        let mut tiles = Vec::new();
        for (name, range) in found {
            let len = range.end.saturating_sub(range.start);
            if len == 0 {
                continue;
            }
            if two_per_beat && len >= 4 {
                let early = range.start + (len * 30) / 100;
                let settle = range.start + (len * 75) / 100;
                tiles.push(Tile {
                    frame: early.min(range.end - 1),
                    label: Some(name.clone()),
                });
                if settle != early {
                    tiles.push(Tile {
                        frame: settle.min(range.end - 1),
                        label: Some(name),
                    });
                }
            } else {
                let mid = range.start + (len * 45) / 100;
                tiles.push(Tile {
                    frame: mid.min(range.end - 1),
                    label: Some(name),
                });
            }
        }
        if !tiles.is_empty() {
            return Ok(tiles);
        }
    }

    let n = count.max(1).min(total as usize) as u32;
    let mut tiles = Vec::with_capacity(n as usize);
    if n == total {
        for frame in frames.start..frames.end {
            tiles.push(Tile { frame, label: None });
        }
    } else {
        for k in 0..n {
            let frame = frames.start + (total * (2 * k + 1)) / (2 * n);
            tiles.push(Tile {
                frame: frame.min(frames.end - 1),
                label: None,
            });
        }
    }
    Ok(tiles)
}

/// Renders `tiles` in parallel at thumbnail scale inside `session` and
/// composites them into one contact-sheet [`Image`].
///
/// # Errors
/// An invalid-value diagnostic for empty `tiles` or too-small `tile_width`,
/// or as [`Session::render_frame_list`].
pub fn contact_sheet(session: &Session, tiles: &[Tile], options: ContactSheet) -> Result<Image> {
    if tiles.is_empty() {
        return Err(Diagnostic::new(Kind::Invalid, "no tiles for contact sheet")
            .expected("at least one frame"));
    }
    if options.tile_width < 16 {
        return Err(Diagnostic::new(
            Kind::Invalid,
            format!("tile width {} px is too small", options.tile_width),
        )
        .expected("a tile width of at least 16 px"));
    }

    let (canvas_w, _) = session.canvas()?;
    let scale = (f64::from(options.tile_width) / f64::from(canvas_w.max(1))).min(1.0);

    // Deduplicate frame numbers before rendering in parallel.
    let mut unique: Vec<u32> = Vec::with_capacity(tiles.len());
    let mut seen = BTreeSet::new();
    for tile in tiles {
        if seen.insert(tile.frame) {
            unique.push(tile.frame);
        }
    }

    let render_opts = RenderOptions {
        quality: options.quality,
        ..RenderOptions::default()
    };
    let rendered: Mutex<BTreeMap<u32, Image>> = Mutex::new(BTreeMap::new());
    session.render_frame_list(&unique, Some(scale), render_opts, |frame, image| {
        rendered
            .lock()
            .expect("contact sheet render map")
            .insert(frame, image);
        Ok(())
    })?;
    let rendered = rendered.into_inner().expect("contact sheet render map");

    let first = rendered
        .get(&tiles[0].frame)
        .expect("every requested tile frame was rendered");
    let tile_w = first.width();
    let tile_h = first.height();

    let cols = match options.columns {
        Some(c) => c.max(1).min(tiles.len() as u32),
        None => auto_columns(tiles.len() as u32),
    };
    let rows = (tiles.len() as u32).div_ceil(cols);

    let width = cols * tile_w + (cols + 1) * GAP;
    let height = rows * tile_h + (rows + 1) * GAP;
    let mut pixels = vec![0_u8; (width * height * 4) as usize];
    for px in pixels.chunks_exact_mut(4) {
        px.copy_from_slice(&[GROUND[0], GROUND[1], GROUND[2], 255]);
    }

    let fps = session.scene().root.fps.max(1e-6);
    let beat_spans = beats(session)?;
    let font_scale = if tile_w >= 420 { 2 } else { 1 };

    for (idx, tile) in tiles.iter().enumerate() {
        let col = (idx as u32) % cols;
        let row = (idx as u32) / cols;
        let x = GAP + col * (tile_w + GAP);
        let y = GAP + row * (tile_h + GAP);
        let image = &rendered[&tile.frame];
        blit_over(&mut pixels, width, image, x, y);

        if options.labels {
            let seconds = f64::from(tile.frame) / fps;
            let resolved_label = tile.label.as_deref().or_else(|| {
                beat_spans
                    .iter()
                    .find(|(_, r)| r.contains(&tile.frame))
                    .map(|(name, _)| name.as_str())
            });
            let caption = match resolved_label {
                Some(name) if !name.is_empty() => {
                    format!("f{:04} {:.2}s  {}", tile.frame, seconds, name)
                }
                _ => format!("f{:04} {:.2}s", tile.frame, seconds),
            };
            draw_pill(
                &mut pixels,
                width,
                height,
                x + 6,
                y + 6,
                tile_w.saturating_sub(12),
                &caption,
                font_scale,
            );
        }
    }

    Image::new(width, height, pixels)
}

/// Balanced column count for `count` tiles: 1..=4 in one row, 5..=6 in 3x2,
/// 7+ in 4 columns.
fn auto_columns(count: u32) -> u32 {
    match count {
        0 | 1 => 1,
        2..=4 => count,
        5..=6 => 3,
        _ => 4,
    }
}

/// Alpha-composites `image` onto `pixels` (`width` px wide) at `(x, y)`.
fn blit_over(pixels: &mut [u8], width: u32, image: &Image, x: u32, y: u32) {
    let source = image.pixels();
    let iw = image.width();
    let ih = image.height();
    for row in 0..ih {
        for col in 0..iw {
            let s = ((row * iw + col) * 4) as usize;
            let d = (((y + row) * width + x + col) * 4) as usize;
            let a = u32::from(source[s + 3]);
            let inv = 255 - a;
            for c in 0..3 {
                let over =
                    (u32::from(source[s + c]) * a + u32::from(pixels[d + c]) * inv + 127) / 255;
                pixels[d + c] = over as u8;
            }
            pixels[d + 3] = 255;
        }
    }
}

/// Stamps a dark rounded-corner-free HUD pill with crisp 5x7 bitmap text at
/// `(x, y)` clamped within `max_width`.
#[allow(clippy::too_many_arguments)]
fn draw_pill(
    pixels: &mut [u8],
    buf_w: u32,
    buf_h: u32,
    x: u32,
    y: u32,
    max_width: u32,
    text: &str,
    scale: u32,
) {
    let pad_x = 5 * scale;
    let pad_y = 3 * scale;
    let glyph_w = 5 * scale;
    let glyph_h = 7 * scale;
    let advance = 6 * scale;

    let max_chars = max_width
        .saturating_sub(pad_x * 2)
        .checked_div(advance)
        .unwrap_or(0) as usize;
    if max_chars == 0 {
        return;
    }

    let chars: Vec<char> = text.chars().take(max_chars).collect();
    let text_w = (chars.len() as u32) * advance - scale;
    let pill_w = (text_w + pad_x * 2).min(max_width);
    let pill_h = glyph_h + pad_y * 2;

    // Translucent dark pill background (84% alpha) with 1px subtle border.
    let x1 = (x + pill_w).min(buf_w);
    let y1 = (y + pill_h).min(buf_h);
    for py in y..y1 {
        for px in x..x1 {
            let border = px == x || px + 1 == x1 || py == y || py + 1 == y1;
            let d = ((py * buf_w + px) * 4) as usize;
            let (rgb, alpha) = if border {
                (PILL_BORDER, 225u32)
            } else {
                (PILL_BG, 214u32)
            };
            let inv = 255 - alpha;
            for c in 0..3 {
                pixels[d + c] = ((u32::from(rgb[c]) * alpha + u32::from(pixels[d + c]) * inv + 127)
                    / 255) as u8;
            }
        }
    }

    // Crisp 5x7 bitmap glyphs.
    let mut cx = x + pad_x;
    let cy = y + pad_y;
    for ch in chars {
        let rows = glyph_5x7(ch);
        for (ry, bits) in rows.iter().enumerate() {
            for rx in 0..5u32 {
                if (bits >> (4 - rx)) & 1 == 0 {
                    continue;
                }
                for sy in 0..scale {
                    let py = cy + (ry as u32) * scale + sy;
                    if py >= buf_h {
                        continue;
                    }
                    for sx in 0..scale {
                        let px = cx + rx * scale + sx;
                        if px >= x + pill_w || px >= buf_w {
                            continue;
                        }
                        let d = ((py * buf_w + px) * 4) as usize;
                        pixels[d] = PILL_FG[0];
                        pixels[d + 1] = PILL_FG[1];
                        pixels[d + 2] = PILL_FG[2];
                        pixels[d + 3] = 255;
                    }
                }
            }
        }
        cx += advance;
        if cx + glyph_w > x + pill_w {
            break;
        }
    }
}

/// Minimal 5x7 pixel font for frame numbers, timestamps, and ASCII beat names
/// (each byte holds 5 bits in LSB 4..=0, top row first).
fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        '0' => [
            0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110,
        ],
        '1' => [
            0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        '2' => [
            0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111,
        ],
        '3' => [
            0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        '4' => [
            0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010,
        ],
        '5' => [
            0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110,
        ],
        '6' => [
            0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110,
        ],
        '7' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
        ],
        '8' => [
            0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110,
        ],
        '9' => [
            0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100,
        ],
        'A' => [
            0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'B' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110,
        ],
        'C' => [
            0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110,
        ],
        'D' => [
            0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100,
        ],
        'E' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111,
        ],
        'F' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'G' => [
            0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01111,
        ],
        'H' => [
            0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'I' => [
            0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        'J' => [
            0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100,
        ],
        'K' => [
            0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001,
        ],
        'L' => [
            0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111,
        ],
        'M' => [
            0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001,
        ],
        'N' => [
            0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001,
        ],
        'O' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'P' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'Q' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101,
        ],
        'R' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001,
        ],
        'S' => [
            0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        'T' => [
            0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'U' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'V' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100,
        ],
        'W' => [
            0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001,
        ],
        'X' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001,
        ],
        'Y' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'Z' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111,
        ],
        '.' => [
            0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100,
        ],
        ':' => [
            0b00000, 0b01100, 0b01100, 0b00000, 0b01100, 0b01100, 0b00000,
        ],
        '-' => [
            0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000,
        ],
        '_' => [
            0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b11111,
        ],
        '/' => [
            0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000,
        ],
        '(' => [
            0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010,
        ],
        ')' => [
            0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000,
        ],
        ' ' => [0b00000; 7],
        _ => [
            0b00000, 0b01110, 0b00001, 0b00110, 0b00100, 0b00000, 0b00100,
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_tiles_uses_labels_and_contact_sheet_builds_grid() {
        let json = r##"{
            "nakkash": 1,
            "size": "320x180",
            "fps": 30,
            "dur": "3s",
            "bg": "#101218",
            "labels": { "intro": "0s", "middle": "1s", "outro": "2s" },
            "layers": [
                { "id": "box", "rect": "100x60", "fill": "#FF5500", "at": "center center" }
            ]
        }"##;
        let session: Session = json.parse().unwrap();
        assert_eq!(beat_range(&session, "intro").unwrap(), 0..30);
        assert_eq!(beat_range(&session, "middle").unwrap(), 30..60);
        assert_eq!(beat_range(&session, "outro").unwrap(), 60..90);
        assert!(beat_range(&session, "missing").is_err());

        let tiles = sample_tiles(&session, DEFAULT_SAMPLE_COUNT).unwrap();
        assert_eq!(tiles.len(), 6);
        assert_eq!(tiles[0].label.as_deref(), Some("intro"));
        assert_eq!(tiles[2].label.as_deref(), Some("middle"));
        assert_eq!(tiles[4].label.as_deref(), Some("outro"));

        let sheet = contact_sheet(
            &session,
            &tiles,
            ContactSheet {
                tile_width: 160,
                ..ContactSheet::default()
            },
        )
        .unwrap();
        // 3 columns x 2 rows of 160x90 tiles + 8px gaps
        assert_eq!(sheet.width(), 3 * 160 + 4 * GAP);
        assert_eq!(sheet.height(), 2 * 90 + 3 * GAP);
    }

    #[test]
    fn beat_range_falls_back_to_top_level_comp_layers() {
        let json = r##"{
            "nakkash": 1,
            "size": "320x180",
            "fps": 24,
            "dur": "48f",
            "bg": "#000000",
            "comps": {
                "a": { "size": "320x180", "dur": "24f", "layers": [{ "id": "r", "rect": "40x40", "fill": "#FFFFFF" }] },
                "b": { "size": "320x180", "dur": "24f", "layers": [{ "id": "r", "rect": "40x40", "fill": "#00FF00" }] }
            },
            "layers": [
                { "id": "beat_a", "comp": "a", "span": "0f-24f" },
                { "id": "beat_b", "comp": "b", "span": "24f-48f", "offset": "24f" }
            ]
        }"##;
        let session: Session = json.parse().unwrap();
        assert_eq!(beat_range(&session, "beat_a").unwrap(), 0..24);
        assert_eq!(beat_range(&session, "beat_b").unwrap(), 24..48);
        assert_eq!(beat_names(&session), vec!["beat_a", "beat_b"]);
    }
}
