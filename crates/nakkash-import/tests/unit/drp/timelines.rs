//! Unit tests for `src/drp/timelines.rs`, on projects written by hand.

use nakkash_format::Kind;
use pretty_assertions::assert_eq;
use proptest::prelude::*;
use rstest::rstest;

use super::super::test_support::{
    clip, digits, file, film, holds, reals, sequence, set, shows, sound, timeline, track,
    transition,
};
use super::super::{Project, read};
use super::*;

/// The project whose one timeline has the clips `items` on one track.
fn one(items: &[String]) -> Project {
    read(&film(
        &[
            timeline("Film", 5.0),
            file("a", [200, 100], 50, 10.0, false),
        ],
        &[track("Film", 0, items, "")],
    ))
    .expect("reads")
}

/// The one clip of `project`.
fn only(project: &Project) -> &Placed {
    &project.timelines[0].tracks[0].clips[0]
}

#[test]
fn a_timeline_has_its_frame_its_tracks_and_their_clips() {
    let project = read(&film(
        &[
            timeline("Film", 5.0),
            file("a.mov", [400, 200], 50, 25.0, true),
            file("still.png", [40, 20], 1, 24.0, false),
            sound("b.wav", 3),
        ],
        &[
            track(
                "Film",
                0,
                &[
                    clip("a.mov", [36_000, 20, 5], ""),
                    transition("Cross Dissolve", [36_015, 10]),
                ],
                "<UserDefinedName>Base</UserDefinedName><Flags>4</Flags>",
            ),
            track(
                "Film",
                1,
                &[clip(
                    "b.wav",
                    [36_000, 30, 0],
                    "<MediaTrackIdx>1</MediaTrackIdx>",
                )],
                "",
            ),
            track("Film", 2, &[], ""),
        ],
    ))
    .expect("reads");
    assert_eq!(project.problems, []);
    let film = &project.timelines[0];
    assert_eq!((film.id.as_str(), film.name.as_str()), ("Film", "Film"));
    assert_eq!(film.kind, TimelineKind::Timeline);
    assert_eq!((film.size, film.frame_rate), ([200, 100], 10.0));
    assert_eq!((film.start, film.duration), (36_000.0, 50.0));
    let kinds: Vec<TrackKind> = film.tracks.iter().map(|track| track.kind).collect();
    assert_eq!(
        kinds,
        [TrackKind::Video, TrackKind::Audio, TrackKind::Other]
    );
    let base = &film.tracks[0];
    assert_eq!((base.name.as_deref(), base.switches), (Some("Base"), 4));
    let placed = &base.clips[0];
    assert_eq!(
        (placed.start, placed.duration, placed.from),
        (36_000.0, 20.0, 5.0)
    );
    assert_eq!(placed.media.as_deref(), Some("a.mov"));
    assert_eq!(placed.settings, Settings::default());
    assert_eq!(base.transitions[0].name, "Cross Dissolve");
    assert_eq!(film.tracks[1].clips[0].channel, 1);
    let media = &project.media["a.mov"];
    assert_eq!(media.path.as_deref(), Some("/media/a.mov"));
    assert_eq!((media.size, media.duration), ([400, 200], 2.0));
    assert!(media.picture && media.sound);
    // One frame stands still.
    assert_eq!(project.media["still.png"].duration, 0.0);
    let sound = &project.media["b.wav"];
    assert_eq!((sound.duration, sound.picture), (3.0, false));
}

#[test]
fn what_is_shown_as_a_clip_says_which_it_is() {
    let of = |tag: &str, id: &str| sequence(tag, id, [200, 100], 10.0, [0.0, 1.0]);
    let project = read(&film(
        &[
            of("Sm2MpCompoundClip", "group"),
            of("Sm2MpMulticamClip", "cameras"),
        ],
        &[
            track(
                "cameras",
                0,
                &[clip("x", [0, 10, 0], "")],
                &holds("Camera 1"),
            ),
            track(
                "group",
                0,
                &[clip("cameras", [0, 10, 0], &shows("Camera 1"))],
                "",
            ),
        ],
    ))
    .expect("reads");
    let [group, cameras] = project.timelines.as_slice() else {
        panic!("{:?}", project.timelines);
    };
    assert_eq!(group.kind, TimelineKind::Compound);
    assert_eq!(cameras.kind, TimelineKind::Multicam);
    assert_eq!(cameras.tracks[0].angle.as_deref(), Some("Camera 1"));
    assert_eq!(group.tracks[0].clips[0].angle.as_deref(), Some("Camera 1"));
}

#[rstest]
#[case("12", Some(12.0))]
#[case("-121", Some(-121.0))]
#[case("45|000000000000e03f", Some(45.5))]
#[case("45|00", None)]
#[case("45|zz00000000000000", None)]
#[case("4.5", None)]
#[case("", None)]
#[case("1|000000000000f07f", None)]
fn frames_are_whole_or_have_a_rest(#[case] text: &str, #[case] read: Option<f64>) {
    assert_eq!(frames(text), read);
}

