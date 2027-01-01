//! Release packaging and verification for `nakkash` archives: builds
//! `.tar.gz` bundles (`.zip` for Windows) containing the binary and repository docs,
//! writes per-archive `.sha256` sidecars and a combined `SHA256SUMS.txt`, and
//! verifies checksums and archive layout.
//!
//! Uses pure-Rust FIPS 180-4 SHA-256 and the system's `tar`, `zip` and `unzip`
//! tools so `xtask` remains standard-library only.

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

/// How a target's files are packed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Packing {
    /// A gzipped tar, which keeps the binary executable.
    TarGz,
    /// A zip, which Windows opens without a tool of its own.
    Zip,
}

impl Packing {
    /// Every packing.
    const ALL: [Packing; 2] = [Packing::TarGz, Packing::Zip];

    /// What an archive's name ends in.
    fn extension(self) -> &'static str {
        match self {
            Packing::TarGz => ".tar.gz",
            Packing::Zip => ".zip",
        }
    }

    /// The packing of the archive `name`, and its name without the ending.
    fn of(name: &str) -> Option<(Packing, &str)> {
        Packing::ALL
            .into_iter()
            .find_map(|p| Some((p, name.strip_suffix(p.extension())?)))
    }

    /// Packs the folder `stem` of `stage` into `archive`.
    fn pack(self, stage: &Path, stem: &str, archive: &Path) -> Result<(), String> {
        let archive = std::path::absolute(archive).map_err(|e| format!("{e}"))?;
        let mut command = match self {
            Packing::TarGz => {
                let mut tar = Command::new("tar");
                tar.env("COPYFILE_DISABLE", "1").arg("-czf");
                tar
            }
            Packing::Zip if cfg!(windows) => {
                let mut tar = Command::new(system_tar());
                tar.args(["-a", "-cf"]);
                tar
            }
            Packing::Zip => {
                let mut zip = Command::new("zip");
                zip.arg("-qrX");
                zip
            }
        };
        run(command.arg(&archive).arg(stem).current_dir(stage)).map(drop)
    }

    /// The paths inside `archive`, one a line.
    fn list(self, archive: &Path) -> Result<String, String> {
        match self {
            Packing::TarGz => run(Command::new("tar").arg("-tzf").arg(archive)),
            Packing::Zip if cfg!(windows) => {
                run(Command::new(system_tar()).arg("-tf").arg(archive))
            }
            Packing::Zip => run(Command::new("unzip").arg("-Z1").arg(archive)),
        }
    }
}

/// Windows's own `tar`, which reads and writes zips; another one first on the
/// `PATH`, as Git brings, does not.
fn system_tar() -> PathBuf {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    Path::new(&root).join("System32").join("tar.exe")
}

