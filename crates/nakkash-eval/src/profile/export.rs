//! The JSON export of a binary's coverage map, as the coverage tool's
//! `export -format=text` writes it, version `3.0.1` (the pinned toolchain,
//! 1.92), read in full with serde, every object refusing keys it does not
//! know, as the export is streamed: each file's record is read and checked
//! as it comes, then dropped; each function's is kept as its symbol, its
//! file and its lines.
//!
//! ```text
//! {"data":[{"files":[{"branches":[],"expansions":[],"filename":"/build/toy/src/local.rs",
//!   "mcdc_records":[],"segments":[[3,1,1001,true,true,false]],"summary":{…}}],
//!  "functions":[{"branches":[],"count":1001,"filenames":["/build/toy/src/local.rs"],
//!   "mcdc_records":[],"name":"_RNvNtCs…","regions":[[3,1,3,36,1001,0,0,0]]}],
//!  "totals":{…}}],"type":"llvm.coverage.json.export","version":"3.0.1"}
//! ```
//!
//! A region is `[line_start, column_start, line_end, column_end, count,
//! file_id, expanded_file_id, kind]`, a branch the same with the true and
//! false counts in place of `count`, a segment `[line, column, count,
//! has_count, is_region_entry, is_gap]`. The stable compiler writes no
//! MC/DC records, so an export holding one is refused rather than misread.

use std::fmt;
use std::io::Read;
use std::marker::PhantomData;

use nakkash_format::{Diagnostic, Kind, Result};
use serde::Deserialize;
use serde::de::{self, Deserializer, SeqAccess, Visitor};

/// The one export version this reader holds the types of.
pub const VERSION: &str = "3.0.1";

/// What the export says of a binary's functions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Export {
    /// How many source files it covers.
    pub files: usize,
    /// Every function of the coverage map, in the export's order.
    pub functions: Vec<ExportFunction>,
}

/// One function of the coverage map.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportFunction {
    /// Its symbol, as the text profile names it.
    pub name: String,
    /// The file it is declared in, as the build named it (absolute).
    pub file: String,
    /// The first line of its regions in that file.
    pub first_line: u32,
    /// The last line of its regions in that file.
    pub last_line: u32,
    /// How many times it was entered in the profile the export was made
    /// with.
    pub count: u64,
}

/// The whole export.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    data: Vec<Data>,
    #[serde(rename = "type")]
    kind: ExportType,
    version: String,
}

/// The export's type tag.
#[derive(Deserialize)]
enum ExportType {
    #[serde(rename = "llvm.coverage.json.export")]
    Coverage,
}

/// One binary's coverage.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Data {
    files: Checked<File>,
    functions: Kept,
    #[serde(rename = "totals")]
    _totals: Summary,
}

/// One source file's coverage, read to check it and dropped.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(rename = "branches")]
    _branches: Vec<Branch>,
    #[serde(rename = "expansions")]
    _expansions: Vec<Expansion>,
    #[serde(rename = "filename")]
    _filename: String,
    #[serde(rename = "mcdc_records")]
    _mcdc_records: Vec<McdcRecord>,
    #[serde(rename = "segments")]
    _segments: Vec<Segment>,
    #[serde(rename = "summary")]
    _summary: Summary,
}

/// One function's coverage.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Function {
    #[serde(rename = "branches")]
    _branches: Vec<Branch>,
    count: u64,
    filenames: Vec<String>,
    #[serde(rename = "mcdc_records")]
    _mcdc_records: Vec<McdcRecord>,
    name: String,
    regions: Vec<Region>,
}

/// A macro expansion's coverage.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Expansion {
    #[serde(rename = "branches")]
    _branches: Vec<Branch>,
    #[serde(rename = "filenames")]
    _filenames: Vec<String>,
    #[serde(rename = "mcdc_records")]
    _mcdc_records: Vec<McdcRecord>,
    #[serde(rename = "source_region")]
    _source_region: Region,
    #[serde(rename = "target_regions")]
    _target_regions: Vec<Region>,
}

/// `[line_start, column_start, line_end, column_end, count, file_id,
/// expanded_file_id, kind]`.
#[derive(Deserialize)]
#[allow(
    dead_code,
    reason = "the lines and the file are read, the rest only checked"
)]
struct Region(u32, u64, u32, u64, u64, u64, u64, u64);

/// `[line_start, column_start, line_end, column_end, true_count,
/// false_count, file_id, expanded_file_id, kind]`.
#[derive(Deserialize)]
#[expect(dead_code, reason = "read to check its form, never used")]
struct Branch(u64, u64, u64, u64, u64, u64, u64, u64, u64);

/// `[line, column, count, has_count, is_region_entry, is_gap_region]`.
#[derive(Deserialize)]
#[expect(dead_code, reason = "read to check its form, never used")]
struct Segment(u64, u64, u64, bool, bool, bool);

/// An MC/DC record, which the stable compiler never writes: refused.
struct McdcRecord;

