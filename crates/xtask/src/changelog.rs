//! Changelog fragments: a change adds `changelog.d/<name>.<kind>.md` with
//! its entries instead of editing `CHANGELOG.md`, so two changes written
//! side by side touch no common line. At a release, [`assemble`] moves the
//! fragments into the `[Unreleased]` section and [`release`] dates it.
//!
//! The functions here work on text; `main.rs` reads and writes the files.

/// The folder of fragments, from the repository's root.
pub const DIR: &str = "changelog.d";

/// The changelog, from the repository's root.
pub const CHANGELOG: &str = "CHANGELOG.md";

/// The file in [`DIR`] that says how to write a fragment; not a fragment.
pub const README: &str = "README.md";

/// The trailer, in any of a change's commit messages, that says it needs
/// no entry.
pub const NO_ENTRY: &str = "Changelog: none";

/// The kinds of entry, in the order Keep a Changelog lists them.
pub const KINDS: [&str; 6] = [
    "added",
    "changed",
    "deprecated",
    "removed",
    "fixed",
    "security",
];

/// The changelog's section for entries not yet released.
const UNRELEASED: &str = "## [Unreleased]";

/// A fragment: its file name, its kind (an index into [`KINDS`]) and its
/// entries.
#[derive(Debug, PartialEq)]
pub struct Fragment {
    /// The file name, `feat-glow.added.md`.
    pub file: String,
    /// The index of its kind in [`KINDS`].
    pub kind: usize,
    /// The entries, without blank lines before or after.
    pub text: String,
}

/// Reads a fragment from its file name and text: the name is
/// `<name>.<kind>.md`, the name in `A-Z`, `a-z`, `0-9`, `.`, `_` and `-`,
/// and the text is one or more list items.
pub fn parse(file: &str, text: &str) -> Result<Fragment, String> {
    let kinds = KINDS.join(", ");
    let stem = file
        .strip_suffix(".md")
        .ok_or_else(|| format!("{DIR}/{file}: a fragment is a `.md` file"))?;
    let (name, kind) = stem.rsplit_once('.').ok_or_else(|| {
        format!("{DIR}/{file}: name it `<name>.<kind>.md`, the kind one of {kinds}")
    })?;
    let kind = KINDS
        .iter()
        .position(|k| *k == kind)
        .ok_or_else(|| format!("{DIR}/{file}: `{kind}` is not a kind; use one of {kinds}"))?;
    let name_ok = !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
    if !name_ok {
        return Err(format!(
            "{DIR}/{file}: the name before the kind may hold A-Z, a-z, 0-9, `.`, `_` and `-` only"
        ));
    }
    let text = text.trim_matches(['\n', '\r', ' ', '\t']);
    if !text.starts_with("- ") {
        return Err(format!(
            "{DIR}/{file}: write the entries as a Markdown list, each item starting with `- `"
        ));
    }
    Ok(Fragment {
        file: file.to_owned(),
        kind,
        text: text.to_owned(),
    })
}

/// A kind's section heading: `### Added`.
fn section(kind: usize) -> String {
    let name = KINDS[kind];
    format!("### {}{}", name[..1].to_uppercase(), &name[1..])
}

/// The lines of the `[Unreleased]` section: from its heading to the next
/// second-level heading.
fn unreleased(lines: &[String]) -> Result<(usize, usize), String> {
    let start = lines
        .iter()
        .position(|l| l == UNRELEASED)
        .ok_or_else(|| format!("{CHANGELOG} has no `{UNRELEASED}` section"))?;
    let end = lines[start + 1..]
        .iter()
        .position(|l| l.starts_with("## "))
        .map_or(lines.len(), |p| start + 1 + p);
    Ok((start, end))
}

/// The changelog with the fragments' entries at the top of their sections
/// of `[Unreleased]`, in the order given (newest first). A section the
/// section lacks is added where Keep a Changelog's order puts it.
pub fn assemble(changelog: &str, fragments: &[Fragment]) -> Result<String, String> {
    let mut lines: Vec<String> = changelog.lines().map(str::to_owned).collect();
    for kind in 0..KINDS.len() {
        let entries: Vec<&str> = fragments
            .iter()
            .filter(|f| f.kind == kind)
            .map(|f| f.text.as_str())
            .collect();
        if entries.is_empty() {
            continue;
        }
        let block: Vec<String> = entries.join("\n").lines().map(str::to_owned).collect();
        let (start, end) = unreleased(&lines)?;
        let heading = section(kind);
        if let Some(at) = lines[start..end].iter().position(|l| *l == heading) {
            let mut at = start + at + 1;
            while at < end && lines[at].trim().is_empty() {
                at += 1;
            }
            lines.splice(at..at, block);
            continue;
        }
        // A section after this kind in Keep a Changelog's order, if any.
        let later = lines[start..end]
            .iter()
            .position(|l| (kind + 1..KINDS.len()).any(|k| *l == section(k)));
        let at = later.map_or_else(
            || {
                let mut at = end;
                while at > start + 1 && lines[at - 1].trim().is_empty() {
                    at -= 1;
                }
                at
            },
            |p| start + p,
        );
        let mut new = Vec::new();
        if later.is_none() {
            new.push(String::new());
        }
        new.push(heading);
        new.push(String::new());
        new.extend(block);
        if later.is_some() {
            new.push(String::new());
        }
        lines.splice(at..at, new);
    }
    let mut out = lines.join("\n");
    out.push('\n');
    Ok(out)
}

/// The changelog with `[Unreleased]` turned into release `version` of
/// `date`, under a new, empty `[Unreleased]`.
pub fn release(changelog: &str, version: &str, date: &str) -> Result<String, String> {
    let parts: Vec<&str> = version.split('.').collect();
    let semver = parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
    if !semver {
        return Err(format!("`{version}` is not a version: MAJOR.MINOR.PATCH"));
    }
    let d = date.as_bytes();
    let dated = d.len() == 10
        && d[4] == b'-'
        && d[7] == b'-'
        && d.iter()
            .enumerate()
            .all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit());
    if !dated {
        return Err(format!("`{date}` is not a date: YYYY-MM-DD"));
    }
    if changelog
        .lines()
        .any(|l| l.starts_with(&format!("## [{version}]")))
    {
        return Err(format!("{CHANGELOG} already has a `[{version}]` section"));
    }
    let mut lines: Vec<String> = changelog.lines().map(str::to_owned).collect();
    let (start, _) = unreleased(&lines)?;
    lines.splice(
        start..=start,
        [
            UNRELEASED.to_owned(),
            String::new(),
            format!("## [{version}] - {date}"),
        ],
    );
    let mut out = lines.join("\n");
    out.push('\n');
    Ok(out)
}

/// Whether a change needs a fragment it lacks: it touches `crates/`, adds or
/// edits no fragment, and none of its commit messages carries the
/// [`NO_ENTRY`] trailer. `changed` lists the paths it changes, `messages`
/// its commit messages.
pub fn lacks_entry(changed: &[String], messages: &str) -> bool {
    let code = changed.iter().any(|p| p.starts_with("crates/"));
    let fragment = changed.iter().any(|p| {
        p.strip_prefix(DIR)
            .and_then(|r| r.strip_prefix('/'))
            .is_some_and(|f| f != README)
    });
    let waived = messages.lines().any(|l| {
        l.split_once(':').is_some_and(|(key, value)| {
            key.trim().eq_ignore_ascii_case("changelog")
                && value.trim().eq_ignore_ascii_case("none")
        })
    });
    code && !fragment && !waived
}

#[cfg(test)]
#[path = "../tests/unit/changelog.rs"]
mod tests;
