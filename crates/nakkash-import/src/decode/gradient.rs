//! The colours of a gradient (`LIST:GCst`): its stream, then a `LIST:GCky`
//! with one `Utf8` per keyframe, each an XML property map. The map holds
//! the gradient's colour stops and alpha stops apart, each stop as an array
//! of floats: offset, midpoint, then red, green, blue and alpha for a colour
//! stop, or the alpha for an alpha stop.
//!
//! ```text
//! <prop.map version='4'><prop.list>
//!   <prop.pair><key>Gradient Color Data</key><prop.list>
//!     <prop.pair><key>Alpha Stops</key><prop.list>
//!       <prop.pair><key>Stops List</key><prop.list>
//!         <prop.pair><key>Stop-0</key><prop.list>
//!           <prop.pair><key>Stops Alpha</key><array>…<float>0</float>…</array>
//! ```
//!
//! [`read`] reads a map into an XML tree with a `winnow` grammar, then
//! looks the stops up by their keys.

use winnow::ascii::multispace0;
use winnow::combinator::{alt, cut_err, delimited, opt, preceded, repeat, terminated};
use winnow::error::{ContextError, ErrMode};
use winnow::prelude::*;
use winnow::token::{take_till, take_until, take_while};

use crate::model::{AlphaStop, ColorStop, GradientStops};

/// How deep elements may nest. The maps nest 13 deep; the limit keeps a
/// corrupted body from exhausting the stack.
const MAX_DEPTH: usize = 64;

/// One XML element, or the text between elements.
#[derive(Debug, Clone, PartialEq)]
enum Node {
    /// `<name …>children</name>` or `<name …/>`.
    Element {
        /// Its tag name.
        name: String,
        /// What it holds, in order.
        children: Vec<Node>,
    },
    /// Text, trimmed.
    Text(String),
}

impl Node {
    /// The elements it holds named `name`.
    fn elements<'n>(&'n self, name: &str) -> impl Iterator<Item = &'n Node> {
        self.children()
            .iter()
            .filter(move |child| matches!(child, Node::Element { name: n, .. } if n == name))
    }

    /// The first element it holds named `name`.
    fn element(&self, name: &str) -> Option<&Node> {
        self.elements(name).next()
    }

    /// What it holds.
    fn children(&self) -> &[Node] {
        match self {
            Node::Element { children, .. } => children,
            Node::Text(_) => &[],
        }
    }

    /// The text it holds.
    fn text(&self) -> &str {
        self.children()
            .iter()
            .find_map(|child| match child {
                Node::Text(text) => Some(text.as_str()),
                Node::Element { .. } => None,
            })
            .unwrap_or_default()
    }

    /// The value of the pair keyed `key` in this `prop.list`.
    fn pair(&self, key: &str) -> Option<&Node> {
        self.elements("prop.pair")
            .find(|pair| pair.element("key").is_some_and(|k| k.text() == key))
            .and_then(|pair| {
                pair.children()
                    .iter()
                    .find(|child| matches!(child, Node::Element { name, .. } if name != "key"))
            })
    }

    /// The value at the `prop.list` keys `path`.
    fn at(&self, path: &[&str]) -> Option<&Node> {
        path.iter().try_fold(self, |node, key| node.pair(key))
    }

    /// The floats of an `array`.
    fn floats(&self) -> Option<Vec<f64>> {
        self.elements("float")
            .map(|float| float.text().parse::<f64>().ok())
            .collect()
    }
}

/// The stops of one keyframe's map, or `None` when it is not a map of
/// stops as the samples lay one out.
pub(super) fn read(text: &str) -> Option<GradientStops> {
    let mut input = text;
    let root = preceded(prolog, terminated(element(0), multispace0))
        .parse_next(&mut input)
        .ok()?;
    if !input.is_empty() {
        return None;
    }
    let data = root.element("prop.list")?.at(&["Gradient Color Data"])?;
    let stops = |kind: &str, values: &str| -> Option<Vec<Vec<f64>>> {
        let list = data.at(&[kind, "Stops List"])?;
        let mut stops: Vec<(usize, Vec<f64>)> = list
            .elements("prop.pair")
            .map(|pair| {
                let key = pair.element("key")?.text();
                let index = key.strip_prefix("Stop-")?.parse::<usize>().ok()?;
                let floats = pair.element("prop.list")?.pair(values)?.floats()?;
                Some((index, floats))
            })
            .collect::<Option<_>>()?;
        stops.sort_by_key(|(index, _)| *index);
        Some(stops.into_iter().map(|(_, floats)| floats).collect())
    };
    let alphas = stops("Alpha Stops", "Stops Alpha")?
        .into_iter()
        .map(|floats| match floats[..] {
            [offset, midpoint, alpha] => Some(AlphaStop {
                offset,
                midpoint,
                alpha,
            }),
            _ => None,
        })
        .collect::<Option<_>>()?;
    let colors = stops("Color Stops", "Stops Color")?
        .into_iter()
        .map(|floats| match floats[..] {
            [offset, midpoint, r, g, b, a] => Some(ColorStop {
                offset,
                midpoint,
                color: [r, g, b, a],
            }),
            _ => None,
        })
        .collect::<Option<_>>()?;
    Some(GradientStops { colors, alphas })
}

/// The result of a grammar piece.
type Step<T> = ModalResult<T, ContextError>;

/// `<?xml …?>`, if the map starts with one.
fn prolog(input: &mut &str) -> Step<()> {
    (
        multispace0,
        opt(delimited("<?", take_until(0.., "?>"), "?>")),
        multispace0,
    )
        .void()
        .parse_next(input)
}

/// A tag name: `prop.pair`, `array.type`.
fn tag(input: &mut &str) -> Step<String> {
    take_while(1.., |c: char| {
        c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')
    })
    .map(str::to_owned)
    .parse_next(input)
}

/// An element and what it holds, inside `depth` elements.
fn element<'i>(depth: usize) -> impl Parser<&'i str, Node, ErrMode<ContextError>> {
    move |input: &mut &'i str| {
        if depth >= MAX_DEPTH {
            return Err(ErrMode::Cut(ContextError::new()));
        }
        let name = preceded('<', tag).parse_next(input)?;
        // Attributes, such as `type='unsigned'`, are not needed.
        let _ = take_till(0.., ['>', '/']).parse_next(input)?;
        if opt("/>").parse_next(input)?.is_some() {
            return Ok(Node::Element {
                name,
                children: Vec::new(),
            });
        }
        let _ = cut_err('>').parse_next(input)?;
        let children: Vec<Node> = repeat(
            0..,
            preceded(
                multispace0,
                alt((
                    element(depth + 1),
                    take_till(1.., '<').map(|text: &str| Node::Text(text.trim().to_owned())),
                )),
            ),
        )
        .parse_next(input)?;
        let _ = (
            multispace0,
            cut_err(("</", name.as_str(), multispace0, '>')),
        )
            .parse_next(input)?;
        Ok(Node::Element { name, children })
    }
}

#[cfg(test)]
#[path = "../../tests/unit/decode/gradient.rs"]
mod tests;
