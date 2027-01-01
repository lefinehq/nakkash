//! Unit tests for `src/footage.rs`.

use super::*;

/// A fresh, resolved scratch folder for one test.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "nakkash-engine-footage-{}-{name}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create a scratch folder");
    nakkash_machine::real_path(&dir).expect("resolve the scratch folder")
}

/// Writes an empty file at `root/relative`, with its folders.
fn touch(root: &Path, relative: &str) -> PathBuf {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, b"").unwrap();
    path
}

#[test]
fn a_file_of_the_same_name_is_found_under_the_project_folder() {
    let root = scratch("by-name");
    let photo = touch(&root, "(Footage)/Photos/Beach.JPG");
    let index = Index::of(&root);
    let stored = r"D:\Author\Template\(Footage)\Photos\beach.jpg";
    assert_eq!(locate(stored, &root, &index), Some(photo));
    assert_eq!(locate("/author/elsewhere/missing.jpg", &root, &index), None);
}

#[test]
fn the_file_sharing_most_of_the_stored_folders_wins_then_the_shallowest() {
    let root = scratch("best");
    touch(&root, "a.png");
    touch(&root, "old/renders/a.png");
    let wanted = touch(&root, "deep/Footage/Logos/a.png");
    let index = Index::of(&root);
    let stored = "/Users/author/Project/Footage/Logos/a.png";
    assert_eq!(locate(stored, &root, &index), Some(wanted));
    // Sharing no folder, the shallowest of the same name is taken.
    assert_eq!(
        locate("/elsewhere/a.png", &root, &index),
        Some(root.join("a.png"))
    );
}

#[test]
fn a_stored_path_that_exists_is_taken_as_it_is() {
    let root = scratch("as-stored");
    let elsewhere = touch(&scratch("as-stored-elsewhere"), "logo.png");
    touch(&root, "logo.png");
    let index = Index::of(&root);
    assert_eq!(
        locate(elsewhere.to_str().unwrap(), &root, &index),
        Some(elsewhere)
    );
}

#[test]
fn the_walk_stops_at_its_depth() {
    let root = scratch("depth");
    let deep: String = (0..=DEPTH).map(|i| format!("d{i}/")).collect();
    touch(&root, &format!("{deep}far.png"));
    touch(&root, "near.png");
    let index = Index::of(&root);
    assert!(index.files.contains_key("near.png"));
    assert!(!index.files.contains_key("far.png"));
}

#[test]
fn a_found_file_is_written_relative_to_the_scene_or_absolute() {
    let root = scratch("written");
    let file = touch(&root, "project/(Footage)/a b.png");
    let scene = root.join("out/scenes");
    assert_eq!(
        written(&file, Some(&scene)).as_deref(),
        Some("../../project/(Footage)/a b.png")
    );
    assert_eq!(
        written(&file, Some(&root.join("project"))).as_deref(),
        Some("(Footage)/a b.png")
    );
    assert_eq!(written(&file, None).as_deref(), file.to_str());
}

#[test]
fn a_found_clip_is_read_for_its_codec_and_a_still_is_not() {
    let root = scratch("clips");
    let fixtures = Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../nakkash-video/tests/fixtures"
    ));
    for (name, copied) in [
        ("argb.mov", "Footage/argb.mov"),
        ("bframes.mp4", "Footage/movie.mp4"),
    ] {
        let path = root.join(copied);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::copy(fixtures.join(name), path).unwrap();
    }
    // Not a clip, and a still, which is never opened.
    touch(&root, "Footage/broken.mov");
    touch(&root, "Footage/photo.png");
    assert_eq!(
        video(&root.join("Footage/argb.mov")),
        Some(Video {
            codec: "QuickTime Animation".into(),
            decodes: true
        })
    );
    assert_eq!(
        video(&root.join("Footage/movie.mp4")),
        Some(Video {
            codec: "H.264".into(),
            // Through the system's decoder (D60).
            decodes: cfg!(target_os = "macos")
        })
    );
    assert_eq!(video(&root.join("Footage/broken.mov")), None);
    assert_eq!(video(&root.join("Footage/photo.png")), None);
}

