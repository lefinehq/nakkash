//! Unit tests for `src/nodes/formula.rs`: each form an expression may have,
//! what is refused and why, and that any text ends within its bounds.

use pretty_assertions::assert_eq;
use proptest::prelude::*;
use rstest::rstest;

use super::*;

/// A tool whose names hold what they are asked for: `A.Size` is the frame,
/// `A.Center` a point, `A.Name` a text, and `A.None` nothing.
struct Fixture {
    names: Vec<Name>,
    steps: usize,
    timed: bool,
}

impl Scope for Fixture {
    fn read(&mut self, name: usize, frame: f64) -> Result<Val, Refusal> {
        let name = &self.names[name];
        let whole = [name.parts.join("."), name.after.join(".")].join("|");
        Ok(match whole.as_str() {
            "A.Size|" => Val::Number(frame),
            "A.Center|" => Val::Point([0.25, 0.75]),
            "A.Center.Y|" | "A.Center|Y" => Val::Number(0.75),
            "A.Name|" => Val::Text("12.5".into()),
            "comp.GetPrefs.Comp.FrameFormat.Rate|" => Val::Number(25.0),
            "Größe|" => Val::Number(3.0),
            other => return Err(Refusal::new(format!("that reads `{other}`"))),
        })
    }

    fn timed(&mut self) {
        self.timed = true;
    }

    fn step(&mut self) -> Result<(), Refusal> {
        self.steps += 1;
        Ok(())
    }
}

/// What `text` gives at `frame`, and whether it asked for the frame.
fn run(text: &str, frame: f64) -> Result<(Val, bool), Refusal> {
    let formula = Formula::read(text)?;
    let mut scope = Fixture {
        names: formula.names().to_vec(),
        steps: 0,
        timed: false,
    };
    let value = formula.run(frame, &mut scope);
    assert!(scope.steps <= formula.steps.len(), "each step once at most");
    Ok((value?, scope.timed))
}

/// The number `text` gives at frame 10.
fn number_of(text: &str) -> f64 {
    match run(text, 10.0) {
        Ok((Val::Number(n), _)) => n,
        other => panic!("{text}: {other:?}"),
    }
}

/// Why `text` is not evaluated.
fn refused(text: &str) -> String {
    match run(text, 10.0) {
        Err(Refusal(why)) => why.as_ref().to_owned(),
        Ok(value) => panic!("{text}: {value:?}"),
    }
}

#[rstest]
#[case("1", 1.0)]
#[case(".5", 0.5)]
#[case("1.5e-1", 0.15)]
#[case("2.", 2.0)]
#[case("1 + 2 * 3", 7.0)]
#[case("(1 + 2) * 3", 9.0)]
#[case("10 - 4 - 3", 3.0)]
#[case("12 / 4 / 3", 1.0)]
#[case("-2 ^ 2", -4.0)]
#[case("2 ^ -1", 0.5)]
#[case("2 ^ 3 ^ 2", 512.0)]
#[case("- -3", 3.0)]
#[case("7 % 3", 1.0)]
#[case("-0.25 % 1", 0.75)]
#[case("7 % -3", -2.0)]
#[case("fmod(-7, 3)", -1.0)]
fn arithmetic_binds_as_the_language_does(#[case] text: &str, #[case] expected: f64) {
    assert_eq!(number_of(text), expected);
}

#[rstest]
#[case("time", 10.0)]
#[case("-0.3+0.6*time/20", 0.0)]
#[case("math.pi - pi", 0.0)]
#[case("sin(0) + math.cos(0)", 1.0)]
#[case("sin(pi/2)", 1.0)]
#[case("tan(0) + asin(0) + acos(1) + atan(0) + atan2(0, 1)", 0.0)]
#[case("floor(-1.5)", -2.0)]
#[case("ceil(1.2)", 2.0)]
#[case("math.abs(-3)", 3.0)]
#[case("sqrt(16)", 4.0)]
#[case("math.pow(2, 5)", 32.0)]
#[case("exp(0) + log(1) + log10(100)", 3.0)]
#[case("deg(pi) + rad(0)", 180.0)]
#[case("min(4, 2, 3)", 2.0)]
#[case("math.max(4)", 4.0)]
#[case("tonumber('4') + tonumber(5)", 9.0)]
fn the_frame_and_the_functions(#[case] text: &str, #[case] expected: f64) {
    assert_eq!(number_of(text), expected);
}