impl<'de> Deserialize<'de> for McdcRecord {
    fn deserialize<D: Deserializer<'de>>(_: D) -> std::result::Result<McdcRecord, D::Error> {
        Err(de::Error::custom(
            "an MC/DC record, which a coverage map of the stable compiler never holds",
        ))
    }
}

/// A file's or the binary's coverage summary.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Summary {
    #[serde(rename = "branches")]
    _branches: Missed,
    #[serde(rename = "functions")]
    _functions: Covered,
    #[serde(rename = "instantiations")]
    _instantiations: Covered,
    #[serde(rename = "lines")]
    _lines: Covered,
    #[serde(rename = "mcdc")]
    _mcdc: Missed,
    #[serde(rename = "regions")]
    _regions: Missed,
}

/// A count, how many of it are covered, and the share.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Covered {
    #[serde(rename = "count")]
    _count: u64,
    #[serde(rename = "covered")]
    _covered: u64,
    #[serde(rename = "percent")]
    _percent: f64,
}

/// [`Covered`] with how many are not.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Missed {
    #[serde(rename = "count")]
    _count: u64,
    #[serde(rename = "covered")]
    _covered: u64,
    #[serde(rename = "notcovered")]
    _notcovered: u64,
    #[serde(rename = "percent")]
    _percent: f64,
}

/// A list whose elements are each read as `T`, checked, and dropped: only
/// how many there were is kept.
struct Checked<T>(usize, PhantomData<T>);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Checked<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        /// Counts the elements as it reads them.
        struct Count<T>(PhantomData<T>);
        impl<'de, T: Deserialize<'de>> Visitor<'de> for Count<T> {
            type Value = Checked<T>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a list")
            }
            fn visit_seq<A: SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> std::result::Result<Checked<T>, A::Error> {
                let mut count = 0;
                while seq.next_element::<T>()?.is_some() {
                    count += 1;
                }
                Ok(Checked(count, PhantomData))
            }
        }
        deserializer.deserialize_seq(Count(PhantomData))
    }
}

/// The functions, each read in full and kept as an [`ExportFunction`].
struct Kept(Vec<ExportFunction>);

impl<'de> Deserialize<'de> for Kept {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Kept, D::Error> {
        /// Keeps each function's symbol, file and lines as it reads it.
        struct Keep;
        impl<'de> Visitor<'de> for Keep {
            type Value = Kept;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a list of functions")
            }
            fn visit_seq<A: SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> std::result::Result<Kept, A::Error> {
                let mut kept = Vec::new();
                while let Some(function) = seq.next_element::<Function>()? {
                    kept.push(keep(function).map_err(de::Error::custom)?);
                }
                Ok(Kept(kept))
            }
        }
        deserializer.deserialize_seq(Keep)
    }
}

/// `function` as kept: its first file, and the lines of its regions there.
fn keep(function: Function) -> std::result::Result<ExportFunction, String> {
    let own = function.regions.iter().filter(|region| region.5 == 0);
    let lines = own.fold(None, |lines: Option<(u32, u32)>, region| {
        Some(lines.map_or((region.0, region.2), |(first, last)| {
            (first.min(region.0), last.max(region.2))
        }))
    });
    let (Some(file), Some((first_line, last_line))) =
        (function.filenames.into_iter().next(), lines)
    else {
        return Err(format!(
            "the function `{}` names no file or no region in it",
            function.name
        ));
    };
    Ok(ExportFunction {
        name: function.name,
        file,
        first_line,
        last_line,
        count: function.count,
    })
}

/// The accepted form of an export.
const EXPECTED: &str = "the coverage tool's JSON export, version 3.0.1: {\"data\":[{\"files\":[…],\"functions\":[…],\"totals\":{…}}],\"type\":\"llvm.coverage.json.export\",\"version\":\"3.0.1\"}";

/// Reads an export from `reader`, streamed.
///
/// # Errors
/// An invalid diagnostic when it is not an export of version 3.0.1: of
/// another version, with a key it does not know or lacks, a value of
/// another form, an MC/DC record, or a function with no region in its
/// own file.
pub fn read(reader: impl Read) -> Result<Export> {
    let raw: Raw = serde_json::from_reader(std::io::BufReader::new(reader)).map_err(|e| {
        Diagnostic::new(Kind::Invalid, format!("not a coverage export: {e}")).expected(EXPECTED)
    })?;
    let ExportType::Coverage = raw.kind;
    if raw.version != VERSION {
        return Err(Diagnostic::new(
            Kind::Invalid,
            format!("a coverage export of version {}", raw.version),
        )
        .expected(EXPECTED));
    }
    let mut export = Export {
        files: 0,
        functions: Vec::new(),
    };
    for data in raw.data {
        export.files += data.files.0;
        export.functions.extend(data.functions.0);
    }
    Ok(export)
}

#[cfg(test)]
#[path = "../../tests/unit/profile/export.rs"]
pub(crate) mod tests;
