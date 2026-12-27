//! The readable tree of a [`File`] that `nakkash inspect` prints: each
//! animation with its layers, when each shows and what is on it, then what
//! the reader could not follow.

use std::fmt;

use nakkash_format::fmt_num;

use super::kinds;
use super::model::{Animation, AssetKind, Content, File, Layer, Properties, Shape, Track};

/// The most characters of a text that are printed.
const WORDS: usize = 60;

impl fmt::Display for File {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.animations
            .iter()
            .try_for_each(|animation| animation.fmt(f))?;
        for file in &self.embedded {
            let what = if file.font { "font" } else { "file" };
            writeln!(
                f,
                "{what} inside: {:?}, {} bytes",
                file.name,
                file.bytes.len()
            )?;
        }
        Ok(())
    }
}

impl fmt::Display for Animation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [width, height] = self.size.map(fmt_num);
        write!(f, "animation {:?}", self.name)?;
        if let Some(version) = &self.version {
            write!(f, " version {version}")?;
        }
        writeln!(
            f,
            " {width}x{height}, {} fps, frames {}-{}",
            fmt_num(self.frame_rate),
            fmt_num(self.first),
            fmt_num(self.last)
        )?;
        for slot in &self.slots {
            writeln!(f, "  slot {:?}", slot.id)?;
        }
        for marker in &self.markers {
            writeln!(
                f,
                "  marker {:?} at {}",
                marker.comment,
                fmt_num(marker.frame)
            )?;
        }
        self.layers.iter().try_for_each(|layer| layer.line(f, 2))?;
        for asset in &self.assets {
            write!(f, "  asset {:?}", asset.id)?;
            if let Some(name) = &asset.name {
                write!(f, " {name:?}")?;
            }
            match &asset.kind {
                AssetKind::Layers(layers) => {
                    writeln!(f, ", composition")?;
                    layers.iter().try_for_each(|layer| layer.line(f, 4))?;
                }
                AssetKind::File { path, size } => {
                    let [width, height] = size.map(fmt_num);
                    writeln!(f, ", {width}x{height} {path:?}")?;
                }
            }
        }
        if !self.skipped.is_empty() {
            writeln!(f, "  not known")?;
        }
        self.skipped
            .iter()
            .try_for_each(|(key, times)| writeln!(f, "    {key}: {times}"))?;
        if !self.problems.is_empty() {
            writeln!(f, "  not followed")?;
        }
        self.problems
            .iter()
            .try_for_each(|problem| writeln!(f, "    {}: {}", problem.at, problem.what))
    }
}

/// How many of `properties` are keyed and how many an expression gives, as
/// the end of a line.
fn moves(f: &mut fmt::Formatter<'_>, properties: &Properties) -> fmt::Result {
    let keyed: Vec<&str> = properties
        .iter()
        .filter(|(_, property)| matches!(property.value, Track::Keys(_)))
        .map(|(key, _)| key.as_str())
        .collect();
    if !keyed.is_empty() {
        write!(f, ", keyed {}", keyed.join(" "))?;
    }
    let given: Vec<&str> = properties
        .iter()
        .filter(|(_, property)| property.expression.is_some())
        .map(|(key, _)| key.as_str())
        .collect();
    if !given.is_empty() {
        write!(f, ", expressions on {}", given.join(" "))?;
    }
    Ok(())
}

impl Layer {
    /// The layer and what is on and in it, `indent` spaces in.
    fn line(&self, f: &mut fmt::Formatter<'_>, indent: usize) -> fmt::Result {
        write!(f, "{:indent$}{} {:?}", "", self.content.name(), self.name)?;
        if let Some(index) = self.index {
            write!(f, " #{index}")?;
        }
        write!(f, ", frames {}-{}", fmt_num(self.first), fmt_num(self.last))?;
        if let Some(parent) = self.parent {
            write!(f, ", in #{parent}")?;
        }
        if self.hidden {
            write!(f, ", off")?;
        }
        if self.cuts {
            write!(f, ", a matte")?;
        }
        if let Some(matte) = self.matte {
            write!(f, ", matte {}", matte.mode)?;
        }
        match &self.content {
            Content::Composition { asset, .. }
            | Content::Image { asset }
            | Content::Sound { asset } => write!(f, " of {asset:?}")?,
            Content::Solid { color, .. } => write!(f, " {color}")?,
            Content::Text(text) => {
                if let Some((_, document)) = text.documents.first() {
                    let words: String = document.words.chars().take(WORDS).collect();
                    write!(
                        f,
                        " {words:?} in {} {}",
                        document.font,
                        fmt_num(document.size)
                    )?;
                }
            }
            Content::Other(code) => write!(f, " of kind {code}")?,
            Content::Null | Content::Shapes(_) => {}
        }
        moves(f, &self.transform)?;
        writeln!(f)?;
        let inner = indent + 2;
        for mask in &self.masks {
            write!(f, "{:inner$}mask {}", "", mask.mode)?;
            moves(f, &mask.properties)?;
            writeln!(f)?;
        }
        for effect in &self.effects {
            let off = if effect.enabled { "" } else { ", off" };
            writeln!(f, "{:inner$}effect {:?}{off}", "", effect.name)?;
        }
        match &self.content {
            Content::Shapes(shapes) => shapes.iter().try_for_each(|shape| shape.line(f, inner)),
            _ => Ok(()),
        }
    }
}

impl Shape {
    /// The shape and those in it, `indent` spaces in. The reader bounds how
    /// deep they are.
    fn line(&self, f: &mut fmt::Formatter<'_>, indent: usize) -> fmt::Result {
        let kind = match self.code.as_str() {
            kinds::GROUP => "group",
            kinds::TRANSFORM => "transform",
            kinds::MERGE => "merge",
            code => kinds::kind(code).map_or(code, |kind| kind.name),
        };
        write!(f, "{:indent$}{kind}", "")?;
        if let Some(name) = &self.name {
            write!(f, " {name:?}")?;
        }
        if self.hidden {
            write!(f, ", off")?;
        }
        moves(f, &self.properties)?;
        writeln!(f)?;
        self.items
            .iter()
            .try_for_each(|item| item.line(f, indent + 2))
    }
}