#[rstest]
#[case::no_number("<Start>soon</Start>", "soon")]
#[case::too_far("<Start>99999999999</Start>", "99999999999")]
fn a_clip_whose_place_does_not_read_is_an_error(#[case] start: &str, #[case] shown: &str) {
    let item = format!("<Element><Sm2TiVideoClip><Name>a</Name>{start}</Sm2TiVideoClip></Element>");
    let error = read(&film(
        &[timeline("Film", 5.0)],
        &[track("Film", 0, &[item], "")],
    ))
    .expect_err("damaged");
    assert_eq!(error.kind, Kind::Invalid);
    assert_eq!(
        error.message,
        format!(
            "`SeqContainer/one.xml` in the project: the clip `a`: `Start` is no number of frames: `{shown}`"
        )
    );
}

#[test]
fn what_does_not_read_is_named_and_the_usual_stands() {
    let odd = "<EffectFiltersBA>00000009</EffectFiltersBA><MediaTimemapBA>zz</MediaTimemapBA>";
    let bare = "<Sm2MpTimelineClip DbId=\"Film\"><Name>Film</Name><Sequence><Sm2Sequence DbId=\"Film-tracks\">\
                <FrameRate>00</FrameRate></Sm2Sequence></Sequence></Sm2MpTimelineClip>";
    let unsized_file = "<Sm2MpVideoClip DbId=\"a\"><Name>a</Name><Video><BtVideoInfo><Clip>00</Clip></BtVideoInfo></Video></Sm2MpVideoClip>";
    let hidden = format!(
        "<Sm2TiTrack><Sequence>Film-tracks</Sequence><LayersVec>{}</LayersVec></Sm2TiTrack>",
        track("Film", 0, &[clip("a", [0, 1, 0], "")], "")
    );
    let project = read(&film(
        &[bare.to_owned(), unsized_file.to_owned()],
        &[
            track("Film", 0, &[clip("a", [0, 10, 0], odd)], ""),
            hidden,
            track("gone", 0, &[clip("a", [0, 10, 0], "")], ""),
        ],
    ))
    .expect("reads");
    let told: Vec<String> = project
        .problems
        .iter()
        .map(|p| {
            format!(
                "{:?} {}: {}",
                p.timeline.as_deref().unwrap_or("-"),
                p.at,
                p.what
            )
        })
        .collect();
    assert_eq!(
        told,
        [
            "\"Film\" Film: its frame rate (does not read)",
            "\"Film\" Film: the size of its frame (does not read)",
            "\"Film\" Film: when it starts and how long it lasts (does not read)",
            "\"-\" a: the size of a file, which does not read (it fills the frame)",
            "\"Film\" a: what is changed of it, which does not read: format 9 is not known",
            "\"Film\" tracks: 1 clips in further layers of a track (left out)",
            "\"-\" project: 1 clips of a timeline the project does not describe (left out)",
        ]
    );
    assert_eq!(only(&project).settings, Settings::default());
    assert_eq!(only(&project).speed, Speed::Own);
}

#[test]
fn settings_are_those_of_the_clip() {
    use super::super::test_support::Set;
    let project = one(&[clip(
        "a",
        [36_000, 10, 0],
        &set(&[(4, &[(40, Set::Real(0.5))])]),
    )]);
    assert_eq!(only(&project).settings.position, [0.5, 0.0]);
}

/// The bytes that say when of its source a clip shows, as versions keep it.
fn map(numbers: &[f64], later: bool) -> Vec<u8> {
    match later {
        true => {
            let numbers = numbers.iter().flat_map(|n| n.to_be_bytes());
            [2].into_iter().chain(numbers).collect()
        }
        false => {
            let numbers = numbers.iter().flat_map(|n| n.to_le_bytes());
            [0, 0, 0, 0, 0, 0, 0, 1]
                .into_iter()
                .chain(numbers)
                .collect()
        }
    }
}

#[rstest]
#[case::its_length_alone(&[4.0], Speed::Own)]
#[case::a_line_as_fast(&[4.0, 0.0, 4.0, 1.0, 5.0], Speed::Own)]
#[case::within_a_frame(&[4.0, 0.0, 4.0, 0.0, 4.04], Speed::Own)]
#[case::twice(&[8.0, 0.0, 4.0, 0.0, 8.0], Speed::Along(vec![[0.0, 0.0], [4.0, 8.0]]))]
#[case::backwards(&[4.0, 0.0, 4.0, 4.0, 0.0], Speed::Along(vec![[0.0, 4.0], [4.0, 0.0]]))]
#[case::no_time_at_all(&[4.0, 2.0, 2.0, 0.0, 4.0], Speed::Curve)]
#[case::more_points(&[4.0, 1.0], Speed::Curve)]
fn a_speed_is_how_far_a_line_goes(#[case] numbers: &[f64], #[case] read: Speed) {
    for later in [true, false] {
        assert_eq!(speed(&map(numbers, later), Some(24.0)), read, "{later}");
    }
}