#[rstest]
#[case("iif(time > 5, 1, 0)", 1.0)]
#[case("iif (time <= 5, 1, 0)", 0.0)]
#[case("iif(time ~= 10, 1, iif(time == 10, 2, 3))", 2.0)]
#[case("iif(not (time < 5) and time >= 10, 1, 0)", 1.0)]
#[case("iif('a' == \"a\", 1, 0)", 1.0)]
#[case("iif('1' == 1, 1, 0)", 0.0)]
#[case("iif(true or false, 1, 0)", 1.0)]
// One of the operands comes out, and 0 counts as true.
#[case("time > 5 and 3 or 4", 3.0)]
#[case("time < 5 and 3 or 4", 4.0)]
#[case("time > 5 and 0 or 4", 0.0)]
// The one it does not come to is not computed.
#[case("iif(time == 10, 0, 1 / (time - 10))", 0.0)]
#[case("time == 10 and 0 or 1 / (time - 10)", 0.0)]
fn conditions(#[case] text: &str, #[case] expected: f64) {
    assert_eq!(number_of(text), expected);
}

#[rstest]
#[case("Point(0.1 * 5, -0.3)", [0.5, -0.3])]
#[case("Point(0.5, 0.5) + A.Center * 2", [1.0, 2.0])]
#[case("2 * A.Center - Point(0, 1)", [0.5, 0.5])]
#[case("-A.Center / 0.25", [-1.0, -3.0])]
fn points(#[case] text: &str, #[case] expected: [f64; 2]) {
    assert_eq!(run(text, 10.0), Ok((Val::Point(expected), false)));
}

#[rstest]
#[case("Text('a')", "a")]
#[case("Text(\"n: \" .. time .. \"%\")", "n: 10%")]
#[case("Text(1 / 3)", "0.33333333333333")]
#[case("Text(-0.5 .. 2)", "-0.52")]
#[case("Text(1e20)", "1e+20")]
#[case("Text(123456789012)", "123456789012")]
#[case("Text(0.00001234)", "1.234e-05")]
#[case("Text(0 * -1)", "0")]
#[case(r#"Text('a\n\t\\\'\"')"#, "a\n\t\\'\"")]
#[case("Text(A.Name:gsub('%.', ', '))", "12, 5")]
#[case("Text(('a b a'):gsub('a', ''):gsub(' ', '-'))", "-b-")]
fn texts(#[case] text: &str, #[case] expected: &str) {
    let (value, _) = run(text, 10.0).expect("runs");
    assert_eq!(value, Val::Text(expected.into()));
}

#[rstest]
#[case("A.Size", 10.0)]
#[case("A.Size[time - 5]", 5.0)]
#[case("A.Center.Y", 0.75)]
#[case("A.Center[3].Y", 0.75)]
#[case("A:GetValue('Size', time - 4)", 6.0)]
#[case("A:GetValue('Size')", 10.0)]
#[case("A:GetValue(\"Center\", 1).Y", 0.75)]
#[case("comp:GetPrefs().Comp.FrameFormat.Rate", 25.0)]
#[case("comp:GetPrefs(\"Comp.FrameFormat.Rate\")", 25.0)]
#[case("Größe * 2", 6.0)]
#[case("#A.Name", 4.0)]
#[case("#'ab' + 1", 3.0)]
#[case("-#A.Name * 2", -8.0)]
#[case("A.Name:len()", 4.0)]
#[case(r"#('a\nb\nc') - #('a\nb\nc'):gsub('\n', '')", 2.0)]
fn names_are_read(#[case] text: &str, #[case] expected: f64) {
    assert_eq!(number_of(text), expected);
}

