//! Unit tests for `src/prproj/decode.rs`: which element holds what, and
//! what is said of the ones it does not know.

use pretty_assertions::assert_eq;
use rstest::rstest;

use super::*;
use crate::prproj::test_support::{File, Settings, TICKS, element, link, packed, spelled, ticks};

/// The project of a clip with `with`, over two seconds of a file ten long.
fn one(file: &mut File, with: Settings) -> Clip {
    let source = file.media("a.mov", [100, 50], 10.0);
    let clip = file.clip("a", source, [1.0, 3.0], with);
    file.main(&[clip]);
    let project = file.read();
    project.sequences[0].video[0].clips[0].clone()
}

/// The one parameter of a clip's one component, written as `param`.
fn param(write: impl FnOnce(&mut File) -> u32) -> Param {
    let mut file = File::default();
    let param = write(&mut file);
    let effect = file.component("EX.ADBE Some Effect", &[param]);
    let clip = one(
        &mut file,
        Settings {
            components: vec![effect],
            ..Settings::default()
        },
    );
    clip.components[0].params[0].clone()
}

fn problems(project: &Project) -> Vec<&str> {
    project.problems.iter().map(|p| p.what.as_str()).collect()
}

#[test]
fn a_sequence_has_its_size_rate_and_clips() {
    let mut file = File::default();
    let clip = one(&mut file, Settings::default());
    let project = file.read();
    let sequence = &project.sequences[0];
    assert_eq!((sequence.size, sequence.frame_rate), ([200, 100], 25.0));
    assert_eq!(sequence.duration(), 3.0);
    assert_eq!((clip.start, clip.end, clip.in_point), (1.0, 3.0, 0.0));
    assert_eq!((clip.speed, clip.source_duration), (1.0, 10.0));
    let media = project.media.values().next().expect("a file");
    assert_eq!((media.size, media.duration), ([100, 50], 10.0));
    assert_eq!(project.version, Some(40));
    assert!(project.problems.is_empty(), "{:?}", project.problems);
}

#[test]
fn a_start_the_file_leaves_out_is_zero() {
    let mut file = File::default();
    let source = file.media("a.mov", [10, 10], 1.0);
    let clip = file.clip("a", source, [0.0, 1.0], Settings::default());
    file.main(&[clip]);
    assert!(!file.xml().contains("<Start>"));
    assert_eq!(file.read().sequences[0].video[0].clips[0].start, 0.0);
}

#[test]
fn an_object_numbered_inside_settings_shadows_none() {
    let mut file = File::default();
    file.raw(
        "<View ObjectID=\"v\"><Kept><VideoTrackGroup ObjectID=\"8\"/><VideoTrackGroup ObjectID=\"9\"/><VideoTrackGroup ObjectID=\"10\"/></Kept></View>",
    );
    one(&mut file, Settings::default());
    assert_eq!(file.read().sequences[0].size, [200, 100]);
}

#[test]
fn of_two_sequences_with_one_id_the_first_counts() {
    let mut file = File::default();
    file.main(&[]);
    file.sequence("main", "Second", [20, 10], &[], &[]);
    let project = file.read();
    let names: Vec<_> = project.sequences.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["Main"]);
    assert_eq!(
        problems(&project),
        ["a second sequence with the id of another (left out)"]
    );
}

#[test]
fn what_a_link_leads_nowhere_for_is_said() {
    let mut file = File::default();
    let clip = file.clip("a", 999, [0.0, 1.0], Settings::default());
    let track = file.track(1, &[clip, 998], &[], "");
    file.sequence("main", "Main", [20, 10], &[track, 997], &[]);
    let project = file.read();
    assert_eq!(
        problems(&project),
        [
            "a source the file does not hold (drawn as nothing)",
            "a clip the file does not hold (left out)",
            "a track the file does not hold (left out)",
        ]
    );
    assert!(
        project
            .problems
            .iter()
            .all(|problem| problem.sequence.as_deref() == Some("main"))
    );
}

#[test]
fn a_setting_the_reader_has_not_met_is_said() {
    let mut file = File::default();
    one(
        &mut file,
        Settings {
            picture: element("Sparkles", "true"),
            ..Settings::default()
        },
    );
    assert_eq!(
        problems(&file.read()),
        ["a clip setting the reader does not know, `Sparkles` (left out)"]
    );
}

