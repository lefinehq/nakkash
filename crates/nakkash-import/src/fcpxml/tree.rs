//! The readable tree of a [`Project`] that `nakkash inspect` prints: each
//! sequence with its clips, what is changed of each and what hangs on it,
//! then what the reader could not follow.

use std::fmt;

use nakkash_format::fmt_num;

use super::model::{
    Clip, Content, Crop, Filter, Fit, Level, Project, SequenceKind, Sides, Spine, Stream, Text,
    Transition,
};

impl fmt::Display for Project {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.version {
            Some(version) => writeln!(f, "project {version}")?,
            None => writeln!(f, "project of an unknown version")?,
        }
        for sequence in &self.sequences {
            let kind = match sequence.kind {
                SequenceKind::Project => "sequence",
                SequenceKind::Compound => "compound clip",
                SequenceKind::Multicam => "multicam clip",
            };
            let [width, height] = sequence.size;
            write!(
                f,
                "{kind} {:?} {width}x{height}, {} fps",
                sequence.name,
                fmt_num(sequence.frame_rate)
            )?;
            if let Some(duration) = sequence.duration {
                write!(f, ", {}s", fmt_num(duration))?;
            }
            if sequence.start != 0.0 {
                write!(f, ", from {}s", fmt_num(sequence.start))?;
            }
            writeln!(f)?;
            for angle in &sequence.angles {
                match (&angle.name, &angle.id) {
                    (None, None) => self.spine(f, &angle.spine, 2)?,
                    (name, id) => {
                        let name = name.as_ref().or(id.as_ref());
                        writeln!(f, "  angle {:?}", name.map_or("", String::as_str))?;
                        self.spine(f, &angle.spine, 4)?;
                    }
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
    /// The clips and transitions of `spine`, `indent` spaces in.
    fn spine(&self, f: &mut fmt::Formatter<'_>, spine: &Spine, indent: usize) -> fmt::Result {
        spine
            .clips
            .iter()
            .try_for_each(|clip| self.clip(f, clip, indent))?;
        spine
            .transitions
            .iter()
            .try_for_each(|transition| writeln!(f, "{:indent$}{transition}", ""))
    }

    /// `clip`, what is changed of it, what is in it and what hangs on it.
    fn clip(&self, f: &mut fmt::Formatter<'_>, clip: &Clip, indent: usize) -> fmt::Result {
        writeln!(f, "{:indent$}{}{clip}", "", self.shown(clip))?;
        let inner = indent + 2;
        clip.settings(f, inner)?;
        clip.filters
            .iter()
            .try_for_each(|filter| writeln!(f, "{:inner$}{filter}", ""))?;
        match &clip.content {
            Content::Joined { clips } => {
                clips
                    .iter()
                    .try_for_each(|clip| self.clip(f, clip, inner))?;
            }
            Content::Storyline { spine } => self.spine(f, spine, inner)?,
            Content::Title { texts, .. } | Content::Caption { texts, .. } => {
                texts
                    .iter()
                    .try_for_each(|text| writeln!(f, "{:inner$}text {text}", ""))?;
            }
            _ => {}
        }
        clip.connected
            .iter()
            .try_for_each(|hung| self.clip(f, hung, inner))
    }

    /// What `clip` is, as its line starts.
    fn shown(&self, clip: &Clip) -> String {
        let effect = |id: &str| {
            let effect = self.effects.get(id);
            effect
                .map_or("missing", |effect| effect.name.as_str())
                .to_owned()
        };
        match &clip.content {
            Content::Gap => "gap".to_owned(),
            Content::Asset { id } => {
                let path = self.assets.get(id).and_then(|asset| asset.path.as_deref());
                format!("file {:?}", path.unwrap_or_default())
            }
            Content::Missing { id } => format!("missing {id:?}"),
            Content::Generator(template) => format!("generator {:?}", effect(&template.effect)),
            Content::Title { template, .. } => format!("title {:?}", effect(&template.effect)),
            Content::Compound { .. } => "compound clip".to_owned(),
            Content::Multicam { picture, sound, .. } => {
                let angle = |angle: &Option<String>| angle.clone().unwrap_or("none".to_owned());
                format!(
                    "multicam clip, angle {} heard {}",
                    angle(picture),
                    angle(sound)
                )
            }
            Content::Joined { .. } => "joined".to_owned(),
            Content::Storyline { .. } => "storyline".to_owned(),
            Content::Caption { .. } => "caption".to_owned(),
        }
    }
}

/// A clip's name, span, and where it departs from the usual.
impl fmt::Display for Clip {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            " {:?}, {}s-{}s",
            self.name,
            fmt_num(self.offset),
            fmt_num(self.end())
        )?;
        if let Some(start) = self.start.filter(|start| *start != 0.0) {
            write!(f, " from {}s", fmt_num(start))?;
        }
        if self.lane != 0 {
            write!(f, ", lane {}", self.lane)?;
        }
        if let Some([start, duration]) = self.heard {
            write!(f, ", heard {}s from {}s", fmt_num(duration), fmt_num(start))?;
        }
        if let Some(rate) = self.conformed {
            write!(f, ", conformed from {} fps", fmt_num(rate))?;
        }
        let quiet = matches!(self.content, Content::Gap | Content::Storyline { .. });
        [
            (!self.picture && !quiet, "no picture"),
            (!self.sound && !quiet, "no sound"),
            (!self.enabled, "off"),
        ]
        .iter()
        .filter(|(set, _)| *set)
        .try_for_each(|(_, what)| write!(f, ", {what}"))
    }
}

impl Clip {
    /// What is changed of the clip, a line each, `indent` spaces in.
    fn settings(&self, f: &mut fmt::Formatter<'_>, indent: usize) -> fmt::Result {
        if let (Some(first), Some(last)) = (self.retime.first(), self.retime.last()) {
            writeln!(
                f,
                "{:indent$}retimed by {} points, {}s-{}s showing {}s-{}s",
                "",
                self.retime.len(),
                fmt_num(first.time),
                fmt_num(last.time),
                fmt_num(first.value),
                fmt_num(last.value)
            )?;
        }
        if self.fit != Fit::Fit {
            writeln!(f, "{:indent$}fit {}", "", self.fit)?;
        }
        if let Some(transform) = &self.transform {
            write!(f, "{:indent$}transform", "")?;
            changed(f, "position", &transform.position, &[0.0; 2])?;
            changed(f, "anchor", &transform.anchor, &[0.0; 2])?;
            changed(f, "scale", &transform.scale, &[1.0; 2])?;
            changed(f, "rotation", &transform.rotation, &0.0)?;
            writeln!(f)?;
        }
        match &self.crop {
            Some(Crop::Trim(sides)) => writeln!(f, "{:indent$}trimmed {sides}", "")?,
            Some(Crop::Fill(sides)) => writeln!(f, "{:indent$}cropped {sides}", "")?,
            Some(Crop::Pan([from, to])) => {
                writeln!(f, "{:indent$}panned from {from} to {to}", "")?;
            }
            None => {}
        }
        if self.corners.is_some() {
            writeln!(f, "{:indent$}corners pulled", "")?;
        }
        if let Some(blend) = &self.blend {
            write!(f, "{:indent$}opacity{}", "", blend.amount)?;
            if let Some(mode) = &blend.mode {
                write!(f, ", mode {mode:?}")?;
            }
            writeln!(f)?;
        }
        if let Some(volume) = &self.volume {
            writeln!(f, "{:indent$}volume{volume} dB", "")?;
        }
        self.settings
            .iter()
            .try_for_each(|name| writeln!(f, "{:indent$}{name}", ""))?;
        self.markers.iter().try_for_each(|marker| {
            let kind = if marker.chapter { "chapter" } else { "marker" };
            writeln!(
                f,
                "{:indent$}{kind} {:?} at {}s",
                "",
                marker.text,
                fmt_num(marker.time)
            )
        })
    }
}

/// The `name` and value of `stream`, unless it is at `rest`.
fn changed<T: Printed + PartialEq>(
    f: &mut fmt::Formatter<'_>,
    name: &str,
    stream: &Stream<T>,
    rest: &T,
) -> fmt::Result {
    match stream {
        Stream::Still(value) if value == rest => Ok(()),
        _ => write!(f, " {name} {stream}"),
    }
}

/// A value that prints as numbers.
trait Printed {
    fn print(&self) -> String;
}

impl Printed for f64 {
    fn print(&self) -> String {
        fmt_num(*self)
    }
}

impl Printed for [f64; 2] {
    fn print(&self) -> String {
        format!("[{}, {}]", fmt_num(self[0]), fmt_num(self[1]))
    }
}

impl<T: Printed> fmt::Display for Stream<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Stream::Still(value) => f.write_str(&value.print()),
            Stream::Keyed(keys) => match (keys.first(), keys.last()) {
                (Some(first), Some(last)) => write!(
                    f,
                    "{} keys {}s-{}s, {} to {}",
                    keys.len(),
                    fmt_num(first.time),
                    fmt_num(last.time),
                    first.value.print(),
                    last.value.print()
                ),
                _ => f.write_str("no keys"),
            },
        }
    }
}

