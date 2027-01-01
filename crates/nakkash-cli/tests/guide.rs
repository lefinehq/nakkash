//! The output the guide pages show is what `nakkash` prints: each command a
//! page shows with its output is run on the example scene, in the page's
//! order, and every place the page shows that command must show that
//! output. A change to what a command prints fails here until the page
//! says the same.
//!
//! Only output that is the same on every platform is held here; a video
//! render's line names the platform's codec, and the pages say so.

mod support;

use std::fs;
use std::path::Path;
use std::process::Command;

use support::scratch;

/// The example scene the pages work on.
const LAUNCH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/launch.json");
/// A scene whose one layer rests partly below the frame, the pages'
/// `scene.json` with a problem to fix.
const OFFSCREEN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/offscreen.json");

/// How a page shows a command and its output.
#[derive(Clone, Copy)]
enum Layout {
    /// In one block: the command after `prefix`, then its output.
    Transcript { prefix: &'static str },
    /// The command after `prefix` in a `sh` block, then its output in a
    /// `text` block.
    Blocks { prefix: &'static str },
}

/// A command a page shows with its output.
struct Step {
    /// Its arguments, after `nakkash`.
    args: &'static [&'static str],
    /// The exit code it gives.
    code: i32,
}

/// A command that succeeds.
const fn ok(args: &'static [&'static str]) -> Step {
    Step { args, code: 0 }
}

/// A guide page and the commands it shows with their output, in order.
struct Page<'a> {
    /// The page, from the repository's root.
    path: &'static str,
    layout: Layout,
    steps: &'a [Step],
}

/// `arg` as a shell reads it: quoted when it holds anything but letters,
/// digits and `-./_:`.
fn quoted(arg: &str) -> String {
    match arg
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "-./_:".contains(c))
    {
        true => arg.to_owned(),
        false => format!("'{arg}'"),
    }
}

/// Every place `page` shows the command `shown`, each with the output the
/// page gives for it: what follows up to a blank line or the block's end.
fn shown_outputs(page: &str, layout: Layout, shown: &str) -> Vec<String> {
    let (opening, between) = match layout {
        Layout::Transcript { prefix } => (format!("{prefix}{shown}\n"), ""),
        Layout::Blocks { prefix } => (format!("```sh\n{prefix}{shown}\n```\n"), "\n```text\n"),
    };
    page.match_indices(&opening)
        .map(|(at, _)| {
            let rest = &page[at + opening.len()..];
            let rest = rest.strip_prefix(between).unwrap_or("<no output block>\n");
            let end = rest
                .find("\n\n")
                .map(|i| i + 1)
                .into_iter()
                .chain(rest.find("```"))
                .min()
                .unwrap_or(rest.len());
            rest[..end].to_owned()
        })
        .collect()
}

/// Runs each command `page` shows in a folder holding the example scene as
/// `examples/launch.json` and `my-film/launch.json` and the offscreen scene
/// as `scene.json`, and compares what it prints with what the page shows.
fn check_page(name: &str, page: &Page<'_>) {
    let dir = scratch(name);
    for (copy, scene) in [
        ("examples/launch.json", LAUNCH),
        ("my-film/launch.json", LAUNCH),
        ("scene.json", OFFSCREEN),
    ] {
        let copy = dir.join(copy);
        fs::create_dir_all(copy.parent().expect("a folder")).expect("a folder");
        fs::copy(scene, copy).expect("copy the scene");
    }
    let text = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(page.path),
    )
    .expect("the page");
    for Step { args, code } in page.steps {
        let out = Command::new(env!("CARGO_BIN_EXE_nakkash"))
            .env_remove("NAKKASH_LOG")
            .current_dir(&dir)
            .args(*args)
            .output()
            .expect("run nakkash");
        // A page shows paths with `/`.
        let slashed = |text: &str| text.replace(std::path::MAIN_SEPARATOR, "/");
        let printed = slashed(&String::from_utf8_lossy(&out.stdout));
        assert_eq!(
            out.status.code(),
            Some(*code),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let shown: Vec<String> = args.iter().map(|arg| quoted(arg)).collect();
        let shown = shown.join(" ");
        let outputs = shown_outputs(&text, page.layout, &shown);
        assert!(!outputs.is_empty(), "{}: `{shown}` is not shown", page.path);
        for output in outputs {
            assert_eq!(
                slashed(&output),
                printed,
                "{}: `{shown}` shows other output than nakkash prints",
                page.path
            );
        }
    }
}

#[test]
fn getting_started_shows_what_nakkash_prints() {
    check_page(
        "guide_getting_started",
        &Page {
            path: "docs/guide/getting-started.md",
            layout: Layout::Transcript {
                prefix: "cargo run -q -p nakkash-cli -- ",
            },
            steps: &[
                ok(&["check", "examples/launch.json"]),
                ok(&["at", "examples/launch.json", "1s", "title"]),
                ok(&["edit", "my-film/launch.json", "title fill=#FF0000"]),
                ok(&[
                    "render",
                    "examples/launch.json",
                    "--frames",
                    "0-29",
                    "--out",
                    "my-film/frames",
                ]),
            ],
        },
    );
}

#[test]
fn the_first_render_shows_what_nakkash_prints() {
    check_page(
        "guide_first_render",
        &Page {
            path: "docs/guide/first-render.md",
            layout: Layout::Blocks { prefix: "nakkash " },
            steps: &[ok(&["at", "my-film/launch.json", "1s", "title"])],
        },
    );
}

#[test]
fn the_page_for_agents_shows_what_nakkash_prints() {
    check_page(
        "guide_for_agents",
        &Page {
            path: "docs/guide/for-agents.md",
            layout: Layout::Blocks { prefix: "nakkash " },
            steps: &[
                ok(&["skill", "install", "--to", "project"]),
                ok(&["check", "scene.json"]),
                ok(&["check", "scene.json", "--measure"]),
                ok(&["edit", "scene.json", "card at=\"center 826\""]),
                ok(&["at", "examples/launch.json", "0.5s", "kicker", "title"]),
            ],
        },
    );
}

#[test]
fn a_shown_output_ends_at_a_blank_line_or_the_block() {
    let page = "```\n$ x a\nOK 1\n\n$ x a\nOK 2\n```\n";
    let layout = Layout::Transcript { prefix: "$ x " };
    assert_eq!(shown_outputs(page, layout, "a"), ["OK 1\n", "OK 2\n"]);
    let page = "```sh\nx a\n```\n\n```text\nOK 3\n```\n";
    let layout = Layout::Blocks { prefix: "x " };
    assert_eq!(shown_outputs(page, layout, "a"), ["OK 3\n"]);
}

#[test]
fn an_argument_is_quoted_as_a_shell_needs_it() {
    assert_eq!(quoted("examples/launch.json"), "examples/launch.json");
    assert_eq!(quoted("0-29"), "0-29");
    assert_eq!(quoted("card fill=#FF0000"), "'card fill=#FF0000'");
}