#[test]
fn a_found_sound_is_read_for_its_format_by_its_first_bytes() {
    let root = scratch("sounds");
    let data = Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../nakkash-audio/tests/data"
    ));
    // Named for another format: the first bytes decide.
    fs::copy(data.join("s16.mp3"), root.join("song.wav")).unwrap();
    fs::write(root.join("song.m4a"), b"\0\0\0\x20ftypM4A \0\0\0\0").unwrap();
    touch(&root, "empty.wav");
    let sound = |name: &str| super::sound(&root.join(name));
    assert_eq!(
        sound("song.wav"),
        Some(Sound {
            format: "MP3".into(),
            decodes: true
        })
    );
    assert_eq!(
        sound("song.m4a"),
        Some(Sound {
            format: "an MP4 container (AAC)".into(),
            decodes: false
        })
    );
    assert_eq!(sound("empty.wav"), None);
}

#[test]
fn a_found_vector_file_is_read_for_its_page_art_and_what_it_cannot_draw() {
    let root = scratch("vectors");
    // Named for a picture: the first bytes decide.
    let logo = crate::test_support::pdf(
        40,
        30,
        "/ArtBox [5 10 25 20]",
        "/ExtGState << /G0 << /OP true >> >>",
        "/G0 gs 0 0 5 5 re f",
    );
    fs::write(root.join("logo.png"), logo).unwrap();
    fs::write(root.join("broken.ai"), "%PDF-1.7\nno objects").unwrap();
    touch(&root, "empty.ai");
    let vector = |name: &str| super::vector(&root.join(name));
    assert_eq!(
        vector("logo.png"),
        Some(Vector {
            format: "PDF".into(),
            reads: true,
            page: [40.0, 30.0],
            art: Some([5.0, 10.0, 20.0, 10.0]),
            unsupported: vec!["overprinting (drawn as if off)".into()],
        })
    );
    assert_eq!(vector("broken.ai").map(|v| v.reads), Some(false));
    assert_eq!(vector("empty.ai"), None);
}

/// Where the files of the sequence stored at `stored` are found under
/// `root`, relative to it.
fn sequence_under(root: &Path, stored: &str) -> Option<String> {
    let sequence = Sequence::parse(stored).expect("a sequence");
    let found = locate_sequence(stored, sequence, root, &Index::of(root))?;
    written(&found, Some(root))
}

#[test]
fn a_sequence_is_found_by_the_folder_holding_all_its_files() {
    let root = scratch("sequence");
    let stored = r"C:\work\Assets\Smoke_08\Smoke_[8-11].jpg";
    for number in 8..=10 {
        touch(&root, &format!("Assets/Smoke_08/smoke_{number:04}.JPG"));
        touch(&root, &format!("copy/smoke_{number:04}.jpg"));
    }
    // One file short everywhere.
    assert_eq!(sequence_under(&root, stored), None);
    touch(&root, "copy/smoke_0011.jpg");
    assert_eq!(
        sequence_under(&root, stored).as_deref(),
        Some("copy/smoke_[0008-0011].jpg")
    );
    // The folder that shares the stored path's wins, in its own letters.
    touch(&root, "Assets/Smoke_08/smoke_0011.JPG");
    assert_eq!(
        sequence_under(&root, stored).as_deref(),
        Some("Assets/Smoke_08/smoke_[0008-0011].JPG")
    );
}

#[test]
fn a_sequence_takes_only_files_numbered_one_way() {
    let root = scratch("sequence-digits");
    for name in ["a_9.png", "a_010.png", "a_11.png", "a_x.png", "a_.png"] {
        touch(&root, name);
    }
    assert_eq!(sequence_under(&root, "/x/a_[9-11].png"), None);
    touch(&root, "a_10.png");
    assert_eq!(
        sequence_under(&root, "/x/a_[9-11].png").as_deref(),
        Some("a_[9-11].png")
    );
    // A range no folder could hold is not walked.
    assert_eq!(sequence_under(&root, "/x/a_[9-4294967295].png"), None);
}

#[test]
fn a_sequence_whose_stored_folder_is_here_is_taken_from_it() {
    let root = scratch("sequence-stored");
    let elsewhere = scratch("sequence-stored-elsewhere");
    for folder in [&root, &elsewhere] {
        touch(folder, "a_01.png");
        touch(folder, "a_02.png");
    }
    let stored = format!("{}/a_[1-2].png", elsewhere.display());
    let sequence = Sequence::parse(&stored).unwrap();
    assert_eq!(
        locate_sequence(&stored, sequence, &root, &Index::of(&root)),
        Some(elsewhere.join("a_[01-02].png"))
    );
}
