//! Unit tests for `src/captions.rs`: the files it reads, how words are put
//! together, and the layer they become.

use super::*;
use pretty_assertions::assert_eq;
use rstest::rstest;

/// The cues of `text` as `start-end words`, a `|` between lines.
fn cues(text: &str) -> Vec<String> {
    match read(text).expect("captions") {
        Captions::Cues(cues) | Captions::Words(cues) => cues.iter().map(shown).collect(),
    }
}

fn shown(cue: &Cue) -> String {
    format!("{}-{} {}", cue.start, cue.end, cue.text.replace('\n', "|"))
}

const SRT: &str = "\u{feff}1\r\n00:00:01,000 --> 00:00:02,500\r\n<i>Hello</i> there,\r\nyou &amp; me\r\n\r\n2\r\n00:01:03,250 --> 01:00:04,000\r\n{\\an8}a < b\r\n";

#[test]
fn subrip_reads_its_times_and_words() {
    assert_eq!(
        cues(SRT),
        ["1-2.5 Hello there,|you & me", "63.25-3604 a < b"]
    );
}

#[test]
fn webvtt_reads_past_its_notes_and_settings() {
    let vtt = "WEBVTT - talk\n\nSTYLE\n::cue { color: red }\n\nNOTE one\nline\n\nintro\n00:01.000 --> 00:02.000 line:0 align:start\n<v Ada>Hi <00:01.500>all\n\n00:03.000 --> 00:04.000\n\n";
    assert_eq!(cues(vtt), ["1-2 Hi all"]);
}

#[rstest]
#[case::a_list(r#"[{"text":"One","start":0,"end":0.5},{"text":"two","start":0.5,"end":1}]"#)]
#[case::words(
    r#"{"words":[{"word":" One","start":0,"end":0.5},{"word":" two","start":0.5,"end":1}]}"#
)]
#[case::in_segments(
    r#"{"segments":[{"start":0,"end":1,"text":"One two","words":[{"word":"One","start":0,"end":0.5},{"word":"two","start":0.5,"end":1}]}]}"#
)]
fn json_words_are_words(#[case] json: &str) {
    assert!(matches!(read(json), Ok(Captions::Words(_))));
    assert_eq!(cues(json), ["0-0.5 One", "0.5-1 two"]);
}

#[test]
fn json_sentences_are_cues() {
    let json =
        r#"{"segments":[{"start":0,"end":1,"text":" One two."},{"start":1,"end":2,"text":"  "}]}"#;
    assert_eq!(
        read(json),
        Ok(Captions::Cues(vec![Cue {
            start: 0.0,
            end: 1.0,
            text: "One two.".into()
        }]))
    );
}

#[rstest]
#[case::nothing("", "the file holds no captions")]
#[case::words_alone("Hello there", "line 1: `Hello there` stands under no time")]
#[case::bad_times(
    "1\n00:00:0x --> 00:00:02,000\nHi",
    "line 2: cannot read the times `00:00:0x --> 00:00:02,000`"
)]
#[case::backwards(
    "00:00:03,000 --> 00:00:02,000\nHi",
    "line 1: cannot read the times `00:00:03,000 --> 00:00:02,000`"
)]
#[case::no_times(
    r#"[{"text":"Hi"}]"#,
    "item 0 of the list has no words with a `start` and an `end`"
)]
#[case::an_object(r#"{"text":"Hi"}"#, "the JSON is no list of timed words")]
fn what_does_not_read_is_named(#[case] text: &str, #[case] message: &str) {
    assert_eq!(read(text).expect_err("no captions").message, message);
}

/// Words half a second apart, `|` a pause of a second more.
fn words(text: &str) -> Vec<Cue> {
    let mut at = 0.0;
    text.split(' ')
        .map(|word| {
            if word.starts_with('|') {
                at += 1.0;
            }
            at += 0.5;
            Cue {
                start: at - 0.5,
                end: at - 0.1,
                text: word.trim_start_matches('|').to_owned(),
            }
        })
        .collect()
}