#[test]
fn it_says_whether_it_asked_for_the_frame() {
    assert_eq!(run("time", 2.0), Ok((Val::Number(2.0), true)));
    assert_eq!(run("1 + 1", 2.0), Ok((Val::Number(2.0), false)));
}

#[test]
fn only_a_bare_name_is_one() {
    let only = |text: &str| Formula::read(text).ok()?.only().cloned();
    let parts = |text: &str| only(text).map(|name| name.parts);
    assert_eq!(parts(" (A.Size) "), Some(vec!["A".into(), "Size".into()]));
    assert_eq!(parts("A.Size + 0"), None);
    assert_eq!(parts("A.Size[time]"), None);
}

#[rstest]
#[case(":return 1", "that is a script")]
#[case("local a = 1", "that is a script")]
#[case("a = 1", "that is a script")]
#[case("1; 2", "that is a script")]
#[case("if time > 1 then 2 end", "that is a script")]
#[case("function() return 1 end", "that is a script")]
#[case("{1, 2}", "that is a script")]
#[case("", "that is empty")]
#[case("1 +", "that ends early")]
#[case("sin(1", "that ends early")]
#[case("noise(time)", "with the function `noise`")]
#[case("random()", "with the function `random`")]
#[case("os.date('%X')", "with the function `date`")]
#[case("io.open('a')", "with the function `open`")]
#[case("math.random()", "with the function `random`")]
#[case("A.Name:upper()", "with the function `upper`")]
#[case("A.Name:gsub('a')", "that gives `gsub` 1 values")]
#[case("A.Size:gsub('a', 'b')", "that replaces a part of what is no text")]
#[case("A.Name:gsub('%d', 'b')", "with a pattern for a part of a text")]
#[case("A.Name:gsub('.', 'b')", "with a pattern for a part of a text")]
#[case("A.Name:gsub('', 'b')", "with a pattern for a part of a text")]
#[case("A.Name:gsub('1%', 'b')", "with a pattern for a part of a text")]
#[case("A.Name:gsub('1', '%0')", "with a pattern for a part of a text")]
#[case(
    "tonumber(A.Name:gsub('1', '2'))",
    "that gives `tonumber` what `gsub` gives"
)]
#[case("comp:Execute('a')", "with the function `Execute`")]
#[case("req:IsQuick()", "with the function `IsQuick`")]
#[case("sin(1, 2)", "that gives `sin` 2 values")]
#[case("1 / 0", "that divides by zero")]
#[case("1 % 0", "that divides by zero")]
#[case("A.Center / 0", "that divides by zero")]
#[case("iif(1, 2, 3)", "with a condition that is neither true nor false")]
#[case("'a' + 1", "that computes with a text")]
#[case("true + 1", "that computes with true or false")]
#[case("sin(A.Center)", "that computes with a point where a number belongs")]
#[case("A.Center == A.Center", "that compares points")]
#[case("Text(A.Center)", "that writes out a point")]
#[case("Text(true)", "that writes out true or false")]
#[case("Text(2^2000)", "that writes out what is no number")]
#[case("tonumber('a')", "that takes a number from a text without one")]
#[case("A.Output[0].DataWindow", "that reads `A.Output|DataWindow`")]
#[case("A.Output[0].DataWindow[3]", "that reads `A.Output|DataWindow.3`")]
#[case("A.Output.DataWindow[5]", "that reads `A.Output.DataWindow|`")]
#[case("0x10", "with a number written another way")]
#[case("'a", "with a text that does not end")]
#[case("'\\065'", "with a text written with `\\`")]
#[case("'a\nb'", "with a text that does not end")]
#[case("#A.Size", "that counts the letters of no text")]
#[case("#", "that ends early")]
#[case("&", "with `&`")]
#[case("1 2", "with a number where none belongs")]
#[case("1 A", "with a name where none belongs")]
#[case("1 'a'", "with a text where none belongs")]
#[case("(1]", "with `]` where none belongs")]
fn what_is_refused(#[case] text: &str, #[case] why: &str) {
    assert_eq!(refused(text), why);
}

