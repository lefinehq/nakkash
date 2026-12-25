//! The releases a [`Source`] holds, and the files in them that may be the
//! faces asked for.

use std::collections::BTreeMap;

use base64::Engine;
use nakkash_format::{Diagnostic, Kind, Result};
use serde::Deserialize;

use nakkash_text::{FontAsk, name_key};

use super::http::Http;
use super::sources::{GOOGLE_FONTS, Source};
use crate::{Licence, Origin, Sha256};

/// The most commits of one Google Fonts folder listed, a hundred a page.
const MAX_COMMIT_PAGES: usize = 10;

/// One release of a family: a tag of its repository, or a commit of Google
/// Fonts that touched its folder.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Release {
    /// The repository, `owner/name`.
    pub repository: String,
    /// The tag (as jsDelivr names it) or commit.
    pub reference: String,
    /// How the release is shown: the repository and the tag, or the date
    /// and the commit.
    pub label: String,
    /// The licence its fonts are under.
    pub licence: Licence,
    /// Where its font files are listed, read when the release is.
    pub listing: Listing,
}

/// Where a release's font files are listed.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Listing {
    /// jsDelivr's listing of a tag, with hashes, else GitHub's tree of it.
    Tag,
    /// The `METADATA.pb` of a Google Fonts folder at the commit.
    Metadata {
        /// The folder.
        folder: String,
    },
}

/// A font file of a release.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RemoteFile {
    /// Its path in the repository.
    pub path: String,
    /// Its hash, where the listing gives one.
    pub sha256: Option<Sha256>,
    /// The PostScript name the listing gives for it, if any; a variable
    /// font's listing names only its first instance.
    pub postscript: Option<String>,
}

impl RemoteFile {
    /// Its name without folders or extension.
    fn stem(&self) -> &str {
        let name = self.path.rsplit('/').next().unwrap_or(&self.path);
        name.rsplit_once('.').map_or(name, |(stem, _)| stem)
    }

    /// Its folder and extension: files that share them are one flavour of
    /// a release, such as its CFF fonts or its hinted TrueType fonts.
    fn flavour(&self) -> (String, String) {
        let (folder, name) = self.path.rsplit_once('/').unwrap_or(("", &self.path));
        let extension = name.rsplit_once('.').map_or("", |(_, e)| e);
        (folder.to_owned(), extension.to_ascii_lowercase())
    }

    /// Whether it looks like a variable font, which may hold many faces.
    fn is_variable(&self) -> bool {
        let stem = self.stem();
        stem.contains('[') || stem.ends_with("VF") || stem.contains("Variable")
    }

    /// Whether it may hold the face `ask` asks for, by its name alone: a
    /// static file named for it as a PostScript name (by its stem or the
    /// name its listing gives, compared as names are, [`name_key`]), a
    /// variable font of its slant, or any file of the family it names. Only the faces the file's own `name` table
    /// gives decide, once it is read.
    fn may_hold(&self, ask: &FontAsk) -> bool {
        let name = ask.name.as_str();
        let named = match self.is_variable() {
            false => {
                let wanted = name_key(name);
                [Some(self.stem()), self.postscript.as_deref()]
                    .into_iter()
                    .flatten()
                    .any(|own| name_key(own) == wanted)
            }
            true => is_italic(self.stem()) == is_italic(name),
        };
        named || self.is_of(name)
    }

    /// Whether its name says it is a file of `family`, as names are
    /// compared ([`name_key`]), with or without a mark of a variable font:
    /// `IBMPlexMono-Medium.ttf` is a file of `IBM Plex Mono`, and
    /// `Inter-Italic[opsz,wght].ttf` and `InterVariable.ttf` are files of
    /// `Inter`; `InterVariable.ttf` is one of `Inter Variable` too.
    pub(crate) fn is_of(&self, family: &str) -> bool {
        let stem = self.stem();
        let part = stem.split(['-', '[']).next().unwrap_or(stem);
        let (key, family) = (name_key(part), name_key(family));
        let unmarked = VARIABLE_MARKS
            .iter()
            .find_map(|mark| key.strip_suffix(mark).filter(|rest| !rest.is_empty()));
        !family.is_empty() && (key == family || unmarked == Some(family.as_str()))
    }
}

/// What a variable font's file name may end its family with, as names are
/// compared: `InterVariable.ttf`, `MontserratVF.ttf`.
const VARIABLE_MARKS: &[&str] = &["variable", "vf"];

/// Whether a file stem or a PostScript name is an italic one.
fn is_italic(name: &str) -> bool {
    name_key(name).contains("italic")
}

/// The files of one flavour of a release that may hold each face asked
/// for: the index of the ask, and its files in the order a render would
/// take them.
pub(crate) type Pick = Vec<(usize, Vec<RemoteFile>)>;

/// Whether `path` is a font file a render can read.
fn is_font(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".ttf") || lower.ends_with(".otf")
}

