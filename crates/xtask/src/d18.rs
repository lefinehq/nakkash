//! D18 naming and home-path hygiene checks: scans repository paths and text
//! files against data-driven trademark rules and machine-specific home-path
//! prefixes, with explicit global and per-file allowlist tables for plain
//! English phrases, upstream OSS coordinates, and synthetic unit-test paths.
//!
//! The functions here work on strings; `main.rs` lists and reads the files.

/// A trademark rule matched as one or more contiguous word tokens separated
/// by horizontal whitespace, hyphens, or wrapped comment line prefixes (never
/// underscores, so identifiers like `fn after_effects()` stay distinct).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TermRule {
    /// Short identifier printed in diagnostics.
    pub id: &'static str,
    /// Word tokens that must appear in order.
    pub tokens: &'static [&'static str],
    /// Whether matching preserves ASCII letter case.
    pub case_sensitive: bool,
}

/// A machine-specific home-directory path prefix to reject.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PathRule {
    /// Short identifier printed in diagnostics.
    pub id: &'static str,
    /// Prefix to locate after a non-path-word boundary.
    pub prefix: &'static str,
    /// Whether matching preserves ASCII letter case.
    pub case_sensitive: bool,
}

/// An exception scoped to one exact repository path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScopedAllow {
    /// Exact repository path relative to the root.
    pub path: &'static str,
    /// Exact substring (phrase or path prefix) allowed in that file.
    pub text: &'static str,
}

/// A single D18 violation reported for a repository path or text line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// Repository-relative path.
    pub path: String,
    /// 1-based line number, or `0` when the path name itself matched.
    pub line: usize,
    /// Identifier of the rule that fired.
    pub rule: &'static str,
    /// Trimmed line (or path) holding the match.
    pub snippet: String,
}

/// Folder prefixes skipped from scanning.
pub const SKIP_PREFIXES: &[&str] = &["vendor/"];

/// Exact repository files skipped from scanning (lockfiles and this check's
/// own rule tables and unit tests).
pub const SKIP_FILES: &[&str] = &[
    "Cargo.lock",
    "pnpm-lock.yaml",
    "crates/xtask/src/d18.rs",
    "crates/xtask/tests/unit/d18.rs",
];

/// Third-party product names and abbreviations prohibited by D18 outside
/// explicit allowlists.
pub const TRADEMARK_RULES: &[TermRule] = &[
    TermRule {
        id: "after-effects",
        tokens: &["after", "effects"],
        case_sensitive: false,
    },
    TermRule {
        id: "aftereffects",
        tokens: &["aftereffects"],
        case_sensitive: false,
    },
    TermRule {
        id: "adobe",
        tokens: &["adobe"],
        case_sensitive: false,
    },
    TermRule {
        id: "ae-abbrev",
        tokens: &["AE"],
        case_sensitive: true,
    },
    TermRule {
        id: "photoshop",
        tokens: &["photoshop"],
        case_sensitive: false,
    },
    TermRule {
        id: "premiere-pro",
        tokens: &["premiere", "pro"],
        case_sensitive: false,
    },
    TermRule {
        id: "illustrator",
        tokens: &["illustrator"],
        case_sensitive: false,
    },
    TermRule {
        id: "final-cut",
        tokens: &["final", "cut"],
        case_sensitive: false,
    },
    TermRule {
        id: "davinci-resolve",
        tokens: &["davinci", "resolve"],
        case_sensitive: false,
    },
    TermRule {
        id: "apple-motion",
        tokens: &["apple", "motion"],
        case_sensitive: false,
    },
    TermRule {
        id: "trapcode",
        tokens: &["trapcode"],
        case_sensitive: false,
    },
    TermRule {
        id: "red-giant",
        tokens: &["red", "giant"],
        case_sensitive: false,
    },
    TermRule {
        id: "cinema-4d",
        tokens: &["cinema", "4d"],
        case_sensitive: false,
    },
    TermRule {
        id: "element-3d",
        tokens: &["element", "3d"],
        case_sensitive: false,
    },
];

/// Exact plain-English or upstream attribution phrases exempt from trademark
/// matching in any file.
pub const ALLOW_PHRASES: &[&str] = &[
    "after effects and transform",
    "\"Final cut.\"",
    "boltframe/aftereffects-aep-parser",
    "`aftereffects-aep-parser` (boltframe)",
];

