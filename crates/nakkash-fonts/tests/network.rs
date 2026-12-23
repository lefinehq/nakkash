//! The fetcher against the real sources. Ignored: it needs the network, and
//! uses a handful of GitHub's 60 hourly requests. Run it with
//! `cargo nextest run -p nakkash-fonts --features fetch --run-ignored only`.

#![cfg(feature = "fetch")]

use nakkash_fonts::fetch::{Fetcher, Request, Sources};
use nakkash_fonts::{Cache, Licence};
use nakkash_text::{FontAsk, Slant};

/// An upright face asked for by `name` at `weight`.
fn ask(name: &str, weight: f32) -> FontAsk {
    FontAsk {
        name: name.into(),
        weight,
        slant: Slant::Normal,
    }
}

/// A temporary cache removed when dropped, even if a test panics.
struct TempCache(Cache);

impl std::ops::Deref for TempCache {
    type Target = Cache;

    fn deref(&self) -> &Cache {
        &self.0
    }
}

impl Drop for TempCache {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(self.0.root());
    }
}

/// A scratch cache for `name`.
fn cache(name: &str) -> TempCache {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let seq = NEXT.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!(
        "nakkash-fonts-network-{name}-{}-{seq}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    TempCache(Cache::new(root))
}

#[test]
#[ignore = "needs the network"]
fn pins_a_release_of_a_family_repository() {
    let cache = cache("release");
    let mut fetcher = Fetcher::new((*cache).clone(), Sources::builtin());
    let resolution = fetcher
        .resolve(Request {
            fonts: vec![ask("Montserrat-ExtraBold", 400.0)],
            judge: None,
            release: Some("v3.100".into()),
        })
        .unwrap();
    assert!(
        resolution.unresolved.is_empty(),
        "{:?}",
        resolution.unresolved
    );
    let font = resolution.lock.get("Montserrat-ExtraBold").unwrap();
    assert_eq!(font.source.repository, "JulietaUla/Montserrat");
    assert_eq!(font.source.reference, "v3.100");
    assert_eq!(font.licence, Licence::Ofl);
    assert_eq!(
        font.sha256.to_string(),
        "46ad03e76f6c012434cba6a8b8f3bcef390f8b33da886cefd107fcbe2793b4c6"
    );
    assert_eq!(cache.load(font).unwrap().len() as u64, font.size);

    // A lock installs into an empty cache from its origins alone.
    let empty = self::cache("install");
    let mut fetcher = Fetcher::new((*empty).clone(), Sources::builtin());
    fetcher.install(&resolution.lock).unwrap();
    assert_eq!(fetcher.downloaded(), 1);
    assert!(empty.load(font).is_ok());
}

#[test]
#[ignore = "needs the network"]
fn reports_fonts_no_open_source_has() {
    let cache = cache("licensed");
    let mut fetcher = Fetcher::new((*cache).clone(), Sources::builtin());
    let resolution = fetcher
        .resolve(Request {
            fonts: vec![ask("Helvetica", 400.0)],
            judge: None,
            release: None,
        })
        .unwrap();
    assert!(resolution.lock.fonts.is_empty());
    assert_eq!(resolution.unresolved[0].font, "Helvetica 400");
}

#[test]
#[ignore = "needs the network"]
fn finds_families_by_weight_static_and_variable() {
    let cache = cache("by-family");
    let mut fetcher = Fetcher::new((*cache).clone(), Sources::builtin());
    let resolution = fetcher
        .resolve(Request {
            fonts: vec![
                ask("IBM Plex Mono", 500.0),
                ask("JetBrains Mono", 500.0),
                ask("Inter", 500.0),
                ask("IBMPlexMono-Medium", 400.0),
            ],
            judge: None,
            release: None,
        })
        .unwrap();
    assert!(
        resolution.unresolved.is_empty(),
        "{:?}",
        resolution.unresolved
    );
    for face in [
        "IBMPlexMono-Medium",
        "JetBrainsMonoRoman-Medium",
        "Inter-Medium",
    ] {
        assert!(
            resolution.lock.get(face).is_some(),
            "{face}: {:?}",
            resolution.lock
        );
    }
}
