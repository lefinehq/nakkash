//! Unit tests for `src/drp.rs`, on projects built in memory.

use std::io::Write;

use flate2::Compression;
use flate2::write::ZlibEncoder;
use pretty_assertions::assert_eq;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use super::*;
use crate::map::{Import, Options};

/// A value of a table of compositions.
pub(super) enum Entry<'a> {
    Bool(bool),
    Number(u32),
    Text(&'a str),
    Texts(&'a [&'a str]),
    Bytes(&'a [u8]),
    /// Nothing, of a kind of this number.
    Kind(u32),
}

/// `text` as the table holds it.
fn text(text: &str) -> Vec<u8> {
    let units: Vec<u8> = text.encode_utf16().flat_map(u16::to_be_bytes).collect();
    [&length(&units)[..], &units].concat()
}

fn length(bytes: &[u8]) -> [u8; 4] {
    u32::try_from(bytes.len()).expect("short").to_be_bytes()
}

/// The table of `entries`.
pub(super) fn table(entries: &[(&str, Entry<'_>)]) -> Vec<u8> {
    let count = u32::try_from(entries.len()).expect("few");
    let mut table = [1_u32.to_be_bytes(), count.to_be_bytes()].concat();
    for (name, entry) in entries {
        let (kind, value) = match entry {
            Entry::Bool(on) => (1, vec![u8::from(*on)]),
            Entry::Number(n) => (2, n.to_be_bytes().to_vec()),
            Entry::Text(value) => (10, text(value)),
            Entry::Texts(values) => {
                let count = u32::try_from(values.len()).expect("few");
                let values = values.iter().flat_map(|value| text(value));
                (11, count.to_be_bytes().into_iter().chain(values).collect())
            }
            Entry::Bytes(bytes) => (12, [&length(bytes)[..], bytes].concat()),
            Entry::Kind(kind) => (*kind, Vec::new()),
        };
        table.extend(text(name));
        table.extend(u32::to_be_bytes(kind));
        table.push(0);
        table.extend(value);
    }
    table
}

/// `bytes` packed after their number, which `write` writes.
pub(super) fn stored(bytes: &[u8], write: fn(u32) -> [u8; 4]) -> Vec<u8> {
    let mut packed = write(u32::try_from(bytes.len()).expect("short")).to_vec();
    let mut encoder = ZlibEncoder::new(&mut packed, Compression::default());
    encoder.write_all(bytes).expect("packs");
    encoder.finish().expect("packs");
    packed
}

/// The composition `head` with its `tools` packed after it.
pub(super) fn packed(head: &str, tools: &str) -> Vec<u8> {
    let tools = stored(format!("{tools}\0").as_bytes(), u32::to_le_bytes);
    [head.as_bytes(), b"\0", &tools].concat()
}

/// The digits a clip keeps `versions` in, compositions of one square each,
/// by their names and colours.
fn digits(versions: &[(&str, f64)]) -> String {
    let made: Vec<(String, String, Vec<u8>)> = versions
        .iter()
        .enumerate()
        .map(|(at, (_, red))| {
            let tools = format!(
                "{{ Square = Background {{ Inputs = {{ TopLeftRed = Input {{ Value = {red} }} }} }},
                   Title = MacroOperator {{
                       Inputs = ordered() {{ Input1 = InstanceInput {{ SourceOp = \"Inner\", Source = \"Size\" }} }},
                       Outputs = {{ Output1 = InstanceOutput {{ SourceOp = \"Inner\", Source = \"Output\" }} }},
                       Tools = ordered() {{ Inner = Transform {{ Inputs = {{
                           Size = Input {{ Value = {red} }}, Input = Input {{ SourceOp = \"Square\" }} }} }} }} }},
                   Out = MediaOut {{ Inputs = {{ Input = Input {{ SourceOp = \"Title\", Source = \"Output1\" }} }} }} }}"
            );
            let head = "Composition { GlobalRange = { 0, 9 }, Prefs = { Comp = { FrameFormat = { Width = 200, Height = 100, Rate = 10 } } }, Compressed = true, }";
            (format!("{at}_name"), format!("{at}_data"), packed(head, &tools))
        })
        .collect();
    let count = u32::try_from(versions.len()).expect("few");
    let mut entries = vec![("count", Entry::Number(count))];
    for ((name, data, bytes), (called, _)) in made.iter().zip(versions) {
        entries.push((name, Entry::Text(called)));
        entries.push((data, Entry::Bytes(bytes)));
    }
    stored(&table(&entries), u32::to_be_bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// A clip called `name` that keeps `digits` and shows version `shown`.
fn clip(name: &str, digits: &str, shown: i32) -> String {
    format!(
        "<Element><Clip DbId=\"1\"><Name>{name}</Name><PrettyType>Title</PrettyType><CompositionTable>\
         <Table><CompositionBA>{digits}</CompositionBA><ActiveCompositionIdx>{shown}</ActiveCompositionIdx></Table>\
         </CompositionTable></Clip></Element>"
    )
}

/// A project whose timeline has `clips`, and more files that hold none.
fn project(clips: &[String]) -> Vec<u8> {
    let timeline = format!(
        "<?xml version=\"1.0\"?><!--one--><Timeline><Part::Of a=\"b::c\"/>{}</Timeline>",
        clips.concat()
    );
    archive(&[
        ("project.xml", b"<Project><Odd::Name/></Project>"),
        ("SeqContainer/one.xml", timeline.as_bytes()),
        ("picture.dat", b"\0CompositionBA"),
    ])
}

pub(crate) fn archive(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in entries {
        writer
            .start_file(*name, SimpleFileOptions::default())
            .expect("an entry");
        writer.write_all(bytes).expect("its bytes");
    }
    writer.finish().expect("an archive").into_inner()
}

/// `file` as a scene of the composition `comp`.
fn imported(file: &[u8], comp: Option<&str>) -> Result<Import> {
    let opened = crate::format::open(file)?;
    opened.layered().import(&Options {
        comp: comp.map(str::to_owned),
        ..Options::default()
    })
}

/// What the import of `made` does not carry over.
fn notes(made: &Import) -> Vec<String> {
    let findings = made.mapping.unsupported.iter();
    findings.map(|f| format!("{}: {}", f.at, f.what)).collect()
}

const TIMELINES: &str = "project: its timelines: how clips follow, cover and fade into one another \
                         (each composition of nodes is imported by itself)";

#[test]
fn it_is_told_from_a_template_by_what_is_in_the_archive() {
    let taken = |file: &[u8]| crate::format::recognise(file).map(|format| format.extension());
    assert_eq!(taken(&project(&[])), Some(".drp"));
    assert_eq!(taken(&archive(&[("a.txt", b"")])), None);
    let template = archive(&[("project.xml", b""), ("definition.json", b"{}")]);
    assert_eq!(taken(&template), Some(".mogrt"));
    assert_eq!(Drp.bundled(), Some("project.drp"));
}

#[test]
fn the_composition_of_a_clip_imports_under_its_name() {
    let file = project(&[
        clip("Empty", "", -1),
        clip("Opening", &digits(&[("One", 0.5)]), 0),
    ]);
    let read = read(&file).expect("reads");
    assert_eq!(read.clips.len(), 1);
    assert_eq!(read.clips[0].name, "Opening");
    assert_eq!(read.clips[0].kind.as_deref(), Some("Title"));
    assert_eq!(read.clips[0].file, "SeqContainer/one.xml");
    let made = imported(&file, None).expect("imports");
    assert_eq!(made.mapping.scene, "Opening");
    assert_eq!(notes(&made), [TIMELINES]);
}

#[test]
fn clips_are_compositions_of_one_project_each_with_its_own_panel() {
    let file = project(&[
        clip("First", &digits(&[("One", 0.5)]), 0),
        clip("Second", &digits(&[("One", 0.25)]), 0),
    ]);
    let error = imported(&file, None).expect_err("which one");
    assert_eq!(error.kind, Kind::Conflict);
    assert!(error.message.contains("`First` (id "), "{}", error.message);
    assert!(error.message.contains("`Second` (id "), "{}", error.message);
    for (name, size) in [("First", 0.5), ("Second", 0.25)] {
        let made = imported(&file, Some(name)).expect("imports");
        let panel = made.mapping.panel.as_ref().expect("a panel");
        assert_eq!((panel.controls, panel.slots), (1, 1), "{name}");
        let id = &panel.ids[0];
        let slot = &made.json["slots"][id.as_str()];
        assert_eq!(slot["point"], serde_json::json!([size, size]));
    }
}

#[test]
fn a_clip_shows_the_version_it_says_and_the_rest_are_named() {
    let versions = [("One", 0.5), ("Two", 0.25)];
    let shown = |at: i32| {
        let file = project(&[clip("Title", &digits(&versions), at)]);
        let others = read(&file).expect("reads").clips.remove(0).others;
        (others, notes(&imported(&file, None).expect("imports")))
    };
    let (others, told) = shown(1);
    assert_eq!(others, ["One"]);
    assert_eq!(
        told,
        [
            TIMELINES,
            "Title: 1 other versions of its composition (left out)"
        ]
    );
    // One that is switched off, or is not there.
    assert_eq!(shown(-1).0, ["Two"]);
    assert_eq!(shown(7).0, ["Two"]);
}

#[test]
fn a_clip_copied_along_a_timeline_is_one() {
    let one = clip("Title", &digits(&[("One", 0.5)]), 0);
    let other = clip("Title", &digits(&[("One", 0.25)]), 0);
    let read = read(&project(&[one.clone(), one, other])).expect("reads");
    assert_eq!(read.clips.len(), 2);
}

#[test]
fn a_project_without_a_composition_says_so() {
    let error = read(&project(&[])).expect_err("nothing to import");
    assert_eq!(error.kind, Kind::Missing);
    assert_eq!(
        error.message,
        "the project holds no composition of nodes to import, and its timelines are not read yet"
    );
}

#[test]
fn damage_is_named_with_its_place() {
    let refused = |file: &[u8]| {
        let error = read(file).expect_err("damaged");
        assert_eq!(error.kind, Kind::Invalid);
        error.message
    };
    assert!(refused(b"PK\x03\x04").starts_with("the file is not a zip archive: "));
    assert_eq!(
        refused(&project(&[clip("Title", "0g", 0)])),
        "the clip `Title` in `SeqContainer/one.xml`: its bytes are not in hexadecimal digits"
    );
    assert_eq!(
        refused(&project(&[clip("Title", "0000", 0)])),
        "the clip `Title` in `SeqContainer/one.xml`: the table of compositions does not read: it is cut short"
    );
    let open = archive(&[("project.xml", b""), ("a.xml", b"<A><CompositionBA>")]);
    assert!(refused(&open).starts_with("`a.xml` in the project: the file's XML does not read: "));
    let entity = b"<!DOCTYPE a [<!ENTITY b \"c\">]><A><CompositionBA>&b;</CompositionBA></A>";
    let entity = archive(&[("project.xml", b""), ("a.xml", entity)]);
    assert!(refused(&entity).starts_with("`a.xml` in the project: the file's XML does not read: "));
}

#[test]
fn only_the_names_of_elements_are_made_plain() {
    assert_eq!(plain_names("<a>b::c</a>"), "<a>b::c</a>");
    assert_eq!(
        plain_names("<A::B c=\"d::e\">f::g</A::B><H::I/>"),
        "<A..B c=\"d::e\">f::g</A..B><H..I/>"
    );
    assert_eq!(plain_names("a::b <c::d"), "a::b <c..d");
}

#[test]
fn it_is_inspected_and_counted_clip_by_clip() {
    let file = project(&[clip("Title", &digits(&[("One", 0.5), ("Two", 1.0)]), 0)]);
    let read = read(&file).expect("reads");
    let printed = read.to_string();
    let start = "clip \"Title\", Title, in SeqContainer/one.xml, 1 other versions\ncomposition 200x100, 10 fps";
    assert!(printed.starts_with(start), "{printed}");
    let report = Opened::report(&read);
    assert_eq!(report.items["composition"], 1);
    assert_eq!(report.effects["Background"], 1);
    assert_eq!(read.model().expect("JSON")["clips"][0]["name"], "Title");
}
