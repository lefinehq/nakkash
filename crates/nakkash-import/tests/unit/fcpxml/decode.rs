//! Unit tests for `src/fcpxml/decode.rs`: which element holds what, and
//! what one that is left out stands for.

use pretty_assertions::assert_eq;
use rstest::rstest;

use super::*;
use crate::fcpxml::test_support::{File, compound};

/// The one clip on the spine of a project, and what was not followed.
fn one(clip: &str) -> (Clip, Vec<String>) {
    let project = File::of(clip).read();
    let whats = project.problems.iter().map(|p| p.what.clone()).collect();
    (project.sequences[0].angles[0].spine.clips[0].clone(), whats)
}

/// A clip of the file `a` with `inside`.
fn with(inside: &str) -> (Clip, Vec<String>) {
    one(&format!(
        "<asset-clip ref=\"a\" offset=\"0s\" duration=\"2s\">{inside}</asset-clip>"
    ))
}

#[test]
fn an_asset_is_the_original_file_with_what_its_format_says() {
    let project = File::default().read();
    let a = &project.assets["a"];
    assert_eq!(a.path.as_deref(), Some("/shoot/a b.mov"));
    assert_eq!((a.size, a.frame_rate, a.sound), ([200, 100], 25.0, true));
    let still = &project.assets["still"];
    assert_eq!((still.frame_rate, still.duration), (0.0, 0.0));
    let sound = &project.assets["s"];
    assert_eq!((sound.picture, sound.sound), (false, true));
    assert_eq!(project.assets["b"].path.as_deref(), Some("/shoot/b.mov"));
}

#[test]
fn a_clip_without_an_offset_follows_the_one_before() {
    let project = File::of(
        "<gap duration=\"2s\"/><asset-clip ref=\"a\" duration=\"3s\"/><asset-clip ref=\"b\"/>",
    )
    .read();
    let clips = &project.sequences[0].angles[0].spine.clips;
    let times: Vec<_> = clips.iter().map(|c| (c.offset, c.duration)).collect();
    // One without a length is as long as its file.
    assert_eq!(times, [(0.0, 2.0), (2.0, 3.0), (5.0, 10.0)]);
}

#[test]
fn a_clip_whose_time_does_not_read_is_left_out_by_name() {
    let project = File::of(
        "<asset-clip ref=\"a\" name=\"Bad\" offset=\"{{x}}/25s\" duration=\"1s\"/>\
         <title ref=\"title\" name=\"Endless\"/>",
    )
    .read();
    assert!(project.sequences[0].angles[0].spine.clips.is_empty());
    let found: Vec<_> = project
        .problems
        .iter()
        .map(|p| (p.at.as_str(), p.what.as_str()))
        .collect();
    assert_eq!(
        found,
        [
            (
                "Main/Bad",
                "a time that does not read, `{{x}}/25s` (left out)"
            ),
            (
                "Main/Endless",
                "no length, and nothing that tells it (left out)"
            ),
        ]
    );
    assert_eq!(project.problems[0].sequence.as_deref(), Some("project 1"));
}

#[test]
fn a_source_the_file_lacks_is_named() {
    let (clip, whats) = one("<video ref=\"r99\" offset=\"0s\" duration=\"1s\"/>");
    assert_eq!(clip.content, Content::Missing { id: "r99".into() });
    assert_eq!(whats, ["a source the file does not hold, `r99` (left out)"]);
}

#[rstest]
#[case::all("", (true, true))]
#[case::picture("srcEnable=\"video\"", (true, false))]
#[case::sound("srcEnable=\"audio\"", (false, true))]
fn a_clip_plays_what_it_says(#[case] attribute: &str, #[case] plays: (bool, bool)) {
    let (clip, _) = one(&format!(
        "<asset-clip ref=\"a\" duration=\"1s\" {attribute}/>"
    ));
    assert_eq!((clip.picture, clip.sound), plays);
}

