//! Unit tests for `src/release.rs`: SHA-256 vectors, version/target/checksum
//! parsing, archive packaging, and tamper verification.

use std::fs;
use std::path::PathBuf;

use pretty_assertions::assert_eq;
use rstest::rstest;

use super::*;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "nakkash-xtask-release-{name}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[rstest]
#[case::empty(
    b"",
    "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
)]
#[case::abc(
    b"abc",
    "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
)]
#[case::fips_448_bit(
    b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq",
    "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
)]
fn sha256_matches_nist_vectors(#[case] input: &[u8], #[case] expected: &str) {
    assert_eq!(sha256_bytes(input), expected);
}

#[test]
fn sha256_matches_million_a_vector() {
    let data = vec![b'a'; 1_000_000];
    assert_eq!(
        sha256_bytes(&data),
        "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
    );
}

#[rstest]
#[case("1.0.0", true)]
#[case("0.1.2-alpha.1", true)]
#[case("1.0.0-rc1", true)]
#[case("v1.0.0", false)]
#[case("1.0", false)]
#[case("1.0.0.0", false)]
#[case("", false)]
#[case("1.0.0-", false)]
#[case("1.0.0-bad_char", false)]
fn version_validation(#[case] input: &str, #[case] ok: bool) {
    assert_eq!(validate_version(input).is_ok(), ok, "{input}");
}

#[rstest]
#[case("aarch64-apple-darwin", true)]
#[case("x86_64-apple-darwin", true)]
#[case("x86_64-unknown-linux-gnu", true)]
#[case("aarch64-unknown-linux-gnu", true)]
#[case("x86_64-pc-windows-msvc", true)]
#[case("wasm32-unknown-unknown", false)]
fn target_lookup(#[case] triple: &str, #[case] ok: bool) {
    assert_eq!(target_spec(triple).is_ok(), ok, "{triple}");
}

#[test]
fn archive_naming_matches_expected_convention() {
    let name = |triple| archive_name("1.0.0", target_spec(triple).expect("a target"));
    assert_eq!(
        name("aarch64-apple-darwin"),
        "nakkash-v1.0.0-aarch64-apple-darwin.tar.gz"
    );
    assert_eq!(
        name("x86_64-pc-windows-msvc"),
        "nakkash-v1.0.0-x86_64-pc-windows-msvc.zip"
    );
    assert_eq!(
        sidecar_name("nakkash-v1.0.0-x86_64-unknown-linux-gnu.tar.gz"),
        "nakkash-v1.0.0-x86_64-unknown-linux-gnu.tar.gz.sha256"
    );
}

#[rstest]
#[case(
    "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  foo.tar.gz\n",
    Some(vec![(
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".to_owned(),
        "foo.tar.gz".to_owned(),
    )])
)]
#[case(
    "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD *bar.tar.gz\n",
    Some(vec![(
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".to_owned(),
        "bar.tar.gz".to_owned(),
    )])
)]
#[case("not-a-digest  foo.tar.gz\n", None)]
#[case(
    "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad\n",
    None
)]
#[case(
    "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  a.tar.gz extra\n",
    None
)]
fn checksum_parsing(#[case] text: &str, #[case] expected: Option<Vec<(String, String)>>) {
    assert_eq!(parse_checksum_lines(text).ok(), expected);
}

#[rstest]
#[case("x86_64-unknown-linux-gnu", "tar.gz")]
#[case("x86_64-pc-windows-msvc", "zip")]
fn package_checksum_verify_and_detect_tampering(#[case] target: &str, #[case] ending: &str) {
    let base = temp_dir(&format!("roundtrip-{ending}"));
    let root = base.join("repo");
    let out = base.join("dist");
    let bin = base.join("nakkash");
    fs::create_dir_all(&root).expect("repo dir");
    fs::write(&bin, b"#!/bin/sh\necho nakkash 1.0.0\n").expect("write binary");
    for doc in BUNDLE_DOCS {
        fs::write(root.join(doc), format!("{doc}\n")).expect("write doc");
    }

    let packaged = package_archive(&root, "1.0.0", target, &bin, &out).expect("package");
    assert_eq!(
        packaged.archive,
        format!("nakkash-v1.0.0-{target}.{ending}")
    );
    assert!(packaged.bytes > 0);

    let rows = write_checksums(&out).expect("checksums");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0, packaged.sha256);
    assert_eq!(verify_dir(&out).expect("verify clean"), 1);

    let manifest = out.join(CHECKSUMS_FILE);
    let bad_manifest = format_checksum_line(&"0".repeat(64), &packaged.archive);
    fs::write(&manifest, bad_manifest).expect("write tampered manifest");
    assert!(verify_dir(&out).is_err(), "tampered SHA256SUMS must fail");

    write_checksums(&out).expect("restore checksums");
    let archive_path = out.join(&packaged.archive);
    let mut bytes = fs::read(&archive_path).expect("read archive");
    bytes[0] ^= 0xff;
    fs::write(&archive_path, bytes).expect("corrupt archive");
    assert!(verify_dir(&out).is_err(), "corrupted archive must fail");

    let _ = fs::remove_dir_all(&base);
}
