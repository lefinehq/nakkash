//! Unit tests for `src/decode.rs`, on hand-built projects.

use pretty_assertions::assert_eq;

use super::*;
use rstest::rstest;

use crate::model::{AutoOrient, BlendMode, LayerKind, Platform, TrackMatte};
use crate::test_support::{cdta, chunk, file, item, list, project, record};

/// A `LIST:Pin` whose `sspc` has `code` and a 100 x 50 size, then `rest`.
fn pin(code: &[u8; 4], rest: &[Vec<u8>]) -> Vec<u8> {
    let sspc = record(
        222,
        &[
            (0x16, code),
            (0x1E, &100u32.to_be_bytes()),
            (0x22, &50u32.to_be_bytes()),
            (0x88, &[0, 0, 0, 1, 0, 0, 0, 1]),
        ],
    );
    list(b"Pin ", &[&[chunk(b"sspc", &sspc)], rest].concat())
}

/// An `opti` whose `fields` are followed by the NUL-padded `name`.
fn opti(fields: &[u8], name: &str) -> Vec<u8> {
    chunk(b"opti", &[fields, name.as_bytes(), &[0; 8]].concat())
}

/// A solid's `opti`: kind, version, length, then alpha, red, green, blue.
fn solid_opti(name: &str) -> Vec<u8> {
    let argb: Vec<u8> = [1.0f32, 1.0, 0.5, 0.0]
        .iter()
        .flat_map(|c| c.to_be_bytes())
        .collect();
    opti(&[b"Soli".as_slice(), &[0; 6], &argb].concat(), name)
}

fn decoded(bytes: &[u8]) -> Project {
    decode(bytes).expect("a valid project")
}

#[test]
fn reads_the_version_and_the_colour_depth() {
    let project = decoded(&project(93, &[]));
    assert_eq!(
        project.version,
        Version {
            major: 93,
            minor: 0
        }
    );
    assert_eq!(project.bits_per_channel, Some(16));
    assert!(project.items.is_empty());
}

#[rstest]
#[case(0x0B00_06EB, Platform::Windows)]
#[case(0x0B48_263B, Platform::Mac)]
#[case(0x0B80_0000, Platform::Mac)]
#[case(0, Platform::Other(0))]
fn reads_the_platform_from_the_builds_bits(#[case] build: u32, #[case] platform: Platform) {
    let head = record(20, &[(0, &93u16.to_be_bytes()), (4, &build.to_be_bytes())]);
    let bytes = file(&[
        chunk(b"head", &head),
        list(b"Fold", &[chunk(b"fdta", &[0; 14])]),
    ]);
    assert_eq!(decoded(&bytes).platform, platform);
}

#[test]
fn reads_folders_and_names_their_contents_folder() {
    let comp = item(Idta::COMPOSITION, 2, "Main", &[cdta(1920, 1080, 30, 4)]);
    let folder = item(Idta::FOLDER, 1, "Scenes", &[list(b"Sfdr", &[comp])]);
    let project = decoded(&project(94, &[folder, item(Idta::FOLDER, 3, "", &[])]));
    let summary: Vec<(u32, &str, Option<u32>)> = project
        .items
        .iter()
        .map(|i| (i.id, i.name.as_str(), i.folder))
        .collect();
    assert_eq!(
        summary,
        [(1, "Scenes", None), (2, "Main", Some(1)), (3, "", None)]
    );
}

#[test]
fn reads_a_composition() {
    let project = decoded(&project(
        94,
        &[item(
            Idta::COMPOSITION,
            2,
            "Main",
            &[cdta(640, 360, 24, 10)],
        )],
    ));
    let ItemKind::Composition(comp) = &project.items[0].kind else {
        panic!("a composition")
    };
    assert_eq!((comp.width, comp.height, comp.frame_rate), (640, 360, 24.0));
    assert_eq!((comp.duration, comp.pixel_aspect), (10.0, 1.0));
    assert_eq!(
        comp.work_area,
        Span {
            start: 0.0,
            end: 10.0
        }
    );
    assert_eq!(
        comp.background,
        Color {
            r: 1.0,
            g: 0.0,
            b: 0.2,
            a: 1.0
        }
    );
}

