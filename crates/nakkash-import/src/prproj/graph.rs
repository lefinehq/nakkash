//! The objects of a `.prproj` project. The file is a flat list of XML
//! elements, each an object with an `ObjectID` (a number) or an `ObjectUID`
//! (a UUID); an element elsewhere names one by `ObjectRef` or `ObjectURef`.
//! The links make a graph that a damaged or crafted file may leave open or
//! close into a loop, so what walks it goes through [`Graph::follow`], which
//! counts its steps.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};

use nakkash_format::{Diagnostic, Kind, Result};
use roxmltree::{Document, Node, NodeId};

/// The most links a reader follows in one file. An object many others name
/// is read once for each, so a small file could otherwise make a model that
/// fills memory.
const MAX_STEPS: usize = 4_000_000;

/// How many characters of a packed value cost as much as one link: a value
/// many others name by its hash is unpacked once for each.
const CHARACTERS_A_STEP: usize = 64;

/// The objects of a project, by id.
#[derive(Debug)]
pub(super) struct Graph<'a, 'd> {
    /// Objects by `ObjectID`.
    numbered: HashMap<&'a str, Node<'a, 'd>>,
    /// Objects by `ObjectUID`.
    named: HashMap<&'a str, Node<'a, 'd>>,
    /// The packed values, by the hash of what they hold: of several with one
    /// hash only the first is written out.
    packed: HashMap<&'a str, &'a str>,
    /// The objects followed to so far.
    met: RefCell<HashSet<NodeId>>,
    /// How many links were followed so far.
    steps: Cell<usize>,
}

impl<'a, 'd> Graph<'a, 'd> {
    /// The objects of `document`: the elements right under its root. Settings
    /// nested deeper hold objects numbered over again for themselves. Of two
    /// with one id the first counts.
    pub(super) fn of(document: &'a Document<'d>) -> Graph<'a, 'd> {
        let mut graph = Graph {
            numbered: HashMap::new(),
            named: HashMap::new(),
            packed: HashMap::new(),
            met: RefCell::default(),
            steps: Cell::new(0),
        };
        for node in document.root_element().children().filter(Node::is_element) {
            if let Some(id) = node.attribute("ObjectID") {
                graph.numbered.entry(id).or_insert(node);
            }
            if let Some(id) = node.attribute("ObjectUID") {
                graph.named.entry(id).or_insert(node);
            }
        }
        for node in document.descendants() {
            if let (Some(hash), Some(text)) = (node.attribute("BinaryHash"), node.text())
                && !text.trim().is_empty()
            {
                graph.packed.entry(hash).or_insert(text);
            }
        }
        graph
    }

    /// The packed text of `node`: its own, or that of the value of the same
    /// hash, when it only names it. None once the file has been followed too
    /// far, which [`Graph::check`] tells.
    pub(super) fn packed(&self, node: Node<'a, 'd>) -> Option<&'a str> {
        let text = node
            .text()
            .filter(|text| !text.trim().is_empty())
            .or_else(|| self.packed.get(node.attribute("BinaryHash")?).copied())?;
        self.steps
            .set(self.steps.get() + text.len() / CHARACTERS_A_STEP);
        self.check().ok().map(|()| text)
    }

    /// Whether the file has been followed no further than any project needs.
    ///
    /// # Errors
    /// An invalid diagnostic after [`MAX_STEPS`] links.
    pub(super) fn check(&self) -> Result<()> {
        match self.steps.get() > MAX_STEPS {
            false => Ok(()),
            true => Err(Diagnostic::new(
                Kind::Invalid,
                format!("the project's objects link to one another more than {MAX_STEPS} times"),
            )
            .expected("a project whose objects are not shared that often")),
        }
    }

    /// The object the element `link` names, or `None` when it names none or
    /// one the file does not hold.
    ///
    /// # Errors
    /// An invalid diagnostic after [`MAX_STEPS`] links.
    pub(super) fn follow(&self, link: Node<'a, 'd>) -> Result<Option<Node<'a, 'd>>> {
        self.steps.set(self.steps.get() + 1);
        self.check()?;
        let found = match (link.attribute("ObjectRef"), link.attribute("ObjectURef")) {
            (Some(id), _) => self.numbered.get(id),
            (None, Some(id)) => self.named.get(id),
            (None, None) => None,
        };
        if let Some(object) = found {
            self.met.borrow_mut().insert(object.id());
        }
        Ok(found.copied())
    }

    /// Every top-level object called `tag`, in file order, counted as met.
    pub(super) fn all(&self, document: &'a Document<'d>, tag: &str) -> Vec<Node<'a, 'd>> {
        document
            .root_element()
            .children()
            .filter(|node| node.has_tag_name(tag) && node.has_attribute("ObjectUID"))
            .inspect(|node| {
                self.met.borrow_mut().insert(node.id());
            })
            .collect()
    }

    /// The top-level objects nothing followed to, counted by name.
    pub(super) fn unmet(&self, document: &'a Document<'d>) -> BTreeMap<String, usize> {
        let met = self.met.borrow();
        let mut counts = BTreeMap::new();
        document
            .root_element()
            .children()
            .filter(|node| {
                (node.has_attribute("ObjectID") || node.has_attribute("ObjectUID"))
                    && !met.contains(&node.id())
            })
            .for_each(|node| {
                *counts.entry(node.tag_name().name().to_owned()).or_default() += 1;
            });
        counts
    }
}
