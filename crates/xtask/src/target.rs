//! Inspects and safely prunes Cargo's `target/` directory:
//!
//! - `cargo xtask target` / `cargo xtask target status [--dir PATH] [--keep N]`
//!   reports total size, per-profile breakdown (`deps/`, `incremental/`,
//!   `build/`, `.fingerprint/`), copy-per-unit ratio, top incremental units,
//!   and reclaimable bytes.
//! - `cargo xtask target prune [--apply] [--keep N] [--dir PATH]` reports what
//!   can be reclaimed (dry-run by default) and removes it when `--apply` is
//!   given.
//!
//! Pruning removes only dead build artifacts without deleting the active
//! caches:
//!
//! 1. Superseded incremental `.rcgu.o` codegen-unit generations inside kept
//!    metadata hashes (left behind on platforms with unpacked split debug
//!    info after every incremental edit).
//! 2. Older duplicate `incremental/<unit>-<hash>/` folders beyond `keep` per
//!    unit, plus orphaned older `s-*` session directories inside kept folders.
//! 3. Obsolete metadata-hash directories and files in `.fingerprint/`,
//!    `build/`, `deps/`, and `examples/` beyond `keep` per
//!    `(package, target, profile)` group.
//!
//! Standard library only, matching the rest of `xtask`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// Default number of newest copies kept per incremental unit and per
/// `(package, target, profile)` fingerprint group.
pub const DEFAULT_KEEP: usize = 2;

/// Number of top incremental units shown in the status summary.
const TOP_UNITS: usize = 8;

/// Summary of one unit's incremental cache directories inside a profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitSummary {
    /// Cargo unit name (the prefix before the incremental hash).
    pub unit: String,
    /// Number of `<unit>-<hash>` folders present.
    pub copies: usize,
    /// Total bytes across all copies of this unit.
    pub bytes: u64,
}

/// Measured disk usage for one Cargo profile folder (such as `debug` or
/// `aarch64-apple-darwin/release`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileStats {
    /// Profile path relative to `target/` (forward slashes).
    pub name: String,
    /// Total bytes inside this profile folder.
    pub total_bytes: u64,
    /// Total regular files inside this profile folder.
    pub total_files: usize,
    /// Total bytes inside `deps/`.
    pub deps_bytes: u64,
    /// Total regular files inside `deps/`.
    pub deps_files: usize,
    /// Bytes used by `.rcgu.o` split-debuginfo object files in `deps/`.
    pub rcgu_bytes: u64,
    /// Count of `.rcgu.o` files in `deps/`.
    pub rcgu_files: usize,
    /// Bytes used by `.rlib` archives in `deps/`.
    pub rlib_bytes: u64,
    /// Bytes used by `.rmeta` metadata files in `deps/`.
    pub rmeta_bytes: u64,
    /// Total bytes inside `incremental/`.
    pub incremental_bytes: u64,
    /// Number of `<unit>-<hash>` folders inside `incremental/`.
    pub incremental_dirs: usize,
    /// Number of distinct unit names inside `incremental/`.
    pub incremental_units: usize,
    /// Total bytes inside `build/`.
    pub build_bytes: u64,
    /// Total bytes inside `.fingerprint/`.
    pub fingerprint_bytes: u64,
    /// Largest incremental units, sorted descending by total bytes.
    pub top_incremental: Vec<UnitSummary>,
}

/// Category of a prunable path in a [`PrunePlan`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PruneKind {
    /// An older `.rcgu.o` generation for the same `(unit-hash, cgu)` slot.
    SupersededObject,
    /// A duplicate `incremental/<unit>-<hash>/` folder beyond `keep`.
    StaleIncrementalDir,
    /// A dead older `s-*` session directory or lock inside a kept incremental folder.
    StaleIncrementalSession,
    /// An obsolete hash in `.fingerprint/`, `build/`, `deps/`, or `examples/`.
    StaleUnitArtifact,
}

/// One file or directory selected for removal by [`plan_prune`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PruneEntry {
    /// Full path under the inspected target directory.
    pub path: PathBuf,
    /// Why this path is safe to remove.
    pub kind: PruneKind,
    /// Whether the path is a directory (`remove_dir_all`) rather than a file.
    pub is_dir: bool,
    /// Total bytes covered by this entry.
    pub bytes: u64,
    /// Total regular files covered by this entry.
    pub files: usize,
}

/// A dry-run plan describing every stale file and folder that can be removed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrunePlan {
    /// Number of newest copies retained per unit / fingerprint group.
    pub keep: usize,
    /// Entries selected for removal, sorted by path.
    pub entries: Vec<PruneEntry>,
}

impl PrunePlan {
    /// Total bytes that applying this plan would free.
    pub fn total_bytes(&self) -> u64 {
        self.entries.iter().map(|e| e.bytes).sum()
    }