#[test]
fn a_clip_has_its_speed_and_direction() {
    let clip = one(
        &mut File::default(),
        Settings {
            clip: format!(
                "<PlaybackSpeed>2</PlaybackSpeed><PlayBackwards>true</PlayBackwards><InPoint>{}</InPoint><OutPoint>{}</OutPoint>",
                ticks(1.0),
                ticks(5.0)
            ),
            ..Settings::default()
        },
    );
    assert_eq!((clip.speed, clip.reversed), (2.0, true));
    assert_eq!((clip.in_point, clip.out_point), (1.0, 5.0));
}

#[test]
fn a_clip_may_hold_a_frame_show_one_camera_or_be_off() {
    let clip = one(
        &mut File::default(),
        Settings {
            clip: element("IsMulticam", "true") + &element("SelectedTrackIndex", "2"),
            picture: format!(
                "<FrameHold>4</FrameHold><FrameHoldStart>{}</FrameHoldStart><ScaleToFramePolicy>1</ScaleToFramePolicy>",
                ticks(3.0)
            ),
            item: element("IsMuted", "true"),
            ..Settings::default()
        },
    );
    assert_eq!((clip.hold, clip.camera), (Some(3.0), Some(2)));
    assert!(clip.fitted && !clip.enabled);
}

#[test]
fn a_varying_speed_has_its_ramps() {
    let mut file = File::default();
    let keys = file.add(
        "TimeComponentParam",
        element(
            "Keyframes",
            format!("{},1,6;{},2,7;{},4,8;", ticks(0.0), ticks(1.0), ticks(2.0)),
        ),
    );
    let remapping = file.add("TimeRemapping", link("Keyframes", keys));
    let clip = one(
        &mut file,
        Settings {
            clip: link("TimeRemapping", remapping),
            ..Settings::default()
        },
    );
    let keys: Vec<_> = clip
        .remap
        .iter()
        .map(|key| (key.time, key.source, key.ramp))
        .collect();
    assert_eq!(
        keys,
        [
            (0.0, 1.0, Ramp::None),
            (1.0, 2.0, Ramp::Start),
            (2.0, 4.0, Ramp::End)
        ]
    );
}

#[rstest]
#[case::number(2, "1.5", Value::Number(1.5))]
#[case::switch(4, "true", Value::Switch(true))]
#[case::choice(7, "3", Value::Choice(3))]
#[case::point(6, "0.25:0.75", Value::Point([0.25, 0.75]))]
#[case::color(5, "", Value::Color(Color { r: 1.0, g: 1.0, b: 0.0, a: 1.0 }))]
fn a_value_reads_by_its_control(#[case] control: u32, #[case] text: &str, #[case] value: Value) {
    let text = match control {
        // Alpha, red, green, blue, 16 bits each.
        5 => u64::from_be_bytes([255, 0, 255, 0, 255, 0, 0, 0]).to_string(),
        _ => text.to_owned(),
    };
    assert_eq!(
        param(|file| file.still(1, control, &text)).value,
        Stream::Still(value)
    );
}

#[rstest]
#[case::switch("VideoComponentParam", SWITCHES, "", "true", Value::Switch(true))]
#[case::whole("VideoComponentParam", WHOLES, "", "2", Value::Number(2.0))]
#[case::menu(
    "VideoComponentParam",
    WHOLES,
    "<DiscontinuousInterpolate>true</DiscontinuousInterpolate>",
    "2",
    Value::Choice(2)
)]
#[case::point("PointComponentParam", "any", "", "0:1", Value::Point([0.0, 1.0]))]
fn a_newer_file_says_a_control_by_its_class(
    #[case] tag: &str,
    #[case] class: &str,
    #[case] more: &str,
    #[case] text: &str,
    #[case] value: Value,
) {
    let read = param(|file| {
        file.classed(
            tag,
            class,
            format!(
                "<ParameterID>1</ParameterID>{more}<StartKeyframe>0,{text},0,0,0,0,0,0</StartKeyframe>"
            ),
        )
    });
    assert_eq!(read.value, Stream::Still(value));
}

#[test]
fn keys_have_their_time_side_and_eases() {
    let read = param(|file| {
        file.keyed(
            1,
            2,
            &[
                format!("{},10,5,0,1.5,0.2,-3,0.4", ticks(1.0)),
                format!("{},20,4,0,0,0,0,0", ticks(2.0)),
            ],
        )
    });
    let Stream::Keyed(keys) = read.value else {
        panic!("keys");
    };
    assert_eq!((keys[0].time, &keys[0].value), (1.0, &Value::Number(10.0)));
    assert_eq!((keys[0].mode, keys[1].mode), (Mode::Bezier, Mode::Hold));
    assert_eq!((keys[0].arrive, keys[0].leave), ([1.5, 0.2], [-3.0, 0.4]));
}