#[rstest]
#[case::nothing("", KeyEase::Smooth)]
#[case::linear("curve=\"linear\"", KeyEase::Linear)]
#[case::smooth("curve=\"smooth\"", KeyEase::Smooth)]
#[case::eased("interp=\"ease\"", KeyEase::Both)]
#[case::into("interp=\"easeIn\"", KeyEase::In)]
#[case::held("interp=\"hold\"", KeyEase::Hold)]
fn a_key_of_a_scale_eases_as_it_says(#[case] attribute: &str, #[case] ease: KeyEase) {
    let (clip, _) = with(&format!(
        "<adjust-transform><param name=\"scale\"><keyframeAnimation>\
         <keyframe time=\"0s\" value=\"2 1\" {attribute}/></keyframeAnimation></param></adjust-transform>"
    ));
    let scale = clip.transform.expect("a transform").scale;
    assert_eq!(
        scale,
        Stream::Keyed(vec![Key {
            time: 0.0,
            value: [2.0, 1.0],
            ease,
            bends: false,
        }])
    );
}

#[test]
fn a_point_moves_evenly_along_a_path_that_bends() {
    let (clip, _) = with(
        "<adjust-transform><param name=\"position\"><keyframeAnimation>\
         <keyframe time=\"2s\" value=\"10 0\" curve=\"linear\"/><keyframe time=\"1s\" value=\"0 5\"/>\
         </keyframeAnimation></param></adjust-transform>",
    );
    let Stream::Keyed(keys) = clip.transform.expect("a transform").position else {
        panic!("keys");
    };
    let found: Vec<_> = keys.iter().map(|k| (k.time, k.ease, k.bends)).collect();
    assert_eq!(
        found,
        [(1.0, KeyEase::Linear, true), (2.0, KeyEase::Linear, false)]
    );
}

#[test]
fn a_curve_the_format_does_not_have_is_named_once() {
    let key = "<keyframe time=\"0s\" value=\"1\" interp=\"bounce\"/>";
    let (_, whats) = with(&format!(
        "<adjust-blend><param name=\"amount\"><keyframeAnimation>{key}{key}</keyframeAnimation></param></adjust-blend>"
    ));
    assert_eq!(
        whats,
        ["keys that move by a curve the format does not have, `bounce` (straight)"]
    );
}

#[test]
fn a_level_comes_in_and_goes_out() {
    let (clip, _) = with(
        "<adjust-volume amount=\"-3dB\"><param name=\"amount\"><fadeIn duration=\"1s\"/>\
         <fadeOut type=\"easeInOut\" duration=\"2s\"/></param></adjust-volume>",
    );
    let volume = clip.volume.expect("a volume");
    assert_eq!(volume.value, Stream::Still(-3.0));
    let fade = |duration, shape| Some(Fade { duration, shape });
    assert_eq!(volume.fade_in, fade(1.0, Shape::EaseIn));
    assert_eq!(volume.fade_out, fade(2.0, Shape::EaseInOut));
}

#[rstest]
#[case::trim(
    "<adjust-crop mode=\"trim\"><trim-rect left=\"5\"/></adjust-crop>",
    Some(Crop::Trim(Sides { left: 5.0, ..Sides::default() }))
)]
#[case::pan(
    "<adjust-crop mode=\"pan\"><pan-rect/><pan-rect top=\"2\"/></adjust-crop>",
    Some(Crop::Pan([Sides::default(), Sides { top: 2.0, ..Sides::default() }]))
)]
#[case::switched_off(
    "<adjust-crop mode=\"trim\" enabled=\"0\"><trim-rect left=\"5\"/></adjust-crop>",
    None
)]
#[case::of_another_kind(
    "<adjust-crop mode=\"pan\"><trim-rect left=\"5\"/></adjust-crop>",
    None
)]
fn a_crop_is_of_its_kind(#[case] crop: &str, #[case] made: Option<Crop>) {
    assert_eq!(with(crop).0.crop, made);
}

#[test]
fn a_setting_that_does_not_read_is_named() {
    let (clip, whats) = with("<adjust-transform position=\"ten five\"/>");
    assert_eq!(clip.transform, None);
    assert_eq!(
        whats,
        ["a `adjust-transform` that does not read (left out)"]
    );
}