#[test]
fn names_footage_after_its_solid_placeholder_or_file() {
    let alias = br#"{"fullpath":"C:\\art\\logo.png","platform":1}"#;
    let items = [
        item(
            Idta::FOOTAGE,
            4,
            "",
            &[pin(b"Soli", &[solid_opti("Red Solid")])],
        ),
        item(
            Idta::FOOTAGE,
            5,
            "",
            &[pin(&[0; 4], &[opti(&[0; 10], "Missing")])],
        ),
        item(
            Idta::FOOTAGE,
            6,
            "",
            &[pin(b"png!", &[list(b"Als2", &[chunk(b"alas", alias)])])],
        ),
        item(
            Idta::FOOTAGE,
            7,
            "Renamed",
            &[pin(b"png!", &[list(b"Als2", &[chunk(b"alas", b"{")])])],
        ),
    ];
    let project = decoded(&project(94, &items));
    let names: Vec<&str> = project.items.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(names, ["Red Solid", "Missing", "logo.png", "Renamed"]);
    let sources: Vec<&Source> = project
        .items
        .iter()
        .map(|i| match &i.kind {
            ItemKind::Footage(footage) => &footage.source,
            _ => panic!("footage"),
        })
        .collect();
    assert_eq!(
        sources,
        [
            &Source::Solid {
                color: Color {
                    r: 1.0,
                    g: 0.5,
                    b: 0.0,
                    a: 1.0
                }
            },
            &Source::Placeholder,
            &Source::File {
                path: Some("C:\\art\\logo.png".into())
            },
            &Source::File { path: None },
        ]
    );
    let ItemKind::Footage(footage) = &project.items[0].kind else {
        panic!("footage")
    };
    assert_eq!(
        (footage.width, footage.height, footage.pixel_aspect),
        (100, 50, 1.0)
    );
}

#[test]
fn counts_the_chunks_it_passes_over() {
    let comp = item(
        Idta::COMPOSITION,
        2,
        "Main",
        &[chunk(b"cdrp", &[0]), cdta(8, 8, 24, 1)],
    );
    let project = decoded(&project(
        94,
        &[comp, chunk(b"fvdv", &[0; 4]), item(9, 3, "?", &[])],
    ));
    let skipped: Vec<(&str, usize)> = project
        .skipped
        .iter()
        .map(|(k, v)| (k.as_str(), *v))
        .collect();
    assert_eq!(
        skipped,
        [("LIST:Item", 1), ("cdrp", 1), ("fdta", 1), ("fvdv", 1)]
    );
}

#[test]
fn names_the_chunk_path_of_a_record_too_short() {
    let comp = item(Idta::COMPOSITION, 2, "Main", &[chunk(b"cdta", &[0; 10])]);
    let error = decode(&project(94, &[item(Idta::FOLDER, 1, "", &[]), comp])).unwrap_err();
    assert_eq!(
        (
            error.kind,
            error.path_text().as_deref(),
            error.expected.as_deref()
        ),
        (
            Kind::Invalid,
            Some("LIST:Fold/LIST:Item[1]/cdta"),
            Some("a whole `cdta` record")
        )
    );
}

#[test]
fn refuses_a_project_without_a_required_chunk() {
    let error = decode(&crate::test_support::file(&[])).unwrap_err();
    assert_eq!(
        (
            error.kind,
            error.path_text().as_deref(),
            error.expected.as_deref()
        ),
        (Kind::Missing, Some("RIFX"), Some("a `head` chunk"))
    );
    let footage = item(Idta::FOOTAGE, 4, "", &[]);
    let error = decode(&project(94, &[footage])).unwrap_err();
    assert_eq!(
        (error.kind, error.path_text().as_deref()),
        (Kind::Missing, Some("LIST:Fold/LIST:Item[0]"))
    );
}

