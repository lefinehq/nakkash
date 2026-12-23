use pretty_assertions::assert_eq;

use crate::motn::test_support::{
    a_box, always, behavior, file, full, group, keyed, node, project, text, under, value,
};
use crate::motn::{Extra, Project, Target, Timing, read};

fn names(project: &Project) -> Vec<(String, String)> {
    let all = project.all();
    all.map(|node| (node.kind.to_string(), node.name.clone()))
        .collect()
}

#[test]
fn objects_keep_their_order_and_their_nesting() {
    let project = read(full().as_bytes()).expect("a project");
    let names = names(&project);
    let names: Vec<(&str, &str)> = names
        .iter()
        .map(|(k, n)| (k.as_str(), n.as_str()))
        .collect();
    assert_eq!(
        names,
        [
            ("Group", "Titles"),
            ("Text", "Title"),
            ("Group", "Boxes"),
            ("Shape", "Box"),
            ("Fade In/Fade Out", "Einblenden/Ausblenden"),
            ("Image", "Drop Zone"),
            ("Media", "Media Layer"),
            ("Clip", "Drop Zone"),
        ]
    );
    assert_eq!(project.published.len(), 2);
    assert_eq!(project.published[0].channel, [2, 369]);
}

#[test]
fn a_rate_with_the_flag_is_a_thousandth_slower() {
    let slowed = file("").replace("<NTSC>0<", "<NTSC>1<");
    let project = read(slowed.as_bytes()).expect("a project");
    assert_eq!(project.frame_rate, 25_000.0 / 1001.0);
}

#[test]
fn an_object_says_when_it_shows() {
    let timed = node(
        "Shape",
        "Box",
        1,
        "<timing in=\"15 30 1 0\" out=\"44 30 1 0\" offset=\"-3 30 1 0\"/><enabled>0</enabled>",
    );
    let project = project(&timed);
    assert_eq!(
        project.nodes[0].timing,
        Some(Timing {
            start: 0.5,
            last: 44.0 / 30.0,
            offset: -0.1
        })
    );
    assert!(!project.nodes[0].enabled);
}

/// Codes nobody has explained are kept as they are.
#[test]
fn keys_keep_their_codes_and_handles() {
    let keys = keyed(
        "X",
        1,
        &[
            (0, 1.0, None, [[0.0; 2], [0.5, 2.0]]),
            (25, 3.0, Some(17), [[-0.25, 0.0], [0.0; 2]]),
        ],
    );
    let project = project(&a_box(&under("Position", 101, &keys), ""));
    let x = project.nodes[0]
        .param(&[1, 100, 101, 1])
        .expect("a position");
    let track = x.value.as_ref().expect("a value");
    assert_eq!(track.fixed(), None);
    assert_eq!(track.keys[0].after, Some([0.5, 2.0]));
    assert_eq!(track.keys[1].code, Some(17));
    assert_eq!(track.keys[1].before, Some([-0.25, 0.0]));
    assert_eq!(project.report().opaque["key code 17"], 1);
}

/// One key is a value that stays, and it is the key's, not the curve's.
#[test]
fn one_key_is_a_value() {
    let keys = keyed("X", 1, &[(3, 7.0, None, [[0.0; 2]; 2])]);
    let project = project(&a_box(&under("Position", 101, &keys), ""));
    let x = project.nodes[0]
        .param(&[1, 100, 101, 1])
        .expect("a position");
    assert_eq!(x.value.as_ref().expect("a value").fixed(), Some(7.0));
}

#[test]
fn a_key_that_does_not_read_is_named() {
    let bad = "<parameter name=\"X\" id=\"1\"><curve value=\"2\"><keypoint><time>30</time>\
               <value>1</value></keypoint></curve></parameter>";
    let project = project(&a_box(bad, ""));
    assert_eq!(project.problems.len(), 1);
    assert_eq!(project.problems[0].at, "Box");
}

#[test]
fn an_outline_has_its_points_with_their_handles() {
    let corner = |index: u32, value: f64, out: f64| {
        format!(
            "<vertex index=\"{index}\" id=\"9\"><vertex_folder name=\"Vertex\" id=\"9\">\
             <parameter name=\"Value\" id=\"2\" value=\"{value}\"/>\
             <parameter name=\"Output Tangent\" id=\"5\" value=\"{out}\"/></vertex_folder></vertex>"
        )
    };
    let outline = format!(
        "<parameter name=\"Animation\" id=\"117\"><curve_X>{}{}</curve_X><curve_Y>{}{}</curve_Y>\
         <closed>1</closed></parameter>",
        corner(0, -5.0, 1.0),
        corner(1, 5.0, 0.0),
        corner(0, 2.0, 3.0),
        corner(1, 4.0, 0.0)
    );
    let inner = under("Object", 2, &under("Shape", 353, &outline));
    let project = project(&node("Shape", "Line", 1, &inner));
    let param = project.nodes[0].param(&[2, 353, 117]).expect("an outline");
    let outline = param.outline.as_ref().expect("points");
    assert!(outline.closed);
    let first = &outline.points[0];
    assert_eq!([first.at[0].value, first.at[1].value], [-5.0, 2.0]);
    assert_eq!([first.out[0].value, first.out[1].value], [1.0, 3.0]);
    assert_eq!(first.into[0].value, 0.0);
}

#[test]
fn a_text_has_its_words_and_their_styles() {
    let project = project(&text("Zwei\u{2028}Zeilen", ""));
    let Extra::Text(text) = &project.nodes[0].extra else {
        panic!("a text");
    };
    assert_eq!(text.words, "Zwei\u{2028}Zeilen");
    assert_eq!(text.styles[0].id, 32);
    assert_eq!(text.runs[0].length, 11);
    assert_eq!(text.paragraphs[0].params[0].id, 401);
}

#[test]
fn a_link_says_what_it_sets_and_by_what() {
    let link = behavior(
        "Link",
        5,
        "<channelBehavior affectingFactory=\"x\" affectingChannel=\"./1/100/101/1\"/>\
         <sourceParentChannelRef>./1/100/101</sourceParentChannelRef>\
         <expressionChannels><sourceChannelRef>./1/100/101/2</sourceChannelRef>\
         <targetChannelID>1</targetChannelID><offsetChannelRef>./60</offsetChannelRef>\
         <minChannelRef>./61</minChannelRef><maxChannelRef>./62</maxChannelRef></expressionChannels>",
    );
    let project = project(&a_box("", &link));
    let Extra::Target(Target {
        channel,
        source,
        parts,
    }) = &project.nodes[0].behaviors[0].extra
    else {
        panic!("a link");
    };
    assert_eq!(
        (channel, source),
        (&vec![1, 100, 101, 1], &vec![1, 100, 101])
    );
    assert_eq!(parts[0].source, [1, 100, 101, 2]);
    assert_eq!((parts[0].to, parts[0].shift), (1, Some(60)));
    assert_eq!(parts[0].bounds, [Some(61), Some(62)]);
}

/// However deep a file nests its objects or its parameters, reading it ends.
#[test]
fn nesting_has_a_bound() {
    let deep = (0..200).fold(String::new(), |inner, id| group("Deep", id, &inner));
    let read = project(&deep);
    assert_eq!(read.all().count(), 128);
    assert_eq!(read.problems.len(), 1);
    let deep = (0..200).fold(value("X", 1, 1.0), |inner, id| under("P", id, &inner));
    let read = project(&node("Shape", "Box", 1, &(always() + &deep)));
    assert_eq!(read.problems.len(), 1);
}
