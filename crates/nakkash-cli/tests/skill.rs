//! End-to-end tests of `nakkash skill install`: it writes the skills of
//! the repository's `skills/` folder into the folder asked for, by path or
//! by convention; it writes nothing with `--dry-run`; it never writes over
//! a file that differs without `--force`; and it refuses a skill's own
//! folder.

mod support;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use pretty_assertions::assert_eq;
use support::{arg, nakkash, scratch, stderr, stdout};

/// The repository's text of `skill`'s `SKILL.md`.
fn repo_skill(skill: &str) -> String {
    let path = format!(
        "{}/../../skills/{skill}/SKILL.md",
        env!("CARGO_MANIFEST_DIR")
    );
    fs::read_to_string(path).expect("the skill in the repository")
}

/// Runs `nakkash` in `dir` with `HOME` set to `home`.
fn nakkash_in(dir: &Path, home: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_nakkash"))
        .env_remove("NAKKASH_LOG")
        .env("HOME", home)
        .current_dir(dir)
        .args(args)
        .output()
        .expect("run nakkash")
}

/// The files of every built-in skill, in the order they install.
const ALL_SKILL_FILES: &[(&str, &[&str])] = &[
    ("nakkash", &["SKILL.md", "references/scene-syntax.md"]),
    ("nakkash-direction", &["SKILL.md"]),
    ("nakkash-motion", &["SKILL.md"]),
    ("nakkash-3d", &["SKILL.md"]),
    (
        "nakkash-media-ui",
        &[
            "SKILL.md",
            "scripts/capture_ui.mjs",
            "scripts/fetch_footage.py",
        ],
    ),
    (
        "nakkash-review",
        &["SKILL.md", "scripts/check_video_integrity.py"],
    ),
    ("nakkash-template", &["SKILL.md"]),
    (
        "nakkash-gradient-bg",
        &[
            "SKILL.md",
            "design.py",
            "diffstats.py",
            "edge.py",
            "gradbg.py",
            "motion_stats.py",
            "rays.py",
            "recipes/brand-exact.json",
            "recipes/edge-hero.json",
            "recipes/ember-story.json",
            "recipes/rays-dawn.json",
            "recipes/teal-mix.json",
            "recipes/violet-wide.json",
            "references/checks.md",
            "references/edge.md",
            "references/glow.md",
            "references/rays.md",
        ],
    ),
];

fn installed(folder: &Path, skill: &str) -> PathBuf {
    folder.join(skill).join("SKILL.md")
}