#[test]
fn refuses_lists_nested_too_deep() {
    let nested = (0..MAX_DEPTH).fold(Vec::new(), |inner, id| {
        item(Idta::FOLDER, id as u32, "", &[list(b"Sfdr", &[inner])])
    });
    let error = decode(&project(94, &[nested])).unwrap_err();
    assert_eq!(
        (error.kind, error.expected.as_deref()),
        (Kind::Invalid, Some("a shallower project"))
    );
}

/// A layer list: an `ldta` of `size` bytes with `id`, `kind`, `source` and
/// `flags`, 200 % stretch, starting at 1 s, in at 0.5 s and out at 2 s of
/// layer time, then `name` and an empty property tree.
fn layer(size: usize, id: u32, kind: u8, source: u32, flags: [u8; 3], name: &str) -> Vec<u8> {
    let ldta = record(
        size,
        &[
            (0x00, &id.to_be_bytes()),
            (0x08, &2i32.to_be_bytes()),
            (0x0C, &[0, 0, 2, 88, 0, 0, 2, 88]),
            (0x14, &[0, 0, 1, 44, 0, 0, 2, 88]),
            (0x1C, &[0, 0, 4, 176, 0, 0, 2, 88]),
            (0x25, &flags),
            (0x28, &source.to_be_bytes()),
            (0x63, &[5]),
            (0x6B, &[3]),
            (0x6C, &1u32.to_be_bytes()),
            (0x83, &[kind]),
            (0x84, &id.saturating_sub(1).to_be_bytes()),
            (size - 4, &(size as u32).to_be_bytes()),
        ],
    );
    list(
        b"Layr",
        &[
            chunk(b"ldta", &ldta),
            chunk(b"Utf8", name.as_bytes()),
            list(b"tdgp", &[]),
        ],
    )
}

/// The layers of the composition that is the first item of `project`.
fn layers(project: &Project) -> &[Layer] {
    match project.items.first().map(|item| &item.kind) {
        Some(ItemKind::Composition(composition)) => &composition.layers,
        _ => panic!("a composition first"),
    }
}

#[test]
fn reads_layers_with_their_timing_switches_and_links() {
    let comp = item(
        Idta::COMPOSITION,
        1,
        "Main",
        &[
            cdta(100, 100, 24, 4),
            layer(164, 10, 4, 0, [0x02, 0x8C, 0x41], "Shapes"),
            layer(160, 11, 0, 2, [0, 0, 0x01], ""),
        ],
    );
    let solid = item(Idta::FOOTAGE, 2, "", &[pin(b"Soli", &[solid_opti("Grey")])]);
    let project = decoded(&project(94, &[comp, solid]));
    let [shapes, grey] = layers(&project) else {
        panic!("two layers")
    };
    assert_eq!(
        (shapes.id, shapes.name.as_str(), shapes.kind),
        (10, "Shapes", LayerKind::Shape)
    );
    assert_eq!(
        (shapes.source, shapes.parent, shapes.matte_layer),
        (None, Some(9), Some(164))
    );
    assert_eq!(
        (
            shapes.start_time,
            shapes.stretch,
            shapes.in_point,
            shapes.out_point
        ),
        (1.0, 2.0, 2.0, 5.0)
    );
    assert_eq!(
        (shapes.blend_mode, shapes.track_matte),
        (BlendMode::Multiply, TrackMatte::Luma)
    );
    assert_eq!(
        shapes.switches,
        Switches {
            enabled: true,
            three_d: true,
            solo: true,
            shy: true,
            guide: true,
            null: true,
            ..Switches::default()
        }
    );
    assert_eq!(
        (grey.name.as_str(), grey.source, grey.matte_layer),
        ("Grey", Some(2), None)
    );
    assert_eq!(grey.kind, LayerKind::Av);
}

