//! Unit tests for `src/compiled/link.rs`: the link line reads as the
//! toolchain prints it, its inputs are the files it links, and its flags
//! are equal for two builds of trees that link alike.

use std::path::{Path, PathBuf};

use super::*;

/// A link line as `--print link-args` writes one on macOS.
const MACOS: &str = concat!(
    r#"env -u IPHONEOS_DEPLOYMENT_TARGET LC_ALL="C" PATH="/a:/b" "cc" "-arch" "arm64" "#,
    r#""/var/folders/x/T/rustcAbC123/symbols.o" "/w/target/release/deps/nakkash-0123456789abcdef.nakkash.89abcdef01234567-cgu.0.rcgu.o" "#,
    r#""/w/target/release/deps/libnakkash_engine-fedcba9876543210.rlib" "#,
    r#""-L" "/w/target/release/build/ring-0011223344556677/out" "-lSystem" "#,
    r#""-o" "/w/target/release/deps/nakkash-0123456789abcdef" "-Wl,-dead_strip" "a \"quoted\" \\ arg\u{e9}""#,
    "\n"
);

#[test]
fn the_line_reads_as_the_program_and_its_arguments() {
    let link = Link::read(MACOS).unwrap();
    assert_eq!(link.program, "cc");
    assert_eq!(link.args.first().map(String::as_str), Some("-arch"));
    // Escapes are read: quotes, backslashes and a code point.
    assert_eq!(link.args.last().unwrap(), "a \"quoted\" \\ argé");
}

#[test]
fn the_inputs_are_the_objects_archives_and_rlibs_it_names() {
    let inputs = Link::read(MACOS).unwrap().inputs();
    assert_eq!(
        inputs,
        vec![
            PathBuf::from("/var/folders/x/T/rustcAbC123/symbols.o"),
            PathBuf::from(
                "/w/target/release/deps/nakkash-0123456789abcdef.nakkash.89abcdef01234567-cgu.0.rcgu.o"
            ),
            PathBuf::from("/w/target/release/deps/libnakkash_engine-fedcba9876543210.rlib"),
        ]
    );
}

#[test]
fn flags_name_folders_alike_and_drop_hashes_and_the_output() {
    let link = Link::read(MACOS).unwrap();
    let flags = link.flags(&[(Path::new("/w/target"), "<target>")]);
    assert_eq!(
        flags,
        [
            "-arch",
            "arm64",
            "-L",
            "<target>/release/build/ring-<hash>/out",
            "-lSystem",
            "-o",
            "<out>",
            "-Wl,-dead_strip",
            "a \"quoted\" \\ argé",
        ]
    );
    // Another build of a tree that links alike, in other folders with
    // other hashes, has the same flags.
    let other = MACOS
        .replace("/w/target", "/elsewhere/t")
        .replace("0011223344556677", "8899aabbccddeeff")
        .replace("0123456789abcdef", "1111111111111111");
    let other = Link::read(&other).unwrap();
    assert_eq!(
        other.flags(&[(Path::new("/elsewhere/t"), "<target>")]),
        flags
    );
    // A flag that differs is seen.
    let more = MACOS.replace(r#""-lSystem""#, r#""-lSystem" "-lz""#);
    assert_ne!(
        Link::read(&more)
            .unwrap()
            .flags(&[(Path::new("/w/target"), "<target>")]),
        flags
    );
}

#[test]
fn hashes_are_only_sixteen_hex_digits_after_a_dash() {
    assert_eq!(
        unhashed("libfoo-0123456789abcdef.rlib"),
        "libfoo-<hash>.rlib"
    );
    assert_eq!(
        unhashed("/T/rustcAbC123/symbols.o"),
        "/T/rustc<hash>/symbols.o"
    );
    // Fifteen or seventeen digits are not a hash.
    assert_eq!(unhashed("a-0123456789abcde."), "a-0123456789abcde.");
    assert_eq!(unhashed("a-0123456789abcdef0"), "a-0123456789abcdef0");
    assert_eq!(unhashed("-lSystem"), "-lSystem");
}

#[test]
fn a_line_without_a_program_or_of_another_form_is_refused() {
    assert!(Link::read("env -u X\n").is_err());
    assert!(Link::read("\"cc\" \"unclosed\n").is_err());
    assert!(Link::read("").is_err());
}
