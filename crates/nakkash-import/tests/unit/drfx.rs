//! Unit tests for `src/drfx.rs`, on bundles built in memory.

use pretty_assertions::assert_eq;

use super::*;
use crate::drp::tests::archive;
use crate::map::Options;

const TITLE: &[u8] = b"{ Tools = ordered() { Title = MacroOperator {
    Inputs = ordered() { Input1 = InstanceInput { SourceOp = \"Back\", Source = \"TopLeftAlpha\" } },
    Outputs = { Output1 = InstanceOutput { SourceOp = \"Back\", Source = \"Output\" } },
    Tools = ordered() { Back = Background { Inputs = { GlobalOut = Input { Value = 9 } } } } } } }";

#[test]
fn each_setting_is_a_composition_under_its_files_name() {
    let file = archive(&[
        ("Edit/Titles/One.png", b"picture"),
        ("Edit/Titles/One.setting", TITLE),
        ("__MACOSX/Edit/Titles/._One.setting", b"\0\x05"),
        ("Two.SETTING", TITLE),
    ]);
    let format = crate::format::recognise(&file).expect("known");
    assert_eq!(format.extension(), ".drfx");
    let opened = format.open(&file).expect("opens");
    assert_eq!(opened.report().items["composition"], 2);
    assert!(
        opened
            .to_string()
            .starts_with("setting \"One\", in Edit/Titles/One.setting\ncomposition")
    );
    let layered = opened.layered();
    let error = layered
        .import(&Options::default())
        .expect_err("one of which");
    assert_eq!(error.kind, Kind::Conflict);
    for name in ["One", "Two"] {
        let options = Options {
            comp: Some(name.to_owned()),
            ..Options::default()
        };
        let made = layered.import(&options).expect("imports");
        assert_eq!(made.mapping.scene, name);
    }
}

#[test]
fn a_damaged_setting_is_named() {
    let error = read(&archive(&[("a/One.setting", b"{ Tools = ")])).expect_err("damaged");
    assert_eq!(error.kind, Kind::Invalid);
    let message = &error.message;
    assert!(
        message.starts_with("`a/One.setting` in the bundle: "),
        "{message}"
    );
    let none = read(&archive(&[("a.txt", b"")])).expect_err("nothing");
    assert_eq!(none.message, "the bundle holds no `.setting` file");
    let zip = read(b"PK\x03\x04").expect_err("cut short");
    assert_eq!(zip.message, "the file is not a zip archive");
}

#[test]
fn a_bundle_of_what_is_not_drawn_says_why() {
    let file = archive(&[(
        "Space.setting",
        b"{ Tools = { View = Renderer3D { }, Hint = Note { } } }",
    )]);
    let bundle = read(&file).expect("reads");
    let error = bundle
        .layered()
        .import(&Options::default())
        .expect_err("nothing to draw");
    assert_eq!(
        error.message,
        "the project holds no composition to import (Space: it ends in tools that give no picture nakkash draws: `Renderer3D`)"
    );
}
