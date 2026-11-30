//! The axes a run varies along, as `nakkash vary --axis` names them
//! ([D78]). One table says what each axis takes, how a value given again
//! combines with the ones before, and which setting of the [`Spec`] it
//! writes. The command's help and its errors are written from the same
//! table, so they list the names the engine has and cannot drift from them.
//!
//! An axis given more than once offers each value as one more choice, and
//! the variants take an axis's choices in turn ([`in_turn`]): with two
//! sizes and two variants, each size is made once. Folders of fonts and
//! brand colours add up instead, and an axis that sets one thing for the
//! whole run, such as a file of rows, takes one value.
//!
//! [D78]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d78-generated-variants-move-along-measured-axes-and-pass-when-they-add-no-error

use std::collections::BTreeMap;
use std::fmt::Display;
use std::path::PathBuf;
use std::str::FromStr;

use nakkash_format::{Diagnostic, Kind, Result};
use serde::{Deserialize, Deserializer};
use strum::{EnumString, IntoStaticStr, VariantArray, VariantNames};

use super::format::ASPECTS;
use super::look::LOOKS;
use super::palette::{BRAND, SCHEMES};
use super::timing::Pace;
use super::typeface::{LONG, Pairs};
use super::{ContentSpec, FormatSpec, LookSpec, PaletteSpec, Spec, TimingSpec, TypeSpec};

/// One axis of `--axis`, by the name it is given on the command line.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, EnumString, IntoStaticStr, VariantArray,
)]
#[strum(serialize_all = "kebab-case")]
pub enum Axis {
    /// A palette scheme.
    Palette,
    /// Brand colours, for the `brand` scheme.
    Brand,
    /// How the headline's new family pairs with its old one.
    Type,
    /// New copy for every text.
    Copy,
    /// A folder of fonts the type axis may draw on.
    Fonts,
    /// A file of rows, each a variant.
    Rows,
    /// A new length.
    Timing,
    /// A tempo, for a beat grid.
    Bpm,
    /// A music track, whose beats are found.
    Music,
    /// How fast moves play.
    Pace,
    /// A canvas of another size.
    Format,
    /// A look.
    Look,
    /// A folder of fonts a look may set text in.
    LookFonts,
}

/// How values of one axis given more than once combine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Repeat {
    /// Each value is one more choice; the variants take them in turn.
    Choices,
    /// The values add up to one pool that every variant draws on.
    Adds,
    /// The axis takes one value for the whole run; a second is refused.
    Once,
}

/// What one axis takes, as the help and the parser read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Takes {
    /// The names its value may be, from the engine's own tables.
    pub names: Vec<&'static str>,
    /// What else its value may be, as the help writes it: `<file>`, `120`.
    pub other: Option<&'static str>,
    /// Whether it may be given without a value, which offers every name.
    pub bare: bool,
    /// Whether one value may list several, split at commas.
    pub list: bool,
    /// How a value given again combines with the ones before.
    pub repeat: Repeat,
}

