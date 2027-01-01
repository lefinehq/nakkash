//! `nakkash captions`: a caption file laid into a scene as a text layer
//! whose words are keyed ([D537]).
//!
//! [D537]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D537-a-caption-file-becomes-a-text-layer.md

use std::fs;
use std::path::Path;
use std::process::ExitCode;

use nakkash_engine::captions::{Grouping, Laying, lay, read};
use nakkash_engine::{Diagnostic, Result, Session};

/// Where the captions go and how they are cut.
pub struct Options<'a> {
    /// The text layer they become.
    pub id: &'a str,
    /// When in the scene the file's time 0 is.
    pub at: &'a str,
    /// At most this many words at once.
    pub words: Option<usize>,
    /// The family a new layer is set in.
    pub font: Option<&'a str>,
    /// The scene file to write, in place of the scene itself.
    pub out: Option<&'a Path>,
}

/// Lays the captions of `file` into the scene at `path`, writes it and
/// prints what was laid.
///
/// # Errors
/// When either file does not read, the captions do not fit the scene, or
/// the scene cannot be written.
pub fn run(path: &Path, file: &Path, options: &Options<'_>) -> Result<ExitCode> {
    let session = Session::open(path)?;
    let text = fs::read_to_string(file).map_err(|e| Diagnostic::io("read", file, &e))?;
    let fps = session.scene().root.fps;
    let grouping = options.words.map_or(Grouping::Lines, Grouping::Words);
    let laid = lay(
        session.document(),
        read(&text)?,
        &Laying {
            id: options.id,
            at: options.at,
            grouping,
            font: options.font,
            fonts: session.fonts()?,
        },
    )?;
    let changed = Session::open_text(path, laid.scene.to_string())?;
    let out = match options.out {
        Some(out) => {
            changed.save_as(out)?;
            out
        }
        None => {
            changed.save()?;
            path
        }
    };
    println!(
        "{} {} in the layer `{}`{}, {:.2}s-{:.2}s, in {}",
        laid.cues,
        if laid.cues == 1 {
            "caption"
        } else {
            "captions"
        },
        options.id,
        if laid.kept {
            ", which keeps its look"
        } else {
            ""
        },
        laid.from,
        laid.to,
        out.display()
    );
    let end = f64::from(changed.frames()?.end) / fps;
    if laid.to > end {
        println!("the scene ends at {end:.2}s, before the last words go");
    }
    Ok(ExitCode::SUCCESS)
}
