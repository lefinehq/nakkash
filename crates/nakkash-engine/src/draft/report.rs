//! What became of every layer of a scene written as a draft, and what the
//! draft leaves out.

use std::fmt;

use serde::Serialize;

/// What a layer became.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, strum::Display)]
#[serde(rename_all = "kebab-case")]
pub enum Became {
    /// A text, whose words can be typed over.
    #[strum(serialize = "text")]
    Text,
    /// The picture file itself.
    #[strum(serialize = "picture")]
    Picture,
    /// The video file itself.
    #[strum(serialize = "video")]
    Video,
    /// The sound file itself.
    #[strum(serialize = "sound")]
    Sound,
    /// A clear picture nakkash drew, which moves by keys.
    #[strum(serialize = "drawn picture")]
    DrawnPicture,
    /// A clear clip nakkash drew, its motion in its frames.
    #[strum(serialize = "drawn clip")]
    DrawnClip,
    /// Nothing.
    #[strum(serialize = "left out")]
    LeftOut,
}

/// One layer of the scene.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DraftLayer {
    /// Its address in the scene.
    pub layer: String,
    /// What it became.
    pub became: Became,
    /// How many keys its motion takes.
    pub keys: usize,
    /// What of it the draft does not show, or shows otherwise.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lost: Vec<String>,
    /// What to look at in the draft: written, but not known to show.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub check: Vec<String>,
}

impl DraftLayer {
    pub(crate) fn new(layer: &str) -> DraftLayer {
        DraftLayer {
            layer: layer.to_owned(),
            became: Became::LeftOut,
            keys: 0,
            lost: Vec::new(),
            check: Vec::new(),
        }
    }

    /// Notes a loss, once.
    pub(crate) fn lose(&mut self, what: impl Into<String>) {
        let what = what.into();
        if !self.lost.contains(&what) {
            self.lost.push(what);
        }
    }

    /// Notes something to look at, once.
    pub(crate) fn check(&mut self, what: impl Into<String>) {
        let what = what.into();
        if !self.check.contains(&what) {
            self.check.push(what);
        }
    }
}

/// What a draft holds of a scene.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct DraftReport {
    /// The scene's layers, back to front, then its sounds.
    pub layers: Vec<DraftLayer>,
}

impl DraftReport {
    /// The layers the draft does not show whole.
    pub fn losses(&self) -> impl Iterator<Item = &DraftLayer> {
        self.layers.iter().filter(|l| !l.lost.is_empty())
    }
}

impl fmt::Display for DraftReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for layer in &self.layers {
            write!(f, "  {}: {}", layer.layer, layer.became)?;
            match layer.keys {
                0 => writeln!(f)?,
                1 => writeln!(f, ", 1 key")?,
                n => writeln!(f, ", {n} keys")?,
            }
        }
        for (title, notes) in [
            (
                "not carried over",
                (|l| &l.lost) as fn(&DraftLayer) -> &Vec<String>,
            ),
            ("to look at in the draft", |l| &l.check),
        ] {
            if self.layers.iter().all(|l| notes(l).is_empty()) {
                continue;
            }
            writeln!(f, "  {title}:")?;
            for layer in &self.layers {
                for note in notes(layer) {
                    writeln!(f, "    {}: {note}", layer.layer)?;
                }
            }
        }
        Ok(())
    }
}