impl Release {
    /// Its font files, from its listing.
    pub(crate) fn files(&self, http: &Http) -> Result<Vec<RemoteFile>> {
        match &self.listing {
            Listing::Tag => tag_files(http, &self.repository, &self.reference),
            Listing::Metadata { folder } => metadata(http, folder, &self.reference),
        }
    }

    /// The flavours of `files` that may hold some of `asks`, in order of
    /// folder and extension, each with the files that may hold each face:
    /// static files before variable ones, each in path order. A render
    /// that loads them in that order takes the first face that answers,
    /// so that is the file a fetch keeps.
    pub(crate) fn candidates(files: &[RemoteFile], asks: &[FontAsk]) -> Vec<Pick> {
        let mut flavours: BTreeMap<(String, String), Vec<&RemoteFile>> = BTreeMap::new();
        for file in files {
            flavours.entry(file.flavour()).or_default().push(file);
        }
        flavours
            .into_values()
            .filter_map(|mut files| {
                files.sort_by(|a, b| (a.is_variable(), &a.path).cmp(&(b.is_variable(), &b.path)));
                let picked: Pick = asks
                    .iter()
                    .enumerate()
                    .filter_map(|(i, ask)| {
                        let holding: Vec<RemoteFile> = files
                            .iter()
                            .filter(|f| f.may_hold(ask))
                            .map(|f| (*f).clone())
                            .collect();
                        (!holding.is_empty()).then_some((i, holding))
                    })
                    .collect();
                (!picked.is_empty()).then_some(picked)
            })
            .collect()
    }

    /// The files of one flavour of `files`, the first in order of folder
    /// and extension that has any, that are files of `family` by their
    /// names ([`RemoteFile::is_of`]), in path order: what a family offers,
    /// read when nothing asked for named a file of it.
    pub(crate) fn family_files(files: &[RemoteFile], family: &str) -> Vec<RemoteFile> {
        let mut flavours: BTreeMap<(String, String), Vec<RemoteFile>> = BTreeMap::new();
        for file in files.iter().filter(|f| f.is_of(family)) {
            flavours
                .entry(file.flavour())
                .or_default()
                .push(file.clone());
        }
        let mut first = flavours.into_values().next().unwrap_or_default();
        first.sort_by(|a, b| a.path.cmp(&b.path));
        first
    }
}

/// Where a file of `origin` is downloaded from: GitHub's raw files, at the
/// tag or commit. They are not counted against the API's limit, and their
/// entity tags follow the content, so a file unchanged between releases is
/// downloaded once.
pub(crate) fn url(origin: &Origin) -> String {
    format!(
        "https://raw.githubusercontent.com/{}/{}/{}",
        origin.repository,
        origin.reference,
        encode_path(&origin.path)
    )
}

/// `path` with every byte outside the unreserved set and `/` escaped, as
/// the brackets of `Montserrat[wght].ttf` must be.
fn encode_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for byte in path.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                out.push(char::from(byte));
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// The releases `source` holds, newest first.
pub(crate) fn releases(http: &Http, source: &Source) -> Result<Vec<Release>> {
    let licence = source.licence().ok_or_else(|| {
        Diagnostic::new(
            Kind::Invalid,
            format!("{source:?} is not under an open licence"),
        )
    })?;
    match source {
        Source::GitHub { github, .. } => tags(http, github, licence),
        Source::Google { google } => commits(http, google, licence),
    }
}

/// A repository's tags, from GitHub, newest first.
fn tags(http: &Http, repository: &str, licence: Licence) -> Result<Vec<Release>> {
    #[derive(Deserialize)]
    struct Tag {
        name: String,
    }
    let path = format!("repos/{repository}/tags?per_page=100");
    let Some(value) = http.github(&path)? else {
        return Ok(Vec::new());
    };
    let tags: Vec<Tag> = from_value(&path, value)?;
    Ok(tags
        .into_iter()
        .map(|tag| Release {
            repository: repository.to_owned(),
            label: format!("{repository} {}", tag.name),
            reference: tag.name,
            licence,
            listing: Listing::Tag,
        })
        .collect())
}