#[test]
fn a_point_uses_its_handles_only_where_its_path_bends() {
    let key = |bends: u32| {
        format!(
            "{},0.5:0.5,5,0,0,0,0,0,{bends},0,-0.1,0,0.1,0",
            ticks(f64::from(bends))
        )
    };
    let read = param(|file| file.keyed(1, 6, &[key(0), key(1)]));
    let Stream::Keyed(keys) = read.value else {
        panic!("keys");
    };
    assert_eq!(keys[0].handles, None);
    assert_eq!(keys[1].handles, Some([[-0.1, 0.0], [0.1, 0.0]]));
}

#[test]
fn a_parameter_that_does_not_vary_has_no_keys() {
    let read = param(|file| {
        file.param(
            1,
            2,
            &format!(
                "<IsTimeVarying>false</IsTimeVarying><StartKeyframe>0,7,0,0,0,0,0,0</StartKeyframe><Keyframes>{},1,0,0,0,0,0,0;</Keyframes>",
                ticks(1.0)
            ),
        )
    });
    assert_eq!(read.value, Stream::Still(Value::Number(7.0)));
}

#[test]
fn keys_at_one_time_leave_the_last() {
    let read = param(|file| {
        file.keyed(
            1,
            2,
            &[
                "5,1,0,0,0,0,0,0".into(),
                "0,3,0,0,0,0,0,0".into(),
                "5,2,0,0,0,0,0,0".into(),
            ],
        )
    });
    let Stream::Keyed(keys) = read.value else {
        panic!("keys");
    };
    let values: Vec<_> = keys.iter().map(|key| key.value.clone()).collect();
    assert_eq!(values, [Value::Number(3.0), Value::Number(2.0)]);
    assert_eq!(keys[1].time, 5.0 / TICKS);
}

#[test]
fn a_value_named_by_its_hash_is_the_one_written_out() {
    let mut file = File::default();
    let blob = packed(&spelled(crate::prproj::test_support::TEXT));
    let first = file.add(
        "ArbVideoComponentParam",
        format!(
            "<ParameterID>1</ParameterID><StartKeyframeValue BinaryHash=\"h\">{blob}</StartKeyframeValue>"
        ),
    );
    let second = file.add(
        "ArbVideoComponentParam",
        "<ParameterID>1</ParameterID><StartKeyframeValue BinaryHash=\"h\"/>",
    );
    let texts = [first, second].map(|param| file.component("EX.ADBE Text", &[param]));
    let clip = one(
        &mut file,
        Settings {
            components: texts.to_vec(),
            ..Settings::default()
        },
    );
    let [a, b] = clip.components.as_slice() else {
        panic!("two texts");
    };
    assert!(matches!(a.params[0].value, Stream::Still(Value::Text(_))));
    assert_eq!(a.params[0].value, b.params[0].value);
}

#[rstest]
#[case::a_choice("3", Value::Choice(3))]
#[case::a_number("-1.", Value::Number(-1.0))]
#[case::a_switch("false", Value::Number(0.0))]
fn a_control_no_panel_shows_holds_what_it_says(#[case] text: &str, #[case] value: Value) {
    let read = param(|file| file.still(121, 10, text));
    assert_eq!(read.value, Stream::Still(value));
}

#[test]
fn data_of_an_effects_own_is_kept_by_its_length() {
    let read = param(|file| file.blob(1, &[1, 2, 3, 4, 5]));
    assert_eq!(read.value, Stream::Still(Value::Data(5)));
}

#[test]
fn a_component_is_named_without_its_host_and_may_be_off() {
    let mut file = File::default();
    let on = file.component("EX.ADBE Invert", &[]);
    let off = file.component_with(
        "PR.ADBE Levels",
        &[],
        "<Bypass>true</Bypass><InstanceName>Mine</InstanceName>",
        &[],
    );
    let clip = one(
        &mut file,
        Settings {
            components: vec![on, off],
            ..Settings::default()
        },
    );
    let read: Vec<_> = clip
        .components
        .iter()
        .map(|c| (c.match_name.as_str(), c.name.as_deref(), c.enabled))
        .collect();
    assert_eq!(
        read,
        [
            ("ADBE Invert", None, true),
            ("ADBE Levels", Some("Mine"), false)
        ]
    );
}

