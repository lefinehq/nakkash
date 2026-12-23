//! The readable tree of a [`Project`] that `nakkash inspect` prints: each
//! sequence with its tracks, the clips on them and each clip's components
//! with their values, then what the reader could not follow.

use std::fmt;

use nakkash_format::fmt_num;

use super::model::{
    Clip, Component, MediaKind, Param, Project, Source, Stream, Track, Transition, Value,
};

impl fmt::Display for Project {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.version {
            Some(version) => writeln!(f, "project {version}")?,
            None => writeln!(f, "project of an unknown version")?,
        }
        for sequence in &self.sequences {
            let [width, height] = sequence.size;
            writeln!(
                f,
                "sequence {:?} {width}x{height}, {} fps, {}s",
                sequence.name,
                fmt_num(sequence.frame_rate),
                fmt_num(sequence.duration())
            )?;
            for (kind, tracks) in [("video", &sequence.video), ("audio", &sequence.audio)] {
                for (index, track) in tracks.iter().enumerate() {
                    self.track(f, kind, index, track)?;
                }
            }
        }
        if !self.problems.is_empty() {
            writeln!(f, "not followed")?;
        }
        self.problems
            .iter()
            .try_for_each(|problem| writeln!(f, "  {}: {}", problem.at, problem.what))
    }
}

impl Project {
    /// One track with its clips; a track without any is left out.
    fn track(
        &self,
        f: &mut fmt::Formatter<'_>,
        kind: &str,
        index: usize,
        track: &Track,
    ) -> fmt::Result {
        if track.clips.is_empty() {
            return Ok(());
        }
        let muted = if track.muted { " (off)" } else { "" };
        writeln!(f, "  {kind} {}{muted}", index + 1)?;
        track.clips.iter().try_for_each(|clip| {
            writeln!(f, "    {}{clip}", self.shown(clip))?;
            clip.components
                .iter()
                .try_for_each(|component| component.lines(f, 6))
        })?;
        track
            .transitions
            .iter()
            .try_for_each(|transition| writeln!(f, "    transition {transition}"))
    }

    /// What `clip` shows, as its line starts.
    fn shown(&self, clip: &Clip) -> String {
        match &clip.source {
            Source::Missing => "missing".to_owned(),
            Source::Sequence(_) => "sequence".to_owned(),
            Source::Media(id) => match self.media.get(id).map(|media| &media.kind) {
                Some(MediaKind::File { path }) => format!("file {path:?}"),
                Some(MediaKind::Graphic) => "graphic".to_owned(),
                Some(MediaKind::Matte { .. }) => "matte".to_owned(),
                Some(MediaKind::Generated { code }) => format!("generated {code:?}"),
                None => "missing".to_owned(),
            },
        }
    }
}

impl Component {
    /// Its name with its parameters, then its masks, `indent` spaces in.
    fn lines(&self, f: &mut fmt::Formatter<'_>, indent: usize) -> fmt::Result {
        write!(f, "{:indent$}{}", "", self.match_name)?;
        if let Some(name) = &self.name {
            write!(f, " {name:?}")?;
        }
        if let Some(group) = self.group {
            write!(f, " in group {group}")?;
        }
        writeln!(f, "{}", if self.enabled { "" } else { " (off)" })?;
        let inner = indent + 2;
        self.params
            .iter()
            .try_for_each(|param| writeln!(f, "{:inner$}{param}", ""))?;
        self.masks.iter().try_for_each(|mask| mask.lines(f, inner))
    }
}

/// A transition's name and span, and the part of it that plays.
impl fmt::Display for Transition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}, {}s-{}s",
            self.match_name,
            fmt_num(self.start),
            fmt_num(self.end)
        )?;
        match self.progress {
            [0.0, 1.0] => Ok(()),
            [from, to] => write!(
                f,
                ", {}% to {}%",
                fmt_num(from * 100.0),
                fmt_num(to * 100.0)
            ),
        }
    }
}

/// A clip's name, span, and where it departs from the usual.
impl fmt::Display for Clip {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            " {:?}, {}s-{}s from {}s",
            self.name,
            fmt_num(self.start),
            fmt_num(self.end),
            fmt_num(self.in_point)
        )?;
        if self.speed != 1.0 {
            write!(f, ", at {}%", fmt_num(self.speed * 100.0))?;
        }
        if !self.remap.is_empty() {
            write!(f, ", remapped by {} keys", self.remap.len())?;
        }
        if let Some(hold) = self.hold {
            write!(f, ", held at {}s", fmt_num(hold))?;
        }
        if let Some(camera) = self.camera {
            write!(f, ", camera {}", camera + 1)?;
        }
        [
            (self.fitted, "fitted"),
            (self.reversed, "backwards"),
            (self.adjustment, "adjustment"),
            (!self.enabled, "off"),
        ]
        .iter()
        .filter(|(set, _)| *set)
        .try_for_each(|(_, what)| write!(f, ", {what}"))
    }
}

/// A parameter's number and name, then its value or its keys.
impl fmt::Display for Param {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.id)?;
        if let Some(name) = &self.name {
            write!(f, " {name}")?;
        }
        match &self.value {
            Stream::Still(value) => write!(f, " = {value}"),
            Stream::Keyed(keys) => {
                write!(f, ": {} keys", keys.len())?;
                match (keys.first(), keys.last()) {
                    (Some(first), Some(last)) => write!(
                        f,
                        " {}s-{}s, {} to {}",
                        fmt_num(first.time),
                        fmt_num(last.time),
                        first.value,
                        last.value
                    ),
                    _ => Ok(()),
                }
            }
        }
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Number(n) => f.write_str(&fmt_num(*n)),
            Value::Switch(on) => write!(f, "{on}"),
            Value::Choice(choice) => write!(f, "choice {choice}"),
            Value::Point([x, y]) => write!(f, "[{}, {}]", fmt_num(*x), fmt_num(*y)),
            Value::Color(c) => write!(
                f,
                "rgba [{}, {}, {}, {}]",
                fmt_num(c.r),
                fmt_num(c.g),
                fmt_num(c.b),
                fmt_num(c.a)
            ),
            Value::Text(text) => write!(f, "{}", text.document),
            Value::Path(path) => write!(f, "path, {} vertices", path.vertices.len()),
            Value::Style(style) => write!(
                f,
                "paints, {} and {} strokes",
                if style.fill.is_some() {
                    "a fill"
                } else {
                    "no fill"
                },
                style.strokes.len()
            ),
            Value::Data(bytes) => write!(f, "data, {bytes} bytes"),
        }
    }
}
