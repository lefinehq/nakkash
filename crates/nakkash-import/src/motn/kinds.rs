//! What an object is: the file lists the kinds it uses at its top, each with
//! a code that is the same in every language, and objects name them by a
//! number of that file.

use super::model::Kind;

/// The kinds by their codes.
const KINDS: [(&str, Kind); 46] = [
    ("7d468273c013498e9806a0d7bc32fddf", Kind::Project),
    ("44da0700f6ab11d68c24000393670732", Kind::Group),
    ("712462a4323911d78f8400039389b702", Kind::Shape),
    ("babfc7777f4711d7aaa7000393833f6a", Kind::Text),
    ("66fc0d6af6a911d6a7a7000393670732", Kind::Image),
    ("615c4bf6406511d88802000a95af90f2", Kind::Generator),
    ("84414060b0fd11d99bb5000a957d5fce", Kind::CloneLayer),
    ("de1a9415beb34e5fb0964d1528bef14a", Kind::Camera),
    ("43c1dc5a125c11d9a1d4000a95b0025a", Kind::Replicator),
    ("caf198bdb7c34dccb8af6ebb4f382ae3", Kind::Replicator),
    ("d14bf2ee2e9411d99824000a95b0025a", Kind::ReplicatorCell),
    ("dab733bb21ab47e08874d786d2fdddc9", Kind::ReplicatorCell),
    ("eb05a238b3c511d7a70f00039366fb58", Kind::Emitter),
    ("8b8df2b5b33d11d7ab8900039366fb58", Kind::ParticleCell),
    ("d50d5edfe0da4075a15238ea73d201bf", Kind::TextGenerator),
    ("6d5e3b5e92ee4a349864eb75a700d6a1", Kind::TextGenerator),
    ("6b337e9c21aa11d7a08700039375d2ba", Kind::Output),
    ("402246385249454b90e08b2ee1b6bf06", Kind::Rig),
    ("65cb4dc9d4504fa281921f5f751fba06", Kind::Widget),
    ("e35c74f01d5042f6b468eb530169bfb7", Kind::Widget),
    ("0dcc884c286f11d8ab08000a9598188a", Kind::ImageMask),
    ("deca4859b16011d7a12d0003936f6f92", Kind::Filter),
    ("68fba2c1aa094655bf4b81587efec626", Kind::Link),
    ("dd0036f96c9e4bfdadb82f71fbf5c9d8", Kind::RigBehavior),
    ("a1a40f72a21111d7a40e00039366fb58", Kind::Fade),
    ("eecb322ed23242d8ae51f33765574dbd", Kind::AlignTo),
    ("9279a0e120d64a82b26b4cf79391ff47", Kind::SequenceText),
    ("a2517b60e88311d78574000a95699864", Kind::TypeOn),
    ("6d8f4799aa9c41b8b228bee616792444", Kind::ScrollText),
    ("7fff3ca035ca4a4cbb38c70b0103158f", Kind::Overshoot),
    ("1a262447ab7011d7bb4600039366fb58", Kind::Oscillate),
    ("7abc31338be411d795d800039366fb58", Kind::Ramp),
    ("742cb47d503411d891e9000a95b0025a", Kind::Rate),
    ("9f94e4b0a66e11d7a13d00039366fb58", Kind::Stop),
    ("bf8eeadc172111d891f6000a95b0025a", Kind::Wriggle),
    ("e7a29264e55311d7a8a300039389b702", Kind::MotionPath),
    ("5806bbd39f5d4141880dbe6cfcf712c0", Kind::Move),
    ("c329cc18a13f11d7a13e00039366fb58", Kind::Spin),
    ("ec10c2b2d8d111d7802e00039366fb58", Kind::RandomMotion),
    ("d0dee83c7e5f11d782c8000393d68f0a", Kind::Gravity),
    ("bf4adc1e7e6011d785dd000393d68f0a", Kind::Drag),
    ("0015fd22aab411d7ba98000393d68f0a", Kind::Spring),
    ("5b94fab1ff544923afa62cc5dfe56450", Kind::TrackPoints),
    ("b52ca8782c4311d88b2e000a95b0025a", Kind::ScaleOverLife),
    ("659953f0ba01440aaf68bcd964299605", Kind::ApplyPenPressure),
    ("05250c0a92cf4cdc834259d2b7359f52", Kind::ApplyPenSpeed),
];

/// The kind with the code `code`, or one unknown that the file calls `name`.
pub(super) fn kind(code: &str, name: &str) -> Kind {
    KINDS
        .iter()
        .find(|(known, _)| code.eq_ignore_ascii_case(known))
        .map_or_else(|| Kind::Other(name.to_owned()), |(_, kind)| kind.clone())
}

#[cfg(test)]
#[path = "../../tests/unit/motn/kinds.rs"]
mod tests;