    /// Total regular files that applying this plan would remove.
    pub fn total_files(&self) -> usize {
        self.entries.iter().map(|e| e.files).sum()
    }

    /// Total bytes in this plan belonging to `kind`.
    pub fn bytes_of(&self, kind: PruneKind) -> u64 {
        self.entries
            .iter()
            .filter(|e| e.kind == kind)
            .map(|e| e.bytes)
            .sum()
    }

    /// Number of plan entries belonging to `kind`.
    pub fn entries_of(&self, kind: PruneKind) -> usize {
        self.entries.iter().filter(|e| e.kind == kind).count()
    }

    /// Total regular files in this plan belonging to `kind`.
    pub fn files_of(&self, kind: PruneKind) -> usize {
        self.entries
            .iter()
            .filter(|e| e.kind == kind)
            .map(|e| e.files)
            .sum()
    }
}

/// Result of executing [`apply_prune`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PruneOutcome {
    /// Number of top-level plan entries removed.
    pub removed_entries: usize,
    /// Total regular files removed across those entries.
    pub removed_files: usize,
    /// Total bytes freed.
    pub freed_bytes: u64,
}

/// Full status report for a Cargo target directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetReport {
    /// Resolved target directory that was inspected.
    pub target_dir: PathBuf,
    /// Total bytes across the entire target directory.
    pub total_bytes: u64,
    /// Total regular files across the entire target directory.
    pub total_files: usize,
    /// Per-profile disk breakdown.
    pub profiles: Vec<ProfileStats>,
    /// Dry-run prune plan using the requested `keep` limit.
    pub plan: PrunePlan,
}

/// Parses the 16-hex-digit Cargo metadata hash from a `deps/` or `examples/`
/// entry name (such as `libnakkash_format-21da7b312f79d421.rlib`,
/// `nakkash_raster-57911068ddfa0114`, or
/// `nakkash_raster-57911068ddfa0114.<cgu>.<hash>.rcgu.o`).
pub fn parse_deps_hash(file_name: &str) -> Option<&str> {
    let stem = file_name.split('.').next()?;
    let (prefix, hash) = stem.rsplit_once('-')?;
    if !prefix.is_empty() && is_hex16(hash) {
        Some(hash)
    } else {
        None
    }
}

/// Parses an incremental codegen-unit object filename of the form
/// `<unit>-<16hex>.<cgu_id>.<content_hash>.rcgu.o`, returning
/// `(unit_and_hash, cgu_id)`.
///
/// Non-incremental object files (`<unit>-<16hex>.<crate>.<hex>-cgu.<n>.rcgu.o`)
/// have four dot-separated parts before `.rcgu.o` and return `None`.
pub fn parse_incremental_rcgu(file_name: &str) -> Option<(&str, &str)> {
    let body = file_name.strip_suffix(".rcgu.o")?;
    let mut parts = body.split('.');
    let unit_hash = parts.next()?;
    let cgu_id = parts.next()?;
    let content_hash = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    parse_deps_hash(unit_hash)?;
    if is_lower_alnum(cgu_id) && is_lower_alnum(content_hash) {
        Some((unit_hash, cgu_id))
    } else {
        None
    }
}

/// Parses an `incremental/<unit>-<hash>` folder name, returning `<unit>`.
pub fn parse_incremental_unit(dir_name: &str) -> Option<&str> {
    let (unit, hash) = dir_name.rsplit_once('-')?;
    if !unit.is_empty() && (10..=16).contains(&hash.len()) && is_lower_alnum(hash) {
        Some(unit)
    } else {
        None
    }
}

/// Parses a `.fingerprint/<package>-<16hex>` or `build/<package>-<16hex>`
/// folder name, returning `(package, hash)`.
pub fn parse_fingerprint_dir(dir_name: &str) -> Option<(&str, &str)> {
    let (pkg, hash) = dir_name.rsplit_once('-')?;
    if !pkg.is_empty() && is_hex16(hash) {
        Some((pkg, hash))
    } else {
        None
    }
}

/// Key identifying one Cargo compilation slot inside `.fingerprint/`:
/// `(package, target_json_name, profile, path, target, compile_kind)`.
/// Including `path`, `target`, and `compile_kind` keeps distinct versions of
/// the same dependency (for example `itertools 0.13` and `0.14`) and distinct
/// target/host builds in separate groups so live dependencies are never pruned.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct FingerprintSlot {
    /// Package name prefix from `<package>-<16hex>`.
    pub package: String,
    /// Target JSON filename (such as `lib-serde.json` or `test-lib-foo.json`).
    pub target_json: String,
    /// Profile hash from `"profile"`.
    pub profile: u64,
    /// Package source path hash from `"path"` (distinguishes multiple versions).
    pub path: u64,
    /// Target descriptor hash from `"target"`.
    pub target: u64,
    /// Host vs target compile kind from `"compile_kind"`.
    pub compile_kind: u64,
}