#[test]
fn a_speed_kept_in_a_table_is_its_points() {
    use super::super::test_support::{Value, message};
    use super::super::tests::{Entry, table};
    let points = |points: &[&[(u64, f64)]]| {
        let point = |sides: &&[(u64, f64)]| {
            let sides: Vec<(u64, Value)> = sides
                .iter()
                .map(|(side, seconds)| (*side, Value::Real(*seconds)))
                .collect();
            (1, Value::Bytes(message(&sides)))
        };
        let points: Vec<(u64, Value)> = points.iter().map(point).collect();
        let kept = [&[0x80][..], &message(&points)].concat();
        speed(&table(&[("KeyframesBA", Entry::Bytes(&kept))]), Some(24.0))
    };
    // A side that is not there is at 0.
    assert_eq!(
        points(&[&[], &[(1, 2.0), (2, 1.0)], &[(1, 3.0), (2, 4.0)]]),
        Speed::Along(vec![[0.0, 0.0], [2.0, 1.0], [3.0, 4.0]])
    );
    // What is more than two sides is no straight line.
    assert_eq!(points(&[&[], &[(1, 2.0), (3, 1.0)]]), Speed::Curve);
    assert_eq!(points(&[&[(1, 2.0)], &[(1, 1.0)]]), Speed::Curve);
    assert_eq!(points(&[&[]]), Speed::Curve);
}

#[test]
fn a_speed_in_another_form_is_a_curve() {
    assert_eq!(speed(&[], None), Speed::Own);
    assert_eq!(speed(&[0, 0, 0, 1, 0, 0, 0, 0], None), Speed::Curve);
    assert_eq!(speed(&[2, 1, 2], None), Speed::Curve);
}

#[test]
fn a_folder_is_joined_as_it_is_written() {
    use super::super::test_support::{Value, message};
    let path = |folder: &str, name: &str| {
        path(&message(&[
            (1, Value::Bytes(folder.as_bytes().to_vec())),
            (2, Value::Bytes(name.as_bytes().to_vec())),
        ]))
    };
    assert_eq!(path("/a/b", "c.mov").as_deref(), Some("/a/b/c.mov"));
    assert_eq!(path("/a/b/", "c.mov").as_deref(), Some("/a/b/c.mov"));
    assert_eq!(path("D:\\a", "c.mov").as_deref(), Some("D:\\a\\c.mov"));
    assert_eq!(path("", "c.mov").as_deref(), Some("c.mov"));
    assert_eq!(path("/a", ""), None);
}

#[test]
fn a_project_unpacks_no_further_than_its_bound() {
    let mut reader = Reader::default();
    let xml = format!(
        "<A>{}</A>",
        track("Film", 0, &[clip("a", [0, 1, 0], &shows("Camera 1"))], "")
    );
    let document = roxmltree::Document::parse(&xml).expect("parses");
    let mut left = Left {
        bytes: 3,
        values: 0,
    };
    let error = reader
        .file(document.root(), &HashMap::new(), &mut left)
        .expect_err("too much");
    assert_eq!(
        error.message,
        "what the project's clips keep unpacks past 256 MiB"
    );
}

#[test]
fn a_project_has_so_many_clips_at_most() {
    let mut reader = Reader {
        placed: MAX_PLACED,
        ..Reader::default()
    };
    let xml = format!(
        "<A>{}</A>",
        track("Film", 0, &[clip("a", [0, 1, 0], "")], "")
    );
    let document = roxmltree::Document::parse(&xml).expect("parses");
    let mut left = Left {
        bytes: 1 << 20,
        values: 0,
    };
    let error = reader
        .file(document.root(), &HashMap::new(), &mut left)
        .expect_err("too many");
    assert_eq!(
        error.message,
        "the project's timelines hold more than 200000 clips"
    );
}

proptest! {
    #[test]
    fn any_value_ends(bytes in prop::collection::vec(any::<u8>(), 0..60), text in "[-0-9|a-f.]{0,24}") {
        let _ = speed(&bytes, Some(24.0));
        let _ = sounds(Some(&bytes));
        let _ = path(&bytes);
        let _ = size(&bytes);
        let _ = frames(&text);
        let written = digits(&bytes);
        let item = format!(
            "<Element><Sm2TiVideoClip><Start>1|{}</Start><FieldsBlob>{written}</FieldsBlob>\
             <EffectFiltersBA>{written}</EffectFiltersBA><MediaTimemapBA>{written}</MediaTimemapBA>\
             <MediaFrameRate>{written}</MediaFrameRate></Sm2TiVideoClip></Element>",
            reals(&[0.5])
        );
        let media = format!(
            "<Sm2MpVideoClip DbId=\"a\"><Video><BtVideoInfo><Clip>{written}</Clip><Time>{written}</Time>\
             <Geometry>{written}</Geometry></BtVideoInfo></Video></Sm2MpVideoClip>"
        );
        read(&film(&[timeline("Film", 5.0), media], &[track("Film", 0, &[item], &format!("<FieldsBlob>{written}</FieldsBlob>"))]))
            .expect("what does not read is named");
    }
}