#[rstest]
#[case::off([0, 0x04, 0x01], LayerKind::Camera, AutoOrient::Off)]
#[case::two_node_camera([0, 0x44, 0x01], LayerKind::Camera, AutoOrient::TowardsPoint)]
#[case::along_path([0, 0x01, 0x07], LayerKind::Av, AutoOrient::AlongPath)]
#[case::towards_camera([0, 0x24, 0x07], LayerKind::Av, AutoOrient::TowardsCamera)]
#[case::characters([0x18, 0x04, 0x87], LayerKind::Text, AutoOrient::CharactersTowardCamera)]
fn reads_how_a_layer_turns_by_itself(
    #[case] flags: [u8; 3],
    #[case] kind: LayerKind,
    #[case] expected: AutoOrient,
) {
    let code = match kind {
        LayerKind::Camera => 2,
        LayerKind::Text => 3,
        _ => 0,
    };
    let comp = item(
        Idta::COMPOSITION,
        1,
        "Main",
        &[cdta(100, 100, 24, 4), layer(164, 10, code, 0, flags, "")],
    );
    let project = decoded(&project(94, &[comp]));
    assert_eq!(layers(&project)[0].switches.orient, expected);
}

#[test]
fn reads_the_renderer_of_a_composition() {
    let prin = |match_name: &str, name: &str| {
        let mut body = vec![0u8; 104];
        body[0x04..0x04 + match_name.len()].copy_from_slice(match_name.as_bytes());
        body[0x34..0x34 + name.len()].copy_from_slice(name.as_bytes());
        body[0x67] = 1;
        list(b"PRin", &[chunk(b"prin", &body), chunk(b"prda", &[0; 12])])
    };
    let renderer = |children: &[Vec<u8>]| {
        let comp = item(Idta::COMPOSITION, 1, "Main", children);
        let project = decoded(&project(94, &[comp]));
        match &project.items[0].kind {
            ItemKind::Composition(composition) => composition.renderer.clone(),
            _ => panic!("a composition"),
        }
    };
    let classic =
        renderer(&[cdta(8, 8, 24, 1), prin("ADBE Escher", "Classic 3D")]).expect("a renderer");
    assert!(classic.is_classic());
    let advanced =
        renderer(&[cdta(8, 8, 24, 1), prin("ADBE Calder", "Advanced 3D")]).expect("a renderer");
    assert_eq!(
        (
            advanced.match_name.as_str(),
            advanced.name.as_str(),
            advanced.is_classic()
        ),
        ("ADBE Calder", "Advanced 3D", false)
    );
    assert_eq!(renderer(&[cdta(8, 8, 24, 1)]), None);
}

#[test]
fn keeps_codes_it_does_not_know() {
    assert_eq!(BlendMode::from(99), BlendMode::Other(99));
    assert_eq!(BlendMode::from(0), BlendMode::Normal);
    assert_eq!(LayerKind::from(6), LayerKind::Other(6));
}

/// The source and name of an image sequence stored in `folder`, its files
/// named `before` and `after` a number from `first` to `last`.
fn sequence_of(
    folder: &str,
    before: &str,
    [first, last]: [u32; 2],
    after: &str,
) -> (Source, String) {
    let sspc = record(
        222,
        &[
            (0x16, b"ZPEG"),
            (0x1E, &100u32.to_be_bytes()),
            (0x22, &50u32.to_be_bytes()),
            (0x88, &[0, 0, 0, 1, 0, 0, 0, 1]),
            (0xAC, &first.to_be_bytes()),
            (0xB0, &last.to_be_bytes()),
        ],
    );
    let alias = serde_json::json!({"fullpath": folder, "target_is_folder": true}).to_string();
    let pin = list(
        b"Pin ",
        &[
            chunk(b"sspc", &sspc),
            chunk(b"Utf8", b""),
            list(b"Als2", &[chunk(b"alas", alias.as_bytes())]),
            chunk(b"Utf8", before.as_bytes()),
            chunk(b"Utf8", after.as_bytes()),
            opti(&[0; 10], ""),
        ],
    );
    let project = decoded(&project(94, &[item(Idta::FOOTAGE, 4, "", &[pin])]));
    let ItemKind::Footage(footage) = &project.items[0].kind else {
        panic!("footage")
    };
    (footage.source.clone(), project.items[0].name.clone())
}

