//! One tool that holds several texts, taken apart into a tool for each of
//! them, a stack of them and what is done to all of them together
//! ([D456]). What was wired to it, or published of it, finds the same
//! under the new names.
//!
//! [D456]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D456-texts-of-a-composition-of-nodes-stand-in-space.md

use std::borrow::Cow;
use std::collections::HashMap;

use super::model::{Body, Composition, Input, Link, Tool, Value};

/// The tool that holds several texts.
const SEVERAL: &str = "MultiText";
/// The input that says in which order they lie.
const ORDER: &str = "TextOrder";
/// What a text states that was one of several in a tool: it hangs by the
/// whole of its lines in a frame.
pub(super) const OF_SEVERAL: &str = "one of several texts";
/// The most texts of one tool that are looked for.
const MOST: u32 = 64;
/// What is done to all the texts together, by what a transform calls it.
const TOGETHER: [(&str, &str); 5] = [
    ("GlobalAngle", "Angle"),
    ("GlobalAspect", "Aspect"),
    ("GlobalCenter", "Center"),
    ("GlobalPivot", "Pivot"),
    ("GlobalSize", "Size"),
];
/// What follows from the others, and what only says how the panel looks.
const DERIVED: [&str; 3] = [
    "GlobalTransformation",
    "GlobalTransformationAspectRatio",
    "TableIndices",
];
/// The inputs of a mask, which cuts all the texts.
const MASK: [&str; 3] = ["ApplyMaskInverted", "EffectMask", "MultiplyByMask"];

/// `composition` with each tool of several texts taken apart; as it is
/// where it holds none.
pub(super) fn apart(composition: &Composition) -> Cow<'_, Composition> {
    if composition.all_tools().all(|tool| tool.kind != SEVERAL) {
        return Cow::Borrowed(composition);
    }
    let mut composition = composition.clone();
    taken_apart(&mut composition.tools);
    Cow::Owned(composition)
}

/// Takes apart the tools of several texts among `tools` and in their
/// groups; what a group publishes of them it publishes of the new ones.
fn taken_apart(tools: &mut Vec<Tool>) -> HashMap<String, Vec<u32>> {
    let mut found = HashMap::new();
    for mut tool in std::mem::take(tools) {
        if tool.kind == SEVERAL {
            let numbers = numbers(&tool);
            found.insert(tool.name.clone(), numbers.clone());
            tools.extend(parts(tool, &numbers));
            continue;
        }
        if let Body::Group(group) = &mut tool.body {
            let inside = taken_apart(&mut group.tools);
            for published in &mut group.published {
                let Some(numbers) = inside.get(&published.tool) else {
                    continue;
                };
                let (own, input) = place(&published.input);
                if let Some(number) = own.filter(|number| numbers.contains(number)) {
                    published.tool = named(&published.tool, number);
                }
                published.input = input.to_owned();
            }
        }
        tools.push(tool);
    }
    found
}

/// The numbers of the texts `tool` states something of, in order.
fn numbers(tool: &Tool) -> Vec<u32> {
    let mut numbers: Vec<u32> = tool
        .inputs
        .iter()
        .filter_map(|input| place(&input.name).0)
        .collect();
    numbers.sort_unstable();
    numbers.dedup();
    numbers
}

/// Which text the input `name` is one of, and what a tool of its own calls
/// it: `Text2.Size` is the `Size` of the second.
fn place(name: &str) -> (Option<u32>, &str) {
    let own = name.strip_prefix("Text").and_then(|rest| {
        let (number, input) = rest.split_once('.')?;
        let number = number.parse().ok()?;
        (1..=MOST).contains(&number).then_some((number, input))
    });
    match own {
        Some((number, input)) => (Some(number), input),
        None => {
            let together = TOGETHER.iter().find(|(whole, _)| *whole == name);
            (None, together.map_or(name, |(_, input)| input))
        }
    }
}

/// What the tool of text `number` of the tool `name` is called.
fn named(name: &str, number: u32) -> String {
    format!("{name} Text{number}")
}

/// An input called `name` that nothing else is known of.
fn input(name: impl Into<String>) -> Input {
    Input {
        name: name.into(),
        value: None,
        link: None,
        expression: None,
        off: false,
    }
}

/// `tool` as a tool for each of its texts, which are `numbers`, the stack
/// of them, and what is done to all, under the name it had.
fn parts(tool: Tool, numbers: &[u32]) -> Vec<Tool> {
    let stack = format!("{} Texts", tool.name);
    let made = |name: String, kind: &str, inputs: Vec<Input>| Tool {
        name,
        kind: kind.to_owned(),
        off: false,
        instance_of: None,
        inputs,
        controls: Vec::new(),
        body: Body::Plain,
    };
    let from = |tool: String| Link {
        tool,
        output: "Output".to_owned(),
    };
    let mut texts: Vec<Tool> = numbers
        .iter()
        .map(|number| {
            let several = Input {
                value: Some(Value::Number(1.0)),
                ..input(OF_SEVERAL)
            };
            made(named(&tool.name, *number), "TextPlus", vec![several])
        })
        .collect();
    let mut stacked: Vec<Input> = numbers
        .iter()
        .map(|number| Input {
            link: Some(from(named(&tool.name, *number))),
            ..input(format!("Layer{number}.Foreground"))
        })
        .collect();
    let mut together = vec![Input {
        link: Some(from(stack.clone())),
        ..input("Input")
    }];
    let shared: Vec<bool> = (tool.inputs.iter())
        .map(|stated| {
            let whole = TOGETHER.iter().any(|(name, _)| *name == stated.name);
            let known = [ORDER].iter().chain(&DERIVED).chain(&MASK);
            place(&stated.name).0.is_none()
                && !whole
                && !known.into_iter().any(|name| *name == stated.name)
        })
        .collect();
    for (stated, shared) in tool.inputs.into_iter().zip(shared) {
        let (own, name) = place(&stated.name);
        let renamed = Input {
            name: name.to_owned(),
            ..stated.clone()
        };
        if let Some(at) = own.and_then(|own| numbers.iter().position(|n| *n == own)) {
            texts[at].inputs.push(renamed);
        } else if shared {
            // The size of the picture, and when it is there.
            for text in &mut texts {
                text.inputs.push(renamed.clone());
            }
        } else if stated.name == ORDER {
            // The first is in front, where a stack states its lowest first.
            if let Some(Value::Point(order)) = stated.value {
                stacked.push(Input {
                    value: Some(Value::Point(order.into_iter().rev().collect())),
                    ..input("LayerOrder")
                });
            }
        } else if !DERIVED.contains(&stated.name.as_str()) {
            together.push(renamed);
        }
    }
    let mut parts = texts;
    parts.push(made(stack, "MultiMerge", stacked));
    parts.push(Tool {
        off: tool.off,
        instance_of: tool.instance_of,
        controls: tool.controls,
        ..made(tool.name, "Transform", together)
    });
    parts
}

#[cfg(test)]
#[path = "../../tests/unit/nodes/texts.rs"]
mod tests;
