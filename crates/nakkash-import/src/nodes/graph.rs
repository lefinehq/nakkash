//! Following a composition's links: which tool a name means, what an input
//! is wired to through groups and instances, and which tools nothing uses.

use std::collections::{HashMap, HashSet};

use super::layers::computed::Computed;
use super::model::{Body, Composition, Group, Input, Key, Link, Tool, Value};

/// What a tool calls the output that is its picture.
const PICTURE: &str = "Output";
/// How many groups or instances a link is followed through.
const MAX_STEPS: usize = 64;

/// A tool of the composition, by its place among all of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) struct Id(usize);

impl Id {
    /// Its place as a number.
    pub(super) fn number(self) -> u32 {
        u32::try_from(self.0).unwrap_or(u32::MAX)
    }
}

/// One output of a tool.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct Port {
    pub(super) tool: Id,
    pub(super) output: String,
}

/// What an input takes its value from.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Source<'c> {
    /// It states nothing.
    Nothing,
    /// A value of its own.
    Value(&'c Value),
    /// The keys of a spline.
    Keys(&'c [Key]),
    /// Another tool.
    Tool(Port),
    /// A tool the file does not hold.
    Missing(&'c Link),
    /// What an expression gives, which the graph does not know: only the
    /// lowering evaluates one.
    Computed(Computed),
}

/// The tools of a composition, by name.
#[derive(Debug)]
pub(super) struct Graph<'c> {
    /// Every tool with the group it is in, a group before its tools.
    tools: Vec<(&'c Tool, Option<Id>)>,
    /// The tools of each group, and of the top level, by name.
    names: HashMap<(Option<Id>, &'c str), Id>,
    /// The first tool of each name, wherever it is.
    anywhere: HashMap<&'c str, Id>,
}

impl<'c> Graph<'c> {
    pub(super) fn new(composition: &'c Composition) -> Graph<'c> {
        let mut graph = Graph {
            tools: Vec::new(),
            names: HashMap::new(),
            anywhere: HashMap::new(),
        };
        graph.add(&composition.tools, None);
        graph
    }

    fn add(&mut self, tools: &'c [Tool], group: Option<Id>) {
        for tool in tools {
            let id = Id(self.tools.len());
            self.tools.push((tool, group));
            self.names.insert((group, &tool.name), id);
            self.anywhere.entry(&tool.name).or_insert(id);
            self.add(tool.tools(), Some(id));
        }
    }

    /// Every tool, a group before the tools in it.
    pub(super) fn ids(&self) -> impl Iterator<Item = Id> + use<> {
        (0..self.tools.len()).map(Id)
    }

    pub(super) fn tool(&self, id: Id) -> &'c Tool {
        self.tools[id.0].0
    }

    /// The groups around `id`, the innermost first.
    pub(super) fn groups(&self, id: Id) -> impl Iterator<Item = Id> + '_ {
        std::iter::successors(self.tools[id.0].1, |group| self.tools[group.0].1)
    }

    /// The tool `name` means to one beside it in `group`: the nearest of
    /// that name, outwards.
    fn named(&self, name: &str, group: Option<Id>) -> Option<Id> {
        let mut around = group;
        loop {
            if let Some(id) = self.names.get(&(around, name)) {
                return Some(*id);
            }
            match around {
                Some(id) => around = self.tools[id.0].1,
                None => return self.anywhere.get(name).copied(),
            }
        }
    }

    /// The tool `name` means to `id`.
    pub(super) fn beside(&self, id: Id, name: &str) -> Option<Id> {
        self.named(name, self.tools[id.0].1)
    }

    /// The group `id` is.
    pub(super) fn group(&self, id: Id) -> Option<&'c Group> {
        match &self.tool(id).body {
            Body::Group(group) => Some(group),
            _ => None,
        }
    }

    /// The input `name` of `id`: its own, or that of the tool it is an
    /// instance of.
    pub(super) fn input(&self, id: Id, name: &str) -> Option<&'c Input> {
        let mut at = id;
        for _ in 0..MAX_STEPS {
            let tool = self.tool(at);
            if let Some(input) = tool.input(name) {
                return Some(input);
            }
            at = self.named(tool.instance_of.as_deref()?, self.tools[at.0].1)?;
        }
        None
    }

    /// The tool a link from inside `group` ends at: past the outputs a group
    /// publishes, at the inner tool that gives them.
    fn port(&self, link: &Link, group: Option<Id>) -> Option<Port> {
        let mut port = Port {
            tool: self.named(&link.tool, group)?,
            output: link.output.clone(),
        };
        for _ in 0..MAX_STEPS {
            let Some(inside) = self.group(port.tool) else {
                return Some(port);
            };
            let published = inside.outputs.iter().find(|o| o.id == port.output);
            let Some(output) = published.or(inside.outputs.first()) else {
                return Some(port);
            };
            port = Port {
                tool: self.named(&output.tool, Some(port.tool))?,
                output: output.output.clone(),
            };
        }
        None
    }

    /// What the group `id` shows as its picture: its first output that is a
    /// picture, as the output called so of a tool is; a modifier's are not.
    pub(super) fn shown_by(&self, id: Id) -> Option<Port> {
        let outputs = &self.group(id)?.outputs;
        let output = outputs
            .iter()
            .find(|output| output.output == PICTURE)
            .or(outputs.first())?;
        self.port(
            &Link {
                tool: output.tool.clone(),
                output: output.output.clone(),
            },
            Some(id),
        )
    }

    /// What the input `name` of `id` takes its value from.
    pub(super) fn source(&self, id: Id, name: &str) -> Source<'c> {
        let Some(input) = self.input(id, name) else {
            return Source::Nothing;
        };
        if let Some(link) = &input.link {
            let Some(port) = self.port(link, self.tools[id.0].1) else {
                return Source::Missing(link);
            };
            return match &self.tool(port.tool).body {
                Body::Spline(keys) => Source::Keys(keys),
                _ => Source::Tool(port),
            };
        }
        match &input.value {
            Some(value) => Source::Value(value),
            None => Source::Nothing,
        }
    }

    /// The tools some input of another uses.
    pub(super) fn used(&self) -> HashSet<Id> {
        let mut used = HashSet::new();
        for id in self.ids() {
            let around = self.tools[id.0].1;
            for link in self.tool(id).inputs.iter().filter_map(|i| i.link.as_ref()) {
                used.extend(self.named(&link.tool, around));
                used.extend(self.port(link, around).map(|port| port.tool));
            }
        }
        used
    }

    /// Whether something is wired to the input `name` of `id`.
    pub(super) fn wired(&self, id: Id, name: &str) -> bool {
        let mut inputs = self.tool(id).inputs.iter();
        inputs.any(|input| input.name == name && input.link.is_some())
    }

    /// Whether a group around `id` publishes the input `name` of it.
    pub(super) fn publishes(&self, id: Id, name: &str) -> bool {
        self.groups(id).any(|group| {
            self.group(group).is_some_and(|inside| {
                inside.published.iter().any(|published| {
                    published.input == name && self.named(&published.tool, Some(group)) == Some(id)
                })
            })
        })
    }

    /// The tool and input that `published` of the group `id` stands for,
    /// past the groups inside it that publish it again.
    pub(super) fn behind(&self, id: Id, tool: &str, input: &str) -> Option<(Id, String)> {
        let mut at = (self.named(tool, Some(id))?, input.to_owned());
        for _ in 0..MAX_STEPS {
            let Some(inside) = self.group(at.0) else {
                return Some(at);
            };
            let next = inside.published.iter().find(|p| p.id == at.1)?;
            at = (self.named(&next.tool, Some(at.0))?, next.input.clone());
        }
        None
    }
}

#[cfg(test)]
#[path = "../../tests/unit/nodes/graph.rs"]
mod tests;