impl Axis {
    /// The axis's name on the command line: `look-fonts`.
    pub fn name(self) -> &'static str {
        self.into()
    }

    /// What the axis takes: the one table the parser, the help and the
    /// errors read.
    pub fn takes(self) -> Takes {
        // Most axes take one free value for the whole run.
        let value = |other| Takes {
            names: Vec::new(),
            other: Some(other),
            bare: false,
            list: false,
            repeat: Repeat::Once,
        };
        // A folder adds to the pool; one name may hold a comma.
        let folder = Takes {
            repeat: Repeat::Adds,
            ..value("<dir>")
        };
        // Names drawn in turn, all of them when the axis has no value.
        let names = |names: &[&'static str]| Takes {
            names: names.to_vec(),
            other: None,
            bare: true,
            list: true,
            repeat: Repeat::Choices,
        };
        match self {
            Axis::Palette => names(&SCHEMES),
            Axis::Brand => Takes {
                list: true,
                repeat: Repeat::Adds,
                ..value("#0F62FE")
            },
            Axis::Type => names(Pairs::VARIANTS),
            Axis::Copy => Takes {
                names: vec![LONG],
                ..value("<text>")
            },
            Axis::Fonts | Axis::LookFonts => folder,
            Axis::Rows | Axis::Music => value("<file>"),
            Axis::Timing => Takes {
                list: true,
                repeat: Repeat::Choices,
                ..value("15s|450f|67%")
            },
            Axis::Bpm => value("120"),
            Axis::Pace => Takes {
                bare: false,
                ..names(Pace::VARIANTS)
            },
            Axis::Format => Takes {
                other: Some("<w>x<h>"),
                ..names(&ASPECTS.map(|(name, ..)| name))
            },
            Axis::Look => names(&LOOKS),
        }
    }

    /// How the help writes the axis: `look[=aurora|riso|ember]`,
    /// `pace=snappy|calm`, `rows=<file>`.
    pub fn usage(self) -> String {
        let takes = self.takes();
        let mut forms = takes.names.clone();
        forms.extend(takes.other);
        let forms = forms.join("|");
        match takes.bare {
            true => format!("{}[={forms}]", self.name()),
            false => format!("{}={forms}", self.name()),
        }
    }

    /// The help of `--axis`: every axis and what it takes, then how
    /// repeats combine, each part from the table.
    pub fn help() -> String {
        let named = |repeat: Repeat| -> String {
            let names: Vec<String> = Axis::VARIANTS
                .iter()
                .filter(|a| a.takes().repeat == repeat)
                .map(|a| format!("`{}`", a.name()))
                .collect();
            names.join(", ")
        };
        format!(
            "An axis, repeatable: {}. Given again, an axis offers another choice, and the \
             variants take each axis's choices in turn, so every one is made before any is \
             made twice; {} add up; {} take one value",
            Axis::usages(),
            named(Repeat::Adds),
            named(Repeat::Once),
        )
    }

    /// Every axis's usage, in the table's order, for the help and the
    /// error that names what an axis may be.
    fn usages() -> String {
        let all: Vec<String> = Axis::VARIANTS
            .iter()
            .map(|a| format!("`{}`", a.usage()))
            .collect();
        all.join(", ")
    }
}

/// The choice of `choices` that a variant's `turn` on its axis takes:
/// each in turn, so every choice is taken before any is taken again.
/// `None` when there are none.
pub(crate) fn in_turn<T>(choices: &[T], turn: usize) -> Option<&T> {
    match choices.len() {
        0 => None,
        n => choices.get(turn % n),
    }
}

/// A value a spec file may write once or as a list: `"pace":"calm"` or
/// `"pace":["calm","snappy"]`.
pub(crate) fn one_or_many<'de, T, D>(deserializer: D) -> std::result::Result<Vec<T>, D::Error>
where
    T: Deserialize<'de>,
    D: Deserializer<'de>,
{
    /// The two forms.
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Form<T> {
        /// One value.
        One(T),
        /// A list.
        Many(Vec<T>),
    }
    Ok(match Form::deserialize(deserializer)? {
        Form::One(one) => vec![one],
        Form::Many(many) => many,
    })
}

impl Spec {
    /// Adds `--axis` values `axes` (`name` or `name=value`) to the spec.
    /// A value of an axis that takes one replaces the spec file's; given
    /// twice on the command line, it is refused.
    ///
    /// # Errors
    /// A diagnostic for a name that is no axis, a value the axis does not
    /// take, an axis that needs a value given none, or one that takes one
    /// value given twice.
    pub fn add_axes(&mut self, axes: &[String]) -> Result<()> {
        let read: Vec<(Axis, Vec<String>)> = axes.iter().map(|a| read(a)).collect::<Result<_>>()?;
        let mut given: BTreeMap<Axis, usize> = BTreeMap::new();
        for (axis, _) in &read {
            let count = given.entry(*axis).or_default();
            *count += 1;
            if *count > 1 && axis.takes().repeat == Repeat::Once {
                return Err(Diagnostic::new(
                    Kind::Invalid,
                    format!("`{}` is given twice", axis.name()),
                )
                .expected(format!("one `{}`: it takes one value", axis.usage())));
            }
        }
        for (axis, values) in read {
            self.set(axis, values)?;
        }
        Ok(())
    }