#[test]
fn length_depth_steps_and_texts_are_bounded() {
    let nested = |n: usize| format!("{}1{}", "(".repeat(n), ")".repeat(n));
    assert_eq!(number_of(&nested(DEEPEST - 1)), 1.0);
    assert_eq!(refused(&nested(DEEPEST)), "nested more than 64 deep");
    assert_eq!(refused(&"-".repeat(5000)), "nested more than 64 deep");
    assert_eq!(refused(&"1^".repeat(2000)), "nested more than 64 deep");
    assert_eq!(number_of(&["1"; 1000].join("+")), 1000.0);
    assert_eq!(refused(&["1"; 1100].join("+")), "of more than 2048 steps");
    assert_eq!(refused(&" 1".repeat(5000)), "longer than 8192 bytes");
    let long = format!("Text('{0}' .. '{0}')", "a".repeat(3000));
    assert_eq!(refused(&long), "with a text longer than 4096 bytes");
    let grown = format!("#('{}'):gsub('a', 'aaa')", "a".repeat(2000));
    assert_eq!(refused(&grown), "with a text longer than 4096 bytes");
}

/// Texts made of the pieces expressions have, and of any others.
fn text() -> impl Strategy<Value = String> {
    let piece = prop::sample::select(vec![
        "iif(",
        "Point(",
        "Text(",
        "sin(",
        "min(",
        "math.",
        "time",
        "A.Size",
        "A.Center",
        ".X",
        "[",
        "]",
        "(",
        ")",
        ",",
        "+",
        "-",
        "*",
        "/",
        "%",
        "^",
        "..",
        "==",
        "<",
        " and ",
        " or ",
        " not ",
        "1",
        "0.5",
        "1e300",
        "'a'",
        "comp:GetPrefs()",
        ":GetValue('Size',",
        ":gsub('a', '",
        ":len()",
        "#",
        "\\n",
        ":",
        "self.",
        "é",
        "\"",
        ";",
    ]);
    let pieces = prop::collection::vec(piece, 0..40).prop_map(|pieces| pieces.concat());
    prop_oneof![pieces, any::<String>()]
}

/// An expression as files have them, with some of its characters changed.
fn mutated() -> impl Strategy<Value = String> {
    let real = prop::sample::select(vec![
        "Point(0.5, 0.5 + amplitude * iif(time > out, 0,bound))",
        "comp.GlobalEnd - (comp.GlobalEnd + 1) % (comp:GetPrefs().Comp.FrameFormat.Rate/speed)",
        "(1-(1-min(max((time-4)/12,0),1))^3)",
        "Point(Profile.Output.DataWindow[3]/Profile.Output.Width+0.004, 0.5)",
        "KAK.CoreMatte == 0 and 0 or 1",
        "A.Center.Y - (#A.Name - #(A.Name:gsub(\"\\n\", \"\"))) * 0.7",
    ]);
    let edits = prop::collection::vec((any::<prop::sample::Index>(), any::<char>()), 0..6);
    (real, edits).prop_map(|(real, edits)| {
        let mut chars: Vec<char> = real.chars().collect();
        for (at, c) in edits {
            let at = at.index(chars.len());
            chars[at] = c;
        }
        chars.into_iter().collect()
    })
}

proptest! {
    #[test]
    fn any_text_ends_within_its_bounds(text in prop_oneof![text(), mutated()], frame in -1e6..1e6) {
        if let Ok(formula) = Formula::read(&text) {
            prop_assert!(formula.steps.len() <= MAX_STEPS);
            // Every jump goes on ahead.
            for (at, step) in formula.steps.iter().enumerate() {
                if let Step::Jump(to) | Step::Unless(to) | Step::And(to) | Step::Or(to) = step {
                    prop_assert!(*to > at && *to <= formula.steps.len());
                }
            }
        }
        let _ = run(&text, frame);
    }
}
