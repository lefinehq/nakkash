//! Unit tests for `src/nodes/graph.rs`: which tool a name means, and what an
//! input is wired to through groups and instances.

use pretty_assertions::assert_eq;

use super::*;
use crate::nodes::read;

/// A photo wired into a group whose inner tools share names with those
/// outside, and an instance of one of them.
const TOOLS: &str = r#"{ Tools = {
    Paint = Background { Inputs = { TopLeftRed = Input { Value = 0.25, }, } },
    Title = GroupOperator {
        Inputs = { Input1 = InstanceInput { SourceOp = "Inner", Source = "Again", } },
        Outputs = { Out = InstanceOutput { SourceOp = "Inner", Source = "Shown", } },
        Tools = {
            Paint = Background { Inputs = { TopLeftRed = Input { Value = 0.75, }, } },
            Inner = GroupOperator {
                Inputs = { Again = InstanceInput { SourceOp = "Move", Source = "Angle", } },
                Outputs = { Shown = InstanceOutput { SourceOp = "Move", Source = "Output", } },
                Tools = {
                    Move = Transform { Inputs = {
                        Angle = Input { SourceOp = "Turn", Source = "Value", },
                        Input = Input { SourceOp = "Paint", Source = "Output", },
                    } },
                    Turn = BezierSpline { KeyFrames = { [0] = { 0 }, [10] = { 90 } } },
                }
            },
        }
    },
    Copy = Background {
        SourceOp = "Paint",
        Inputs = { TopLeftBlue = Input { Value = 1, }, }
    },
    Over = Merge { Inputs = {
        Background = Input { SourceOp = "Gone", Source = "Output", },
        Foreground = Input { SourceOp = "Title", Source = "Out", },
    } },
} }"#;

/// Checks `check` on the graph of [`TOOLS`].
fn on(check: impl FnOnce(&Graph<'_>)) {
    let composition = read(TOOLS.as_bytes()).expect("reads");
    check(&Graph::new(&composition));
}

/// The tool at `path`, groups first.
fn at(graph: &Graph<'_>, path: &[&str]) -> Id {
    path.iter()
        .fold(None, |group, name| Some(graph.names[&(group, *name)]))
        .expect("a path")
}

fn red(graph: &Graph<'_>, id: Id) -> Option<f64> {
    match graph.source(id, "TopLeftRed") {
        Source::Value(Value::Number(red)) => Some(*red),
        _ => None,
    }
}

#[test]
fn a_name_means_the_nearest_tool_outwards() {
    on(|graph| {
        let inner = at(graph, &["Title", "Inner", "Move"]);
        let Source::Tool(port) = graph.source(inner, "Input") else {
            panic!("wired");
        };
        assert_eq!(port.tool, at(graph, &["Title", "Paint"]));
        assert_eq!(red(graph, port.tool), Some(0.75));
    });
}

#[test]
fn a_wire_to_a_group_ends_at_the_tool_that_gives_its_output() {
    on(|graph| {
        let over = at(graph, &["Over"]);
        let expected = Port {
            tool: at(graph, &["Title", "Inner", "Move"]),
            output: "Output".to_owned(),
        };
        assert_eq!(
            graph.source(over, "Foreground"),
            Source::Tool(expected.clone())
        );
        assert_eq!(graph.shown_by(at(graph, &["Title"])), Some(expected));
    });
}

#[test]
fn a_wire_to_a_tool_the_file_does_not_hold_says_which() {
    on(|graph| {
        let Source::Missing(link) = graph.source(at(graph, &["Over"]), "Background") else {
            panic!("missing");
        };
        assert_eq!(link.tool, "Gone");
        assert_eq!(graph.source(at(graph, &["Over"]), "Blend"), Source::Nothing);
    });
}

#[test]
fn an_instance_has_what_it_does_not_state_from_its_tool() {
    on(|graph| {
        let copy = at(graph, &["Copy"]);
        assert_eq!(red(graph, copy), Some(0.25));
        assert!(matches!(
            graph.source(copy, "TopLeftBlue"),
            Source::Value(Value::Number(1.0))
        ));
    });
}

#[test]
fn a_published_input_stands_for_the_innermost() {
    on(|graph| {
        let title = at(graph, &["Title"]);
        let inner = at(graph, &["Title", "Inner", "Move"]);
        assert_eq!(
            graph.behind(title, "Inner", "Again"),
            Some((inner, "Angle".to_owned()))
        );
        assert_eq!(graph.behind(title, "Nobody", "Again"), None);
        assert!(graph.publishes(inner, "Angle"));
        assert!(!graph.publishes(inner, "Size"));
        assert!(matches!(graph.source(inner, "Angle"), Source::Keys(keys) if keys.len() == 2));
    });
}

#[test]
fn what_nothing_uses_is_left() {
    on(|graph| {
        let used = graph.used();
        let left: Vec<&str> = graph
            .ids()
            .filter(|id| !used.contains(id))
            .map(|id| graph.tool(id).name.as_str())
            .collect();
        assert_eq!(left, ["Paint", "Inner", "Copy", "Over"]);
    });
}

#[test]
fn groups_and_instances_in_a_circle_end() {
    let composition = read(
        br#"{ Tools = {
            A = Merge { SourceOp = "B" },
            B = Merge { SourceOp = "A" },
            G = GroupOperator {
                Outputs = { Out = InstanceOutput { SourceOp = "G", Source = "Out", } },
                Tools = { X = Merge { } }
            },
        } }"#,
    )
    .expect("reads");
    let graph = Graph::new(&composition);
    assert_eq!(graph.source(at(&graph, &["A"]), "Input"), Source::Nothing);
    assert_eq!(graph.shown_by(at(&graph, &["G"])), None);
}