/// What `command` writes to its standard output.
///
/// # Errors
/// When it cannot start or fails, with what it says.
fn run(command: &mut Command) -> Result<String, String> {
    let tool = command.get_program().to_string_lossy().into_owned();
    let output = command.output().map_err(|e| format!("{tool}: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "{tool} exited with {}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// A supported release target triple and its bundle metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TargetSpec {
    /// Rust target triple used in archive names and `cargo build --target`.
    pub triple: &'static str,
    /// Human-readable platform label.
    pub label: &'static str,
    /// Binary filename placed inside the archive.
    pub bin_name: &'static str,
    /// How its files are packed.
    pub packing: Packing,
}

/// Supported release targets, in table order.
pub const TARGETS: &[TargetSpec] = &[
    TargetSpec {
        triple: "aarch64-apple-darwin",
        label: "macOS Apple Silicon",
        bin_name: "nakkash",
        packing: Packing::TarGz,
    },
    TargetSpec {
        triple: "x86_64-apple-darwin",
        label: "macOS Intel",
        bin_name: "nakkash",
        packing: Packing::TarGz,
    },
    TargetSpec {
        triple: "x86_64-unknown-linux-gnu",
        label: "Linux x86_64",
        bin_name: "nakkash",
        packing: Packing::TarGz,
    },
    TargetSpec {
        triple: "aarch64-unknown-linux-gnu",
        label: "Linux arm64",
        bin_name: "nakkash",
        packing: Packing::TarGz,
    },
    TargetSpec {
        triple: "x86_64-pc-windows-msvc",
        label: "Windows x86_64",
        bin_name: "nakkash.exe",
        packing: Packing::Zip,
    },
];

/// Documentation and licence files bundled alongside the release binary.
pub const BUNDLE_DOCS: &[&str] = &[
    "README.md",
    "LICENSE-APACHE",
    "LICENSE-MIT",
    "THIRD_PARTY_LICENSES.txt",
    "CHANGELOG.md",
];

/// Combined checksum manifest written next to release archives.
pub const CHECKSUMS_FILE: &str = "SHA256SUMS.txt";

/// Metadata describing an archive created by [`package_archive`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackagedArchive {
    /// Archive filename (without directory).
    pub archive: String,
    /// Lowercase 64-digit hexadecimal SHA-256 digest of the archive.
    pub sha256: String,
    /// Size of the archive in bytes.
    pub bytes: u64,
}

/// Validates a semantic version string (`MAJOR.MINOR.PATCH` with an optional
/// `-<prerelease>` suffix, no leading `v`).
pub fn validate_version(version: &str) -> Result<(), String> {
    if version.is_empty() || version.starts_with('v') {
        return Err(format!(
            "`{version}` is not a valid version; expected MAJOR.MINOR.PATCH[-prerelease] without a leading `v`"
        ));
    }
    let (core, pre) = match version.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (version, None),
    };
    let parts: Vec<&str> = core.split('.').collect();
    let core_ok = parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
    if !core_ok {
        return Err(format!(
            "`{version}` is not a valid version; expected MAJOR.MINOR.PATCH[-prerelease]"
        ));
    }
    if let Some(pre) = pre {
        let pre_ok = !pre.is_empty()
            && pre.split('.').all(|seg| {
                !seg.is_empty() && seg.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            });
        if !pre_ok {
            return Err(format!(
                "`{version}` has an invalid prerelease suffix; expected [A-Za-z0-9.-]+"
            ));
        }
    }
    Ok(())
}

/// Looks up the [`TargetSpec`] for `triple`, listing supported triples on
/// mismatch.
pub fn target_spec(triple: &str) -> Result<&'static TargetSpec, String> {
    TARGETS.iter().find(|t| t.triple == triple).ok_or_else(|| {
        let known: Vec<&str> = TARGETS.iter().map(|t| t.triple).collect();
        format!(
            "unsupported target `{triple}`; expected one of: {}",
            known.join(", ")
        )
    })
}

/// Returns the archive root folder name (`nakkash-v<version>-<target>`).
pub fn bundle_stem(version: &str, target: &str) -> String {
    format!("nakkash-v{version}-{target}")
}

/// Returns the archive filename: [`bundle_stem`] and what its packing ends in.
pub fn archive_name(version: &str, target: &TargetSpec) -> String {
    let stem = bundle_stem(version, target.triple);
    format!("{stem}{}", target.packing.extension())
}

/// Returns the per-archive checksum sidecar filename (`<archive>.sha256`).
pub fn sidecar_name(archive: &str) -> String {
    format!("{archive}.sha256")
}

/// Formats one standard checksum line (`<64-hex>  <filename>\n`).
pub fn format_checksum_line(digest_hex: &str, filename: &str) -> String {
    format!("{digest_hex}  {filename}\n")
}

/// Parses standard `<64-hex>  <filename>` checksum lines (allowing an optional
/// leading `*` binary marker on the filename).
pub fn parse_checksum_lines(text: &str) -> Result<Vec<(String, String)>, String> {
    let mut entries = Vec::new();
    for (idx, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.split_whitespace();
        let digest = parts
            .next()
            .ok_or_else(|| format!("checksum line {}: missing digest", idx + 1))?;
        let name = parts
            .next()
            .ok_or_else(|| format!("checksum line {}: missing filename", idx + 1))?;
        if parts.next().is_some() {
            return Err(format!(
                "checksum line {}: unexpected extra field in `{line}`",
                idx + 1
            ));
        }
        if digest.len() != 64 || !digest.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(format!(
                "checksum line {}: invalid SHA-256 digest `{digest}`",
                idx + 1
            ));
        }
        let name = name.strip_prefix('*').unwrap_or(name);
        if name.is_empty() {
            return Err(format!("checksum line {}: empty filename", idx + 1));
        }
        entries.push((digest.to_ascii_lowercase(), name.to_owned()));
    }
    Ok(entries)
}

/// Computes the lowercase hex FIPS 180-4 SHA-256 digest of `data`.
#[cfg(test)]
pub fn sha256_bytes(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hasher.finalize_hex()
}