/// Exact phrases exempt from trademark matching only in the named file.
pub const ALLOW_FILE_PHRASES: &[ScopedAllow] = &[
    ScopedAllow {
        path: "crates/nakkash-fonts/src/sources.json",
        text: "adobe-fonts/source-sans-pro",
    },
    ScopedAllow {
        path: "crates/nakkash-fonts/src/sources.json",
        text: "adobe-fonts/source-serif-pro",
    },
];

/// Machine-specific home and temp directory path prefixes prohibited outside
/// scoped test exceptions.
pub const HOME_PATH_RULES: &[PathRule] = &[
    PathRule {
        id: "home-path",
        prefix: "/Users/",
        case_sensitive: true,
    },
    PathRule {
        id: "home-path",
        prefix: "/home/",
        case_sensitive: true,
    },
    PathRule {
        id: "home-path",
        prefix: "/var/folders/",
        case_sensitive: true,
    },
    PathRule {
        id: "home-path",
        prefix: "C:\\Users\\",
        case_sensitive: false,
    },
    PathRule {
        id: "home-path",
        prefix: "C:/Users/",
        case_sensitive: false,
    },
];

/// Synthetic placeholder and upstream fixture paths exempt only in the exact
/// file where they live.
pub const ALLOW_HOME_PATHS: &[ScopedAllow] = &[
    ScopedAllow {
        path: "crates/nakkash-cli/tests/unit/commands/skill/destination.rs",
        text: "/home/ada",
    },
    ScopedAllow {
        path: "crates/nakkash-engine/tests/unit/footage.rs",
        text: "/Users/author/",
    },
    ScopedAllow {
        path: "crates/nakkash-eval/tests/unit/compiled/link.rs",
        text: "/var/folders/x/T/rustcAbC123/",
    },
    ScopedAllow {
        path: "crates/nakkash-eval/tests/unit/compiled/wrapper.rs",
        text: "/home/.cargo/",
    },
    ScopedAllow {
        path: "crates/nakkash-fuzz/tests/unit/oracle.rs",
        text: "/Users/someone/",
    },
    ScopedAllow {
        path: "crates/nakkash-fuzz/tests/unit/oracle.rs",
        text: "/Users/a/",
    },
    ScopedAllow {
        path: "crates/nakkash-fuzz/tests/unit/oracle.rs",
        text: "/home/ci/",
    },
    ScopedAllow {
        path: "crates/nakkash-fuzz/tests/unit/oracle.rs",
        text: "/home/b/",
    },
    ScopedAllow {
        path: "crates/nakkash-fuzz/tests/unit/oracle.rs",
        text: "C:\\Users\\a\\",
    },
    ScopedAllow {
        path: "crates/nakkash-import/tests/unit/map/footage.rs",
        text: "/Users/someone/",
    },
    ScopedAllow {
        path: "crates/nakkash-import/tests/snapshots/fixtures__Benchmark.snap",
        text: "/Users/gabrielpeal/",
    },
    ScopedAllow {
        path: "bench/compare/test_run.py",
        text: "/home/tester",
    },
];

/// Whether `path` is excluded from D18 checks.
pub fn is_skipped(path: &str) -> bool {
    let file_name = path.rsplit('/').next().unwrap_or(path);
    SKIP_FILES.contains(&path)
        || SKIP_FILES.contains(&file_name)
        || SKIP_PREFIXES.iter().any(|p| path.starts_with(p))
}

/// Checks a repository-relative path name itself against [`TRADEMARK_RULES`].
pub fn check_path(path: &str) -> Vec<Finding> {
    let mut findings = Vec::new();
    for rule in TRADEMARK_RULES {
        if find_term_matches(path, rule, false).is_empty() {
            continue;
        }
        findings.push(Finding {
            path: path.to_owned(),
            line: 0,
            rule: rule.id,
            snippet: path.to_owned(),
        });
    }
    findings
}

