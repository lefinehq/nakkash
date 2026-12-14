//! Unit tests for `src/commands/skill/destination.rs`: which skills folder
//! `--dir` and `--to` name, where each file of a skill goes in it, and the
//! folders refused.

use std::path::{Path, PathBuf};

use clap::Parser;
use pretty_assertions::assert_eq;
use rstest::rstest;

use super::*;

/// The target options alone, parsed as the command line gives them.
#[derive(Parser)]
struct Options {
    #[command(flatten)]
    target: Target,
}

fn parse(args: &[&str]) -> std::result::Result<Target, clap::Error> {
    Options::try_parse_from(std::iter::once("install").chain(args.iter().copied()))
        .map(|options| options.target)
}

const SKILL: Skill = Skill {
    name: "nakkash",
    files: &[File {
        path: "SKILL.md",
        text: "",
    }],
};

#[rstest]
#[case::relative(&["--dir", "agent/skills"], "agent/skills")]
#[case::absolute(&["--dir", "/srv/agent/skills"], "/srv/agent/skills")]
#[case::dot(&["--dir", "."], ".")]
#[case::project(&["--to", "project"], ".agents/skills")]
#[case::home(&["--to", "home"], "/home/ada/.agents/skills")]
#[case::claude_project(&["--to", "claude-project"], ".claude/skills")]
#[case::claude_home(&["--to", "claude-home"], "/home/ada/.claude/skills")]
fn a_target_names_one_skills_folder(#[case] args: &[&str], #[case] folder: &str) {
    let target = parse(args).expect("valid options");
    assert_eq!(
        target
            .folder(Some(Path::new("/home/ada")))
            .expect("a folder"),
        PathBuf::from(folder)
    );
}

#[rstest]
#[case::neither(&[])]
#[case::both(&["--dir", "skills", "--to", "project"])]
#[case::an_unknown_convention(&["--to", "anywhere"])]
fn a_target_is_one_folder_by_path_or_by_convention(#[case] args: &[&str]) {
    assert!(parse(args).is_err(), "{args:?}");
}

#[rstest]
#[case::no_home(None)]
#[case::an_empty_home(Some(""))]
fn the_home_convention_needs_a_home_folder(#[case] home: Option<&str>) {
    let error = Convention::Home
        .folder(home.map(Path::new))
        .expect_err("no home folder");
    assert_eq!(error.kind, Kind::Missing);
    assert_eq!(error.kind.exit_code(), 2);
    assert!(error.to_string().contains("--to project"), "{error}");
}

#[rstest]
#[case::no_home(None)]
#[case::an_empty_home(Some(""))]
fn the_claude_home_convention_needs_a_home_folder(#[case] home: Option<&str>) {
    let error = Convention::ClaudeHome
        .folder(home.map(Path::new))
        .expect_err("no home folder");
    assert_eq!(error.kind, Kind::Missing);
    assert!(error.to_string().contains("--to claude-project"), "{error}");
}

#[test]
fn the_project_convention_needs_no_home_folder() {
    assert_eq!(
        Convention::Project.folder(None).expect("a folder"),
        PathBuf::from(CONVENTION)
    );
}

#[test]
fn a_target_without_a_folder_says_what_to_give() {
    let target = Target {
        dir: None,
        to: None,
    };
    let error = target.folder(None).expect_err("nothing given");
    assert_eq!(error.kind, Kind::Missing);
    assert!(error.to_string().contains("--dir"), "{error}");
}

#[rstest]
#[case::top_level("agent/skills", "SKILL.md", "agent/skills/nakkash/SKILL.md")]
#[case::nested(
    "agent/skills",
    "references/loop.md",
    "agent/skills/nakkash/references/loop.md"
)]
#[case::absolute("/srv/skills", "SKILL.md", "/srv/skills/nakkash/SKILL.md")]
#[case::current(".", "SKILL.md", "./nakkash/SKILL.md")]
fn a_file_goes_in_its_skills_folder(
    #[case] folder: &str,
    #[case] path: &'static str,
    #[case] expected: &str,
) {
    let file = File { path, text: "" };
    let got = file_path(Path::new(folder), &SKILL, &file);
    assert_eq!(got, Path::new(expected));
    // Joined part by part, so the platform's separator is used throughout.
    assert_eq!(
        got.components().count(),
        Path::new(expected).components().count()
    );
}

#[test]
fn a_folder_of_skills_is_accepted() {
    check_folder(Path::new("agent/skills"), |_| false).expect("a folder of skills");
}

#[test]
fn one_skills_own_folder_is_refused_and_its_parent_offered() {
    let folder = Path::new("agent/skills/nakkash");
    let asked = std::cell::RefCell::new(Vec::new());
    let error = check_folder(folder, |path| {
        asked.borrow_mut().push(path.to_path_buf());
        true
    })
    .expect_err("one skill's folder");
    assert_eq!(asked.into_inner(), [folder.join(SKILL_FILE)]);
    assert_eq!(error.kind, Kind::Invalid);
    let text = error.to_string();
    assert!(text.contains("one skill's folder"), "{text}");
    assert!(text.contains("--dir agent/skills"), "{text}");
}

#[test]
fn a_skill_folder_without_a_parent_is_refused_without_one_offered() {
    let error = check_folder(Path::new("nakkash"), |_| true).expect_err("one skill's folder");
    let text = error.to_string();
    assert!(
        text.ends_with("expected the folder that holds it"),
        "{text}"
    );
}