#[rstest]
#[case::at_the_end_of_a_sentence("One two. Three", Grouping::Lines, &["0-1 One two.", "1-1.4 Three"])]
#[case::at_a_pause("One two |three", Grouping::Lines, &["0-0.9 One two", "2-2.4 three"])]
#[case::where_it_grows_too_long("aaaaaaaa bbbbbbbb cccccccc", Grouping::Lines, &["0-1 aaaaaaaa bbbbbbbb", "1-1.4 cccccccc"])]
#[case::word_by_word("One two", Grouping::Words(1), &["0-0.5 One", "0.5-0.9 two"])]
#[case::two_at_a_time("One two three", Grouping::Words(2), &["0-1 One two", "1-1.4 three"])]
#[case::without_spaces("你好 世界", Grouping::Lines, &["0-0.9 你好世界"])]
#[case::wide_characters("你好你好你好 世界世界世界", Grouping::Lines, &["0-0.5 你好你好你好", "0.5-0.9 世界世界世界"])]
fn words_are_cut_into_cues(
    #[case] text: &str,
    #[case] grouping: Grouping,
    #[case] expected: &[&str],
) {
    let cues = grouped::cues(&words(text), grouping, 11.0);
    assert_eq!(cues.iter().map(shown).collect::<Vec<_>>(), expected);
}

/// The 1080p scene of `layers`.
fn scene(layers: &str) -> Document {
    nakkash_format::parse_document(&format!(
        r#"{{"nakkash":1,"size":"1080p","fps":30,"dur":"5s","layers":[{layers}]}}"#
    ))
    .expect("a scene")
}

/// Lays `captions` into `doc` as the layer `id`, with the built-in fonts.
fn lay(doc: &Document, captions: Captions, id: &str, at: &str, grouping: Grouping) -> Result<Laid> {
    let laying = Laying {
        id,
        at,
        grouping,
        font: None,
        fonts: &FontSet::builtin(),
    };
    super::lay(doc, captions, &laying)
}

const TWO: &str =
    "1\n00:00:01,000 --> 00:00:02,000\nOne\n\n2\n00:00:01,500 --> 00:00:03,000\nTwo\n";

#[test]
fn the_words_shown_together_stand_one_above_another() {
    let captions = read(TWO).expect("captions");
    let laid = lay(&scene(""), captions, "captions", "0.5s", Grouping::Lines).expect("lays");
    assert_eq!(
        (laid.cues, laid.from, laid.to, laid.kept),
        (2, 1.5, 3.5, false)
    );
    let layer = &laid.scene["layers"][0];
    assert_eq!(layer["offset"], "0.5s");
    assert_eq!(
        layer["anim"]["text"],
        json!([
            ["0s", ""],
            ["1s", "One"],
            ["1.5s", "One\nTwo"],
            ["2s", "Two"],
            ["3s", ""]
        ])
    );
}

/// On a wide canvas a line stops where the eye would have to travel; on a
/// tall one it takes the width there is.
#[rstest]
#[case::wide("1920x1080", "wrap 1132x184")]
#[case::tall("1080x1920", "wrap 864x244")]
fn lines_are_as_long_as_is_read_at_a_glance(#[case] size: &str, #[case] fit: &str) {
    let doc = nakkash_format::parse_document(&format!(
        r#"{{"nakkash":1,"size":"{size}","fps":30,"dur":"5s","layers":[]}}"#
    ))
    .expect("a scene");
    let laid = lay(
        &doc,
        read(TWO).expect("captions"),
        "captions",
        "0s",
        Grouping::Lines,
    );
    assert_eq!(laid.expect("lays").scene["layers"][0]["fit"], fit);
}

#[test]
fn a_layer_that_is_there_keeps_its_look() {
    let doc = scene(
        r##"{"id":"under","rect":"10x10"},
            {"id":"words","text":"Old","font":"Inter Variable 80 700","fill":"#FFCC00","at":"center 200",
             "anim":{"text":[[0,"Old"]],"opacity":"0 -> 1 @0-5f"}},
            {"id":"over","rect":"10x10"}"##,
    );
    let laid = lay(
        &doc,
        read(TWO).expect("captions"),
        "words",
        "0s",
        Grouping::Lines,
    )
    .expect("lays");
    assert!(laid.kept);
    let layers = laid.scene["layers"].as_array().expect("layers");
    assert_eq!(layers.len(), 3);
    assert_eq!(
        (&layers[1]["text"], &layers[1]["fill"]),
        (&json!("One"), &json!("#FFCC00"))
    );
    assert_eq!(layers[1]["anim"]["opacity"], "0 -> 1 @0-5f");
    assert_eq!(layers[1]["anim"]["text"][1], json!(["1s", "One"]));
}