/// Computes the lowercase hex FIPS 180-4 SHA-256 digest of the file at `path`,
/// streaming in 64 KiB chunks.
pub fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        match file.read(&mut buf) {
            Ok(0) => return Ok(hasher.finalize_hex()),
            Ok(n) => hasher.update(&buf[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(format!("{}: {e}", path.display())),
        }
    }
}

/// Packages `bin_path` and [`BUNDLE_DOCS`] from `root` into
/// the archive [`archive_name`] names in `out_dir`, plus its `.sha256` sidecar.
pub fn package_archive(
    root: &Path,
    version: &str,
    target: &str,
    bin_path: &Path,
    out_dir: &Path,
) -> Result<PackagedArchive, String> {
    validate_version(version)?;
    let spec = target_spec(target)?;
    if !bin_path.is_file() {
        return Err(format!(
            "binary `{}` does not exist or is not a file",
            bin_path.display()
        ));
    }
    for doc in BUNDLE_DOCS {
        let doc_path = root.join(doc);
        if !doc_path.is_file() {
            return Err(format!(
                "required bundle file `{}` is missing",
                doc_path.display()
            ));
        }
    }
    fs::create_dir_all(out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;

    let stem = bundle_stem(version, target);
    let archive = archive_name(version, spec);
    let archive_path = out_dir.join(&archive);
    let stage = out_dir.join(format!(".stage-{stem}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&stage);

    let result = (|| {
        let bundle_dir = stage.join(&stem);
        fs::create_dir_all(&bundle_dir).map_err(|e| format!("{}: {e}", bundle_dir.display()))?;

        let dest_bin = bundle_dir.join(spec.bin_name);
        fs::copy(bin_path, &dest_bin).map_err(|e| format!("{}: {e}", dest_bin.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = fs::metadata(&dest_bin)
                .map_err(|e| format!("{}: {e}", dest_bin.display()))?
                .permissions();
            perms.set_mode(0o755);
            fs::set_permissions(&dest_bin, perms)
                .map_err(|e| format!("{}: {e}", dest_bin.display()))?;
        }

        for doc in BUNDLE_DOCS {
            let src = root.join(doc);
            let dst = bundle_dir.join(doc);
            fs::copy(&src, &dst).map_err(|e| format!("{}: {e}", dst.display()))?;
        }

        spec.packing.pack(&stage, &stem, &archive_path)?;

        let sha256 = sha256_file(&archive_path)?;
        let bytes = fs::metadata(&archive_path)
            .map_err(|e| format!("{}: {e}", archive_path.display()))?
            .len();
        let sidecar = out_dir.join(sidecar_name(&archive));
        fs::write(&sidecar, format_checksum_line(&sha256, &archive))
            .map_err(|e| format!("{}: {e}", sidecar.display()))?;

        Ok(PackagedArchive {
            archive,
            sha256,
            bytes,
        })
    })();

    let _ = fs::remove_dir_all(&stage);
    result
}

/// Lists the sorted names of the archives directly inside `dir`.
fn list_archives(dir: &Path) -> Result<Vec<String>, String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut names = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| format!("{}: {e}", dir.display()))?;
        if entry.path().is_file() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if Packing::of(&name).is_some() {
                names.push(name);
            }
        }
    }
    names.sort();
    if names.is_empty() {
        return Err(format!("no archives found in {}", dir.display()));
    }
    Ok(names)
}

/// Refreshes per-archive `.sha256` sidecars and writes the combined
/// [`CHECKSUMS_FILE`] for all archives in `dir`.
pub fn write_checksums(dir: &Path) -> Result<Vec<(String, String)>, String> {
    let archives = list_archives(dir)?;
    let mut rows = Vec::with_capacity(archives.len());
    let mut combined = String::new();
    for name in archives {
        let digest = sha256_file(&dir.join(&name))?;
        let line = format_checksum_line(&digest, &name);
        let sidecar = dir.join(sidecar_name(&name));
        fs::write(&sidecar, &line).map_err(|e| format!("{}: {e}", sidecar.display()))?;
        combined.push_str(&line);
        rows.push((digest, name));
    }
    let manifest = dir.join(CHECKSUMS_FILE);
    fs::write(&manifest, combined).map_err(|e| format!("{}: {e}", manifest.display()))?;
    Ok(rows)
}