#[rstest]
#[case::unknown("<adjust-something amount=\"1\"/>", &["adjust-something"])]
#[case::switched_off("<adjust-stabilization enabled=\"0\"/>", &[])]
#[case::no_conversion("<adjust-colorConform conformType=\"conformNone\"/>", &[])]
#[case::channels_as_they_are("<audio-channel-source srcCh=\"1, 2\"/>", &[])]
#[case::one_of_two_channels_off(
    "<audio-channel-source srcCh=\"1\"/><audio-channel-source srcCh=\"1\" active=\"0\"/>",
    &["audio-channel-source"]
)]
#[case::another_channel("<audio-channel-source srcCh=\"2\"/>", &["audio-channel-source"])]
#[case::a_change_of_the_only_channel(
    "<audio-channel-source srcCh=\"1, 2\"><adjust-humReduction frequency=\"60\"/></audio-channel-source>",
    &["adjust-humReduction"]
)]
#[case::two_levels(
    "<adjust-volume amount=\"3dB\"/><audio-role-source><adjust-volume amount=\"1dB\"/></audio-role-source>",
    &["adjust-volume"]
)]
#[case::centred("<adjust-panner mode=\"1\" amount=\"0\"/>", &[])]
fn a_setting_that_changes_something_is_kept_by_name(#[case] inside: &str, #[case] kept: &[&str]) {
    assert_eq!(with(inside).0.settings, kept);
}

#[test]
fn a_change_of_the_only_sound_is_one_of_the_clip() {
    let clip = with(
        "<audio-channel-source srcCh=\"1, 2\"><adjust-volume amount=\"-6dB\"/>\
         <filter-audio ref=\"blur\"/></audio-channel-source>",
    )
    .0;
    assert_eq!(
        clip.volume.map(|level| level.value),
        Some(Stream::Still(-6.0))
    );
    assert_eq!(clip.filters[0].name, "blur", "by its id, having no name");
    assert!(clip.sound);
    assert!(
        !with("<audio-role-source role=\"dialogue\" active=\"0\"/>")
            .0
            .sound
    );
}

#[test]
fn a_sound_as_long_as_its_clip_is_not_cut_apart() {
    let heard = |attributes: &str| {
        let spine = format!(
            "<asset-clip ref=\"a\" offset=\"0s\" start=\"1s\" duration=\"2s\" {attributes}/>"
        );
        File::of(spine).read().sequences[0].angles[0].spine.clips[0].heard
    };
    assert_eq!(heard("audioStart=\"1s\" audioDuration=\"2s\""), None);
    assert_eq!(heard("audioDuration=\"3s\""), Some([1.0, 3.0]));
}

#[test]
fn what_only_organises_is_counted() {
    let project = File::of(
        "<asset-clip ref=\"a\" duration=\"1s\"><note>x</note><keyword start=\"0s\" value=\"y\"/>\
         <keyword start=\"0s\" value=\"z\"/></asset-clip>",
    )
    .read();
    assert!(project.problems.is_empty(), "{:?}", project.problems);
    let counted: Vec<_> = project
        .skipped
        .iter()
        .map(|(name, count)| (name.as_str(), *count))
        .collect();
    assert_eq!(counted, [("keyword", 2), ("note", 1)]);
}

#[test]
fn an_audition_is_its_first_take_where_the_audition_is() {
    let (clip, whats) = one(
        "<audition offset=\"4s\" lane=\"2\"><asset-clip ref=\"b\" name=\"Take 1\" offset=\"9s\" duration=\"1s\"/>\
         <asset-clip ref=\"a\" name=\"Take 2\" duration=\"3s\"/></audition>",
    );
    assert_eq!(
        (clip.name.as_str(), clip.offset, clip.lane),
        ("Take 1", 4.0, 2)
    );
    assert_eq!(
        whats,
        ["the other takes of an audition, 1 (the chosen one is used)"]
    );
}