    /// Writes `values` of `axis`, each already one it takes, into the
    /// spec: the one place an axis meets the setting it changes.
    fn set(&mut self, axis: Axis, values: Vec<String>) -> Result<()> {
        let paths = || values.iter().map(PathBuf::from).collect::<Vec<_>>();
        let one = values.first().cloned();
        match axis {
            Axis::Palette => self.palette().schemes.extend(values),
            Axis::Brand => {
                let palette = self.palette();
                palette.brand.extend(values);
                if !palette.schemes.iter().any(|s| s == BRAND) {
                    palette.schemes.push(BRAND.to_owned());
                }
            }
            Axis::Type => {
                let pairs = values
                    .iter()
                    .map(|v| parsed::<Pairs>(axis, v))
                    .collect::<Result<Vec<_>>>()?;
                self.typeface().pairs.extend(pairs);
            }
            Axis::Copy => self.typeface().copy = one,
            Axis::Fonts => self.typeface().fonts.extend(paths()),
            Axis::Rows => self.content().rows = one.map(PathBuf::from),
            Axis::Timing => self.timing().durations.extend(values),
            Axis::Bpm => self.timing().bpm = one.as_deref().map(|v| parsed(axis, v)).transpose()?,
            Axis::Music => self.timing().music = one.map(PathBuf::from),
            Axis::Pace => {
                let paces = values
                    .iter()
                    .map(|v| parsed::<Pace>(axis, v))
                    .collect::<Result<Vec<_>>>()?;
                self.timing().pace.extend(paces);
            }
            Axis::Format => self.format().sizes.extend(values),
            Axis::Look => self.look().looks.extend(values),
            Axis::LookFonts => self.look().fonts.extend(paths()),
        }
        Ok(())
    }

    /// The palette axis, named.
    fn palette(&mut self) -> &mut PaletteSpec {
        self.palette.get_or_insert_default()
    }

    /// The type axis, named.
    fn typeface(&mut self) -> &mut TypeSpec {
        self.typeface.get_or_insert_default()
    }

    /// The content axis, named.
    fn content(&mut self) -> &mut ContentSpec {
        self.content.get_or_insert_default()
    }

    /// The timing axis, named.
    fn timing(&mut self) -> &mut TimingSpec {
        self.timing.get_or_insert_default()
    }

    /// The format axis, named.
    fn format(&mut self) -> &mut FormatSpec {
        self.format.get_or_insert_default()
    }

    /// The look axis, named.
    fn look(&mut self) -> &mut LookSpec {
        self.look.get_or_insert_default()
    }

    /// Checks the names a spec file gives an axis, as `--axis` checks
    /// them: a scheme or a look the engine does not have is refused, not
    /// drawn as another.
    pub(crate) fn check_names(&self) -> Result<()> {
        if let Some(p) = &self.palette {
            // `brand` is chosen by giving brand colours.
            let schemes = p.schemes.iter().filter(|s| *s != BRAND);
            named(Axis::Palette, schemes)?;
        }
        if let Some(l) = &self.look {
            named(Axis::Look, &l.looks)?;
        }
        Ok(())
    }
}

/// `text`, one `--axis` value, read: its axis and its values, each one
/// the axis takes.
fn read(text: &str) -> Result<(Axis, Vec<String>)> {
    let (name, value) = match text.split_once('=') {
        Some((name, value)) => (name, Some(value)),
        None => (text, None),
    };
    let axis = Axis::from_str(name).map_err(|_| {
        Diagnostic::new(Kind::Invalid, format!("`{text}` is not an axis")).expected(Axis::usages())
    })?;
    let takes = axis.takes();
    let values: Vec<String> = match value {
        None if takes.bare => Vec::new(),
        None => {
            return Err(
                Diagnostic::new(Kind::Missing, format!("`{name}` needs a value"))
                    .expected(format!("`{}`", axis.usage())),
            );
        }
        Some(value) if takes.list => value.split(',').map(|v| v.trim().to_owned()).collect(),
        Some(value) => vec![value.to_owned()],
    };
    // An axis with names and nothing else takes only those names.
    if takes.other.is_none() {
        named(axis, &values)?;
    }
    Ok((axis, values))
}

/// Refuses the first of `values` that is not one of `axis`'s names.
fn named<S: AsRef<str>>(axis: Axis, values: impl IntoIterator<Item = S>) -> Result<()> {
    let names = axis.takes().names;
    match values.into_iter().find(|v| !names.contains(&v.as_ref())) {
        Some(bad) => Err(not_taken(axis, bad.as_ref())),
        None => Ok(()),
    }
}

/// `value` read as what `axis` takes: a pairing, a pace, a tempo.
fn parsed<T: FromStr>(axis: Axis, value: &str) -> Result<T> {
    value.parse().map_err(|_| not_taken(axis, value))
}

/// The error for a value `axis` does not take.
fn not_taken(axis: Axis, value: impl Display) -> Diagnostic {
    Diagnostic::new(
        Kind::Invalid,
        format!("`{value}` is not a `{}` value", axis.name()),
    )
    .expected(format!("`{}`", axis.usage()))
}

#[cfg(test)]
#[path = "../../tests/unit/vary/axis.rs"]
mod tests;