/// Verifies every archive in `dir`: its `.sha256` sidecar, its
/// internal layout (binary, [`BUNDLE_DOCS`], no `._*` AppleDouble entries), and
/// [`CHECKSUMS_FILE`] when present. Returns the number of verified archives.
pub fn verify_dir(dir: &Path) -> Result<usize, String> {
    let archives = list_archives(dir)?;
    let mut computed = std::collections::BTreeMap::new();

    for name in &archives {
        let archive_path = dir.join(name);
        let actual = sha256_file(&archive_path)?;
        let sidecar = dir.join(sidecar_name(name));
        let sidecar_text = fs::read_to_string(&sidecar)
            .map_err(|e| format!("{}: missing or unreadable sidecar: {e}", sidecar.display()))?;
        let entries = parse_checksum_lines(&sidecar_text)?;
        if entries.len() != 1 || entries[0].1 != *name {
            return Err(format!(
                "{}: expected single checksum line for `{name}`",
                sidecar.display()
            ));
        }
        if entries[0].0 != actual {
            return Err(format!(
                "{}: SHA-256 mismatch (sidecar {}, actual {actual})",
                sidecar.display(),
                entries[0].0
            ));
        }

        let (packing, stem) =
            Packing::of(name).ok_or_else(|| format!("{name}: not an archive of a release"))?;
        let listing = packing.list(&archive_path)?;
        let mut seen = BTreeSet::new();
        for entry in listing.lines() {
            let trimmed = entry.trim_start_matches("./").trim_end_matches('/');
            if trimmed.is_empty() {
                continue;
            }
            let base = Path::new(trimmed)
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            if base.starts_with("._") {
                return Err(format!(
                    "{}: contains disallowed metadata entry `{entry}`",
                    archive_path.display()
                ));
            }
            seen.insert(trimmed.to_owned());
        }

        let bin_name = TARGETS
            .iter()
            .find(|t| stem.ends_with(t.triple))
            .map_or("nakkash", |t| t.bin_name);
        let mut required = vec![format!("{stem}/{bin_name}")];
        for doc in BUNDLE_DOCS {
            required.push(format!("{stem}/{doc}"));
        }
        for req in required {
            if !seen.contains(&req) {
                return Err(format!(
                    "{}: missing required archive entry `{req}`",
                    archive_path.display()
                ));
            }
        }

        computed.insert(name.clone(), actual);
    }

    let manifest = dir.join(CHECKSUMS_FILE);
    if manifest.exists() {
        let text =
            fs::read_to_string(&manifest).map_err(|e| format!("{}: {e}", manifest.display()))?;
        let rows = parse_checksum_lines(&text)?;
        let mut listed = BTreeSet::new();
        for (digest, name) in rows {
            let Some(actual) = computed.get(&name) else {
                return Err(format!(
                    "{}: lists missing archive `{name}`",
                    manifest.display()
                ));
            };
            if *actual != digest {
                return Err(format!(
                    "{}: SHA-256 mismatch for `{name}` (listed {digest}, actual {actual})",
                    manifest.display()
                ));
            }
            listed.insert(name);
        }
        for name in computed.keys() {
            if !listed.contains(name) {
                return Err(format!(
                    "{}: archive `{name}` is not listed",
                    manifest.display()
                ));
            }
        }
    }

    Ok(archives.len())
}

// ------------------------------------------------------------------ SHA-256

/// FIPS 180-4 SHA-256 initial hash values.
const H0: [u32; 8] = [
    0x6a09_e667,
    0xbb67_ae85,
    0x3c6e_f372,
    0xa54f_f53a,
    0x510e_527f,
    0x9b05_688c,
    0x1f83_d9ab,
    0x5be0_cd19,
];

