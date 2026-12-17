//! `nakkash codecs`: the codec libraries a render may load, kept in the
//! codec store of the cache ([D184]).
//!
//! [D184]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D184-h-264-on-linux-from-a-fetched-library.md

use std::process::ExitCode;

use clap::Subcommand;
use nakkash_encode::CodecLibraries;
use nakkash_encode::fetch::{Fetched, fetch_library};
use nakkash_encode::h264::{H264_NOTICE, codec_store, h264_library_here, platform};
use nakkash_engine::Result;
use nakkash_fonts::Cache;

/// The `nakkash codecs` commands.
#[derive(Debug, Subcommand)]
pub enum CodecsCommand {
    /// Download the H.264 library for this platform from its maker into the
    /// cache, checked against its pinned hash; renders then encode H.264 by
    /// default. The only codec command that reaches the network.
    Fetch,
    /// Print which codec libraries the cache holds and which codec a render
    /// uses by default.
    List,
}

impl CodecsCommand {
    /// Runs the command.
    ///
    /// # Errors
    /// A diagnostic when the cache cannot be found, or as the fetch.
    pub fn run(&self) -> Result<ExitCode> {
        let store = codec_store(Cache::user()?.root());
        match self {
            CodecsCommand::Fetch => {
                let Some(pinned) = h264_library_here() else {
                    println!("no H.264 library is pinned for {}", platform());
                    return Ok(ExitCode::SUCCESS);
                };
                let done = fetch_library(pinned, &store, |line| eprintln!("{line}"))?;
                let verb = match done {
                    Fetched::Kept => "kept",
                    Fetched::Present => "already kept",
                };
                println!(
                    "H.264 library {} for {}: {verb} in {}",
                    pinned.version,
                    pinned.platform,
                    store.root().display()
                );
                println!("{H264_NOTICE}");
                Ok(ExitCode::SUCCESS)
            }
            CodecsCommand::List => {
                let libraries = CodecLibraries::in_store(&store)?;
                match (h264_library_here(), libraries.h264()) {
                    (Some(pinned), Some(path)) => {
                        println!("h264 library {} kept: {}", pinned.version, path.display())
                    }
                    (Some(_), None) => println!("h264 library not kept: `nakkash codecs fetch`"),
                    (None, _) => println!("h264 library none pinned for {}", platform()),
                }
                println!(
                    "default codec {}",
                    nakkash_encode::Codec::preferred(&libraries)
                );
                Ok(ExitCode::SUCCESS)
            }
        }
    }
}