/// Checks the text of repository file `path` against [`TRADEMARK_RULES`] and
/// [`HOME_PATH_RULES`], honoring global and per-file allowlists.
pub fn check_text(path: &str, text: &str) -> Vec<Finding> {
    let line_starts = line_start_offsets(text);
    let lines: Vec<&str> = text.lines().collect();
    let mut exempt_spans = phrase_exempt_spans(path, text);
    exempt_spans.sort_unstable();

    let mut findings = Vec::new();
    for rule in TRADEMARK_RULES {
        for (start, end) in find_term_matches(text, rule, true) {
            if is_covered(start, end, &exempt_spans) {
                continue;
            }
            let line = line_number_at(&line_starts, start);
            let snippet = lines.get(line - 1).map_or("", |l| l.trim()).to_owned();
            findings.push(Finding {
                path: path.to_owned(),
                line,
                rule: rule.id,
                snippet,
            });
        }
    }

    let allowed_paths: Vec<&str> = ALLOW_HOME_PATHS
        .iter()
        .filter(|a| a.path == path)
        .map(|a| a.text)
        .collect();
    for (idx, line) in lines.iter().enumerate() {
        for rule in HOME_PATH_RULES {
            if let Some(at) = find_home_path(line, rule, &allowed_paths) {
                let _ = at;
                findings.push(Finding {
                    path: path.to_owned(),
                    line: idx + 1,
                    rule: rule.id,
                    snippet: line.trim().to_owned(),
                });
                break;
            }
        }
    }

    findings.sort_by(|a, b| a.line.cmp(&b.line).then_with(|| a.rule.cmp(b.rule)));
    findings
}

/// Formats a [`Finding`] as a single diagnostic line.
pub fn format_finding(f: &Finding) -> String {
    if f.line == 0 {
        format!("{}: [{}] {}", f.path, f.rule, f.snippet)
    } else {
        format!("{}:{}: [{}] {}", f.path, f.line, f.rule, f.snippet)
    }
}

fn line_start_offsets(text: &str) -> Vec<usize> {
    let mut starts = vec![0];
    for (idx, b) in text.bytes().enumerate() {
        if b == b'\n' {
            starts.push(idx + 1);
        }
    }
    starts
}

fn line_number_at(starts: &[usize], offset: usize) -> usize {
    match starts.binary_search(&offset) {
        Ok(i) => i + 1,
        Err(i) => i,
    }
}

fn phrase_exempt_spans(path: &str, text: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    for phrase in ALLOW_PHRASES {
        push_exact_spans(text, phrase, &mut spans);
    }
    for entry in ALLOW_FILE_PHRASES {
        if entry.path == path {
            push_exact_spans(text, entry.text, &mut spans);
        }
    }
    spans
}

fn push_exact_spans(text: &str, needle: &str, spans: &mut Vec<(usize, usize)>) {
    let mut from = 0;
    while let Some(rel) = text[from..].find(needle) {
        let start = from + rel;
        let end = start + needle.len();
        spans.push((start, end));
        from = start + 1;
    }
}

fn is_covered(start: usize, end: usize, spans: &[(usize, usize)]) -> bool {
    spans.iter().any(|&(s, e)| s <= start && end <= e)
}

fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn match_token(text: &str, pos: usize, token: &str, case_sensitive: bool) -> Option<usize> {
    let bytes = text.as_bytes();
    let tok = token.as_bytes();
    let end = pos.checked_add(tok.len())?;
    if end > bytes.len() {
        return None;
    }
    let slice = &bytes[pos..end];
    let matches = if case_sensitive {
        slice == tok
    } else {
        slice.eq_ignore_ascii_case(tok)
    };
    if !matches {
        return None;
    }
    Some(end)
}

/// Skips optional possessive `'s`, `’s`, or bare apostrophe immediately after a
/// matched word when checking trailing word boundaries.
fn skip_possessive(text: &str, pos: usize) -> usize {
    let rest = &text[pos..];
    if let Some(after) = rest.strip_prefix("'s").or_else(|| rest.strip_prefix("’s")) {
        let used = rest.len() - after.len();
        let next_is_word = after.as_bytes().first().is_some_and(|&b| is_word_byte(b));
        if !next_is_word {
            return pos + used;
        }
    } else if let Some(after) = rest.strip_prefix('\'').or_else(|| rest.strip_prefix('’')) {
        let used = rest.len() - after.len();
        let next_is_word = after.as_bytes().first().is_some_and(|&b| is_word_byte(b));
        if !next_is_word {
            return pos + used;
        }
    }
    pos
}

