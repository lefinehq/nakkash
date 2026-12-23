//! Builds `.motn` files for the tests, object by object, so each test states
//! only what it is about.

use super::{Project, read};

/// The kinds the files of the tests use, each with its number there.
const KINDS: [(u32, &str, &str); 24] = [
    (1, "7d468273c013498e9806a0d7bc32fddf", "Project"),
    (2, "712462a4323911d78f8400039389b702", "Shape"),
    (3, "babfc7777f4711d7aaa7000393833f6a", "Text"),
    (4, "66fc0d6af6a911d6a7a7000393670732", "Image"),
    (5, "615c4bf6406511d88802000a95af90f2", "Generator"),
    (6, "84414060b0fd11d99bb5000a957d5fce", "Clone Layer"),
    (7, "0dcc884c286f11d8ab08000a9598188a", "Image Mask"),
    (8, "deca4859b16011d7a12d0003936f6f92", "ProPlugin Filter"),
    (
        9,
        "a1a40f72a21111d7a40e00039366fb58",
        "Einblenden/Ausblenden",
    ),
    (10, "68fba2c1aa094655bf4b81587efec626", "Link"),
    (11, "dd0036f96c9e4bfdadb82f71fbf5c9d8", "Rig Behavior"),
    (12, "e35c74f01d5042f6b468eb530169bfb7", "Widget"),
    (13, "1a262447ab7011d7bb4600039366fb58", "Oscillate"),
    (14, "7abc31338be411d795d800039366fb58", "Ramp"),
    (15, "742cb47d503411d891e9000a95b0025a", "Rate"),
    (16, "c329cc18a13f11d7a13e00039366fb58", "Spin"),
    (17, "5806bbd39f5d4141880dbe6cfcf712c0", "Move"),
    (18, "e7a29264e55311d7a8a300039389b702", "Motion Path"),
    (19, "eecb322ed23242d8ae51f33765574dbd", "Align To"),
    (20, "0015fd22aab411d7ba98000393d68f0a", "Spring"),
    (21, "43c1dc5a125c11d9a1d4000a95b0025a", "Replicator"),
    (22, "de1a9415beb34e5fb0964d1528bef14a", "Camera"),
    (23, "00000000000000000000000000000000", "Novelty"),
    (24, "402246385249454b90e08b2ee1b6bf06", "Rig"),
];

/// The number of `kind` in the files of the tests.
pub(crate) fn number(kind: &str) -> u32 {
    let found = KINDS.iter().find(|(_, _, name)| *name == kind);
    found.map_or(23, |(number, ..)| *number)
}

/// A file of 200 by 100 px at 25 frames a second, 50 frames long, whose
/// scene holds `scene`.
pub(crate) fn file(scene: &str) -> String {
    let kinds: String = KINDS
        .iter()
        .map(|(id, code, name)| {
            format!(
                "<factory id=\"{id}\" uuid=\"{code}\"><description>{name}</description></factory>"
            )
        })
        .collect();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE ozxmlscene>\n<ozml version=\"5.13\">\
         <displayversion>5.7</displayversion>{kinds}<scene><sceneSettings><width>200</width>\
         <height>100</height><duration>50</duration><frameRate>25</frameRate><NTSC>0</NTSC>\
         <backgroundColor red=\"0\" green=\"0\" blue=\"0\" alpha=\"1\"/></sceneSettings>{scene}\
         </scene></ozml>"
    )
}

/// The file whose scene holds `scene`, read.
pub(crate) fn project(scene: &str) -> Project {
    read(file(scene).as_bytes()).expect("a project")
}

/// When an object shows, in frames.
pub(crate) fn timing(first: i32, last: i32, offset: i32) -> String {
    format!("<timing in=\"{first} 25 1 0\" out=\"{last} 25 1 0\" offset=\"{offset} 25 1 0\"/>")
}

/// All along the file.
pub(crate) fn always() -> String {
    timing(0, 49, 0)
}

/// An object of `kind` with `inner`, which says when it shows.
pub(crate) fn node(kind: &str, name: &str, id: u32, inner: &str) -> String {
    let number = number(kind);
    format!(
        "<scenenode name=\"{name}\" id=\"{id}\" factoryID=\"{number}\" version=\"5\">{inner}</scenenode>"
    )
}

/// A behaviour of `kind`.
pub(crate) fn behavior(kind: &str, id: u32, inner: &str) -> String {
    let number = number(kind);
    let all = always();
    format!("<behavior name=\"{kind}\" id=\"{id}\" factoryID=\"{number}\">{all}{inner}</behavior>")
}

/// A group.
pub(crate) fn group(name: &str, id: u32, inner: &str) -> String {
    format!(
        "<layer name=\"{name}\" id=\"{id}\">{}{inner}</layer>",
        always()
    )
}

/// The parameter with the number `id` and the value `value`.
pub(crate) fn value(name: &str, id: u32, value: f64) -> String {
    format!("<parameter name=\"{name}\" id=\"{id}\" flags=\"8589934608\" value=\"{value}\"/>")
}

/// The parameters `inner` under one.
pub(crate) fn under(name: &str, id: u32, inner: &str) -> String {
    format!("<parameter name=\"{name}\" id=\"{id}\" flags=\"8589938704\">{inner}</parameter>")
}