impl fmt::Display for Level {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, " {}", self.value)?;
        for (name, fade) in [("in", self.fade_in), ("out", self.fade_out)] {
            if let Some(fade) = fade {
                write!(
                    f,
                    ", {name} over {}s {}",
                    fmt_num(fade.duration),
                    fade.shape
                )?;
            }
        }
        Ok(())
    }
}

impl fmt::Display for Sides {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "[{}, {}, {}, {}]",
            fmt_num(self.left),
            fmt_num(self.top),
            fmt_num(self.right),
            fmt_num(self.bottom)
        )
    }
}

impl fmt::Display for Filter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kind = if self.sound { "sound effect" } else { "effect" };
        write!(f, "{kind} {:?}", self.name)?;
        match self.enabled {
            true => Ok(()),
            false => f.write_str(" (off)"),
        }
    }
}

impl fmt::Display for Transition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "transition {:?}, {}s-{}s",
            self.name,
            fmt_num(self.offset),
            fmt_num(self.offset + self.duration)
        )
    }
}

/// The words, quoted, and the font and size of the first.
impl fmt::Display for Text {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let words: String = self.runs.iter().map(|run| run.text.as_str()).collect();
        write!(f, "{words:?}")?;
        let Some(run) = self.runs.first() else {
            return Ok(());
        };
        if let Some(font) = &run.style.font {
            write!(f, ", {font}")?;
        }
        if let Some(face) = &run.style.face {
            write!(f, " {face}")?;
        }
        match run.style.size {
            Some(size) => write!(f, " {}", fmt_num(size)),
            None => Ok(()),
        }
    }
}
