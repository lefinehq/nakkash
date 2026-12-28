use super::*;
use crate::nodes::read;

const FILE: &str = r#"Composition { Tools = ordered() {
    All = GroupOperator {
        Inputs = ordered() {
            Words = InstanceInput { SourceOp = "T", Source = "Text2.StyledText" },
            Large = InstanceInput { SourceOp = "T", Source = "GlobalSize" },
        },
        Outputs = { Out = InstanceOutput { SourceOp = "T", Source = "Output" } },
        Tools = ordered() {
            T = MultiText { Inputs = {
                Width = Input { Value = 100 },
                TextOrder = Input { Value = ScriptVal { { [0] = 2, 1 } } },
                GlobalSize = Input { Value = 0.5 },
                ["Text1.StyledText"] = Input { Value = "one" },
                ["Text2.StyledText"] = Input { Value = "two" },
            } },
        },
    },
} }"#;

#[test]
fn each_text_becomes_a_tool_and_keeps_what_was_published_of_it() {
    let composition = read(FILE.as_bytes()).unwrap();
    let apart = apart(&composition);
    let tools: Vec<(&str, &str)> = apart
        .all_tools()
        .map(|tool| (tool.name.as_str(), tool.kind.as_str()))
        .collect();
    assert_eq!(
        tools,
        [
            ("All", "GroupOperator"),
            ("T Text1", "TextPlus"),
            ("T Text2", "TextPlus"),
            ("T Texts", "MultiMerge"),
            ("T", "Transform"),
        ]
    );
    let Body::Group(group) = &apart.tools[0].body else {
        panic!("a group");
    };
    let published: Vec<(&str, &str)> = group
        .published
        .iter()
        .map(|published| (published.tool.as_str(), published.input.as_str()))
        .collect();
    assert_eq!(published, [("T Text2", "StyledText"), ("T", "Size")]);
    let value = |tool: usize, name: &str| group.tools[tool].input(name).unwrap().value.clone();
    assert_eq!(value(0, "Width"), Some(Value::Number(100.0)));
    assert_eq!(value(1, "StyledText"), Some(Value::Text("two".into())));
    assert_eq!(value(2, "LayerOrder"), Some(Value::Point(vec![1.0, 2.0])));
    assert_eq!(value(3, "Size"), Some(Value::Number(0.5)));
}

#[test]
fn a_composition_without_several_texts_in_a_tool_is_left_alone() {
    let composition = read(b"Composition { Tools = { T = TextPlus { } } }").unwrap();
    assert!(matches!(apart(&composition), Cow::Borrowed(_)));
}