/// FIPS 180-4 SHA-256 round constants.
const K: [u32; 64] = [
    0x428a_2f98,
    0x7137_4491,
    0xb5c0_fbcf,
    0xe9b5_dba5,
    0x3956_c25b,
    0x59f1_11f1,
    0x923f_82a4,
    0xab1c_5ed5,
    0xd807_aa98,
    0x1283_5b01,
    0x2431_85be,
    0x550c_7dc3,
    0x72be_5d74,
    0x80de_b1fe,
    0x9bdc_06a7,
    0xc19b_f174,
    0xe49b_69c1,
    0xefbe_4786,
    0x0fc1_9dc6,
    0x240c_a1cc,
    0x2de9_2c6f,
    0x4a74_84aa,
    0x5cb0_a9dc,
    0x76f9_88da,
    0x983e_5152,
    0xa831_c66d,
    0xb003_27c8,
    0xbf59_7fc7,
    0xc6e0_0bf3,
    0xd5a7_9147,
    0x06ca_6351,
    0x1429_2967,
    0x27b7_0a85,
    0x2e1b_2138,
    0x4d2c_6dfc,
    0x5338_0d13,
    0x650a_7354,
    0x766a_0abb,
    0x81c2_c92e,
    0x9272_2c85,
    0xa2bf_e8a1,
    0xa81a_664b,
    0xc24b_8b70,
    0xc76c_51a3,
    0xd192_e819,
    0xd699_0624,
    0xf40e_3585,
    0x106a_a070,
    0x19a4_c116,
    0x1e37_6c08,
    0x2748_774c,
    0x34b0_bcb5,
    0x391c_0cb3,
    0x4ed8_aa4a,
    0x5b9c_ca4f,
    0x682e_6ff3,
    0x748f_82ee,
    0x78a5_636f,
    0x84c8_7814,
    0x8cc7_0208,
    0x90be_fffa,
    0xa450_6ceb,
    0xbef9_a3f7,
    0xc671_78f2,
];

struct Sha256 {
    state: [u32; 8],
    len_bytes: u64,
    buf: [u8; 64],
    buf_len: usize,
}

impl Sha256 {
    fn new() -> Self {
        Self {
            state: H0,
            len_bytes: 0,
            buf: [0; 64],
            buf_len: 0,
        }
    }

    fn update(&mut self, mut input: &[u8]) {
        self.len_bytes = self.len_bytes.wrapping_add(input.len() as u64);
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(input.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&input[..take]);
            self.buf_len += take;
            input = &input[take..];
            if self.buf_len == 64 {
                let block = self.buf;
                compress(&mut self.state, &block);
                self.buf_len = 0;
            }
        }
        while input.len() >= 64 {
            let (block, rest) = input.split_at(64);
            let block: &[u8; 64] = block.try_into().expect("64-byte block");
            compress(&mut self.state, block);
            input = rest;
        }
        if !input.is_empty() {
            self.buf[..input.len()].copy_from_slice(input);
            self.buf_len = input.len();
        }
    }

    fn finalize_hex(mut self) -> String {
        let bit_len = self.len_bytes.wrapping_mul(8);
        self.buf[self.buf_len] = 0x80;
        self.buf_len += 1;
        if self.buf_len > 56 {
            self.buf[self.buf_len..].fill(0);
            let block = self.buf;
            compress(&mut self.state, &block);
            self.buf_len = 0;
        }
        self.buf[self.buf_len..56].fill(0);
        self.buf[56..64].copy_from_slice(&bit_len.to_be_bytes());
        let block = self.buf;
        compress(&mut self.state, &block);

        let mut out = String::with_capacity(64);
        for word in self.state {
            use std::fmt::Write;
            let _ = write!(&mut out, "{word:08x}");
        }
        out
    }
}

fn compress(state: &mut [u32; 8], block: &[u8; 64]) {
    let mut w = [0u32; 64];
    for (i, word) in w.iter_mut().take(16).enumerate() {
        let j = i * 4;
        *word = u32::from_be_bytes([block[j], block[j + 1], block[j + 2], block[j + 3]]);
    }
    for i in 16..64 {
        let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
        let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16]
            .wrapping_add(s0)
            .wrapping_add(w[i - 7])
            .wrapping_add(s1);
    }

    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
    for i in 0..64 {
        let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let ch = (e & f) ^ ((!e) & g);
        let temp1 = h
            .wrapping_add(s1)
            .wrapping_add(ch)
            .wrapping_add(K[i])
            .wrapping_add(w[i]);
        let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        let temp2 = s0.wrapping_add(maj);

        h = g;
        g = f;
        f = e;
        e = d.wrapping_add(temp1);
        d = c;
        c = b;
        b = a;
        a = temp1.wrapping_add(temp2);
    }

    state[0] = state[0].wrapping_add(a);
    state[1] = state[1].wrapping_add(b);
    state[2] = state[2].wrapping_add(c);
    state[3] = state[3].wrapping_add(d);
    state[4] = state[4].wrapping_add(e);
    state[5] = state[5].wrapping_add(f);
    state[6] = state[6].wrapping_add(g);
    state[7] = state[7].wrapping_add(h);
}

#[cfg(test)]
#[path = "../tests/unit/release.rs"]
mod tests;