/// Advances across a separator between tokens in a multi-word trademark:
/// horizontal whitespace, hyphens, or a single newline followed by comment
/// markers (`///`, `//!`, `//`, `#`, `*`, `>`). Never crosses a blank line or
/// underscore.
fn skip_separator(text: &str, mut pos: usize, allow_wrap: bool) -> Option<usize> {
    let bytes = text.as_bytes();
    let start = pos;
    while pos < bytes.len() && matches!(bytes[pos], b' ' | b'\t' | b'-') {
        pos += 1;
    }
    if pos < bytes.len() && (bytes[pos] == b'\n' || bytes[pos] == b'\r') {
        if !allow_wrap {
            return None;
        }
        if bytes[pos] == b'\r' {
            pos += 1;
        }
        if pos >= bytes.len() || bytes[pos] != b'\n' {
            return None;
        }
        pos += 1;
        while pos < bytes.len() && matches!(bytes[pos], b' ' | b'\t') {
            pos += 1;
        }
        // Reject blank lines (next char is another newline or EOF).
        if pos >= bytes.len() || matches!(bytes[pos], b'\n' | b'\r') {
            return None;
        }
        // Skip optional comment prefix on the wrapped line.
        let mut saw_prefix = false;
        if text[pos..].starts_with("///") || text[pos..].starts_with("//!") {
            pos += 3;
            saw_prefix = true;
        } else if text[pos..].starts_with("//") {
            pos += 2;
            saw_prefix = true;
        } else if matches!(bytes[pos], b'#' | b'*' | b'>') {
            pos += 1;
            saw_prefix = true;
        }
        if saw_prefix {
            while pos < bytes.len() && matches!(bytes[pos], b' ' | b'\t') {
                pos += 1;
            }
        }
        return (pos > start).then_some(pos);
    }
    (pos > start).then_some(pos)
}

fn find_term_matches(text: &str, rule: &TermRule, allow_wrap: bool) -> Vec<(usize, usize)> {
    let bytes = text.as_bytes();
    let Some(first) = rule.tokens.first() else {
        return Vec::new();
    };
    let mut matches = Vec::new();
    let mut pos = 0;
    while pos < bytes.len() {
        // Skip UTF-8 continuation bytes.
        if !text.is_char_boundary(pos) {
            pos += 1;
            continue;
        }
        let prev_ok = pos == 0 || !is_word_byte(bytes[pos - 1]);
        if !prev_ok {
            pos += 1;
            continue;
        }
        let Some(mut cursor) = match_token(text, pos, first, rule.case_sensitive) else {
            pos += 1;
            continue;
        };
        let mut ok = true;
        for token in &rule.tokens[1..] {
            let Some(next) = skip_separator(text, cursor, allow_wrap) else {
                ok = false;
                break;
            };
            let Some(after) = match_token(text, next, token, rule.case_sensitive) else {
                ok = false;
                break;
            };
            cursor = after;
        }
        if ok {
            let end = skip_possessive(text, cursor);
            let next_ok = end == bytes.len() || !is_word_byte(bytes[end]);
            if next_ok {
                matches.push((pos, end));
                pos = end;
                continue;
            }
        }
        pos += 1;
    }
    matches
}

fn is_path_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-')
}

fn find_home_path(line: &str, rule: &PathRule, allowed_prefixes: &[&str]) -> Option<usize> {
    let bytes = line.as_bytes();
    let prefix = rule.prefix.as_bytes();
    let mut pos = 0;
    while pos + prefix.len() <= bytes.len() {
        let slice = &bytes[pos..pos + prefix.len()];
        let hit = if rule.case_sensitive {
            slice == prefix
        } else {
            slice.eq_ignore_ascii_case(prefix)
        };
        if hit {
            let prev_ok = pos == 0 || !is_path_word_byte(bytes[pos - 1]);
            if prev_ok {
                let tail = &line[pos..];
                let allowed = allowed_prefixes.iter().any(|p| tail.starts_with(p));
                if !allowed {
                    return Some(pos);
                }
            }
        }
        pos += 1;
    }
    None
}

#[cfg(test)]
#[path = "../tests/unit/d18.rs"]
mod tests;