#[test]
fn install_writes_every_skill_into_the_folder() {
    let folder = scratch("skill_install_all").join("skills");
    let out = nakkash(&["skill", "install", "--dir", arg(&folder)]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let mut expected = String::new();
    for (skill, files) in ALL_SKILL_FILES {
        for file in *files {
            let path = folder.join(skill).join(file);
            expected.push_str(&format!("created {}\n", path.display()));
        }
    }
    assert_eq!(stdout(&out), expected);
    for (skill, _) in ALL_SKILL_FILES {
        let text = fs::read_to_string(installed(&folder, skill)).expect("installed");
        assert_eq!(text, repo_skill(skill), "{skill}");
    }
}

#[test]
fn installing_again_changes_nothing() {
    let folder = scratch("skill_install_again");
    let first = nakkash(&["skill", "install", "nakkash", "--dir", arg(&folder)]);
    assert_eq!(first.status.code(), Some(0), "{}", stderr(&first));
    let again = nakkash(&["skill", "install", "nakkash", "--dir", arg(&folder)]);
    assert_eq!(again.status.code(), Some(0));
    assert_eq!(
        stdout(&again),
        format!(
            "unchanged {}\nunchanged {}\n",
            installed(&folder, "nakkash").display(),
            folder.join("nakkash/references/scene-syntax.md").display()
        )
    );
}

#[test]
fn install_takes_only_the_skills_named() {
    let folder = scratch("skill_install_one");
    let out = nakkash(&[
        "skill",
        "install",
        "nakkash-template",
        "--dir",
        arg(&folder),
    ]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert!(installed(&folder, "nakkash-template").is_file());
    assert!(!folder.join("nakkash").exists());
}

#[test]
fn an_unknown_skill_is_a_usage_error() {
    let folder = scratch("skill_install_unknown");
    let out = nakkash(&["skill", "install", "nakkash-nope", "--dir", arg(&folder)]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        stderr(&out).contains("nakkash-template"),
        "{}",
        stderr(&out)
    );
    assert_eq!(fs::read_dir(&folder).expect("the folder").count(), 0);
}

#[test]
fn a_dry_run_prints_the_plan_and_writes_nothing() {
    let folder = scratch("skill_install_dry_run").join("skills");
    let out = nakkash(&[
        "skill",
        "install",
        "nakkash",
        "--dir",
        arg(&folder),
        "--dry-run",
    ]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(
        stdout(&out),
        format!(
            "would create {}\nwould create {}\n",
            installed(&folder, "nakkash").display(),
            folder.join("nakkash/references/scene-syntax.md").display()
        )
    );
    assert!(!folder.exists());
}

#[test]
fn a_differing_file_is_kept_unless_forced() {
    let folder = scratch("skill_install_force");
    let file = installed(&folder, "nakkash");
    fs::create_dir_all(file.parent().expect("a parent")).expect("a skill folder");
    fs::write(&file, "my notes\n").expect("a changed skill");

    let refused = nakkash(&["skill", "install", "--dir", arg(&folder)]);
    assert_eq!(refused.status.code(), Some(2));
    assert_eq!(stdout(&refused), "");
    assert!(
        stderr(&refused).starts_with(&format!("error: `{}` is already there", file.display())),
        "{}",
        stderr(&refused)
    );
    assert_eq!(fs::read_to_string(&file).expect("kept"), "my notes\n");
    // Nothing at all is written, not even the skill that was not there.
    assert!(!folder.join("nakkash-template").exists());

    let dry = nakkash(&[
        "skill",
        "install",
        "nakkash",
        "--dir",
        arg(&folder),
        "--dry-run",
    ]);
    assert_eq!(dry.status.code(), Some(2));
    assert_eq!(
        stdout(&dry),
        format!(
            "differs {}\nwould create {}\n",
            file.display(),
            folder.join("nakkash/references/scene-syntax.md").display()
        )
    );

    let forced = nakkash(&[
        "skill",
        "install",
        "nakkash",
        "--dir",
        arg(&folder),
        "--force",
    ]);
    assert_eq!(forced.status.code(), Some(0), "{}", stderr(&forced));
    assert_eq!(
        stdout(&forced),
        format!(
            "replaced {}\ncreated {}\n",
            file.display(),
            folder.join("nakkash/references/scene-syntax.md").display()
        )
    );
    assert_eq!(
        fs::read_to_string(&file).expect("replaced"),
        repo_skill("nakkash")
    );
}

#[test]
fn one_skills_own_folder_is_refused() {
    let folder = scratch("skill_install_into_a_skill");
    let first = nakkash(&["skill", "install", "nakkash", "--dir", arg(&folder)]);
    assert_eq!(first.status.code(), Some(0), "{}", stderr(&first));
    let skill = folder.join("nakkash");
    let out = nakkash(&["skill", "install", "--dir", arg(&skill)]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        stderr(&out).contains("one skill's folder"),
        "{}",
        stderr(&out)
    );
    assert!(!skill.join("nakkash").exists());
}

#[test]
fn the_project_convention_is_agents_skills_in_the_current_folder() {
    let project = scratch("skill_install_project");
    let out = nakkash_in(
        &project,
        &project.join("home"),
        &["skill", "install", "nakkash", "--to", "project"],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let file = Path::new(".agents/skills").join("nakkash").join("SKILL.md");
    let syntax = Path::new(".agents/skills")
        .join("nakkash")
        .join("references/scene-syntax.md");
    assert_eq!(
        stdout(&out),
        format!("created {}\ncreated {}\n", file.display(), syntax.display())
    );
    assert_eq!(
        fs::read_to_string(project.join(&file)).expect("installed"),
        repo_skill("nakkash")
    );
}

#[test]
fn the_home_convention_is_agents_skills_in_the_home_folder() {
    let root = scratch("skill_install_home");
    let home = root.join("home");
    fs::create_dir_all(&home).expect("a home folder");
    let out = nakkash_in(
        &root,
        &home,
        &["skill", "install", "nakkash", "--to", "home"],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let base = home.join(".agents/skills");
    let file = installed(&base, "nakkash");
    assert_eq!(
        stdout(&out),
        format!(
            "created {}\ncreated {}\n",
            file.display(),
            base.join("nakkash/references/scene-syntax.md").display()
        )
    );
    assert!(file.is_file());
}

#[test]
fn the_claude_home_convention_is_claude_skills_in_the_home_folder() {
    let root = scratch("skill_install_claude_home");
    let home = root.join("home");
    fs::create_dir_all(&home).expect("a home folder");
    let out = nakkash_in(
        &root,
        &home,
        &["skill", "install", "nakkash", "--to", "claude-home"],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let base = home.join(".claude/skills");
    let file = installed(&base, "nakkash");
    assert_eq!(
        stdout(&out),
        format!(
            "created {}\ncreated {}\n",
            file.display(),
            base.join("nakkash/references/scene-syntax.md").display()
        )
    );
    assert!(file.is_file());
}

#[test]
fn a_folder_is_given_by_path_or_by_convention() {
    let folder = scratch("skill_install_neither");
    let neither = nakkash(&["skill", "install"]);
    assert_eq!(neither.status.code(), Some(2));
    let both = nakkash(&["skill", "install", "--dir", arg(&folder), "--to", "project"]);
    assert_eq!(both.status.code(), Some(2));
    assert_eq!(fs::read_dir(&folder).expect("the folder").count(), 0);
}
