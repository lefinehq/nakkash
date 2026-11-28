//! `cfg` predicates as written, and what they say on one platform.
//!
//! An item's `cfg`s are kept as predicates ([`Cfg`]) beside their sort
//! ([`CfgKind`](super::CfgKind)). A predicate is evaluated against a platform a record was
//! drawn on ([`Target`]) in three values ([`Truth`]): the options a
//! platform fixes by its processor and system (`target_arch`, `target_os`,
//! `unix` and the like) are known, and so are those no build of the binary
//! sets ([`UNSET`]: `test`, `doc` and the like); every other option (a
//! feature, a target feature, `debug_assertions`, an option a build script
//! sets) is [`Truth::Unknown`]. `all` is false when any part is false, `any` true
//! when any part is true, so an unknown part does not always make the whole
//! unknown. A platform this module does not list knows no option.

use nakkash_engine::record::Platform;
use serde::Serialize;
use syn::punctuated::Punctuated;
use syn::{Expr, ExprLit, Lit, Meta, Token};

/// A `cfg` predicate as written.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Cfg {
    /// An option, with its value when it has one: `unix`,
    /// `target_os = "macos"`.
    Option {
        /// The option's name.
        name: String,
        /// Its value, for `name = "value"`.
        value: Option<String>,
    },
    /// `all(…)`: every part holds.
    All(Vec<Cfg>),
    /// `any(…)`: some part holds.
    Any(Vec<Cfg>),
    /// `not(…)`.
    Not(Box<Cfg>),
    /// A predicate that does not read: never known.
    Unreadable,
}

/// Whether a predicate holds on a platform.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Truth {
    /// It holds.
    True,
    /// It does not hold.
    False,
    /// The platform does not say.
    Unknown,
}

impl Truth {
    /// `self` and `other`.
    fn and(self, other: Truth) -> Truth {
        match (self, other) {
            (Truth::False, _) | (_, Truth::False) => Truth::False,
            (Truth::True, Truth::True) => Truth::True,
            _ => Truth::Unknown,
        }
    }

    /// `self` or `other`.
    fn or(self, other: Truth) -> Truth {
        match (self, other) {
            (Truth::True, _) | (_, Truth::True) => Truth::True,
            (Truth::False, Truth::False) => Truth::False,
            _ => Truth::Unknown,
        }
    }

    /// Not `self`.
    fn not(self) -> Truth {
        match self {
            Truth::True => Truth::False,
            Truth::False => Truth::True,
            Truth::Unknown => Truth::Unknown,
        }
    }
}

/// The options a platform's processor and system fix, by name: an option
/// named here is known on every listed platform, true exactly when the
/// platform lists it with that value.
pub const EXACT: &[&str] = &[
    "target_arch",
    "target_os",
    "target_family",
    "target_vendor",
    "target_pointer_width",
    "target_endian",
    "unix",
    "windows",
];

/// The options no build of the binary sets, on any platform: they hold
/// only for tests, documentation and lints.
pub const UNSET: &[&str] = &["test", "doc", "doctest", "docsrs", "miri", "clippy"];

/// A platform whose fixed options are known: what [`Platform::target`]
/// names it, and the options that hold on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Target {
    /// [`Platform::target`]: the processor and system, such as
    /// `aarch64-macos`.
    pub name: &'static str,
    /// The options of [`EXACT`] that hold, with their values.
    pub holds: &'static [(&'static str, Option<&'static str>)],
}

/// The platforms records are drawn on, with the options that hold on each.
pub const TARGETS: &[Target] = &[
    Target {
        name: "aarch64-macos",
        holds: &[
            ("target_arch", Some("aarch64")),
            ("target_os", Some("macos")),
            ("target_family", Some("unix")),
            ("target_vendor", Some("apple")),
            ("target_pointer_width", Some("64")),
            ("target_endian", Some("little")),
            ("unix", None),
        ],
    },
    Target {
        name: "x86_64-linux",
        holds: &[
            ("target_arch", Some("x86_64")),
            ("target_os", Some("linux")),
            ("target_family", Some("unix")),
            ("target_vendor", Some("unknown")),
            ("target_pointer_width", Some("64")),
            ("target_endian", Some("little")),
            ("unix", None),
        ],
    },
];

/// What a platform knows of `cfg` options: the listed target it is, if
/// any.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Known(Option<&'static Target>);

impl Known {
    /// What `platform` knows: its target's options when [`TARGETS`] lists
    /// it, else none.
    pub fn of(platform: &Platform) -> Known {
        Known::named(&platform.target)
    }

    /// What the platform whose target is `name` knows.
    pub fn named(name: &str) -> Known {
        Known(TARGETS.iter().find(|target| target.name == name))
    }

    /// Whether `cfg` holds here.
    pub fn eval(self, cfg: &Cfg) -> Truth {
        match cfg {
            Cfg::Option { name, value } => self.option(name, value.as_deref()),
            Cfg::All(parts) => {
                (parts.iter()).fold(Truth::True, |all, part| all.and(self.eval(part)))
            }
            Cfg::Any(parts) => {
                (parts.iter()).fold(Truth::False, |any, part| any.or(self.eval(part)))
            }
            Cfg::Not(part) => self.eval(part).not(),
            Cfg::Unreadable => Truth::Unknown,
        }
    }

    /// Whether every one of `cfgs` holds here.
    pub fn all(self, cfgs: &[Cfg]) -> Truth {
        (cfgs.iter()).fold(Truth::True, |all, cfg| all.and(self.eval(cfg)))
    }

    /// Whether the option `name` (`= value`) holds here.
    fn option(self, name: &str, value: Option<&str>) -> Truth {
        if value.is_none() && UNSET.contains(&name) {
            return Truth::False;
        }
        let Some(target) = self.0.filter(|_| EXACT.contains(&name)) else {
            return Truth::Unknown;
        };
        match target.holds.contains(&(name, value)) {
            true => Truth::True,
            false => Truth::False,
        }
    }
}

/// `predicate` as a [`Cfg`].
pub fn predicate(predicate: &Meta) -> Cfg {
    let nested = |list: &syn::MetaList| {
        list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
            .map(|parts| parts.iter().map(self::predicate).collect::<Vec<_>>())
    };
    let name = |path: &syn::Path| path.get_ident().map(ToString::to_string);
    match predicate {
        Meta::Path(path) => {
            name(path).map_or(Cfg::Unreadable, |name| Cfg::Option { name, value: None })
        }
        Meta::NameValue(pair) => match (name(&pair.path), &pair.value) {
            (
                Some(name),
                Expr::Lit(ExprLit {
                    lit: Lit::Str(value),
                    ..
                }),
            ) => Cfg::Option {
                name,
                value: Some(value.value()),
            },
            _ => Cfg::Unreadable,
        },
        Meta::List(list) => match (name(&list.path).as_deref(), nested(list)) {
            (Some("all"), Ok(parts)) => Cfg::All(parts),
            (Some("any"), Ok(parts)) => Cfg::Any(parts),
            (Some("not"), Ok(mut parts)) if parts.len() == 1 => Cfg::Not(Box::new(parts.remove(0))),
            _ => Cfg::Unreadable,
        },
    }
}

#[cfg(test)]
#[path = "../../tests/unit/source/cfg.rs"]
mod tests;
