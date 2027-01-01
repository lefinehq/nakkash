//! Keys one JSON object writes more than once ([D532]). JSON lets them
//! pass, and the last one counts, so the values before it are lost without
//! a word: a layer with two `fill`s shows the second.
//!
//! [D532]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D532-check-tells-a-key-written-twice.md

use std::collections::BTreeMap;
use std::fmt;

use serde::de::{DeserializeSeed, Deserializer, Error, MapAccess, SeqAccess, Visitor};

/// A key one object writes more than once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repeated {
    /// Where it is: `layers[title].fill`, a list's entry by its `id` when
    /// it has one, else by its place.
    pub path: String,
    /// How many times it is written.
    pub times: usize,
}

impl fmt::Display for Repeated {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} is written {} times, and only the last one counts",
            self.path, self.times
        )
    }
}

/// The keys `json` writes more than once in one object, in the order the
/// objects end; none when it is not JSON.
pub fn repeated_keys(json: &str) -> Vec<Repeated> {
    let mut reader = serde_json::Deserializer::from_str(json);
    match Read.deserialize(&mut reader) {
        Ok(Seen { found, .. }) => found
            .into_iter()
            .map(|(path, times)| Repeated {
                path: path.trim_start_matches('.').to_owned(),
                times,
            })
            .collect(),
        Err(_) => Vec::new(),
    }
}

/// What one value holds.
#[derive(Default)]
struct Seen {
    /// The value, when it is text: an entry's `id`.
    text: Option<String>,
    /// Its `id`, when it is an object with one.
    id: Option<String>,
    /// The keys repeated inside it, each by its path from it, `.key` or
    /// `[entry]` first, with how many times it is written.
    found: Vec<(String, usize)>,
}

/// Reads one value.
struct Read;

impl<'de> DeserializeSeed<'de> for Read {
    type Value = Seen;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Seen, D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Read {
    type Value = Seen;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a JSON value")
    }

    fn visit_bool<E: Error>(self, _: bool) -> Result<Seen, E> {
        Ok(Seen::default())
    }

    fn visit_i64<E: Error>(self, _: i64) -> Result<Seen, E> {
        Ok(Seen::default())
    }

    fn visit_u64<E: Error>(self, _: u64) -> Result<Seen, E> {
        Ok(Seen::default())
    }

    fn visit_f64<E: Error>(self, _: f64) -> Result<Seen, E> {
        Ok(Seen::default())
    }

    fn visit_unit<E: Error>(self) -> Result<Seen, E> {
        Ok(Seen::default())
    }

    fn visit_str<E: Error>(self, text: &str) -> Result<Seen, E> {
        Ok(Seen {
            text: Some(text.to_owned()),
            ..Seen::default()
        })
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<Seen, A::Error> {
        let mut seen = Seen::default();
        let mut at = 0;
        while let Some(entry) = list.next_element_seed(Read)? {
            let name = entry.id.unwrap_or_else(|| at.to_string());
            let inside = entry.found.into_iter();
            seen.found
                .extend(inside.map(|(path, times)| (format!("[{name}]{path}"), times)));
            at += 1;
        }
        Ok(seen)
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Seen, A::Error> {
        let mut seen = Seen::default();
        let mut times: BTreeMap<String, usize> = BTreeMap::new();
        while let Some(key) = map.next_key::<String>()? {
            let value = map.next_value_seed(Read)?;
            if key == "id" {
                seen.id = value.text;
            }
            let inside = value.found.into_iter();
            seen.found
                .extend(inside.map(|(path, times)| (format!(".{key}{path}"), times)));
            *times.entry(key).or_default() += 1;
        }
        let repeated = times.into_iter().filter(|&(_, times)| times > 1);
        seen.found
            .extend(repeated.map(|(key, times)| (format!(".{key}"), times)));
        Ok(seen)
    }
}

#[cfg(test)]
#[path = "../tests/unit/repeated.rs"]
mod tests;
