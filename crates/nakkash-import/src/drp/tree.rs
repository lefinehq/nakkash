//! The readable tree of a [`Project`] that `nakkash inspect` prints: each
//! timeline with its tracks and clips, then the compositions of nodes, then
//! what the reader could not follow.

use std::fmt;

use nakkash_format::fmt_num;

use super::Project;
use super::model::{Placed, Scaling, Settings, Speed, Timeline, TimelineKind, TrackKind};

/// What is said of a grade.
const GRADE: &str = "a colour grade (not read)";

impl fmt::Display for Project {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for timeline in &self.timelines {
            self.timeline(f, timeline)?;
        }
        for clip in &self.clips {
            write!(f, "clip {:?}", clip.name)?;
            if let Some(kind) = &clip.kind {
                write!(f, ", {kind}")?;
            }
            write!(f, ", in {}", clip.file)?;
            if !clip.others.is_empty() {
                write!(f, ", {} other versions", clip.others.len())?;
            }
            writeln!(f)?;
            clip.composition.fmt(f)?;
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
    fn timeline(&self, f: &mut fmt::Formatter<'_>, timeline: &Timeline) -> fmt::Result {
        let kind = match timeline.kind {
            TimelineKind::Timeline => "timeline",
            TimelineKind::Compound => "compound clip",
            TimelineKind::Multicam => "multicam clip",
            TimelineKind::Worked => "clip of tracks for nodes",
        };
        let [width, height] = timeline.size;
        writeln!(
            f,
            "{kind} {:?} {width}x{height}, {} fps, {} frames from {}",
            timeline.name,
            fmt_num(timeline.frame_rate),
            fmt_num(timeline.duration),
            fmt_num(timeline.start)
        )?;
        if timeline.graded {
            writeln!(f, "  {GRADE}")?;
        }
        for track in &timeline.tracks {
            if track.clips.is_empty() && track.transitions.is_empty() {
                continue;
            }
            let kind = match track.kind {
                TrackKind::Video => "video",
                TrackKind::Audio => "audio",
                TrackKind::Other => "other",
            };
            write!(f, "  {kind}")?;
            if let Some(name) = &track.name {
                write!(f, " {name:?}")?;
            }
            if let Some(angle) = &track.angle {
                write!(f, ", angle {angle:?}")?;
            }
            if track.off {
                write!(f, ", off")?;
            }
            if track.switches != 0 {
                write!(f, ", switches {}", track.switches)?;
            }
            writeln!(f)?;
            for clip in &track.clips {
                self.clip(f, clip)?;
            }
            for transition in &track.transitions {
                writeln!(
                    f,
                    "    transition {:?}, {} frames from {}",
                    transition.name,
                    fmt_num(transition.duration),
                    fmt_num(transition.start)
                )?;
            }
        }
        Ok(())
    }

    fn clip(&self, f: &mut fmt::Formatter<'_>, clip: &Placed) -> fmt::Result {
        write!(
            f,
            "    {:?}, {} frames from {}, in at {}",
            clip.name,
            fmt_num(clip.duration),
            fmt_num(clip.start),
            fmt_num(clip.from)
        )?;
        if let Some(kind) = &clip.kind {
            write!(f, ", {kind}")?;
        }
        if clip.off {
            write!(f, ", off")?;
        }
        if let Some(angle) = &clip.angle {
            write!(f, ", angle {angle:?}")?;
        }
        match &clip.speed {
            Speed::Own => {}
            Speed::Along(points) => match points.as_slice() {
                [[from, shows], [to, last]] => {
                    let times = (last - shows) / (to - from);
                    write!(f, ", {} times as fast", fmt_num(times))?;
                }
                points => write!(f, ", its speed changed at {} points", points.len())?,
            },
            Speed::Curve => write!(f, ", its speed on a curve")?,
        }
        writeln!(f)?;
        let file = clip.media.as_ref().and_then(|id| self.media.get(id));
        let path = file.and_then(|file| file.path.as_ref());
        if let Some(path) = path.or(clip.path.as_ref()) {
            writeln!(f, "      file {path:?}")?;
        }
        if clip.composition.is_some() {
            writeln!(f, "      a composition of nodes")?;
        }
        if clip.graded {
            writeln!(f, "      {GRADE}")?;
        }
        fmt::Display::fmt(&clip.settings, f)
    }
}

impl fmt::Display for Settings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let usual = Settings::default();
        let pair = |[x, y]: [f64; 2]| format!("[{}, {}]", fmt_num(x), fmt_num(y));
        if self.scaling != usual.scaling {
            let how = match self.scaling {
                Scaling::Fit => "fitted",
                Scaling::Own => "px on px",
                Scaling::Fill => "filling the frame",
                Scaling::Stretch => "drawn out to the frame",
            };
            writeln!(f, "      laid {how}")?;
        }
        for (name, own, usual) in [
            ("zoom", self.zoom, usual.zoom),
            ("position", self.position, usual.position),
            ("about", self.anchor, usual.anchor),
            ("leaning away by", self.lean, usual.lean),
            ("fades over", self.fades, usual.fades),
        ] {
            if own != usual {
                writeln!(f, "      {name} {}", pair(own))?;
            }
        }
        if self.rotation != usual.rotation {
            let turned = fmt_num(self.rotation);
            writeln!(f, "      turned {turned} degrees against the clock")?;
        }
        for (on, how) in self.flip.iter().zip(["across", "upside down"]) {
            if *on {
                writeln!(f, "      mirrored {how}")?;
            }
        }
        for (cut, side) in self.crop.iter().zip(["left", "top", "right", "bottom"]) {
            if *cut > 0.0 {
                writeln!(f, "      cut on the {side} {}", fmt_num(*cut))?;
            }
        }
        if self.softness != usual.softness {
            writeln!(f, "      cut softly {}", fmt_num(self.softness))?;
        }
        if self.crop_stays {
            writeln!(f, "      the cut stays where it is in the frame")?;
        }
        if self.opacity != usual.opacity {
            writeln!(f, "      opacity {}", fmt_num(self.opacity))?;
        }
        if self.composite != usual.composite {
            writeln!(f, "      composite mode {}", self.composite)?;
        }
        self.left_out
            .iter()
            .try_for_each(|what| writeln!(f, "      {what} (not read)"))
    }
}
