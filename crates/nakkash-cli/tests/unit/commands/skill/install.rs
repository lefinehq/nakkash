//! Unit tests for `src/commands/skill/install.rs`: what installing does to
//! each file, when it is refused, and the lines it prints.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use pretty_assertions::assert_eq;
use rstest::rstest;

use super::super::embedded::File;
use super::*;

const ONE: Skill = Skill {
    name: "one",
    files: &[
        File {
            path: "SKILL.md",
            text: "one\n",
        },
        File {
            path: "notes/more.md",
            text: "more\n",
        },
    ],
};

const TWO: Skill = Skill {
    name: "two",
    files: &[File {
        path: "SKILL.md",
        text: "two\n",
    }],
};

/// A folder of files held in memory, read as [`plan`] reads one.
fn reader(files: &[(&str, &str)]) -> impl Fn(&Path) -> Result<Option<Vec<u8>>> {
    let files: HashMap<PathBuf, Vec<u8>> = files
        .iter()
        .map(|(path, text)| (PathBuf::from(path), text.as_bytes().to_vec()))
        .collect();
    move |path| Ok(files.get(path).cloned())
}

fn step(path: &str, text: &'static str, action: Action) -> Step {
    Step {
        path: PathBuf::from(path),
        text,
        action,
    }
}

#[rstest]
#[case::missing(None, Action::Create)]
#[case::same(Some("one\n"), Action::Keep)]
#[case::other_text(Some("one, edited\n"), Action::Replace)]
#[case::other_line_ends(Some("one\r\n"), Action::Replace)]
#[case::empty(Some(""), Action::Replace)]
fn an_action_follows_what_the_file_holds(#[case] existing: Option<&str>, #[case] action: Action) {
    assert_eq!(Action::of(existing.map(str::as_bytes), "one\n"), action);
}

#[test]
fn only_keeping_writes_nothing() {
    assert!(Action::Create.writes());
    assert!(Action::Replace.writes());
    assert!(!Action::Keep.writes());
}

#[test]
fn a_plan_lists_every_file_of_every_skill_in_order() {
    let steps = plan(Path::new("skills"), &[&ONE, &TWO], reader(&[])).expect("a plan");
    assert_eq!(
        steps,
        [
            step("skills/one/SKILL.md", "one\n", Action::Create),
            step("skills/one/notes/more.md", "more\n", Action::Create),
            step("skills/two/SKILL.md", "two\n", Action::Create),
        ]
    );
}

#[test]
fn a_plan_reads_what_is_there() {
    let read = reader(&[
        ("skills/one/SKILL.md", "one\n"),
        ("skills/one/notes/more.md", "mine\n"),
    ]);
    let actions: Vec<Action> = plan(Path::new("skills"), &[&ONE], read)
        .expect("a plan")
        .iter()
        .map(|step| step.action)
        .collect();
    assert_eq!(actions, [Action::Keep, Action::Replace]);
}

#[test]
fn a_plan_stops_at_a_file_it_cannot_read() {
    let read = |path: &Path| -> Result<Option<Vec<u8>>> {
        Err(Diagnostic::new(
            Kind::Io,
            format!("cannot read `{}`", path.display()).replace('\\', "/"),
        ))
    };
    let error = plan(Path::new("skills"), &[&ONE], read).expect_err("unreadable");
    assert_eq!(error.kind, Kind::Io);
    assert!(error.to_string().contains("skills/one/SKILL.md"), "{error}");
}

#[rstest]
#[case::nothing_differs(false, &[Action::Create, Action::Keep], true)]
#[case::one_differs(false, &[Action::Create, Action::Replace], false)]
#[case::forced(true, &[Action::Replace, Action::Replace], true)]
fn a_differing_file_is_replaced_only_when_forced(
    #[case] force: bool,
    #[case] actions: &[Action],
    #[case] allowed: bool,
) {
    let steps: Vec<Step> = actions
        .iter()
        .enumerate()
        .map(|(i, &action)| Step {
            path: PathBuf::from(format!("skills/s{i}/SKILL.md")),
            text: "",
            action,
        })
        .collect();
    assert_eq!(guard(&steps, force).is_ok(), allowed);
}

#[test]
fn a_refusal_names_every_differing_file_and_the_way_out() {
    let steps = [
        step("a/SKILL.md", "", Action::Replace),
        step("b/SKILL.md", "", Action::Keep),
        step("c/SKILL.md", "", Action::Replace),
    ];
    let error = guard(&steps, false).expect_err("refused");
    assert_eq!(error.kind, Kind::Conflict);
    assert_eq!(error.kind.exit_code(), 2);
    assert_eq!(
        error.to_string(),
        "`a/SKILL.md`, `c/SKILL.md` are already there and differ from the skill this nakkash carries; expected `--force` to replace what differs"
    );
}

#[test]
fn a_refusal_of_one_file_reads_in_the_singular() {
    let error = guard(&[step("a/SKILL.md", "", Action::Replace)], false).expect_err("refused");
    assert!(
        error
            .to_string()
            .starts_with("`a/SKILL.md` is already there and differs"),
        "{error}"
    );
}

#[rstest]
#[case::created(Action::Create, false, false, "created s/SKILL.md")]
#[case::would_create(Action::Create, true, false, "would create s/SKILL.md")]
#[case::replaced(Action::Replace, false, true, "replaced s/SKILL.md")]
#[case::would_replace(Action::Replace, true, true, "would replace s/SKILL.md")]
#[case::differs(Action::Replace, true, false, "differs s/SKILL.md")]
#[case::unchanged(Action::Keep, false, false, "unchanged s/SKILL.md")]
#[case::unchanged_dry(Action::Keep, true, true, "unchanged s/SKILL.md")]
fn a_line_says_what_happened_to_the_file(
    #[case] action: Action,
    #[case] dry_run: bool,
    #[case] force: bool,
    #[case] expected: &str,
) {
    let step = step("s/SKILL.md", "", action);
    let line = Line {
        step: &step,
        dry_run,
        force,
    };
    assert_eq!(line.to_string(), expected);
}
