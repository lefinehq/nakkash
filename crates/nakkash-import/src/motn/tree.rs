//! The readable tree of a [`Project`] that `nakkash inspect` prints: each
//! object with when it shows, the parameters that differ from their defaults,
//! and what is on and in it, then what the reader could not follow.

use std::fmt;

use nakkash_format::fmt_num;

use super::model::{Extra, Node, Param, Project, Text, Track};

/// The most characters of a text that are printed.
const WORDS: usize = 60;

impl fmt::Display for Project {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [width, height] = self.size;
        match &self.version {
            Some(version) => write!(f, "project {version}")?,
            None => write!(f, "project of an unknown version")?,
        }
        writeln!(
            f,
            " {width}x{height}, {} fps, {} frames",
            fmt_num(self.frame_rate),
            fmt_num(self.frames)
        )?;
        for published in &self.published {
            let channel: Vec<String> = published.channel.iter().map(u64::to_string).collect();
            writeln!(
                f,
                "publishes {:?}: {} of #{}",
                published.name,
                match channel.is_empty() {
                    true => "all".to_owned(),
                    false => channel.join("/"),
                },
                published.object
            )?;
        }
        // With a stack of its own, though the reader bounds how deep it is.
        let mut open: Vec<(&Node, usize)> = self.nodes.iter().rev().map(|node| (node, 0)).collect();
        while let Some((node, indent)) = open.pop() {
            node.line(f, indent)?;
            let from = open.len();
            open.extend(node.inner().map(|inner| (inner, indent + 2)));
            open[from..].reverse();
        }
        if !self.problems.is_empty() {
            writeln!(f, "not followed")?;
        }
        self.problems
            .iter()
            .try_for_each(|problem| writeln!(f, "  {}: {}", problem.at, problem.what))
    }
}

impl Node {
    /// The object without what is in it, `indent` spaces in.
    fn line(&self, f: &mut fmt::Formatter<'_>, indent: usize) -> fmt::Result {
        write!(f, "{:indent$}{} {:?}", "", self.kind, self.name)?;
        if let Some(id) = self.id {
            write!(f, " #{id}")?;
        }
        if let Some(timing) = &self.timing
            && timing.last >= timing.start
        {
            let [start, last] = [timing.start, timing.last].map(fmt_num);
            write!(f, ", {start}s-{last}s")?;
            if timing.offset != 0.0 {
                write!(f, " from {}s", fmt_num(timing.offset))?;
            }
        }
        if !self.enabled {
            write!(f, ", off")?;
        }
        let path = |ids: &[u64]| {
            let ids: Vec<String> = ids.iter().map(u64::to_string).collect();
            ids.join("/")
        };
        let inner = indent + 2;
        match &self.extra {
            Extra::None => writeln!(f)?,
            Extra::Text(text) => {
                writeln!(f)?;
                text.lines(f, inner)?;
            }
            Extra::File(file) => {
                if let Some(path) = &file.path {
                    write!(f, ", {path:?}")?;
                }
                if let Some([width, height]) = file.size {
                    write!(f, ", {}x{}", fmt_num(width), fmt_num(height))?;
                }
                writeln!(f)?;
            }
            Extra::Widget(widget) => {
                let choices: Vec<&str> = widget.choices.iter().map(|(_, c)| c.as_str()).collect();
                write!(f, ", {}", widget.kind)?;
                match choices.is_empty() {
                    true => writeln!(f)?,
                    false => writeln!(f, " {choices:?}")?,
                }
            }
            Extra::Plugin(plugin) => writeln!(f, ", {:?}", plugin.name)?,
            Extra::Target(target) => {
                write!(f, ", sets {}", path(&target.channel))?;
                match target.source.is_empty() {
                    true => writeln!(f)?,
                    false => writeln!(f, " by {}", path(&target.source))?,
                }
            }
        }
        changed(f, &self.params, "", inner)
    }
}

/// The parameters in `params` that are not as by default, each by its path
/// of names under `above`. The styles of a text are printed with it.
fn changed(
    f: &mut fmt::Formatter<'_>,
    params: &[Param],
    above: &str,
    indent: usize,
) -> fmt::Result {
    for param in params {
        // The two halves every object has say nothing.
        let name = match (above, param.id) {
            ("", 1 | 2) => String::new(),
            ("", _) => param.name.clone(),
            _ => format!("{above}/{}", param.name),
        };
        let shown = param.value.as_ref().filter(|track| {
            track
                .fixed()
                .is_none_or(|value| Some(value) != param.default)
        });
        if let Some(track) = shown {
            let off = if param.off { ", off" } else { "" };
            writeln!(
                f,
                "{:indent$}{} {track}{off}",
                "",
                name.trim_start_matches('/')
            )?;
        }
        if let Some(outline) = &param.outline {
            let kind = if outline.closed { "closed" } else { "open" };
            let points = outline.points.len();
            writeln!(f, "{:indent$}outline of {points} points, {kind}", "")?;
        }
        if param.off && param.value.is_none() {
            continue;
        }
        let name = if name.is_empty() {
            "/".to_owned()
        } else {
            name
        };
        changed(f, &param.params, name.trim_end_matches('/'), indent)?;
    }
    Ok(())
}

impl fmt::Display for Track {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (Some(first), Some(last)) = (self.keys.first(), self.keys.last()) else {
            return write!(f, "{}", fmt_num(self.value));
        };
        if self.keys.len() == 1 {
            return write!(f, "{}", fmt_num(first.value));
        }
        write!(
            f,
            "{} keys {}s-{}s, {} to {}",
            self.keys.len(),
            fmt_num(first.time),
            fmt_num(last.time),
            fmt_num(first.value),
            fmt_num(last.value)
        )?;
        let mut codes: Vec<i64> = self.keys.iter().filter_map(|key| key.code).collect();
        codes.sort_unstable();
        codes.dedup();
        match codes.is_empty() {
            true => Ok(()),
            false => write!(f, ", codes {codes:?}"),
        }
    }
}

impl Text {
    fn lines(&self, f: &mut fmt::Formatter<'_>, indent: usize) -> fmt::Result {
        let mut words: String = self.words.chars().take(WORDS).collect();
        if words.len() < self.words.len() {
            words.push('…');
        }
        writeln!(f, "{:indent$}words {words:?}", "")?;
        for style in &self.styles {
            let font = style.params.iter().find_map(|param| param.text.as_deref());
            writeln!(f, "{:indent$}style {:?}", "", font.unwrap_or_default())?;
            changed(f, &style.params, "", indent + 2)?;
        }
        self.paragraphs
            .iter()
            .try_for_each(|style| changed(f, &style.params, "", indent))
    }
}