#[test]
fn a_graphic_groups_its_parts() {
    let mut file = File::default();
    let numbered = |file: &mut File, name: &str, id: u32| {
        file.component_with(name, &[], &element("ID", id.to_string()), &[])
    };
    let group = numbered(&mut file, "EX.ADBE Graphic SubGroup", 4);
    let shape = numbered(&mut file, "EX.ADBE Shape", 5);
    let pin = file.add(
        "PinVectorItem",
        element("ChildPinID", "5") + &element("ParentPinID", "4"),
    );
    let map = file.add(
        "ComponentGroupMap",
        element("PinVector", link("PinVectorItem", pin)),
    );
    let clip = one(
        &mut file,
        Settings {
            components: vec![group, shape],
            chain: link("ComponentGroupMap", map),
            ..Settings::default()
        },
    );
    let groups: Vec<_> = clip.components.iter().map(|c| c.group).collect();
    assert_eq!(groups, [None, Some(4)]);
}

#[test]
fn a_transition_has_its_span_and_may_run_in_part_or_backwards() {
    let mut file = File::default();
    let part = file.transition(
        "EX.ADBE Cross Dissolve New",
        [1.0, 2.0],
        "<StartPercent>0.25</StartPercent>",
    );
    let back = file.transition(
        "EX.ADBE Dip To Black",
        [3.0, 4.0],
        "<Reverse>true</Reverse>",
    );
    let track = file.track(1, &[], &[back, part], "<IsMuted>true</IsMuted>");
    file.sequence("main", "Main", [20, 10], &[track], &[]);
    let project = file.read();
    let track = &project.sequences[0].video[0];
    assert!(track.muted);
    let read: Vec<_> = track
        .transitions
        .iter()
        .map(|t| (t.match_name.as_str(), t.start, t.end, t.progress))
        .collect();
    assert_eq!(
        read,
        [
            ("ADBE Cross Dissolve New", 1.0, 2.0, [0.25, 1.0]),
            ("ADBE Dip To Black", 3.0, 4.0, [1.0, 0.0]),
        ]
    );
}

#[test]
fn a_picture_the_tool_makes_is_told_by_its_code() {
    let mut file = File::default();
    let bars = u32::from_be_bytes(*b"BARS").to_string();
    let sources = [
        file.graphic([10, 10]),
        file.media(&u32::from_be_bytes(*b"BLAK").to_string(), [10, 10], 1.0),
        file.media(&bars, [10, 10], 1.0),
        file.media("7", [10, 10], 1.0),
    ];
    let clips: Vec<u32> = sources
        .iter()
        .enumerate()
        .map(|(i, source)| {
            let i = i as f64;
            file.clip("x", *source, [i, i + 1.0], Settings::default())
        })
        .collect();
    file.main(&clips);
    let project = file.read();
    let kinds: Vec<_> = project.sequences[0].video[0]
        .clips
        .iter()
        .map(|clip| match &clip.source {
            Source::Media(id) => project.media[id].kind.clone(),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(
        kinds,
        [
            MediaKind::Graphic,
            MediaKind::Matte { color: BLACK },
            MediaKind::Generated {
                code: "BARS".into()
            },
            MediaKind::File { path: "7".into() },
        ]
    );
}

#[test]
fn a_level_of_sound_left_out_is_at_the_top_of_its_scale() {
    let mut file = File::default();
    let first = file.add("AudioComponentParam", element("Name", "Mute"));
    let level = file.add("AudioComponentParam", element("Name", "Level"));
    let volume = file.add(
        "AudioFilterComponent",
        format!(
            "<FilterMatchName>Internal Volume Mono</FilterMatchName><AudioComponent><Component><Params>{}{}</Params></Component></AudioComponent>",
            format_args!("<Param Index=\"0\" ObjectRef=\"{first}\"/>"),
            format_args!("<Param Index=\"1\" ObjectRef=\"{level}\"/>"),
        ),
    );
    let clip = one(
        &mut file,
        Settings {
            components: vec![volume],
            ..Settings::default()
        },
    );
    let read: Vec<_> = clip.components[0]
        .params
        .iter()
        .map(|p| (p.id, p.value.clone()))
        .collect();
    assert_eq!(
        read,
        [
            (0, Stream::Still(Value::Number(0.0))),
            (1, Stream::Still(Value::Number(1.0)))
        ]
    );
}