/// Extracts an unsigned integer field `"<key>": <u64>` from a Cargo
/// fingerprint `.json` file without a JSON crate.
pub fn parse_json_u64(json: &str, key: &str) -> Option<u64> {
    let needle = format!("\"{key}\"");
    let mut rest = json;
    while let Some(pos) = rest.find(&needle) {
        let after = rest[pos + needle.len()..].trim_start();
        if let Some(after_colon) = after.strip_prefix(':') {
            let digits = after_colon.trim_start();
            let len = digits.bytes().take_while(|b| b.is_ascii_digit()).count();
            if len > 0 {
                return digits[..len].parse().ok();
            }
        }
        rest = &rest[pos + needle.len()..];
    }
    None
}

/// Parses the [`FingerprintSlot`] identity from a Cargo fingerprint `.json`
/// file.
pub fn parse_fingerprint_slot(package: &str, target_json: &str, json: &str) -> FingerprintSlot {
    FingerprintSlot {
        package: package.to_owned(),
        target_json: target_json.to_owned(),
        profile: parse_json_u64(json, "profile").unwrap_or(0),
        path: parse_json_u64(json, "path").unwrap_or(0),
        target: parse_json_u64(json, "target").unwrap_or(0),
        compile_kind: parse_json_u64(json, "compile_kind").unwrap_or(0),
    }
}

/// Formats a byte count using IEC units (`B`, `KiB`, `MiB`, `GiB`, `TiB`).
pub fn format_bytes(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = KIB * 1024.0;
    const GIB: f64 = MIB * 1024.0;
    const TIB: f64 = GIB * 1024.0;

    let b = bytes as f64;
    if b >= TIB {
        format!("{:.2} TiB", b / TIB)
    } else if b >= GIB {
        format!("{:.2} GiB", b / GIB)
    } else if b >= MIB {
        format!("{:.1} MiB", b / MIB)
    } else if b >= KIB {
        format!("{:.1} KiB", b / KIB)
    } else {
        format!("{bytes} B")
    }
}

/// Inspects `target_dir` and computes both usage breakdown and a dry-run
/// [`PrunePlan`] keeping the newest `keep` copies per unit / group.
pub fn inspect(target_dir: &Path, keep: usize) -> Result<TargetReport, String> {
    validate_keep(keep)?;
    if !target_dir.exists() {
        return Ok(TargetReport {
            target_dir: target_dir.to_path_buf(),
            total_bytes: 0,
            total_files: 0,
            profiles: Vec::new(),
            plan: PrunePlan {
                keep,
                entries: Vec::new(),
            },
        });
    }
    if !target_dir.is_dir() {
        return Err(format!("`{}` is not a directory", target_dir.display()));
    }

    let (total_bytes, total_files) = dir_usage(target_dir)?;
    let profile_dirs = discover_profiles(target_dir)?;
    let mut profiles = Vec::with_capacity(profile_dirs.len());
    let mut entries = Vec::new();

    for (name, path) in profile_dirs {
        let stats = inspect_profile(&name, &path)?;
        profiles.push(stats);
        plan_profile_prune(&path, keep, &mut entries)?;
    }
    entries.sort_by(|a, b| a.path.cmp(&b.path));

    Ok(TargetReport {
        target_dir: target_dir.to_path_buf(),
        total_bytes,
        total_files,
        profiles,
        plan: PrunePlan { keep, entries },
    })
}

/// Computes a dry-run [`PrunePlan`] for `target_dir`.
pub fn plan_prune(target_dir: &Path, keep: usize) -> Result<PrunePlan, String> {
    validate_keep(keep)?;
    if !target_dir.exists() {
        return Ok(PrunePlan {
            keep,
            entries: Vec::new(),
        });
    }
    if !target_dir.is_dir() {
        return Err(format!("`{}` is not a directory", target_dir.display()));
    }
    let mut entries = Vec::new();
    for (_, path) in discover_profiles(target_dir)? {
        plan_profile_prune(&path, keep, &mut entries)?;
    }
    entries.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(PrunePlan { keep, entries })
}

