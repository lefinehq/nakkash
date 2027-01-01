//! A scene written to another folder keeps reading its files: the paths
//! it names relative to its own folder are written relative to the new
//! one.

use std::path::{Component, Path, Prefix};

use serde_json::Value as Json;

/// The keys whose string values are files relative to the scene's folder:
/// the scene's `fonts`, and a layer's `image`, `video` and `audio`.
const FILES: [&str; 3] = ["image", "video", "audio"];

/// Whether a file is named from the folder that names it, so it is written
/// anew when that folder changes. `/a.png` is not: on Windows it leaves out
/// its drive, and still starts at a root.
pub(crate) fn follows_its_folder(file: &str) -> bool {
    let file = Path::new(file);
    file.is_relative() && !file.has_root()
}

/// Rewrites every relative file `raw` names from the folder `from` to the
/// folder `to`: in its layers, its compositions, its slots and its styles. A
/// value that follows a slot, `"$logo"`, names no file and is left as it is.
pub(crate) fn files(raw: &mut Json, from: &Path, to: &Path) {
    let moved = |path: &mut String| {
        if !nakkash_format::slots::is_reference(path)
            && follows_its_folder(path)
            && let Some(relative) = relative(&from.join(path.as_str()), to)
        {
            *path = relative;
        }
    };
    if let Some(Json::Array(fonts)) = raw.get_mut("fonts") {
        fonts
            .iter_mut()
            .filter_map(|font| match font {
                Json::String(path) => Some(path),
                _ => None,
            })
            .for_each(moved);
    }
    fn walk(json: &mut Json, moved: &dyn Fn(&mut String)) {
        match json {
            Json::Object(fields) => {
                for (key, value) in fields.iter_mut() {
                    match (FILES.contains(&key.as_str()), value) {
                        (true, Json::String(path)) => moved(path),
                        (_, value) => walk(value, moved),
                    }
                }
            }
            Json::Array(items) => items.iter_mut().for_each(|item| walk(item, moved)),
            _ => {}
        }
    }
    for key in ["layers", "comps", "slots", "styles"] {
        if let Some(part) = raw.get_mut(key) {
            walk(part, &moved);
        }
    }
}

/// `path` relative to the folder `base`, as [`relative`] writes it: how an
/// instance's file is named from its template's folder ([D91]).
///
/// [D91]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D091-an-agent-fills-a-template-through-a-pinned-instance-a-brief.md
pub(crate) fn relative_to(path: &Path, base: &Path) -> Option<String> {
    relative(path, base)
}

/// The drive or the share `path` is on, with `/` between its parts; empty
/// where paths have none.
fn volume(path: &Path) -> String {
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return String::new();
    };
    match prefix.kind() {
        Prefix::Disk(drive) | Prefix::VerbatimDisk(drive) => {
            format!("{}:", char::from(drive.to_ascii_uppercase()))
        }
        Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => {
            format!("//{}/{}", server.to_string_lossy(), share.to_string_lossy())
        }
        _ => prefix.as_os_str().to_string_lossy().replace('\\', "/"),
    }
}

/// Whether a path from one of these absolute paths to the other exists: none
/// leads from one drive to another.
pub(crate) fn on_one_volume(a: &Path, b: &Path) -> bool {
    volume(a).eq_ignore_ascii_case(&volume(b))
}

/// `path` relative to the folder `base`, both made absolute, written with
/// `/`; absolute when they are on two drives.
fn relative(path: &Path, base: &Path) -> Option<String> {
    let path = std::path::absolute(path).ok()?;
    let base = std::path::absolute(base).ok()?;
    let clean = |p: &Path| -> Vec<String> {
        let mut parts: Vec<String> = Vec::new();
        for component in p.components() {
            match component {
                Component::ParentDir => _ = parts.pop(),
                Component::Normal(part) => parts.push(part.to_string_lossy().into_owned()),
                Component::CurDir | Component::RootDir | Component::Prefix(_) => {}
            }
        }
        parts
    };
    let (parts, from) = (clean(&path), clean(&base));
    if !on_one_volume(&path, &base) {
        return Some(format!("{}/{}", volume(&path), parts.join("/")));
    }
    let shared = parts.iter().zip(&from).take_while(|(a, b)| a == b).count();
    let ups = std::iter::repeat_n("..".to_owned(), from.len() - shared);
    let parts: Vec<String> = ups.chain(parts[shared..].iter().cloned()).collect();
    Some(match parts.is_empty() {
        true => ".".to_owned(),
        false => parts.join("/"),
    })
}

#[cfg(test)]
#[path = "../tests/unit/relocate.rs"]
mod tests;
