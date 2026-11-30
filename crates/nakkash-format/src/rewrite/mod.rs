//! Writing an edited value over the text it was read from ([D105]), so an
//! edit changes only the bytes of what it changes: whitespace, key order,
//! the spelling of numbers and line endings stay as written, and a one
//! value edit is a one line diff.
//!
//! The text is read with the byte range of every value ([`source`]), the
//! layout it is written in is read from it ([`style`]), and the edited
//! value is compared with it container by container ([`plan`]). A new key
//! or item takes the separator, colon and indent of its neighbours. The
//! text written is read back and must be exactly the edited value, as a
//! compacted scene must read as the scene it was ([D91]); otherwise
//! nothing is written. The canonical writer, [`write_document`], is for a
//! value with no text yet.
//!
//! [`write_document`]: crate::write_document
//! [D91]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d91-an-agent-fills-a-template-through-a-pinned-instance-a-brief-and-one-merge-point
//! [D105]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d105-an-edit-writes-over-the-text-it-read

mod plan;
mod source;
mod style;

use serde_json::Value as Json;

use crate::{Diagnostic, Kind, Result, canon};

/// `edited` written over `text`, the JSON it was read from and edited:
/// `text` with only the values that differ written again.
///
/// # Errors
/// A syntax diagnostic when `text` is not JSON, or an invalid-value one
/// when what would be written does not read back as `edited`; nothing is
/// written then.
pub fn write_over(text: &str, edited: &Json) -> Result<String> {
    let root = source::read(text)?;
    let written = plan::apply(text, plan::splices(text, &root, edited));
    match written {
        Some(written) if reads_as(&written, edited) => Ok(written),
        _ => Err(Diagnostic::new(
            Kind::Invalid,
            "the edit written over the file's text does not read back as the edited scene",
        )
        .expected("a file whose text reads as JSON with each key once")),
    }
}

/// Whether `text` reads as `value`, in its canonical form: every key in
/// the same order, every number the same number.
fn reads_as(text: &str, value: &Json) -> bool {
    serde_json::from_str::<Json>(text)
        .is_ok_and(|read| canon::canonical(&read) == canon::canonical(value))
}

#[cfg(test)]
#[path = "../../tests/unit/rewrite/mod.rs"]
mod tests;
