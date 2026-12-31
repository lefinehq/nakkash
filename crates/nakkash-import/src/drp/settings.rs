//! What a clip changes of its picture: a message ([`super::message`]) of
//! filters, each with a number for its kind and its parameters, each with a
//! number of its own and a value where it is not the usual one.
//!
//! No description of these numbers is published. Those read here are the
//! ones that projects made to differ in one setting alone showed, each with
//! its original's own frames ([D455]); every other that is stated is named
//! with its value.
//!
//! [D455]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D455-what-the-originals-own-frames-of-a-drp-settle.md

use super::kept::Left;
use super::message::{Field, Message, Unread, unpack};
use super::model::{Scaling, Settings};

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
    /// Whether something is on, in a plain value.
    pub(super) const SWITCH: u64 = 5;
    /// Two real numbers from their highest bytes, in a plain value.
    pub(super) const PAIR: u64 = 7;
}

/// How a picture mixes with what is below it.
const COMPOSITE: u64 = 2;
/// Where a picture sits.
const TRANSFORM: u64 = 4;
/// How a picture is cut.
const CROP: u64 = 6;
/// How a picture is laid into the frame.
const SCALING: u64 = 44;
/// How a clip comes in and goes out.
const FADES: u64 = 72;
/// An effect that is a plug-in, by its name.
const PLUGIN: u64 = 50;
/// An effect that is a composition of nodes, by its name.
const NODES: u64 = 148;

/// The parameters that are read, by their numbers.
mod parameter {
    /// Which way a picture mixes, by the number of the choice.
    pub(super) const MODE: u64 = 0;
    /// How much of it shows, per cent.
    pub(super) const OPACITY: u64 = 1;
    /// How far right it is.
    pub(super) const ACROSS: u64 = 40;
    /// How far up it is.
    pub(super) const UP: u64 = 41;
    /// How wide and how high it is, 1 as it is laid.
    pub(super) const WIDER: u64 = 42;
    pub(super) const HIGHER: u64 = 43;
    /// Whether the panel holds both as one, which changes no picture.
    pub(super) const GANGED: u64 = 44;
    /// How far its top leans away, and its right side.
    pub(super) const PITCH: u64 = 45;
    pub(super) const YAW: u64 = 46;
    /// How far it is turned, in degrees against the clock.
    pub(super) const TURNED: u64 = 47;
    /// The point it grows and turns about, right and up of its middle.
    pub(super) const ANCHOR: u64 = 48;
    /// Whether it is mirrored, across and down.
    pub(super) const MIRRORED: u64 = 50;
    pub(super) const UPENDED: u64 = 51;
    /// How much is cut off on the left; on the right, at the top and at the
    /// bottom are the numbers after it.
    pub(super) const LEFT: u64 = 54;
    pub(super) const RIGHT: u64 = 55;
    pub(super) const TOP: u64 = 56;
    pub(super) const BOTTOM: u64 = 57;
    /// How soft the cut is.
    pub(super) const SOFTNESS: u64 = 58;
    /// Whether the cut stays where it is in the frame as the picture moves.
    pub(super) const RETAINED: u64 = 151;
    /// Which frame it shows where its own fall between two, by the number of
    /// the choice.
    pub(super) const BETWEEN: u64 = 91;
    /// Which way it is laid into the frame, by the number of the choice.
    pub(super) const LAID: u64 = 92;
    /// How many frames it comes in for, and goes out for.
    pub(super) const INTO: u64 = 137;
    pub(super) const OUT: u64 = 138;
    /// How far a transition is through.
    pub(super) const PASSED: u64 = 139;
}

/// What [`called`] is told of a parameter of a transition's filter, whatever
/// its number: no filter has this one.
const TRANSITION: u64 = u64::MAX;
/// How many bytes two keys and the straight line between them take.
const TWO_KEYS: usize = 36;

/// The most settings of one clip that are named.
const MOST_NAMED: usize = 100;