#[test]
fn what_hangs_on_a_joined_clip_is_told_from_what_is_in_it() {
    let (clip, _) = one(
        "<clip start=\"5s\" duration=\"2s\"><video ref=\"a\" offset=\"0s\" duration=\"10s\"/>\
         <video ref=\"b\" lane=\"1\" offset=\"5s\" duration=\"1s\"/></clip>",
    );
    let names = |clips: &[Clip]| clips.iter().map(|c| c.name.clone()).collect::<Vec<_>>();
    let Content::Joined { clips } = &clip.content else {
        panic!("joined clips");
    };
    assert_eq!(
        (names(clips), names(&clip.connected)),
        (vec!["a".into()], vec!["b".into()])
    );
}

#[test]
fn a_synchronised_clip_holds_what_lasts_as_long_as_it() {
    let (clip, _) = one(
        "<sync-clip duration=\"4s\"><asset-clip ref=\"a\" offset=\"0s\" duration=\"4s\"/>\
         <asset-clip ref=\"s\" lane=\"-1\" offset=\"0s\" duration=\"9s\"/>\
         <asset-clip ref=\"b\" lane=\"1\" offset=\"1s\" duration=\"1s\"/>\
         <title ref=\"title\" name=\"t\" lane=\"2\" offset=\"0s\" duration=\"4s\"/></sync-clip>",
    );
    let names = |clips: &[Clip]| clips.iter().map(|c| c.name.clone()).collect::<Vec<_>>();
    let Content::Joined { clips } = &clip.content else {
        panic!("joined clips");
    };
    assert_eq!(names(clips), ["a", "s"]);
    assert_eq!(names(&clip.connected), ["b", "t"]);
}

#[test]
fn a_style_is_the_one_named_with_what_the_run_states() {
    let (clip, _) = one(
        "<title ref=\"title\" duration=\"1s\"><text>\n  <text-style ref=\"x\" italic=\"1\">One</text-style>\n  \
         <text-style ref=\"y\"> two</text-style></text>\
         <text-style-def id=\"x\"><text-style font=\"Futura\" fontSize=\"20\" underline=\"1\"/></text-style-def></title>",
    );
    let Content::Title { texts, .. } = clip.content else {
        panic!("a title");
    };
    let runs: Vec<_> = texts[0]
        .runs
        .iter()
        .map(|run| {
            let style = &run.style;
            (
                run.text.as_str(),
                style.font.as_deref(),
                style.italic,
                style.other.len(),
            )
        })
        .collect();
    assert_eq!(
        runs,
        [
            ("One", Some("Futura"), Some(true), 1),
            (" two", None, None, 0)
        ]
    );
}

#[test]
fn a_compound_clip_is_a_sequence_and_tells_the_length_of_one_that_does_not() {
    let project = File::of("<ref-clip ref=\"inner\" offset=\"0s\"/>")
        .with(compound("inner", "Inner", "<gap duration=\"4s\"/>"))
        .read();
    let kinds: Vec<_> = project
        .sequences
        .iter()
        .map(|sequence| (sequence.name.as_str(), sequence.kind))
        .collect();
    assert_eq!(
        kinds,
        [
            ("Main", SequenceKind::Project),
            ("Inner", SequenceKind::Compound)
        ]
    );
    assert_eq!(project.sequences[0].angles[0].spine.clips[0].duration, 4.0);
}

#[rstest]
#[case::by_its_name("<conform-rate srcFrameRate=\"29.97\"/>", Some(30_000.0 / 1001.0))]
#[case::whole("<conform-rate srcFrameRate=\"25\"/>", Some(25.0))]
#[case::at_its_own_speed("<conform-rate scaleEnabled=\"0\" srcFrameRate=\"25\"/>", None)]
#[case::of_no_rate("<conform-rate/>", None)]
fn a_source_may_play_frame_for_frame(#[case] rate: &str, #[case] conformed: Option<f64>) {
    assert_eq!(with(rate).0.conformed, conformed);
}