/// Deletes every entry in `plan` under `target_dir`, refusing any path that
/// does not stay inside `target_dir`.
pub fn apply_prune(target_dir: &Path, plan: &PrunePlan) -> Result<PruneOutcome, String> {
    let mut outcome = PruneOutcome {
        removed_entries: 0,
        removed_files: 0,
        freed_bytes: 0,
    };
    for entry in &plan.entries {
        if !entry.path.starts_with(target_dir) || entry.path == target_dir {
            return Err(format!(
                "refusing to remove `{}` outside target directory `{}`",
                entry.path.display(),
                target_dir.display()
            ));
        }
        let res = if entry.is_dir {
            fs::remove_dir_all(&entry.path)
        } else {
            fs::remove_file(&entry.path)
        };
        match res {
            Ok(()) => {
                outcome.removed_entries += 1;
                outcome.removed_files += entry.files;
                outcome.freed_bytes += entry.bytes;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("{}: {e}", entry.path.display())),
        }
    }
    Ok(outcome)
}

/// Formats a [`TargetReport`] as a concise human-readable report.
pub fn format_status(report: &TargetReport) -> String {
    let mut out = String::new();
    let _ = writeln!(
        &mut out,
        "target: {} ({}, {} files)",
        report.target_dir.display(),
        format_bytes(report.total_bytes),
        report.total_files
    );
    if report.profiles.is_empty() {
        let _ = writeln!(&mut out, "no Cargo profile directories found");
        return out;
    }

    for p in &report.profiles {
        let ratio = if p.incremental_units > 0 {
            p.incremental_dirs as f64 / p.incremental_units as f64
        } else {
            0.0
        };
        let _ = writeln!(
            &mut out,
            "\nprofile `{}`: {} ({} files)",
            p.name,
            format_bytes(p.total_bytes),
            p.total_files
        );
        let _ = writeln!(
            &mut out,
            "  deps:        {} ({} files; .rcgu.o {} in {} files, .rlib {}, .rmeta {})",
            format_bytes(p.deps_bytes),
            p.deps_files,
            format_bytes(p.rcgu_bytes),
            p.rcgu_files,
            format_bytes(p.rlib_bytes),
            format_bytes(p.rmeta_bytes),
        );
        let _ = writeln!(
            &mut out,
            "  incremental: {} ({} folders across {} units, {:.1}x copies/unit)",
            format_bytes(p.incremental_bytes),
            p.incremental_dirs,
            p.incremental_units,
            ratio
        );
        let _ = writeln!(
            &mut out,
            "  build:       {}  |  .fingerprint: {}",
            format_bytes(p.build_bytes),
            format_bytes(p.fingerprint_bytes),
        );
        if !p.top_incremental.is_empty() {
            let _ = writeln!(&mut out, "  largest incremental units:");
            for u in &p.top_incremental {
                let _ = writeln!(
                    &mut out,
                    "    {:<32} {:>3} copies  {:>10}",
                    u.unit,
                    u.copies,
                    format_bytes(u.bytes)
                );
            }
        }
    }

    let _ = writeln!(&mut out);
    out.push_str(&format_prune_summary(&report.plan, false));
    out
}

/// Formats a [`PrunePlan`] summary for either dry-run or `--apply` output.
pub fn format_prune_summary(plan: &PrunePlan, applied: bool) -> String {
    let mut out = String::new();
    let verb = if applied { "freed" } else { "reclaimable" };
    let _ = writeln!(
        &mut out,
        "prune (--keep {}): {} {} across {} entries ({} files)",
        plan.keep,
        format_bytes(plan.total_bytes()),
        verb,
        plan.entries.len(),
        plan.total_files()
    );

    let rows = [
        (PruneKind::SupersededObject, "superseded .rcgu.o objects"),
        (PruneKind::StaleIncrementalDir, "stale incremental folders"),
        (
            PruneKind::StaleIncrementalSession,
            "stale incremental sessions",
        ),
        (
            PruneKind::StaleUnitArtifact,
            "stale old-hash deps/build/.fingerprint",
        ),
    ];
    for (kind, label) in rows {
        let count = plan.entries_of(kind);
        if count > 0 {
            let _ = writeln!(
                &mut out,
                "  {:<38} {:>7} entries ({:>7} files)  {:>10}",
                label,
                count,
                plan.files_of(kind),
                format_bytes(plan.bytes_of(kind))
            );
        }
    }

    if !applied && !plan.entries.is_empty() {
        let _ = writeln!(
            &mut out,
            "dry run: nothing removed; pass `--apply` to delete these entries"
        );
    }
    out
}

fn validate_keep(keep: usize) -> Result<(), String> {
    if keep == 0 {
        return Err("`--keep` must be at least 1 so active build caches stay intact".to_owned());
    }
    Ok(())
}

