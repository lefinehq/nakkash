//! What writing a value over a text changes in it ([D105]): the value is
//! compared with the text container by container, and each difference
//! becomes a [`Splice`]. A value that differs is replaced; an entry the
//! value no longer has is deleted with the separator that joined it; a new
//! entry is inserted beside the entry before it, with the separator, the
//! colon and the indent its neighbours are written with. Everything else
//! keeps its bytes.
//!
//! The entries of a container before and after are aligned with Myers'
//! diff: an object's by key, a list's by value. A list item that changed
//! in place is paired with the item it was, so only what changed inside
//! it is written; a key that moved is deleted and inserted where it went.
//!
//! [D105]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D105-an-edit-writes-over-the-text-it-read.md

use std::ops::Range;

use jsonc_parser::ast::Value as Node;
use jsonc_parser::common::Ranged;
use serde_json::Value as Json;
use similar::DiffTag;
use similar::algorithms::{Capture, Replace, myers};

use super::source::{Entry, entries, indent_before, is_container, line_indent, same, span};
use super::style::Layout;

/// One change of a text: the bytes in `range` replaced by `with`, which
/// inserts when the range is empty and deletes when `with` is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Splice {
    /// The bytes replaced.
    pub(super) range: Range<usize>,
    /// What they are replaced by.
    pub(super) with: String,
}

/// The splices that make `text`, whose value is `root`, read as `value`.
pub(super) fn splices(text: &str, root: &Node<'_>, value: &Json) -> Vec<Splice> {
    let mut plan = Plan {
        text,
        layout: Layout::of(text, root),
        splices: Vec::new(),
    };
    let lines = plan.layout.indents();
    plan.value(root, value, lines);
    plan.splices
}

/// `text` with `splices` made; `None` when two of them overlap.
pub(super) fn apply(text: &str, mut splices: Vec<Splice>) -> Option<String> {
    // An insertion at the start of a deletion goes before it.
    splices.sort_by_key(|s| (s.range.start, s.range.end));
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for splice in &splices {
        if splice.range.start < at {
            return None;
        }
        out.push_str(&text[at..splice.range.start]);
        out.push_str(&splice.with);
        at = splice.range.end;
    }
    out.push_str(&text[at..]);
    Some(out)
}

/// A new entry of a container: a key and its value, or a list's item.
#[derive(Debug, Clone, Copy)]
struct Fresh<'v> {
    /// The key; `None` for an item of a list.
    key: Option<&'v str>,
    /// The value.
    value: &'v Json,
}

/// Entries are aligned as the same entry: properties by key, items by value.
impl PartialEq<Entry<'_, '_>> for Fresh<'_> {
    fn eq(&self, entry: &Entry<'_, '_>) -> bool {
        match (self.key, entry.key) {
            (Some(key), Some(was)) => key == was,
            (None, None) => same(entry.value, self.value),
            _ => false,
        }
    }
}

/// The splices found so far, and what they are found in.
struct Plan<'t> {
    /// The text written over.
    text: &'t str,
    /// Its layout, which new values are written in.
    layout: Layout,
    /// The splices so far, in no order.
    splices: Vec<Splice>,
}

