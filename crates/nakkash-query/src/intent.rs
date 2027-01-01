//! What a scene says it does on purpose, which `check` does not report
//! ([D132]).
//!
//! [D132]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D132-check-measures-what-can-show-tells-copies-once-and-skips.md

use crate::{Code, Violation};
use nakkash_format::{Address, CheckRule, Scene};

/// The rule a layer names in its `check` to break `code` on purpose;
/// `None` for the rules no layer can ([`CheckRule`]).
pub fn rule_of(code: Code) -> Option<CheckRule> {
    match code {
        Code::Offscreen => Some(CheckRule::Offscreen),
        Code::Unsafe => Some(CheckRule::Unsafe),
        Code::Judder => Some(CheckRule::Judder),
        Code::Jump => Some(CheckRule::Jump),
        Code::TextHold => Some(CheckRule::TextHold),
        Code::Easing => Some(CheckRule::Easing),
        Code::Contrast => Some(CheckRule::Contrast),
        Code::Overlap => Some(CheckRule::Overlap),
        Code::NoFrame => Some(CheckRule::NoFrame),
        Code::Unseen => Some(CheckRule::Unseen),
        Code::Upscale => Some(CheckRule::Upscale),
        Code::SoundCut => Some(CheckRule::SoundCut),
        Code::NoSound => Some(CheckRule::NoSound),
        Code::SmallText => Some(CheckRule::SmallText),
        Code::Crowd | Code::Flash | Code::Overload | Code::Pin | Code::Still => None,
    }
}

/// Whether `violation` is one `scene` breaks on purpose ([D132]): its
/// layer, the layer it runs into (`with`), or a layer either is inside
/// names its rule in `check`.
///
/// [D132]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D132-check-measures-what-can-show-tells-copies-once-and-skips.md
pub fn intended(scene: &Scene, violation: &Violation) -> bool {
    rule_of(violation.code).is_some_and(|rule| {
        std::iter::once(&violation.address)
            .chain(&violation.with)
            .any(|address| intends(scene, address, rule))
    })
}

/// Whether the layer at `address`, or one it is inside, breaks `rule` on
/// purpose.
fn intends(scene: &Scene, address: &Address, rule: CheckRule) -> bool {
    (1..=address.layers.len()).any(|depth| {
        scene
            .layer(&address.layers[..depth])
            .is_some_and(|layer| layer.intended.binary_search(&rule).is_ok())
    })
}