fn is_hex16(s: &str) -> bool {
    s.len() == 16 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn is_lower_alnum(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

fn is_profile_dir(path: &Path) -> bool {
    path.join("deps").is_dir()
        || path.join("incremental").is_dir()
        || path.join(".fingerprint").is_dir()
}

/// Discovers Cargo profile directories directly under `target_dir` and one
/// level deeper (for `<target-triple>/<profile>` layouts).
fn discover_profiles(target_dir: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    let mut found = Vec::new();
    let entries = fs::read_dir(target_dir).map_err(|e| format!("{}: {e}", target_dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("{}: {e}", target_dir.display()))?;
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if !ft.is_dir() || ft.is_symlink() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();
        if is_profile_dir(&path) {
            found.push((name, path));
            continue;
        }
        let Ok(sub_entries) = fs::read_dir(&path) else {
            continue;
        };
        for sub in sub_entries.flatten() {
            let Ok(sub_ft) = sub.file_type() else {
                continue;
            };
            if !sub_ft.is_dir() || sub_ft.is_symlink() {
                continue;
            }
            let sub_path = sub.path();
            if is_profile_dir(&sub_path) {
                let sub_name = sub.file_name().to_string_lossy().into_owned();
                found.push((format!("{name}/{sub_name}"), sub_path));
            }
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(found)
}

fn inspect_profile(name: &str, path: &Path) -> Result<ProfileStats, String> {
    let (total_bytes, total_files) = dir_usage(path)?;

    let mut deps_bytes = 0u64;
    let mut deps_files = 0usize;
    let mut rcgu_bytes = 0u64;
    let mut rcgu_files = 0usize;
    let mut rlib_bytes = 0u64;
    let mut rmeta_bytes = 0u64;
    let deps_dir = path.join("deps");
    if deps_dir.is_dir() {
        let entries =
            fs::read_dir(&deps_dir).map_err(|e| format!("{}: {e}", deps_dir.display()))?;
        for entry in entries {
            let entry = entry.map_err(|e| format!("{}: {e}", deps_dir.display()))?;
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_symlink() {
                continue;
            }
            let file_name = entry.file_name().to_string_lossy().into_owned();
            let (sz, cnt) = if ft.is_dir() {
                dir_usage(&entry.path())?
            } else {
                let sz = fs::symlink_metadata(entry.path())
                    .map(|m| m.len())
                    .unwrap_or(0);
                (sz, 1)
            };
            deps_bytes += sz;
            deps_files += cnt;
            if !ft.is_dir() {
                if file_name.ends_with(".rcgu.o") {
                    rcgu_bytes += sz;
                    rcgu_files += 1;
                } else if file_name.ends_with(".rlib") {
                    rlib_bytes += sz;
                } else if file_name.ends_with(".rmeta") {
                    rmeta_bytes += sz;
                }
            }
        }
    }

    let mut incremental_bytes = 0u64;
    let mut incremental_dirs = 0usize;
    let mut by_unit: BTreeMap<String, (usize, u64)> = BTreeMap::new();
    let inc_dir = path.join("incremental");
    if inc_dir.is_dir() {
        let entries = fs::read_dir(&inc_dir).map_err(|e| format!("{}: {e}", inc_dir.display()))?;
        for entry in entries {
            let entry = entry.map_err(|e| format!("{}: {e}", inc_dir.display()))?;
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if !ft.is_dir() || ft.is_symlink() {
                continue;
            }
            let dir_name = entry.file_name().to_string_lossy().into_owned();
            let (sz, _) = dir_usage(&entry.path())?;
            incremental_bytes += sz;
            incremental_dirs += 1;
            let unit = parse_incremental_unit(&dir_name)
                .unwrap_or(&dir_name)
                .to_owned();
            let slot = by_unit.entry(unit).or_insert((0, 0));
            slot.0 += 1;
            slot.1 += sz;
        }
    }
    let incremental_units = by_unit.len();
    let mut top_incremental: Vec<UnitSummary> = by_unit
        .into_iter()
        .map(|(unit, (copies, bytes))| UnitSummary {
            unit,
            copies,
            bytes,
        })
        .collect();
    top_incremental.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.unit.cmp(&b.unit)));
    top_incremental.truncate(TOP_UNITS);

    let (build_bytes, _) = if path.join("build").is_dir() {
        dir_usage(&path.join("build"))?
    } else {
        (0, 0)
    };
    let (fingerprint_bytes, _) = if path.join(".fingerprint").is_dir() {
        dir_usage(&path.join(".fingerprint"))?
    } else {
        (0, 0)
    };

    Ok(ProfileStats {
        name: name.to_owned(),
        total_bytes,
        total_files,
        deps_bytes,
        deps_files,
        rcgu_bytes,
        rcgu_files,
        rlib_bytes,
        rmeta_bytes,
        incremental_bytes,
        incremental_dirs,
        incremental_units,
        build_bytes,
        fingerprint_bytes,
        top_incremental,
    })
}

fn plan_profile_prune(
    profile_dir: &Path,
    keep: usize,
    out: &mut Vec<PruneEntry>,
) -> Result<(), String> {
    let stale_hashes = plan_fingerprint_prune(profile_dir, keep, out)?;
    plan_deps_prune(profile_dir, &stale_hashes, out)?;
    plan_build_prune(profile_dir, &stale_hashes, out)?;
    plan_examples_prune(profile_dir, &stale_hashes, out)?;
    plan_incremental_prune(profile_dir, keep, out)?;
    Ok(())
}

/// Scans `.fingerprint/` and selects obsolete `<package>-<16hex>` hashes beyond
/// `keep` per `(package, target_json, profile)` group. Returns the set of
/// stale 16-hex hashes whose matching `deps/`, `build/`, and `examples/`
/// artifacts can also be removed.
fn plan_fingerprint_prune(
    profile_dir: &Path,
    keep: usize,
    out: &mut Vec<PruneEntry>,
) -> Result<BTreeSet<String>, String> {
    let fp_dir = profile_dir.join(".fingerprint");
    if !fp_dir.is_dir() {
        return Ok(BTreeSet::new());
    }

    // Group key: FingerprintSlot -> list of (mtime_ns, hash)
    let mut groups: BTreeMap<FingerprintSlot, Vec<(u128, String)>> = BTreeMap::new();
    // All parsed fingerprint directories by hash.
    let mut dirs_by_hash: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
    // Hashes that lack any parsed JSON file stay conservatively kept.
    let mut kept_hashes: BTreeSet<String> = BTreeSet::new();

    let entries = fs::read_dir(&fp_dir).map_err(|e| format!("{}: {e}", fp_dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("{}: {e}", fp_dir.display()))?;
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if !ft.is_dir() || ft.is_symlink() {
            continue;
        }
        let dir_name = entry.file_name().to_string_lossy().into_owned();
        let Some((pkg, hash)) = parse_fingerprint_dir(&dir_name) else {
            continue;
        };
        let hash = hash.to_owned();
        let path = entry.path();
        dirs_by_hash
            .entry(hash.clone())
            .or_default()
            .push(path.clone());

        let mut dir_mtime = path_mtime_ns(&path);
        let mut slots: Vec<FingerprintSlot> = Vec::new();
        let Ok(children) = fs::read_dir(&path) else {
            kept_hashes.insert(hash);
            continue;
        };
        for child in children.flatten() {
            let child_path = child.path();
            dir_mtime = dir_mtime.max(path_mtime_ns(&child_path));
            let child_name = child.file_name().to_string_lossy().into_owned();
            if child_name.ends_with(".json")
                && let Ok(text) = fs::read_to_string(&child_path)
            {
                slots.push(parse_fingerprint_slot(pkg, &child_name, &text));
            }
        }
        if slots.is_empty() {
            kept_hashes.insert(hash);
            continue;
        }
        for slot in slots {
            groups
                .entry(slot)
                .or_default()
                .push((dir_mtime, hash.clone()));
        }
    }

    for mut members in groups.into_values() {
        members.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
        for (_, hash) in members.into_iter().take(keep) {
            kept_hashes.insert(hash);
        }
    }

    let mut stale_hashes = BTreeSet::new();
    for (hash, paths) in dirs_by_hash {
        if kept_hashes.contains(&hash) {
            continue;
        }
        stale_hashes.insert(hash);
        for path in paths {
            let (bytes, files) = dir_usage(&path)?;
            out.push(PruneEntry {
                path,
                kind: PruneKind::StaleUnitArtifact,
                is_dir: true,
                bytes,
                files,
            });
        }
    }
    Ok(stale_hashes)
}

/// One incremental `.rcgu.o` file tracked inside a `(unit-hash, cgu)` group.
struct RcguFile {
    mtime_ns: u128,
    name: String,
    path: PathBuf,
    size: u64,
}

/// One `incremental/<unit>-<hash>` copy tracked under its unit name.
struct IncrementalCopy {
    mtime_ns: u128,
    name: String,
    path: PathBuf,
    bytes: u64,
    files: usize,
}

/// Plans removal of stale old-hash files in `deps/` and superseded `.rcgu.o`
/// codegen-unit generations inside kept hashes.
fn plan_deps_prune(
    profile_dir: &Path,
    stale_hashes: &BTreeSet<String>,
    out: &mut Vec<PruneEntry>,
) -> Result<(), String> {
    let deps_dir = profile_dir.join("deps");
    if !deps_dir.is_dir() {
        return Ok(());
    }

    // For kept hashes: (unit_and_hash, cgu_id) -> generations of that CGU.
    let mut rcgu_groups: BTreeMap<(String, String), Vec<RcguFile>> = BTreeMap::new();

    let entries = fs::read_dir(&deps_dir).map_err(|e| format!("{}: {e}", deps_dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("{}: {e}", deps_dir.display()))?;
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_symlink() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();

        if let Some(hash) = parse_deps_hash(&name)
            && stale_hashes.contains(hash)
        {
            let (bytes, files) = if ft.is_dir() {
                dir_usage(&path)?
            } else {
                (fs::symlink_metadata(&path).map(|m| m.len()).unwrap_or(0), 1)
            };
            out.push(PruneEntry {
                path,
                kind: PruneKind::StaleUnitArtifact,
                is_dir: ft.is_dir(),
                bytes,
                files,
            });
            continue;
        }

        if !ft.is_dir()
            && let Some((unit_hash, cgu_id)) = parse_incremental_rcgu(&name)
        {
            let meta = fs::symlink_metadata(&path).ok();
            let size = meta.as_ref().map_or(0, fs::Metadata::len);
            let mtime_ns = meta.as_ref().map_or(0, metadata_mtime_ns);
            rcgu_groups
                .entry((unit_hash.to_owned(), cgu_id.to_owned()))
                .or_default()
                .push(RcguFile {
                    mtime_ns,
                    name,
                    path,
                    size,
                });
        }
    }

    for mut files in rcgu_groups.into_values() {
        if files.len() <= 1 {
            continue;
        }
        files.sort_by(|a, b| {
            b.mtime_ns
                .cmp(&a.mtime_ns)
                .then_with(|| b.name.cmp(&a.name))
        });
        for entry in files.into_iter().skip(1) {
            out.push(PruneEntry {
                path: entry.path,
                kind: PruneKind::SupersededObject,
                is_dir: false,
                bytes: entry.size,
                files: 1,
            });
        }
    }
    Ok(())
}

/// Plans removal of obsolete `build/<package>-<16hex>/` directories matching
/// pruned fingerprint hashes.
fn plan_build_prune(
    profile_dir: &Path,
    stale_hashes: &BTreeSet<String>,
    out: &mut Vec<PruneEntry>,
) -> Result<(), String> {
    if stale_hashes.is_empty() {
        return Ok(());
    }
    let build_dir = profile_dir.join("build");
    if !build_dir.is_dir() {
        return Ok(());
    }
    let entries = fs::read_dir(&build_dir).map_err(|e| format!("{}: {e}", build_dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("{}: {e}", build_dir.display()))?;
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if !ft.is_dir() || ft.is_symlink() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if let Some((_, hash)) = parse_fingerprint_dir(&name)
            && stale_hashes.contains(hash)
        {
            let path = entry.path();
            let (bytes, files) = dir_usage(&path)?;
            out.push(PruneEntry {
                path,
                kind: PruneKind::StaleUnitArtifact,
                is_dir: true,
                bytes,
                files,
            });
        }
    }
    Ok(())
}

/// Plans removal of obsolete hashed artifacts inside `examples/`.
fn plan_examples_prune(
    profile_dir: &Path,
    stale_hashes: &BTreeSet<String>,
    out: &mut Vec<PruneEntry>,
) -> Result<(), String> {
    if stale_hashes.is_empty() {
        return Ok(());
    }
    let ex_dir = profile_dir.join("examples");
    if !ex_dir.is_dir() {
        return Ok(());
    }
    let entries = fs::read_dir(&ex_dir).map_err(|e| format!("{}: {e}", ex_dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("{}: {e}", ex_dir.display()))?;
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_symlink() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if let Some(hash) = parse_deps_hash(&name)
            && stale_hashes.contains(hash)
        {
            let path = entry.path();
            let (bytes, files) = if ft.is_dir() {
                dir_usage(&path)?
            } else {
                (fs::symlink_metadata(&path).map(|m| m.len()).unwrap_or(0), 1)
            };
            out.push(PruneEntry {
                path,
                kind: PruneKind::StaleUnitArtifact,
                is_dir: ft.is_dir(),
                bytes,
                files,
            });
        }
    }
    Ok(())
}

/// Plans removal of older duplicate `incremental/<unit>-<hash>/` folders beyond
/// `keep`, and stale duplicate `s-*` session directories inside kept folders.
fn plan_incremental_prune(
    profile_dir: &Path,
    keep: usize,
    out: &mut Vec<PruneEntry>,
) -> Result<(), String> {
    let inc_dir = profile_dir.join("incremental");
    if !inc_dir.is_dir() {
        return Ok(());
    }

    let mut by_unit: BTreeMap<String, Vec<IncrementalCopy>> = BTreeMap::new();
    let entries = fs::read_dir(&inc_dir).map_err(|e| format!("{}: {e}", inc_dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("{}: {e}", inc_dir.display()))?;
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if !ft.is_dir() || ft.is_symlink() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(unit) = parse_incremental_unit(&name) else {
            continue;
        };
        let path = entry.path();
        let (bytes, files, mtime_ns) = dir_usage_and_mtime(&path)?;
        by_unit
            .entry(unit.to_owned())
            .or_default()
            .push(IncrementalCopy {
                mtime_ns,
                name,
                path,
                bytes,
                files,
            });
    }

    for mut copies in by_unit.into_values() {
        copies.sort_by(|a, b| {
            b.mtime_ns
                .cmp(&a.mtime_ns)
                .then_with(|| b.name.cmp(&a.name))
        });
        for copy in copies.iter().take(keep) {
            plan_stale_sessions(&copy.path, out)?;
        }
        for copy in copies.into_iter().skip(keep) {
            out.push(PruneEntry {
                path: copy.path,
                kind: PruneKind::StaleIncrementalDir,
                is_dir: true,
                bytes: copy.bytes,
                files: copy.files,
            });
        }
    }
    Ok(())
}

/// Inside a kept `incremental/<unit>-<hash>/` directory, removes older crashed
/// `s-*` session directories and their `.lock` files when more than one session
/// directory exists.
fn plan_stale_sessions(unit_dir: &Path, out: &mut Vec<PruneEntry>) -> Result<(), String> {
    let entries = fs::read_dir(unit_dir).map_err(|e| format!("{}: {e}", unit_dir.display()))?;
    let mut sessions: Vec<(u128, String, PathBuf, u64, usize)> = Vec::new();
    let mut locks: Vec<(String, PathBuf, u64)> = Vec::new();

    for entry in entries {
        let entry = entry.map_err(|e| format!("{}: {e}", unit_dir.display()))?;
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_symlink() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();
        if ft.is_dir() && name.starts_with("s-") {
            let (bytes, files, mtime) = dir_usage_and_mtime(&path)?;
            sessions.push((mtime, name, path, bytes, files));
        } else if !ft.is_dir() && name.starts_with("s-") && name.ends_with(".lock") {
            let bytes = fs::symlink_metadata(&path).map(|m| m.len()).unwrap_or(0);
            locks.push((name, path, bytes));
        }
    }

    if sessions.len() <= 1 {
        return Ok(());
    }
    sessions.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    let kept_name = sessions[0].1.clone();
    for (_, _, path, bytes, files) in sessions.into_iter().skip(1) {
        out.push(PruneEntry {
            path,
            kind: PruneKind::StaleIncrementalSession,
            is_dir: true,
            bytes,
            files,
        });
    }
    for (lock_name, path, bytes) in locks {
        let stem = lock_name.strip_suffix(".lock").unwrap_or(&lock_name);
        let matches_kept = kept_name == stem
            || kept_name
                .strip_prefix(stem)
                .is_some_and(|rest| rest.starts_with('-'));
        if !matches_kept {
            out.push(PruneEntry {
                path,
                kind: PruneKind::StaleIncrementalSession,
                is_dir: false,
                bytes,
                files: 1,
            });
        }
    }
    Ok(())
}

fn dir_usage(root: &Path) -> Result<(u64, usize), String> {
    let (bytes, files, _) = dir_usage_and_mtime(root)?;
    Ok((bytes, files))
}

fn dir_usage_and_mtime(root: &Path) -> Result<(u64, usize, u128), String> {
    let mut total_bytes = 0u64;
    let mut total_files = 0usize;
    let mut max_mtime = path_mtime_ns(root);
    let mut stack = vec![root.to_path_buf()];

    while let Some(dir) = stack.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(e) => e,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(format!("{}: {e}", dir.display())),
        };
        for entry in entries {
            let entry = match entry {
                Ok(e) => e,
                Err(_) => continue,
            };
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_symlink() {
                continue;
            }
            let path = entry.path();
            if ft.is_dir() {
                max_mtime = max_mtime.max(path_mtime_ns(&path));
                stack.push(path);
            } else if let Ok(meta) = fs::symlink_metadata(&path) {
                total_bytes += meta.len();
                total_files += 1;
                max_mtime = max_mtime.max(metadata_mtime_ns(&meta));
            }
        }
    }
    Ok((total_bytes, total_files, max_mtime))
}

fn path_mtime_ns(path: &Path) -> u128 {
    fs::symlink_metadata(path)
        .map(|m| metadata_mtime_ns(&m))
        .unwrap_or(0)
}

fn metadata_mtime_ns(meta: &fs::Metadata) -> u128 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos())
}

#[cfg(test)]
#[allow(dead_code)]
fn system_time_from_secs(secs: u64) -> std::time::SystemTime {
    UNIX_EPOCH + std::time::Duration::from_secs(secs)
}

#[cfg(test)]
#[path = "../tests/unit/target.rs"]
mod tests;