impl Plan<'_> {
    /// Makes `node` read as `value`. `lines` says whether a new container
    /// written in its place takes lines of its own.
    fn value(&mut self, node: &Node<'_>, value: &Json, lines: bool) {
        if same(node, value) {
            return;
        }
        let fresh: Vec<Fresh<'_>> = match (node, value) {
            (Node::Object(_), Json::Object(map)) => map
                .iter()
                .map(|(key, value)| Fresh {
                    key: Some(key),
                    value,
                })
                .collect(),
            (Node::Array(_), Json::Array(items)) => items
                .iter()
                .map(|value| Fresh { key: None, value })
                .collect(),
            _ => {
                // A container written over keeps the shape it had.
                let lines = match is_container(node) {
                    true => self.layout.indents() && self.text[span(node)].contains('\n'),
                    false => lines,
                };
                let indent = line_indent(self.text, node.start());
                let with = self.layout.write(value, lines, indent);
                self.splices.push(Splice {
                    range: span(node),
                    with,
                });
                return;
            }
        };
        self.container(node, &fresh);
    }

    /// Makes the object or list `node` hold `fresh`.
    fn container(&mut self, node: &Node<'_>, fresh: &[Fresh<'_>]) {
        let old = entries(node);
        let lines = self.lines_inside(node, &old);
        let pairs = align(&old, fresh);
        for &(was, now) in &pairs {
            self.value(old[was].value, fresh[now].value, lines);
        }
        if pairs.is_empty() {
            self.refill(node, &old, fresh, lines);
            return;
        }
        self.delete(&old, &pairs);
        self.insert(node, &old, fresh, &pairs, lines);
    }

    /// Deletes each run of old entries no pair keeps, with the separator
    /// before the entry after it, or, at the end, the one after the entry
    /// before it, so the entries left are joined as they were.
    fn delete(&mut self, old: &[Entry<'_, '_>], pairs: &[(usize, usize)]) {
        let mut kept = vec![false; old.len()];
        for &(was, _) in pairs {
            kept[was] = true;
        }
        let mut start = 0;
        while start < old.len() {
            if kept[start] {
                start += 1;
                continue;
            }
            let end = (start..old.len()).find(|&i| kept[i]).unwrap_or(old.len());
            // Some entry is kept, so a run that reaches the end has one before it.
            let range = match end < old.len() {
                true => old[start].span.start..old[end].span.start,
                false => old[start - 1].span.end..old[end - 1].span.end,
            };
            self.splices.push(Splice {
                range,
                with: String::new(),
            });
            start = end;
        }
    }

    /// Inserts each new entry no pair holds after the old entry paired with
    /// the new entry before it, or before the first kept entry, written as
    /// that neighbour is.
    fn insert(
        &mut self,
        node: &Node<'_>,
        old: &[Entry<'_, '_>],
        fresh: &[Fresh<'_>],
        pairs: &[(usize, usize)],
        lines: bool,
    ) {
        let mut groups: Vec<(Option<usize>, Vec<usize>)> = Vec::new();
        let mut after = None;
        let mut paired = pairs.iter().peekable();
        for now in 0..fresh.len() {
            if let Some(&(was, _)) = paired.next_if(|&&(_, n)| n == now) {
                after = Some(was);
                continue;
            }
            match groups.last_mut() {
                Some((anchor, group)) if *anchor == after => group.push(now),
                _ => groups.push((after, vec![now])),
            }
        }
        for (after, group) in groups {
            let near = after.unwrap_or(pairs[0].0);
            let separator = self.separator(node, old, near);
            let colon = &self.text[old[near].colon.clone()];
            let indent = line_indent(self.text, old[near].span.start);
            let written = group
                .iter()
                .map(|&now| self.entry(fresh[now], colon, lines, indent));
            let (at, with) = match after {
                Some(was) => (
                    old[was].span.end,
                    written.map(|w| format!("{separator}{w}")).collect(),
                ),
                None => (
                    old[near].span.start,
                    written.map(|w| format!("{w}{separator}")).collect(),
                ),
            };
            self.splices.push(Splice {
                range: at..at,
                with,
            });
        }
    }

    /// Writes the inside of `node`, none of whose entries is kept, as
    /// `fresh`, between the space the old entries had around them: on lines
    /// of their own when the old entries were, or, in a container that was
    /// empty, when it opens a line or the text indents.
    fn refill(&mut self, node: &Node<'_>, old: &[Entry<'_, '_>], fresh: &[Fresh<'_>], lines: bool) {
        let inside = node.start() + 1..node.end() - 1;
        let close = line_indent(self.text, inside.end).to_owned();
        let newline = self.layout.newline;
        let opens = self.text[inside.clone()].contains('\n');
        let with = match (old.first().zip(old.last()), fresh.is_empty()) {
            (_, true) if opens => format!("{newline}{close}"),
            (_, true) => String::new(),
            (Some((first, last)), false) => {
                let on_lines = self.opens_lines(node, old);
                let indent = indent_before(self.text, first.span.start)
                    .filter(|_| on_lines)
                    .unwrap_or_default();
                let colon = old.iter().find(|e| e.key.is_some()).map_or_else(
                    || self.layout.colon.clone(),
                    |e| self.text[e.colon.clone()].to_owned(),
                );
                let separator = match on_lines {
                    true => format!(",{newline}{indent}"),
                    false => self.layout.comma.clone(),
                };
                let written: Vec<String> = fresh
                    .iter()
                    .map(|&f| self.entry(f, &colon, lines, indent))
                    .collect();
                format!(
                    "{}{}{}",
                    &self.text[inside.start..first.span.start],
                    written.join(&separator),
                    &self.text[last.span.end..inside.end]
                )
            }
            (None, false) => {
                let indent = format!("{close}{}", self.layout.unit);
                let colon = self.layout.colon.clone();
                let written: Vec<String> = fresh
                    .iter()
                    .map(|&f| self.entry(f, &colon, lines, &indent))
                    .collect();
                match opens || self.layout.indents() {
                    true => format!(
                        "{newline}{indent}{}{newline}{close}",
                        written.join(&format!(",{newline}{indent}"))
                    ),
                    false => written.join(&self.layout.comma),
                }
            }
        };
        self.splices.push(Splice {
            range: inside,
            with,
        });
    }

    /// `fresh` written as an entry: its key and `colon`, if it has a key,
    /// then its value, a container on lines from `indent` when `lines`.
    fn entry(&self, fresh: Fresh<'_>, colon: &str, lines: bool, indent: &str) -> String {
        let value = self.layout.write(fresh.value, lines, indent);
        match fresh.key {
            Some(key) => format!("{}{colon}{value}", Json::from(key)),
            None => value,
        }
    }

    /// What separates the old entry `at` from its neighbour: the separator
    /// after it, else the one before it, else, for the only entry, a comma
    /// and its line's indent when it starts a line, or the text's comma.
    fn separator(&self, node: &Node<'_>, old: &[Entry<'_, '_>], at: usize) -> String {
        let between =
            |a: &Entry<'_, '_>, b: &Entry<'_, '_>| self.text[a.span.end..b.span.start].to_owned();
        if let Some(next) = old.get(at + 1) {
            return between(&old[at], next);
        }
        if let Some(before) = at.checked_sub(1) {
            return between(&old[before], &old[at]);
        }
        match self.opens_lines(node, old) {
            true => format!(
                ",{}{}",
                self.layout.newline,
                indent_before(self.text, old[at].span.start).unwrap_or_default()
            ),
            false => self.layout.comma.clone(),
        }
    }

    /// Whether a new container among `old`, the entries of `node`, takes
    /// lines of its own: as the first container among them does, else as
    /// the entries do, and never in a text that does not indent.
    fn lines_inside(&self, node: &Node<'_>, old: &[Entry<'_, '_>]) -> bool {
        self.layout.indents()
            && old.iter().find(|e| is_container(e.value)).map_or_else(
                || old.is_empty() || self.opens_lines(node, old),
                |e| self.text[span(e.value)].contains('\n'),
            )
    }

    /// Whether the first of `old`, the entries of `node`, starts a line
    /// after the bracket.
    fn opens_lines(&self, node: &Node<'_>, old: &[Entry<'_, '_>]) -> bool {
        let end = old.first().map_or(node.end() - 1, |e| e.span.start);
        self.text[node.start() + 1..end].contains('\n')
    }
}

/// The old and new entries that are the same entry, each pair `(old, new)`
/// in the order of both: those Myers' diff finds equal, and, for a list,
/// the items of a replaced run paired in order, so an item changed in
/// place is changed, not deleted and inserted.
fn align(old: &[Entry<'_, '_>], fresh: &[Fresh<'_>]) -> Vec<(usize, usize)> {
    let mut hook = Replace::new(Capture::new());
    let Ok(()) = myers::diff(&mut hook, old, 0..old.len(), fresh, 0..fresh.len());
    let list = fresh.iter().all(|f| f.key.is_none()) && old.iter().all(|e| e.key.is_none());
    hook.into_inner()
        .into_ops()
        .iter()
        .flat_map(|op| match op.as_tag_tuple() {
            (DiffTag::Equal, was, now) => was.zip(now).collect(),
            (DiffTag::Replace, was, now) if list => was.zip(now).collect(),
            _ => Vec::new(),
        })
        .collect()
}

#[cfg(test)]
#[path = "../../tests/unit/rewrite/plan.rs"]
mod tests;
