//! Unit tests for `src/nodes.rs`: which files it takes, and what `inspect`
//! prints of one.

use pretty_assertions::assert_eq;
use rstest::rstest;

use crate::format::recognise;

/// A composition written for the tests: a photo and a macro's title over
/// it, faded in.
pub(super) const COMPOSITION: &str = r#"Composition {
	CurrentTime = 10,
	RenderRange = { 10, 39 },
	GlobalRange = { 10, 69 },
	Version = "Test 1.0",
	Tools = {
		Out = Saver {
			Inputs = {
				Input = Input { SourceOp = "Over", Source = "Output", }
			},
		},
		Photo = Loader {
			Clips = {
				Clip {
					ID = "Clip1",
					Filename = "/shoot/photo.png",
					FormatID = "PNGFormat",
					Length = 1,
					GlobalStart = 10,
					GlobalEnd = 69
				}
			},
		},
		Title = MacroOperator {
			Inputs = ordered() {
				Input1 = InstanceInput {
					SourceOp = "Words",
					Source = "StyledText",
				},
				Input2 = InstanceInput {
					SourceOp = "Words",
					Source = "Center",
					Name = "Place",
					Page = "Controls",
					DefaultX = 0.5,
					DefaultY = 0.25,
				},
			},
			Outputs = {
				MainOutput1 = InstanceOutput { SourceOp = "Words", Source = "Output", }
			},
			Tools = ordered() {
				Words = TextPlus {
					Inputs = {
						StyledText = Input { Value = "Hello, world", },
						Font = Input { Value = "Open Sans", },
						Size = Input { Value = 0.1, Expression = "time * 0.01", },
						Center = Input { Value = { 0.5, 0.25 }, },
					},
				},
			},
		},
		Over = Merge {
			Inputs = {
				Blend = Input { SourceOp = "Fade", Source = "Value", },
				Background = Input { SourceOp = "Photo", Source = "Output", },
				Foreground = Input { SourceOp = "Title", Source = "MainOutput1", },
				ApplyMode = Input { Value = FuID { "Screen" }, },
			},
			ViewInfo = OperatorInfo { Pos = { 0, 0 } },
		},
		Fade = BezierSpline {
			SplineColor = { Red = 225, Green = 255, Blue = 0 },
			KeyFrames = {
				[10] = { 0, RH = { 15, 0 } },
				[25] = { 1, LH = { 20, 1 } }
			}
		},
	},
	Prefs = {
		Comp = {
			FrameFormat = { Width = 640, Rate = 25, },
		}
	},
}"#;

/// The extension of the format that takes `file`.
fn taken_by(file: &[u8]) -> Option<&'static str> {
    recognise(file).map(|format| format.extension())
}

#[rstest]
#[case::a_composition(COMPOSITION, Some(".comp"))]
#[case::a_setting("{\n\tTools = ordered() {", Some(".setting"))]
#[case::after_a_comment("-- made by hand\n{ Tools = {", Some(".setting"))]
#[case::returned("return { Tools = {", Some(".setting"))]
#[case::another_table("{ Title = \"x\" }", None)]
#[case::a_scene("{ \"nakkash\": 1 }", None)]
#[case::a_word("Composition of a year", None)]
fn a_file_is_taken_by_its_first_words(#[case] file: &str, #[case] expected: Option<&str>) {
    assert_eq!(taken_by(file.as_bytes()), expected);
}

#[test]
fn prints_a_composition_as_a_tree_with_its_counts() {
    let made = crate::format::open(COMPOSITION.as_bytes()).expect("reads");
    insta::assert_snapshot!(format!("{made}{}", made.report()));
}

#[test]
fn the_model_is_json() {
    let made = crate::format::open(COMPOSITION.as_bytes()).expect("reads");
    let json = made.model().expect("writes");
    assert_eq!(json["frame"]["rate"], 25.0);
    assert_eq!(
        json["tools"][2]["body"]["group"]["published"][1]["name"],
        "Place"
    );
    assert_eq!(json["tools"][4]["body"]["spline"][0]["right"][0], 15.0);
}