#[test]
fn what_cannot_be_laid_is_refused() {
    let box_ = scene(r#"{"id":"captions","rect":"10x10"}"#);
    let lay = |doc: &Document, grouping| {
        super::tests::lay(
            doc,
            read(TWO).expect("captions"),
            "captions",
            "0s",
            grouping,
        )
        .expect_err("not laid")
        .message
    };
    assert_eq!(
        lay(&box_, Grouping::Lines),
        "the layer `captions` is no text layer"
    );
    assert_eq!(
        lay(&scene(""), Grouping::Words(1)),
        "the file times its lines and not each word, so it cannot be cut into fewer"
    );
}

/// The built-in fonts and, after them, one with Arabic letters.
fn with_arabic() -> FontSet {
    let mut fonts = FontSet::builtin();
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../nakkash-text/tests/fixtures/FixtureArabic-Regular.ttf"
    );
    fonts.add_file(file.as_ref()).expect("a font");
    fonts
}

/// The captions `words`, one second long, laid with `fonts` in the family
/// `font`: the font of their layer, or why they are not laid.
fn set_in(
    doc: &Document,
    words: &str,
    font: Option<&str>,
    fonts: &FontSet,
) -> std::result::Result<String, String> {
    let captions = Captions::Cues(vec![Cue {
        start: 0.0,
        end: 1.0,
        text: words.to_owned(),
    }]);
    let laying = Laying {
        id: "captions",
        at: "0s",
        grouping: Grouping::Lines,
        font,
        fonts,
    };
    let laid = super::lay(doc, captions, &laying).map_err(|e| e.message)?;
    let layers = laid.scene["layers"].as_array().expect("layers");
    let font = &layers.last().expect("the captions")["font"];
    Ok(font.as_str().expect("a font").to_owned())
}

#[test]
fn captions_are_set_in_a_font_that_has_their_characters() {
    let doc = scene("");
    let fonts = with_arabic();
    let set = |words, font| set_in(&doc, words, font, &fonts);
    assert_eq!(set("Merhaba", None), Ok("Inter Variable 49 700".into()));
    assert_eq!(set("مرحبا", None), Ok("FixtureArabic 49 400".into()));
    assert_eq!(
        set("Hello", Some("fixture arabic")),
        Ok("FixtureArabic 49 400".into())
    );
}

#[test]
fn characters_no_font_has_are_named() {
    let (doc, builtin) = (scene(""), FontSet::builtin());
    assert_eq!(
        set_in(&doc, "ok 你好", None, &builtin),
        Err("no font of the scene has a glyph for `你好`".into())
    );
    assert_eq!(
        set_in(&doc, "ok 你好", Some("Inter Variable"), &builtin),
        Err("the font of the layer `captions` has no glyph for `你好`".into())
    );
    assert_eq!(
        set_in(&doc, "ok", Some("Papyrus"), &builtin),
        Err("unknown font `Papyrus`".into())
    );
    // A layer that is there keeps its font, so the words must suit it.
    let there = scene(r#"{"id":"captions","text":"Old","font":"Inter Variable 40"}"#);
    assert_eq!(
        set_in(&there, "مرحبا", None, &with_arabic()),
        Err("the font of the layer `captions` has no glyph for `مرحبا`".into())
    );
}

#[test]
fn a_cue_of_three_lines_stands_higher() {
    let down = |text: &str| {
        let captions = Captions::Cues(vec![Cue {
            start: 0.0,
            end: 1.0,
            text: text.to_owned(),
        }]);
        let laid = lay(&scene(""), captions, "captions", "0s", Grouping::Lines).expect("lays");
        laid.scene["layers"][0]["position"][1].as_f64().expect("y")
    };
    assert_eq!(down("One"), 929.0);
    assert_eq!(down("One\nTwo"), 929.0);
    // The third line's feet stand on the safe area's edge, 1026 px down.
    assert_eq!(down("One\nTwo\nThree"), 889.0);
}