/// The parameters `inner` under one that is switched off.
pub(crate) fn off(name: &str, id: u32, inner: &str) -> String {
    format!("<parameter name=\"{name}\" id=\"{id}\" flags=\"8589971472\">{inner}</parameter>")
}

/// A key: its frame, its value, its code and its handles.
pub(crate) type Key = (i32, f64, Option<i32>, [[f64; 2]; 2]);

/// A parameter with keys.
pub(crate) fn keyed(name: &str, id: u32, keys: &[Key]) -> String {
    let keys: String = keys
        .iter()
        .map(|(frame, value, code, [before, after])| {
            let code = code.map_or(String::new(), |code| format!(" interpolation=\"{code}\""));
            format!(
                "<keypoint{code} flags=\"0\"><time>{frame} 25 1 0</time><value>{value}</value>\
                 <inputTangentTime>{}</inputTangentTime><inputTangentValue>{}</inputTangentValue>\
                 <outputTangentTime>{}</outputTangentTime><outputTangentValue>{}</outputTangentValue>\
                 </keypoint>",
                before[0], before[1], after[0], after[1]
            )
        })
        .collect();
    format!(
        "<parameter name=\"{name}\" id=\"{id}\" flags=\"8606711824\"><curve type=\"1\" default=\"0\" \
         value=\"0\"><numberOfKeypoints>2</numberOfKeypoints>{keys}</curve></parameter>"
    )
}

/// The half of an object's parameters that say where it is and how it
/// shows.
pub(crate) fn properties(transform: &str, rest: &str) -> String {
    let transform = under("Transform", 100, transform);
    under("Properties", 1, &format!("{transform}{rest}"))
}

/// The contents of a rectangle of `size` px in red.
pub(crate) fn rectangle(size: [f64; 2]) -> String {
    let color = under(
        "Fill Color",
        111,
        &(value("Red", 1, 1.0) + &value("Green", 2, 0.0) + &value("Blue", 3, 0.0)),
    );
    let sides = value("Width", 1, size[0]) + &value("Height", 2, size[1]);
    let shape = [
        value("Shape Type", 100, 5.0),
        under("Fill", 113, &color),
        off("Outline", 108, ""),
        under("Size", 160, &sides),
    ]
    .concat();
    under("Object", 2, &under("Shape", 353, &shape))
}

/// A red rectangle of 40 by 20 px called `Box`, number 10, with `more` on
/// it.
pub(crate) fn a_box(transform: &str, more: &str) -> String {
    let inner = [
        always(),
        properties(transform, ""),
        rectangle([40.0, 20.0]),
        more.to_owned(),
    ]
    .concat();
    node("Shape", "Box", 10, &inner)
}

/// The words `words` in one style, with `more` on them.
pub(crate) fn text(words: &str, more: &str) -> String {
    laid_out(words, "", more)
}

/// The words `words` in one style, laid out as the parameters `layout` say,
/// with `more` on them.
pub(crate) fn laid_out(words: &str, layout: &str, more: &str) -> String {
    let style = [
        "<parameter name=\"Font\" id=\"83\" flags=\"0\"><font>OpenSans-Bold</font></parameter>",
        &value("Size", 3, 24.0),
    ]
    .concat();
    let inner = format!(
        "<paragraphStyle id=\"31\">{}</paragraphStyle><style name=\"Style\" id=\"32\">{}{style}</style>\
         <styleRun style=\"32\" offset=\"0\" length=\"{}\"/>{}{}{more}",
        value("Alignment", 401, 1.0),
        always(),
        words.encode_utf16().count(),
        always(),
        under(
            "Object",
            2,
            &format!(
                "<parameter name=\"Text\" id=\"369\" flags=\"0\"><text>{words}</text></parameter>\
                 {layout}"
            )
        ),
    );
    node("Text", "Title", 30, &inner)
}

/// A file with one of most things in it.
pub(crate) fn full() -> String {
    let fade = behavior(
        "Einblenden/Ausblenden",
        11,
        &value("Fade In Time", 200, 5.0),
    );
    let keys = keyed(
        "X",
        1,
        &[
            (0, -50.0, None, [[0.0; 2], [0.5, 0.0]]),
            (49, 50.0, Some(15), [[-0.5, 0.0], [0.0; 2]]),
        ],
    );
    let title = group("Titles", 20, &text("Hello there", ""));
    let boxes = group("Boxes", 21, &a_box(&under("Position", 101, &keys), &fade));
    let zone = node(
        "Image",
        "Drop Zone",
        40,
        &(always()
            + &under(
                "Properties",
                1,
                &under("Media", 324, &value("Source Media", 300, 41.0)),
            )),
    );
    let media = format!(
        "<footage name=\"Media Layer\" id=\"42\"><clip name=\"Drop Zone\" id=\"41\">\
         <pathURL>Drop Zone.tiff</pathURL><missingWidth>120</missingWidth>\
         <missingHeight>80</missingHeight>{}</clip></footage>",
        timing(0, 0, 0)
    );
    let publish = "<publishSettings><version>2</version>\
                   <target object=\"30\" channel=\"./2/369\" name=\"Words\"/>\
                   <target object=\"11\" channel=\"11\" name=\"Fade\"/></publishSettings>";
    file(&format!("{publish}{title}{boxes}{zone}{media}"))
}
