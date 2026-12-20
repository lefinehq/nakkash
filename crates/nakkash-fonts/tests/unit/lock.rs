//! Unit tests for `src/lock.rs`.

use pretty_assertions::assert_eq;

use super::*;

fn font(postscript: &str) -> LockedFont {
    LockedFont {
        postscript: postscript.into(),
        family: "Montserrat".into(),
        version: "Version 3.100".into(),
        licence: Licence::Ofl,
        source: Origin {
            repository: "JulietaUla/Montserrat".into(),
            reference: "v3.100".into(),
            path: format!("otf/{postscript}.otf"),
        },
        sha256: Sha256::of(postscript.as_bytes()),
        size: 53144,
    }
}

#[test]
fn keeps_its_entries_in_order() {
    let lock = Lock::new(vec![
        font("Montserrat-Medium"),
        font("Montserrat-ExtraBold"),
        font("Montserrat-Medium"),
    ]);
    let names: Vec<_> = lock.fonts.iter().map(|f| f.postscript.as_str()).collect();
    assert_eq!(names, ["Montserrat-ExtraBold", "Montserrat-Medium"]);
}

#[test]
fn reads_what_it_writes() {
    let lock = Lock::new(vec![font("Montserrat-ExtraBold")]);
    assert_eq!(Lock::parse(&lock.to_json()).unwrap(), lock);
    assert!(lock.to_json().contains(r#""ref": "v3.100""#));
    assert!(lock.to_json().contains(r#""licence": "OFL-1.1""#));
}

#[test]
fn rejects_another_version_and_unknown_keys() {
    let lock = Lock::new(vec![font("Montserrat-ExtraBold")]).to_json();
    let later = lock.replace(r#""lock": 1"#, r#""lock": 2"#);
    assert!(
        Lock::parse(&later)
            .unwrap_err()
            .message
            .contains("version 2")
    );
    let extra = lock.replace(r#""lock": 1"#, r#""lock": 1, "url": "x""#);
    assert!(Lock::parse(&extra).is_err());
}

#[test]
fn a_lock_loads_each_file_once_in_its_order() {
    let mut italic = font("Montserrat-MediumItalic");
    italic.sha256 = font("Montserrat-Bold").sha256;
    let lock = Lock::new(vec![
        font("Montserrat-Medium"),
        italic,
        font("Montserrat-Bold"),
    ]);
    let files: Vec<&str> = lock.files().map(|f| f.postscript.as_str()).collect();
    assert_eq!(files, ["Montserrat-Bold", "Montserrat-Medium"]);
}