/// The font files of a tag: listed with their hashes by jsDelivr, or by
/// GitHub's tree of the tag where jsDelivr will not list it (a repository
/// over its size limit).
fn tag_files(http: &Http, repository: &str, tag: &str) -> Result<Vec<RemoteFile>> {
    #[derive(Deserialize)]
    struct Files {
        files: Vec<Listed>,
    }
    #[derive(Deserialize)]
    struct Listed {
        name: String,
        hash: String,
    }
    #[derive(Deserialize)]
    struct Tree {
        tree: Vec<Entry>,
    }
    #[derive(Deserialize)]
    struct Entry {
        path: String,
        #[serde(rename = "type")]
        kind: String,
    }
    let url = format!("https://data.jsdelivr.com/v1/packages/gh/{repository}@{tag}?structure=flat");
    if let Some(body) = http.listing(&url)? {
        return Ok(json::<Files>(&url, &body)?
            .files
            .into_iter()
            .filter(|file| is_font(&file.name))
            .map(|file| RemoteFile {
                path: file.name.trim_start_matches('/').to_owned(),
                sha256: base64::engine::general_purpose::STANDARD
                    .decode(&file.hash)
                    .ok()
                    .and_then(|bytes| <[u8; 32]>::try_from(bytes).ok())
                    .map(Sha256::from_bytes),
                postscript: None,
            })
            .collect());
    }
    let path = format!("repos/{repository}/git/trees/{tag}?recursive=1");
    let Some(value) = http.github(&path)? else {
        return Ok(Vec::new());
    };
    Ok(from_value::<Tree>(&path, value)?
        .tree
        .into_iter()
        .filter(|entry| entry.kind == "blob" && is_font(&entry.path))
        .map(|entry| RemoteFile {
            path: entry.path,
            sha256: None,
            postscript: None,
        })
        .collect())
}

fn from_value<T: for<'de> Deserialize<'de>>(path: &str, value: serde_json::Value) -> Result<T> {
    serde_json::from_value(value)
        .map_err(|e| Diagnostic::new(Kind::Invalid, format!("GitHub's {path}: {e}")))
}

/// The commits of Google Fonts that touched `folder`, newest first.
fn commits(http: &Http, folder: &str, licence: Licence) -> Result<Vec<Release>> {
    #[derive(Deserialize)]
    struct Commit {
        sha: String,
        commit: Details,
    }
    #[derive(Deserialize)]
    struct Details {
        committer: Person,
    }
    #[derive(Deserialize)]
    struct Person {
        date: String,
    }
    let mut commits: Vec<Commit> = Vec::new();
    for page in 1..=MAX_COMMIT_PAGES {
        let path = format!("repos/{GOOGLE_FONTS}/commits?path={folder}&per_page=100&page={page}");
        let Some(value) = http.github(&path)? else {
            break;
        };
        let found: Vec<Commit> = from_value(&path, value)?;
        let full = found.len() == 100;
        commits.extend(found);
        if !full {
            break;
        }
    }
    Ok(commits
        .into_iter()
        .map(|commit| {
            let date = commit
                .commit
                .committer
                .date
                .get(..10)
                .unwrap_or_default()
                .to_owned();
            Release {
                repository: GOOGLE_FONTS.to_owned(),
                label: format!(
                    "{GOOGLE_FONTS} {date} {}",
                    commit.sha.get(..7).unwrap_or(&commit.sha)
                ),
                reference: commit.sha,
                licence,
                listing: Listing::Metadata {
                    folder: folder.to_owned(),
                },
            }
        })
        .collect())
}

/// The font files the `METADATA.pb` of Google Fonts' `folder` lists at
/// `commit`; none where the folder is absent.
fn metadata(http: &Http, folder: &str, commit: &str) -> Result<Vec<RemoteFile>> {
    let url =
        format!("https://raw.githubusercontent.com/{GOOGLE_FONTS}/{commit}/{folder}/METADATA.pb");
    let Some(metadata) = http.get_immutable(&url)? else {
        return Ok(Vec::new());
    };
    Ok(metadata_files(&String::from_utf8_lossy(&metadata))
        .into_iter()
        .filter(|(filename, _)| is_font(filename))
        .map(|(filename, postscript)| RemoteFile {
            path: format!("{folder}/{filename}"),
            sha256: None,
            postscript,
        })
        .collect())
}

/// The `filename` and `post_script_name` of every `fonts` block of a
/// Google Fonts `METADATA.pb` (protobuf text format).
fn metadata_files(text: &str) -> Vec<(String, Option<String>)> {
    let mut files = Vec::new();
    let mut depth = 0usize;
    let mut current: Option<(Option<String>, Option<String>)> = None;
    for line in text.lines().map(str::trim) {
        if line.ends_with('{') {
            depth += 1;
            if depth == 1 && line.trim_end_matches('{').trim() == "fonts" {
                current = Some((None, None));
            }
            continue;
        }
        if line == "}" {
            if depth == 1
                && let Some((Some(filename), postscript)) = current.take()
            {
                files.push((filename, postscript));
            }
            depth = depth.saturating_sub(1);
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim().trim_matches('"').to_owned();
        if let Some((filename, postscript)) = current.as_mut().filter(|_| depth == 1) {
            match key.trim() {
                "filename" => *filename = Some(value),
                "post_script_name" => *postscript = Some(value),
                _ => {}
            }
        }
    }
    files
}

fn json<T: for<'de> Deserialize<'de>>(url: &str, body: &[u8]) -> Result<T> {
    serde_json::from_slice(body).map_err(|e| {
        Diagnostic::new(
            Kind::Invalid,
            format!("{url} is not what it should be: {e}"),
        )
    })
}

#[cfg(test)]
#[path = "../../tests/unit/fetch/releases.rs"]
mod tests;
