//! What a clip changes of its picture: a message ([`super::message`]) of
//! filters, each with a number for its kind and its parameters, each with a
//! number of its own and a value where it is not the usual one.
//!
//! No description of these numbers is published. Those read here are the
//! ones that several clips agree on ([D405]); every other that is stated is
//! named with its value.
//!
//! [D405]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D405-the-timelines-of-a-drp-import.md

use super::kept::Left;
use super::message::{Field, Message, Unread, unpack};
use super::model::Settings;

/// The fields of the message and of what is in it.
mod field {
    /// The filters, in the message.
    pub(super) const FILTER: u64 = 1;
    /// The kind of a filter.
    pub(super) const KIND: u64 = 1;
    /// The parameters of a filter.
    pub(super) const PARAMETER: u64 = 9;
    /// The number of a parameter.
    pub(super) const NUMBER: u64 = 1;
    /// What it is set to.
    pub(super) const VALUE: u64 = 3;
    /// The keys of a parameter, in place of a value.
    pub(super) const KEYS: u64 = 10;
    /// A plain value, in what a parameter is set to.
    pub(super) const PLAIN: u64 = 1;
    /// The state of a plug-in, in what a parameter is set to.
    pub(super) const PLUGIN: u64 = 2;
    /// The name of a plug-in, in its state.
    pub(super) const PLUGIN_NAME: u64 = 2;
    /// A real number, in a plain value.
    pub(super) const REAL: u64 = 2;
    /// A text, in a plain value.
    pub(super) const TEXT: u64 = 3;
    /// A choice, in a plain value.
    pub(super) const CHOICE: u64 = 4;
}

/// How a picture mixes with what is below it.
const COMPOSITE: u64 = 2;
/// Where a picture sits.
const TRANSFORM: u64 = 4;
/// How a picture is cut.
const CROP: u64 = 6;
/// An effect that is a plug-in, by its name.
const PLUGIN: u64 = 50;
/// An effect that is a composition of nodes, by its name.
const NODES: u64 = 148;

/// The parameters that are read, by their numbers.
mod parameter {
    /// Which way a picture mixes, by the number of the choice.
    pub(super) const MODE: u64 = 0;
    /// How far right it is, in widths of the frame.
    pub(super) const ACROSS: u64 = 40;
    /// How far up it is, in heights of the frame.
    pub(super) const UP: u64 = 41;
    /// How wide and how high it is, 1 as it fits.
    pub(super) const WIDER: u64 = 42;
    pub(super) const HIGHER: u64 = 43;
    /// How much is cut off on the right, in widths of the picture.
    pub(super) const RIGHT: u64 = 55;
}

/// The most settings of one clip that are named.
const MOST_NAMED: usize = 100;

/// What a parameter is set to.
enum Stated {
    Real(f64),
    Choice(u64),
    Text(String),
    Keys,
    Other,
}

/// The settings `kept` holds, unpacked within what is `left`.
///
/// # Errors
/// When the message does not read, or unpacks to more than is left.
pub(super) fn read(kept: &[u8], left: &mut Left) -> Result<Settings, Unread> {
    let bytes = unpack(kept, left)?;
    let unread = || Unread::Damaged("its settings are no message of fields".to_owned());
    let message = Message::read(&bytes).ok_or_else(unread)?;
    let mut settings = Settings::default();
    for filter in message.all(field::FILTER) {
        let filter = filter.message().ok_or_else(unread)?;
        let kind = filter.number(field::KIND).unwrap_or_default();
        for parameter in filter.all(field::PARAMETER) {
            let parameter = parameter.message().ok_or_else(unread)?;
            settings.take(kind, &parameter);
        }
    }
    let more = settings.left_out.len().saturating_sub(MOST_NAMED);
    if more > 0 {
        settings.left_out.truncate(MOST_NAMED);
        settings.left_out.push(format!("{more} more settings"));
    }
    Ok(settings)
}

impl Settings {
    /// Takes over `parameter` of a filter of the kind `kind`, or names it.
    fn take(&mut self, kind: u64, parameter: &Message<'_>) {
        // One that is at its usual value holds nothing.
        let Some(stated) = stated(parameter) else {
            return;
        };
        let number = parameter.number(field::NUMBER).unwrap_or_default();
        match (kind, number, &stated) {
            (COMPOSITE, parameter::MODE, Stated::Choice(choice)) => self.composite = *choice,
            (TRANSFORM, parameter::ACROSS, Stated::Real(n)) => self.position[0] = *n,
            (TRANSFORM, parameter::UP, Stated::Real(n)) => self.position[1] = *n,
            (TRANSFORM, parameter::WIDER, Stated::Real(n)) if *n > 0.0 => self.zoom[0] = *n,
            (TRANSFORM, parameter::HIGHER, Stated::Real(n)) if *n > 0.0 => self.zoom[1] = *n,
            (CROP, parameter::RIGHT, Stated::Real(n)) if (0.0..=1.0).contains(n) => {
                self.crop_right = *n;
            }
            _ => self.left_out.push(called(kind, number, &stated)),
        }
    }
}

/// What `parameter` is set to, if anything.
fn stated(parameter: &Message<'_>) -> Option<Stated> {
    if parameter.field(field::KEYS).is_some() {
        return Some(Stated::Keys);
    }
    let value = parameter.inside(field::VALUE)?;
    if let Some(plugin) = value.inside(field::PLUGIN) {
        let name = plugin.text(field::PLUGIN_NAME).unwrap_or_default();
        // It is called by its maker first and by itself last.
        let own = name.rsplit('.').next().unwrap_or_default();
        return Some(Stated::Text(own.to_owned()));
    }
    let plain = value.inside(field::PLAIN)?;
    Some(
        match (
            plain.field(field::REAL),
            plain.text(field::TEXT),
            plain.number(field::CHOICE),
        ) {
            (Some(Field::Real(n)), ..) if n.is_finite() => Stated::Real(n),
            (_, Some(text), _) => Stated::Text(text),
            (.., Some(choice)) => Stated::Choice(choice),
            _ => Stated::Other,
        },
    )
}

/// What the report calls the parameter `number` of a filter of the kind
/// `kind`.
fn called(kind: u64, number: u64, stated: &Stated) -> String {
    if let (PLUGIN | NODES, Stated::Text(name)) = (kind, stated) {
        return format!("the effect `{name}`");
    }
    let of = match kind {
        COMPOSITE => "how it is composited".to_owned(),
        TRANSFORM => "its transform".to_owned(),
        CROP => "its crop".to_owned(),
        _ => format!("the setting {kind}"),
    };
    let value = match stated {
        Stated::Real(n) => format!(", {}", nakkash_format::fmt_num(*n)),
        Stated::Choice(choice) => format!(", choice {choice}"),
        Stated::Text(text) => format!(", `{text}`"),
        Stated::Keys => ", which is keyed".to_owned(),
        Stated::Other => String::new(),
    };
    format!("the parameter {number} of {of}{value}")
}

#[cfg(test)]
#[path = "../../tests/unit/drp/settings.rs"]
mod tests;
