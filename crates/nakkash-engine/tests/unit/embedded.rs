//! Unit tests for `src/embedded.rs`.

use super::*;

/// A fresh folder of its own.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nakkash-embedded-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("a folder");
    nakkash_machine::real_path(&dir).expect("a folder")
}

/// A file called `name`.
fn file(name: &str, font: bool) -> Embedded {
    Embedded {
        name: name.into(),
        bytes: name.as_bytes().to_vec(),
        font,
    }
}

#[test]
fn files_go_beside_the_scene_fonts_apart() {
    let dir = scratch("beside");
    let scene = dir.join("intro.json");
    let saved = save(&[file("a.png", false), file("b.ttf", true)], Some(&scene)).expect("saved");
    let folder = dir.join("intro_files");
    assert_eq!(saved.footage["a.png"], folder.join("a.png"));
    assert_eq!(saved.fonts, [folder.join("b.ttf")]);
    assert_eq!(fs::read(folder.join("a.png")).expect("the file"), b"a.png");
}

#[test]
fn a_name_cannot_lead_out_of_the_folder() {
    let dir = scratch("inside");
    let scene = dir.join("intro.json");
    let saved = save(&[file("../../out.png", false)], Some(&scene)).expect("saved");
    assert_eq!(
        saved.footage["../../out.png"],
        dir.join("intro_files/out.png")
    );
}

#[test]
fn without_a_scene_the_same_files_have_the_same_folder() {
    let of = |name| save(&[file(name, false)], None).expect("saved").footage[name].clone();
    assert_eq!(of("same.png"), of("same.png"));
    assert_ne!(of("same.png").parent(), of("other.png").parent());
}

#[test]
fn a_file_with_nothing_inside_makes_no_folder() {
    let dir = scratch("none");
    save(&[], Some(&dir.join("intro.json"))).expect("saved");
    assert!(!dir.join("intro_files").exists());
}
