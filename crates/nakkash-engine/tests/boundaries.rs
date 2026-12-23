//! D37, D38, D39, D46, D48, D80 and D81. Engines stay behind our own types. No crate's public API names an
//! engine (the shaper, the rasteriser, the parsers): a `pub` line in any
//! crate's source that names one fails here, with where. Vocabulary crates
//! (`kurbo`, `peniko`, `linebender_resource_handle`) are allowed.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The engines no public API may name.
const ENGINES: &[&str] = &[
    "parley",
    "fontique",
    "harfrust",
    "skrifa",
    "read_fonts",
    "vello_cpu",
    "vello_common",
    "fearless_simd",
    "binrw",
    "winnow",
    "png",
    "ureq",
    "boa_engine",
    "boa_parser",
    "boa_ast",
    "boa_interner",
    "rav1e",
    "hayro_syntax",
    "hayro_interpret",
    "mp4_atom",
    "objc2_core_foundation",
    "objc2_core_media",
    "objc2_core_video",
    "objc2_video_toolbox",
];

/// The workspace's crates folder.
const CRATES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/..");

/// Every Rust file under `dir`.
fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("read a source folder") {
        let path = entry.expect("a folder entry").path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn no_public_api_names_an_engine() {
    let mut files = Vec::new();
    for krate in fs::read_dir(CRATES).expect("read the crates folder") {
        let src = krate.expect("a crate").path().join("src");
        if src.is_dir() {
            sources(&src, &mut files);
        }
    }
    let mut found = Vec::new();
    for file in &files {
        let text = fs::read_to_string(file).expect("read a source file");
        for (number, line) in text.lines().enumerate() {
            let line = line.trim_start();
            // `pub(crate)` and narrower are not public.
            if !line.starts_with("pub ") {
                continue;
            }
            for engine in ENGINES {
                if line.contains(&format!("{engine}::")) || line.contains(&format!("use {engine}"))
                {
                    found.push(format!("{}:{}: {line}", file.display(), number + 1));
                }
            }
        }
    }
    assert!(files.len() > 50, "only {} source files", files.len());
    assert!(
        found.is_empty(),
        "public lines that name an engine:\n{}",
        found.join("\n")
    );
}

/// Network clients (D39).
const NETWORK: &[&str] = &["ureq", "reqwest", "hyper", "curl", "isahc", "attohttpc"];

/// The script engine (D38).
const SCRIPT: &[&str] = &["boa_engine", "boa_parser", "boa_ast", "boa_interner"];

/// Every crate of the workspace, by name.
fn crates() -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(CRATES)
        .expect("read the crates folder")
        .map(|entry| entry.expect("a crate").path())
        .filter(|dir| dir.join("Cargo.toml").is_file())
        .map(|dir| dir.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// The packages `krate` links in a build of its own with its default
/// features, dev-dependencies left out: its resolved graph, as Cargo builds
/// it, so a dependency reached through another crate or a feature counts.
fn linked(krate: &str) -> Vec<String> {
    let out = Command::new(env!("CARGO"))
        .args(["tree", "--offline", "--quiet", "-p", krate])
        .args(["-e", "normal", "--prefix", "none", "--format", "{p}"])
        .current_dir(CRATES)
        .output()
        .expect("run cargo tree");
    assert!(
        out.status.success(),
        "cargo tree -p {krate}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let mut names: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| line.split(' ').next())
        .map(str::to_owned)
        .collect();
    names.sort();
    names.dedup();
    names
}

/// The crates of the workspace, other than `allowed`, that link one of
/// `banned`, each with what it links.
fn linking(banned: &[&str], allowed: &[&str]) -> Vec<String> {
    crates()
        .into_iter()
        .filter(|krate| !allowed.contains(&krate.as_str()))
        .filter_map(|krate| {
            let found: Vec<String> = linked(&krate)
                .into_iter()
                .filter(|name| banned.contains(&name.as_str()))
                .collect();
            (!found.is_empty()).then(|| format!("{krate}: {}", found.join(", ")))
        })
        .collect()
}

/// D39: a render never reaches the network. Only the CLI, which runs
/// `nakkash fonts fetch` and turns on the font crate's `fetch` feature, links
/// a network client.
#[test]
fn nothing_that_renders_can_reach_the_network() {
    let found = linking(NETWORK, &["nakkash", "nakkash-cli"]);
    assert!(
        found.is_empty(),
        "only the CLI may reach the network (D39):\n{}",
        found.join("\n")
    );
}

/// D38: a render never runs JavaScript. Only the script crate itself and
/// the CLI, which turns on the import's `bake` feature, link the script
/// engine; the engine crate renders and imports without it.
#[test]
fn nothing_that_renders_links_the_script_engine() {
    let found = linking(SCRIPT, &["nakkash", "nakkash-cli", "nakkash-expr"]);
    assert!(
        found.is_empty(),
        "only the CLI's import may run expressions (D38):\n{}",
        found.join("\n")
    );
}

/// D80: inference lives in `nakkash-ml` and `nakkash-onnx`, and only the
/// CLI, behind its `ml` feature, links them; what reads, compiles or draws
/// a scene reads baked assets through `nakkash-baked` and never infers.
#[test]
fn nothing_that_renders_links_inference() {
    let inference = ["nakkash-ml", "nakkash-onnx"];
    let found = linking(
        &inference,
        &["nakkash", "nakkash-cli", "nakkash-ml", "nakkash-onnx"],
    );
    assert!(
        found.is_empty(),
        "only the CLI may link the inference crates (D80):\n{}",
        found.join("\n")
    );
}

/// D81: the inference runtime's binding is reached only through
/// `nakkash-onnx`, which loads the locked runtime library.
#[test]
fn only_the_runtime_crate_links_the_runtime_binding() {
    let found = linking(
        &["ort", "ort-sys"],
        &["nakkash", "nakkash-cli", "nakkash-onnx"],
    );
    assert!(
        found.is_empty(),
        "only nakkash-onnx may link the runtime binding (D81):\n{}",
        found.join("\n")
    );
}

/// D46: video is the CLI's last step. No crate that reads, compiles or
/// draws a scene links the encoder; frames reach it through the CLI.
#[test]
fn nothing_that_renders_links_the_encoder() {
    let found = linking(
        &["nakkash-encode"],
        &["nakkash", "nakkash-cli", "nakkash-encode"],
    );
    assert!(
        found.is_empty(),
        "only the CLI may link the encoder (D46):\n{}",
        found.join("\n")
    );
}

/// D46 and D60: the binding to the system's codecs is reached only through
/// the crates that put it behind their codec traits, `nakkash-encode` for
/// encoding and `nakkash-video` for decoding, so nothing that draws a scene
/// calls its encoder.
#[test]
fn the_system_codecs_are_reached_only_through_the_codec_crates() {
    let through = ["nakkash-encode", "nakkash-video", "nakkash-videotoolbox"];
    let found: Vec<String> = crates()
        .into_iter()
        .filter(|krate| !through.contains(&krate.as_str()))
        .filter(|krate| direct(krate).iter().any(|d| d == "nakkash-videotoolbox"))
        .collect();
    assert!(
        found.is_empty(),
        "crates that depend on nakkash-videotoolbox directly (D46, D60): {}",
        found.join(", ")
    );
}

/// The packages `krate` depends on directly, dev-dependencies left out.
fn direct(krate: &str) -> Vec<String> {
    let out = Command::new(env!("CARGO"))
        .args(["tree", "--offline", "--quiet", "-p", krate, "--depth", "1"])
        .args(["-e", "normal", "--prefix", "none", "--format", "{p}"])
        .current_dir(CRATES)
        .output()
        .expect("run cargo tree");
    assert!(
        out.status.success(),
        "cargo tree -p {krate}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .skip(1)
        .filter_map(|line| line.split(' ').next())
        .map(str::to_owned)
        .collect()
}

/// Encoders under the GPL, or software encoders of patented codecs
/// compiled in (D13).
const BARRED_CODECS: &[&str] = &[
    "x264",
    "x264-sys",
    "x265",
    "x265-sys",
    "ffmpeg-next",
    "ffmpeg-sys-next",
    "rsmpeg",
    "rusty_ffmpeg",
];

/// D13: the binary holds no GPL encoder and no H.264 or HEVC software
/// encoder compiled in. OpenH264 may come only as a binary loaded at run
/// time, so its `source` feature, which compiles it in, is never on.
#[test]
fn no_barred_encoder_is_compiled_in() {
    let found = linking(BARRED_CODECS, &[]);
    assert!(
        found.is_empty(),
        "barred encoders (D13):\n{}",
        found.join("\n")
    );
    let out = Command::new(env!("CARGO"))
        .args([
            "tree",
            "--offline",
            "--quiet",
            "--workspace",
            "-e",
            "normal",
        ])
        .args(["--prefix", "none", "--format", "{p} [{f}]"])
        .current_dir(CRATES)
        .output()
        .expect("run cargo tree");
    assert!(
        out.status.success(),
        "cargo tree: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let compiled: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter(|line| line.starts_with("openh264"))
        .filter(|line| line.contains("[source") || line.contains(",source"))
        .map(str::to_owned)
        .collect();
    assert!(
        compiled.is_empty(),
        "OpenH264 compiled in (D13):\n{}",
        compiled.join("\n")
    );
}

/// The crates that may hold unsafe code (D48): platform bindings, and the
/// one call that sets a vector's length once its spare room is written in
/// parallel (`nakkash-fill`).
const UNSAFE_ALLOWED: &[&str] = &["nakkash-fill", "nakkash-machine", "nakkash-videotoolbox"];

/// D48: every other crate takes the workspace's lints, which forbid unsafe
/// code, so the compiler holds the line; and `nakkash-fill`, which is not a
/// platform binding, denies unsafe code but for its one block.
#[test]
fn only_listed_crates_leave_the_workspace_lints() {
    let found: Vec<String> = crates()
        .into_iter()
        .filter(|krate| !UNSAFE_ALLOWED.contains(&krate.as_str()))
        .filter(|krate| {
            let manifest = fs::read_to_string(Path::new(CRATES).join(krate).join("Cargo.toml"))
                .expect("read a manifest");
            !manifest.contains("[lints]\nworkspace = true")
        })
        .collect();
    assert!(
        found.is_empty(),
        "crates without the workspace's lints (D48): {}",
        found.join(", ")
    );
    let workspace = fs::read_to_string(Path::new(CRATES).join("../Cargo.toml")).expect("read");
    assert!(
        workspace.contains("unsafe_code = \"forbid\""),
        "the workspace forbids unsafe code"
    );
}

/// D48: `nakkash-fill`, which is not a platform binding, denies unsafe code
/// and lets exactly one unsafe block through. No lint counts what a crate
/// lets through (and `forbid` would refuse the one allow), so its sources,
/// the unit tests compiled into it and its own tests alike, are read: the
/// lint is named once in all of them, by an `allow` or an `expect` on an
/// item, never on a module or the crate, and that item is the one unsafe
/// block, the only unsafe code anywhere in them.
#[test]
fn nakkash_fill_lets_one_unsafe_block_through() {
    let krate = Path::new(CRATES).join("nakkash-fill");
    let manifest = fs::read_to_string(krate.join("Cargo.toml")).expect("read the manifest");
    assert!(
        manifest.contains("unsafe_code = \"deny\""),
        "nakkash-fill denies unsafe code"
    );
    let mut files = Vec::new();
    sources(&krate.join("src"), &mut files);
    sources(&krate.join("tests"), &mut files);
    let lines: Vec<(PathBuf, String)> = files
        .iter()
        .flat_map(|file| {
            let text = fs::read_to_string(file).expect("read a source");
            text.lines()
                .map(|line| (file.clone(), line.trim().to_owned()))
                .collect::<Vec<_>>()
        })
        .collect();
    let named: Vec<usize> = (0..lines.len())
        .filter(|&i| lines[i].1.contains("unsafe_code"))
        .collect();
    let [at] = named[..] else {
        panic!(
            "unsafe_code named {} times, not once: {:?}",
            named.len(),
            named.iter().map(|&i| &lines[i]).collect::<Vec<_>>()
        );
    };
    let (file, attribute) = &lines[at];
    assert!(
        ["#[allow(unsafe_code", "#[expect(unsafe_code"]
            .iter()
            .any(|outer| attribute.starts_with(outer)),
        "{}: unsafe code is let through by `{attribute}`, not by an allow on one block",
        file.display()
    );
    assert_eq!(
        lines.get(at + 1).map(|(_, line)| line.as_str()),
        Some("unsafe {"),
        "{}: the allow is on an unsafe block",
        file.display()
    );
    let unsafe_code: Vec<&(PathBuf, String)> = lines
        .iter()
        .filter(|(_, line)| {
            [
                "unsafe {",
                "unsafe fn",
                "unsafe impl",
                "unsafe extern",
                "unsafe trait",
            ]
            .iter()
            .any(|keyword| line.contains(keyword))
        })
        .collect();
    assert_eq!(
        unsafe_code.len(),
        1,
        "unsafe code in nakkash-fill: {unsafe_code:?}"
    );
}
