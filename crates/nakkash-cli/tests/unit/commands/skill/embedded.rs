//! Unit tests for `src/commands/skill/embedded.rs`: the built-in skills are
//! the repository's `skills/` folder, file for file and byte for byte.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use pretty_assertions::assert_eq;
use rstest::rstest;

use super::*;

/// The repository's `skills/` folder.
fn skills_folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../skills")
}

/// Every file under `dir`, by its `/`-separated path from `dir`.
fn files_under(dir: &Path, prefix: &str, out: &mut BTreeMap<String, String>) {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .expect("read a skills folder")
        .map(|entry| entry.expect("a folder entry"))
        .collect();
    entries.sort_by_key(fs::DirEntry::file_name);
    for entry in entries {
        let name = entry.file_name().into_string().expect("a Unicode name");
        let path = format!("{prefix}{name}");
        match entry.file_type().expect("a file type").is_dir() {
            true => files_under(&entry.path(), &format!("{path}/"), out),
            false => {
                let text = fs::read_to_string(entry.path()).expect("a text file");
                out.insert(path, text);
            }
        }
    }
}

#[test]
fn the_built_in_skills_are_the_skills_folder() {
    let mut on_disk = BTreeMap::new();
    files_under(&skills_folder(), "", &mut on_disk);
    let built_in: BTreeMap<String, String> = SKILLS
        .iter()
        .flat_map(|skill| {
            skill.files.iter().map(|file| {
                (
                    format!("{}/{}", skill.name, file.path),
                    file.text.to_owned(),
                )
            })
        })
        .collect();
    let paths = |files: &BTreeMap<String, String>| files.keys().cloned().collect::<Vec<_>>();
    assert_eq!(
        paths(&built_in),
        paths(&on_disk),
        "list each file of `skills/` in `SKILLS`"
    );
    assert_eq!(built_in, on_disk);
}

#[test]
fn every_skill_names_itself_in_its_frontmatter() {
    for skill in SKILLS {
        let first = skill.files.first().expect("a skill has files");
        assert_eq!(
            first.path, "SKILL.md",
            "{}: SKILL.md comes first",
            skill.name
        );
        let frontmatter = first
            .text
            .strip_prefix("---\n")
            .and_then(|rest| rest.split_once("\n---\n"))
            .map(|(head, _)| head)
            .expect("a skill starts with frontmatter");
        assert!(
            frontmatter
                .lines()
                .any(|line| line == format!("name: {}", skill.name)),
            "{}: {frontmatter}",
            skill.name
        );
    }
}

#[test]
fn skill_names_are_unique_and_offered_in_order() {
    let offered: Vec<&str> = names().collect();
    let mut unique = offered.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(offered.len(), unique.len(), "{offered:?}");
    assert_eq!(
        offered,
        [
            "nakkash",
            "nakkash-direction",
            "nakkash-motion",
            "nakkash-3d",
            "nakkash-media-ui",
            "nakkash-review",
            "nakkash-template",
            "nakkash-gradient-bg",
        ]
    );
}

#[rstest]
#[case::none_is_every_skill(&[], &["nakkash", "nakkash-direction", "nakkash-motion", "nakkash-3d", "nakkash-media-ui", "nakkash-review", "nakkash-template", "nakkash-gradient-bg"])]
#[case::one(&["nakkash-template"], &["nakkash-template"])]
#[case::in_the_built_in_order(&["nakkash-template", "nakkash"], &["nakkash", "nakkash-template"])]
#[case::each_once(&["nakkash", "nakkash"], &["nakkash"])]
fn chosen_skills_follow_the_built_in_order(#[case] asked: &[&str], #[case] expected: &[&str]) {
    let asked: Vec<String> = asked.iter().map(|&name| name.to_owned()).collect();
    let got: Vec<&str> = chosen(&asked).iter().map(|skill| skill.name).collect();
    assert_eq!(got, expected);
}