#[rstest]
#[case::windows(r"C:\art\smoke", r"C:\art\smoke\smoke_[8-120].jpg")]
#[case::elsewhere("/art/smoke", "/art/smoke/smoke_[8-120].jpg")]
fn a_folder_of_numbered_files_is_a_sequence(#[case] folder: &str, #[case] path: &str) {
    let (source, name) = sequence_of(folder, "smoke_", [8, 120], ".jpg");
    assert_eq!(source, Source::Sequence { path: path.into() });
    assert_eq!(name, "smoke_[8-120].jpg");
}

#[rstest]
#[case::out_of_the_folder("../../secret_", [1, 2], ".png")]
#[case::down_a_folder("smoke_", [1, 2], r"\x.png")]
#[case::backwards("smoke_", [2, 1], ".png")]
#[case::no_pictures("clip_", [1, 2], ".mov")]
#[case::no_names("", [0, 0], "")]
fn a_folder_that_names_no_pictures_in_it_stays_a_file(
    #[case] before: &str,
    #[case] numbers: [u32; 2],
    #[case] after: &str,
) {
    let (source, _) = sequence_of("/art/smoke", before, numbers, after);
    let path = Some("/art/smoke".into());
    assert_eq!(source, Source::File { path });
}

#[rstest]
#[case::straight_222(222, 32, 0, [0, 0, 0], 0, AlphaMode::Straight)]
#[case::premul_black_222(222, 32, 1, [0, 0, 0], 1, AlphaMode::Premultiplied { color: [0, 0, 0] })]
#[case::premul_color_222(222, 32, 1, [255, 128, 0], 1, AlphaMode::Premultiplied { color: [255, 128, 0] })]
#[case::premul_black_286(286, 32, 1, [0, 0, 0], 1, AlphaMode::Premultiplied { color: [0, 0, 0] })]
#[case::ignore_32bit(222, 32, 0, [0, 0, 0], 3, AlphaMode::Ignore)]
#[case::rgb_24bit_stays_straight(222, 24, 0, [0, 0, 0], 3, AlphaMode::Straight)]
#[case::audio_0bit_stays_straight(222, 0, 0, [0, 0, 0], 3, AlphaMode::Straight)]
fn reads_sspc_alpha_interpretation(
    #[case] size: usize,
    #[case] depth: u16,
    #[case] flags: u8,
    #[case] matte: [u8; 3],
    #[case] mode: u8,
    #[case] expected: AlphaMode,
) {
    let sspc = record(
        size,
        &[
            (0x16, b"MOoV"),
            (0x1E, &100u32.to_be_bytes()),
            (0x22, &50u32.to_be_bytes()),
            (0x3E, &depth.to_be_bytes()),
            (0x45, &[flags, matte[0], matte[1], matte[2], mode]),
            (0x88, &[0, 0, 0, 1, 0, 0, 0, 1]),
        ],
    );
    let alias = serde_json::json!({"fullpath": "/art/clip.mov"}).to_string();
    let pin = list(
        b"Pin ",
        &[
            chunk(b"sspc", &sspc),
            list(b"Als2", &[chunk(b"alas", alias.as_bytes())]),
        ],
    );
    let project = decoded(&project(94, &[item(Idta::FOOTAGE, 4, "", &[pin])]));
    let ItemKind::Footage(footage) = &project.items[0].kind else {
        panic!("footage")
    };
    assert_eq!(footage.alpha, expected);
}
