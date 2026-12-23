//! Content-addressed on-disk frame cache ([D369]): stores LZ4-compressed RGBA8
//! frames keyed by backend (`cpu` / `gpu`) and [`nakkash_raster::frame_identity`].
//!
//! Two frames with the same identity draw bit-identical pixels ([D90]), so an
//! edit to one beat of a multi-beat film reuses every unchanged beat's frames
//! from disk without re-rasterizing them. Writes are atomic via sibling temp
//! files, and unreadable or corrupted entries silently fall back to re-drawing.
//!
//! [D90]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D090-a-frame-is-drawn-from-a-plan-that-knows-what-each-drawing-is.md
//! [D369]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D369-content-addressed-disk-frame-cache-for-iterative-renders.md

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use nakkash_format::{Diagnostic, Result};
use nakkash_raster::Image;

/// File header magic bytes for cached frame blobs.
const MAGIC: &[u8; 4] = b"NKF1";

/// Header length: 4-byte magic + 4-byte width + 4-byte height.
const HEADER_LEN: usize = 12;

/// Monotonic suffix for atomic temp files across threads in one process.
static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Hit/miss counters for a [`FrameCache`] over one session or render.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CacheStats {
    /// Frames loaded from disk without re-rasterizing.
    pub hits: u64,
    /// Frames rasterized and written into the cache.
    pub misses: u64,
}

impl CacheStats {
    /// Total cache lookups (`hits + misses`).
    pub fn total(self) -> u64 {
        self.hits + self.misses
    }
}

/// Content-addressed on-disk cache of rendered RGBA8 frames.
#[derive(Debug)]
pub struct FrameCache {
    root: PathBuf,
    hits: AtomicU64,
    misses: AtomicU64,
}

impl FrameCache {
    /// Opens or creates a frame cache rooted at `dir`.
    ///
    /// # Errors
    /// A [`Kind::Io`](nakkash_format::Kind::Io) diagnostic if `dir` cannot be created.
    pub fn open(dir: impl Into<PathBuf>) -> Result<Self> {
        let root = dir.into();
        fs::create_dir_all(&root).map_err(|e| Diagnostic::io("create", &root, &e))?;
        Ok(Self {
            root,
            hits: AtomicU64::new(0),
            misses: AtomicU64::new(0),
        })
    }

    /// Root directory of this cache.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Current hit/miss totals recorded through this handle.
    pub fn stats(&self) -> CacheStats {
        CacheStats {
            hits: self.hits.load(Ordering::Relaxed),
            misses: self.misses.load(Ordering::Relaxed),
        }
    }

    /// Looks up a cached frame for `(backend, id)` matching `expected_w x expected_h`.
    /// Records a hit on success or a miss when absent, mismatched, or unreadable.
    pub(crate) fn get(
        &self,
        backend: &str,
        id: u128,
        expected_w: u32,
        expected_h: u32,
    ) -> Option<Image> {
        let path = self.entry_path(backend, id);
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(_) => {
                self.misses.fetch_add(1, Ordering::Relaxed);
                return None;
            }
        };
        if let Some(image) = decode(&bytes, expected_w, expected_h) {
            self.hits.fetch_add(1, Ordering::Relaxed);
            Some(image)
        } else {
            self.misses.fetch_add(1, Ordering::Relaxed);
            None
        }
    }

    /// Atomically writes `image` under `(backend, id)`. Best-effort: I/O errors
    /// leave the render unaffected.
    pub(crate) fn put(&self, backend: &str, id: u128, image: &Image) {
        let path = self.entry_path(backend, id);
        let Some(parent) = path.parent() else {
            return;
        };
        if fs::create_dir_all(parent).is_err() {
            return;
        }
        let encoded = encode(image);
        let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp = parent.join(format!(".tmp-{}-{seq}.nkf", std::process::id()));
        if fs::write(&tmp, encoded).is_ok() && fs::rename(&tmp, &path).is_err() {
            let _ = fs::remove_file(&tmp);
        }
    }

    /// Two-hex-sharded path `<root>/<xx>/<backend>-<id:032x>.nkf`.
    fn entry_path(&self, backend: &str, id: u128) -> PathBuf {
        let hex = format!("{id:032x}");
        self.root
            .join(&hex[..2])
            .join(format!("{backend}-{hex}.nkf"))
    }
}

/// Encodes `image` as `NKF1 || width_le || height_le || lz4(rgba8)`.
fn encode(image: &Image) -> Vec<u8> {
    let compressed = lz4_flex::compress_prepend_size(image.pixels());
    let mut out = Vec::with_capacity(HEADER_LEN + compressed.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&image.width().to_le_bytes());
    out.extend_from_slice(&image.height().to_le_bytes());
    out.extend_from_slice(&compressed);
    out
}

/// Decodes a cached blob and verifies its dimensions and byte count.
fn decode(bytes: &[u8], expected_w: u32, expected_h: u32) -> Option<Image> {
    if bytes.len() < HEADER_LEN || &bytes[..4] != MAGIC {
        return None;
    }
    let width = u32::from_le_bytes(bytes[4..8].try_into().ok()?);
    let height = u32::from_le_bytes(bytes[8..12].try_into().ok()?);
    if width != expected_w || height != expected_h {
        return None;
    }
    let expected_len = (width as usize)
        .checked_mul(height as usize)?
        .checked_mul(4)?;
    let pixels = lz4_flex::decompress_size_prepended(&bytes[HEADER_LEN..]).ok()?;
    if pixels.len() != expected_len {
        return None;
    }
    Image::new(width, height, pixels).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_isolation_and_corruption_resilience() {
        let dir = std::env::temp_dir().join(format!("nakkash-fcache-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let cache = FrameCache::open(&dir).unwrap();

        let pixels = vec![
            10, 20, 30, 255, 40, 50, 60, 128, 70, 80, 90, 255, 0, 0, 0, 0,
        ];
        let img = Image::new(2, 2, pixels).unwrap();
        let id = 0xdead_beef_cafe_babe_0123_4567_89ab_cdef_u128;

        // First lookup misses.
        assert!(cache.get("cpu", id, 2, 2).is_none());
        assert_eq!(cache.stats(), CacheStats { hits: 0, misses: 1 });

        // Put under cpu hits on cpu, misses on gpu.
        cache.put("cpu", id, &img);
        assert_eq!(cache.get("cpu", id, 2, 2), Some(img.clone()));
        assert!(cache.get("gpu", id, 2, 2).is_none());
        assert_eq!(cache.stats(), CacheStats { hits: 1, misses: 2 });

        // Corrupted file degrades cleanly to a miss.
        let path = cache.entry_path("cpu", id);
        fs::write(&path, b"corrupt").unwrap();
        assert!(cache.get("cpu", id, 2, 2).is_none());
        assert_eq!(cache.stats(), CacheStats { hits: 1, misses: 3 });

        let _ = fs::remove_dir_all(&dir);
    }
}
