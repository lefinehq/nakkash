//! The materials of pictures and clips: a file, its size and length, and
//! the part of it that shows.

use nakkash_raster::kurbo::{Rect, Size};
use serde_json::{Value as Json, json};

use super::blank;
use super::model::STILL;

/// The part of a picture that shows, in shares of its size from its top
/// left.
pub(super) type Part = Rect;

/// All of it.
pub(super) const WHOLE: Part = Rect::new(0.0, 0.0, 1.0, 1.0);

/// `shown`, in units of a picture `size` large, as a share of it.
pub(super) fn part(shown: Rect, size: Size) -> Part {
    let across = |x: f64| (x / size.width).clamp(0.0, 1.0);
    let down = |y: f64| (y / size.height).clamp(0.0, 1.0);
    Rect::new(
        across(shown.x0),
        down(shown.y0),
        across(shown.x1),
        down(shown.y1),
    )
}

/// `seconds` in whole µs, cut as the format's own files have it.
pub(super) fn micros(seconds: f64) -> i64 {
    (seconds * 1e6 + 1e-3).floor() as i64
}

/// The material of a still picture.
pub(super) fn photo(path: &str, import: &str, size: (u32, u32), part: Part) -> Json {
    media("photo", path, import, size, STILL, part)
}

/// The material of a clip `length` µs long.
pub(super) fn video(path: &str, import: &str, size: (u32, u32), length: i64, part: Part) -> Json {
    media("video", path, import, size, length, part)
}

/// The material of a file of `kind`, imported as `import`.
fn media(kind: &str, path: &str, import: &str, size: (u32, u32), length: i64, part: Part) -> Json {
    let name = path.rsplit('/').next().unwrap_or(path);
    blank::over(
        "media",
        json!({
        "type": kind,
        "path": path,
        "material_name": name,
        "local_material_id": import,
        "duration": length,
        "width": size.0,
        "height": size.1,
        "has_audio": kind == "video",
        "crop": {
                    "upper_left_x": part.x0, "upper_left_y": part.y0,
                    "upper_right_x": part.x1, "upper_right_y": part.y0,
                    "lower_left_x": part.x0, "lower_left_y": part.y1,
                    "lower_right_x": part.x1, "lower_right_y": part.y1,
                },
        }),
    )
}