/// What a parameter is set to.
enum Stated {
    Real(f64),
    Choice(u64),
    Switch(bool),
    Pair([f64; 2]),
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

/// The number of the filter that makes a transition, of which `kept` is the
/// message, and what is changed of it, which is not read.
///
/// # Errors
/// When the message does not read, or unpacks to more than is left.
pub(super) fn passing(kept: &[u8], left: &mut Left) -> Result<(Option<u64>, Vec<String>), Unread> {
    let bytes = unpack(kept, left)?;
    let unread = || Unread::Damaged("its settings are no message of fields".to_owned());
    let message = Message::read(&bytes).ok_or_else(unread)?;
    let Some(filter) = message.inside(field::FILTER) else {
        return Ok((None, Vec::new()));
    };
    let mut changed = Vec::new();
    for parameter in filter.all(field::PARAMETER) {
        let parameter = parameter.message().ok_or_else(unread)?;
        let Some(stated) = stated(&parameter) else {
            continue;
        };
        let number = parameter.number(field::NUMBER).unwrap_or_default();
        let keys = parameter.field(field::KEYS);
        // How far it is through is always keyed, from its start to its end.
        if number == parameter::PASSED
            && matches!(keys, Some(Field::Bytes(keys)) if keys.len() == TWO_KEYS)
        {
            continue;
        }
        if changed.len() < MOST_NAMED {
            changed.push(called(TRANSITION, number, &stated));
        }
    }
    Ok((filter.number(field::KIND), changed))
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
            (COMPOSITE, parameter::OPACITY, Stated::Real(n)) if (0.0..=100.0).contains(n) => {
                self.opacity = n / 100.0;
            }
            (TRANSFORM, parameter::ACROSS, Stated::Real(n)) => self.position[0] = *n,
            (TRANSFORM, parameter::UP, Stated::Real(n)) => self.position[1] = *n,
            (TRANSFORM, parameter::WIDER, Stated::Real(n)) if *n > 0.0 => self.zoom[0] = *n,
            (TRANSFORM, parameter::HIGHER, Stated::Real(n)) if *n > 0.0 => self.zoom[1] = *n,
            (TRANSFORM, parameter::GANGED, Stated::Switch(_)) => {}
            (TRANSFORM, parameter::PITCH, Stated::Real(n)) => self.lean[1] = *n,
            (TRANSFORM, parameter::YAW, Stated::Real(n)) => self.lean[0] = *n,
            (TRANSFORM, parameter::TURNED, Stated::Real(n)) => self.rotation = *n,
            (TRANSFORM, parameter::ANCHOR, Stated::Pair(pair)) => self.anchor = *pair,
            (TRANSFORM, parameter::MIRRORED, Stated::Switch(on)) => self.flip[0] = *on,
            (TRANSFORM, parameter::UPENDED, Stated::Switch(on)) => self.flip[1] = *on,
            (CROP, parameter::LEFT, Stated::Real(n)) if share(*n) => self.crop[0] = *n,
            (CROP, parameter::TOP, Stated::Real(n)) if share(*n) => self.crop[1] = *n,
            (CROP, parameter::RIGHT, Stated::Real(n)) if share(*n) => self.crop[2] = *n,
            (CROP, parameter::BOTTOM, Stated::Real(n)) if share(*n) => self.crop[3] = *n,
            (CROP, parameter::SOFTNESS, Stated::Real(n)) if n.abs() <= 100.0 => {
                self.softness = *n;
            }
            (CROP, parameter::RETAINED, Stated::Switch(on)) => self.crop_stays = *on,
            // As the project says, and the nearest.
            (SCALING, parameter::BETWEEN, Stated::Choice(0 | 1)) => {}
            (SCALING, parameter::BETWEEN, Stated::Choice(2)) => self.blends = true,
            (SCALING, parameter::LAID, Stated::Choice(1)) => self.scaling = Scaling::Own,
            (SCALING, parameter::LAID, Stated::Choice(2)) => self.scaling = Scaling::Fit,
            (SCALING, parameter::LAID, Stated::Choice(3)) => self.scaling = Scaling::Fill,
            (SCALING, parameter::LAID, Stated::Choice(4)) => self.scaling = Scaling::Stretch,
            (FADES, parameter::INTO, Stated::Real(n)) if *n >= 0.0 => self.fades[0] = *n,
            (FADES, parameter::OUT, Stated::Real(n)) if *n >= 0.0 => self.fades[1] = *n,
            _ => self.left_out.push(called(kind, number, &stated)),
        }
    }
}

/// Whether `n` is a share of a whole.
fn share(n: f64) -> bool {
    (0.0..=1.0).contains(&n)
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
    if let Some(Field::Bytes(pair)) = plain.field(field::PAIR) {
        let real = |at: usize| {
            let eight = pair.get(at..)?.first_chunk::<8>()?;
            Some(f64::from_be_bytes(*eight)).filter(|n| n.is_finite())
        };
        return Some(match (real(0), real(8)) {
            (Some(x), Some(y)) => Stated::Pair([x, y]),
            _ => Stated::Other,
        });
    }
    if let Some(on) = plain.number(field::SWITCH) {
        return Some(Stated::Switch(on != 0));
    }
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
        TRANSITION => "the transition".to_owned(),
        _ => format!("the setting {kind}"),
    };
    let value = match stated {
        Stated::Real(n) => format!(", {}", nakkash_format::fmt_num(*n)),
        Stated::Choice(choice) => format!(", choice {choice}"),
        Stated::Switch(on) => format!(", {}", if *on { "on" } else { "off" }),
        Stated::Pair([x, y]) => format!(
            ", [{}, {}]",
            nakkash_format::fmt_num(*x),
            nakkash_format::fmt_num(*y)
        ),
        Stated::Text(text) => format!(", `{text}`"),
        Stated::Keys => ", which is keyed".to_owned(),
        Stated::Other => String::new(),
    };
    format!("the parameter {number} of {of}{value}")
}

#[cfg(test)]
#[path = "../../tests/unit/drp/settings.rs"]
mod tests;
