//! Downloads the pinned codec libraries into the codec store ([D184]): the
//! only code of the crate that reaches the network, behind its `fetch`
//! feature, which only the CLI turns on.
//!
//! The archive is read whole into memory (it is under a megabyte), checked
//! against its pin, unpacked, and the library enters the store only with
//! the hash its pin gives.
//!
//! [D184]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D184-h-264-on-linux-from-a-fetched-library.md

use std::io::Read;
use std::time::Duration;

use nakkash_baked::Store;
use nakkash_format::{Diagnostic, Kind, Result};
use sha2::{Digest, Sha256};

use crate::h264::PinnedLibrary;

/// What a fetch did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fetched {
    /// Downloaded and kept.
    Kept,
    /// The store already had it.
    Present,
}

/// Puts `pinned` into `store`, downloading it when the store lacks it, and
/// tells `progress` what it starts.
///
/// # Errors
/// A [`Kind::Io`] diagnostic when the download fails; a [`Kind::Invalid`]
/// one when the archive or the library is not what the pin says.
pub fn fetch_library(
    pinned: &PinnedLibrary,
    store: &Store,
    progress: impl Fn(&str),
) -> Result<Fetched> {
    if store.checked_path(&pinned.hash())?.is_some() {
        return Ok(Fetched::Present);
    }
    progress(&format!(
        "downloading {} ({} bytes)",
        pinned.url, pinned.archive_size
    ));
    let archive = download(pinned.url, pinned.archive_size)?;
    check(&archive, pinned.archive_sha256, pinned.url)?;
    let library = unpack(&archive, pinned.size)?;
    check(&library, pinned.sha256, "the unpacked library")?;
    store.put(&library)?;
    Ok(Fetched::Kept)
}

/// The body of `url`, which must be `size` bytes.
fn download(url: &str, size: u64) -> Result<Vec<u8>> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_global(Some(Duration::from_secs(300)))
        .user_agent(concat!("nakkash-encode/", env!("CARGO_PKG_VERSION")))
        .build()
        .into();
    let failed = |what: String| Diagnostic::new(Kind::Io, format!("downloading {url}: {what}"));
    let mut response = agent.get(url).call().map_err(|e| failed(e.to_string()))?;
    if !response.status().is_success() {
        return Err(failed(format!("HTTP {}", response.status())));
    }
    let mut body = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(size + 1)
        .read_to_end(&mut body)
        .map_err(|e| failed(e.to_string()))?;
    if body.len() as u64 != size {
        return Err(failed(format!("{} bytes, not {size}", body.len())));
    }
    Ok(body)
}

/// The one file in a bzip2 `archive`, at most `size` bytes.
pub(crate) fn unpack(archive: &[u8], size: u64) -> Result<Vec<u8>> {
    let mut library = Vec::new();
    bzip2::read::BzDecoder::new(archive)
        .take(size + 1)
        .read_to_end(&mut library)
        .map_err(|e| Diagnostic::new(Kind::Invalid, format!("the library's archive: {e}")))?;
    Ok(library)
}

/// Fails unless `bytes` hash to `expected`.
fn check(bytes: &[u8], expected: &str, what: &str) -> Result<()> {
    let found = Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    if found == expected {
        return Ok(());
    }
    Err(
        Diagnostic::new(Kind::Invalid, format!("{what} has SHA-256 {found}"))
            .expected(format!("SHA-256 {expected}, as pinned")),
    )
}

#[cfg(test)]
#[path = "../tests/unit/fetch.rs"]
mod tests;
