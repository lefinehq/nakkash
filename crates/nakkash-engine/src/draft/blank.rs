//! What a draft's files hold that no scene changes: `blank.json`, every
//! field the format expects at its neutral value, by the kind of thing it is
//! in. The code writes only the fields that say something.

use std::sync::LazyLock;

use serde_json::{Map, Value as Json};

static BLANK: LazyLock<Map<String, Json>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("blank.json")).expect("blank.json is an object")
});

/// The neutral fields of `kind`.
///
/// # Panics
/// If `blank.json` has no such kind.
pub(super) fn of(kind: &str) -> Map<String, Json> {
    BLANK[kind]
        .as_object()
        .expect("a kind is an object")
        .clone()
}

/// The fields `said`, an object, over the neutral ones of `kind`.
pub(super) fn over(kind: &str, said: Json) -> Json {
    let mut all = of(kind);
    if let Json::Object(said) = said {
        all.extend(said);
    }
    Json::Object(all)
}
