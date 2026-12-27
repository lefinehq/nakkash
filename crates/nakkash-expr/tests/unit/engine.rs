//! Unit tests for `src/engine.rs`: the corpus's idioms over a small host.

use std::collections::HashMap;
use std::rc::Rc;

use pretty_assertions::assert_eq;

use super::*;

/// A node of the test host.
#[derive(Default)]
struct TestNode {
    kind: Option<NodeKind>,
    name: String,
    up: Option<NodeId>,
    children: Vec<NodeId>,
    attributes: HashMap<&'static str, Val>,
    keys: Vec<(f64, Val)>,
    value: Option<Val>,
    /// Holds an expression not baked yet.
    pending: bool,
    /// A layer's parent.
    parent: Option<NodeId>,
    /// A layer's source composition.
    source: Option<NodeId>,
}

/// A project: comp "Main" (30 fps), layers "CONTROLS" and "Title", and
/// the rig of [`rig`].
struct TestHost {
    nodes: Vec<TestNode>,
    /// Seeds other than the node's id.
    seeds: HashMap<NodeId, u64>,
}

impl TestHost {
    fn add(&mut self, up: Option<NodeId>, kind: NodeKind, name: &str) -> NodeId {
        let id = self.nodes.len() as NodeId;
        self.nodes.push(TestNode {
            kind: Some(kind),
            name: name.into(),
            up,
            ..TestNode::default()
        });
        if let Some(up) = up {
            self.nodes[up as usize].children.push(id);
        }
        id
    }

    fn property(&mut self, up: NodeId, name: &str, value: Val) -> NodeId {
        let id = self.add(Some(up), NodeKind::Property, name);
        self.nodes[id as usize].value = Some(value);
        id
    }

    fn keyed(&mut self, up: NodeId, name: &str, keys: Vec<(f64, Val)>) -> NodeId {
        let id = self.add(Some(up), NodeKind::Property, name);
        self.nodes[id as usize].keys = keys;
        id
    }
}

/// Node ids of the test project.
struct Ids {
    position: NodeId,
    opacity: NodeId,
    rotation: NodeId,
    text: NodeId,
}

fn v2(x: f64, y: f64) -> Val {
    Val::Vector(vec![x, y])
}

fn project() -> (Rc<TestHost>, Ids) {
    let mut h = TestHost {
        nodes: Vec::new(),
        seeds: HashMap::new(),
    };
    let project = h.add(None, NodeKind::Project, "project");
    let main = h.add(Some(project), NodeKind::Comp, "Main");
    for (k, v) in [
        ("width", 1920.0),
        ("height", 1080.0),
        ("frameDuration", 1.0 / 30.0),
        ("duration", 10.0),
        ("numLayers", 2.0),
    ] {
        h.nodes[main as usize].attributes.insert(k, Val::Number(v));
    }
    let controls = h.add(Some(main), NodeKind::Layer, "CONTROLS");
    h.nodes[controls as usize]
        .attributes
        .insert("index", Val::Number(1.0));
    let effects = h.add(Some(controls), NodeKind::Group, "ADBE Effect Parade");
    let colour = h.add(Some(effects), NodeKind::Group, "Color_01");
    h.property(
        colour,
        "ADBE Color Control-0001",
        Val::Vector(vec![0.0, 0.0, 0.0, 1.0]),
    );
    let check = h.add(Some(effects), NodeKind::Group, "Shadows ON/OFF");
    h.property(check, "ADBE Checkbox Control-0001", Val::Number(1.0));
    let title = h.add(Some(main), NodeKind::Layer, "Title");
    h.nodes[title as usize].source = Some(main);
    h.nodes[title as usize]
        .attributes
        .insert("index", Val::Number(2.0));
    h.nodes[title as usize]
        .attributes
        .insert("inPoint", Val::Number(0.0));
    let transform = h.add(Some(title), NodeKind::Group, "ADBE Transform Group");
    let position = h.keyed(
        transform,
        "ADBE Position",
        vec![
            (0.0, v2(0.0, 0.0)),
            (1.0, v2(500.0, 300.0)),
            (2.0, v2(800.0, 300.0)),
        ],
    );
    let opacity = h.keyed(
        transform,
        "ADBE Opacity",
        vec![(0.0, Val::Number(0.0)), (1.0, Val::Number(100.0))],
    );
    let rotation = h.property(transform, "ADBE Rotate Z", Val::Number(0.0));
    h.nodes[rotation as usize].pending = true;
    h.keyed(
        transform,
        "ADBE Scale",
        vec![(0.0, v2(0.0, 0.0)), (1.0, v2(100.0, 100.0))],
    );
    rig(&mut h, main);
    let words = h.add(Some(title), NodeKind::Group, "ADBE Text Properties");
    let text = h.property(
        words,
        "ADBE Text Document",
        Val::Text("Awesome creative assets".into()),
    );
    (
        Rc::new(h),
        Ids {
            position,
            opacity,
            rotation,
            text,
        },
    )
}

/// Layers in `main` whose spaces nest, as a connector line's do: "Rig" at
/// [100, 50], turned 90° and scaled 200 %; "Card" under it at [20, 0],
/// its anchor [10, 10], scaled 50 %; "Line" under it as it is, with a
/// path; and "Deep", a 3D layer.
fn rig(h: &mut TestHost, main: NodeId) {
    let layer = |h: &mut TestHost, name: &str, parent: Option<NodeId>, props: &[(&str, Val)]| {
        let id = h.add(Some(main), NodeKind::Layer, name);
        h.nodes[id as usize].parent = parent;
        let transform = h.add(Some(id), NodeKind::Group, "ADBE Transform Group");
        for (name, value) in props {
            h.property(transform, name, value.clone());
        }
        id
    };
    let rig = layer(
        h,
        "Rig",
        None,
        &[
            ("ADBE Position", v2(100.0, 50.0)),
            ("ADBE Scale", v2(200.0, 200.0)),
            ("ADBE Rotate Z", Val::Number(90.0)),
        ],
    );
    layer(
        h,
        "Card",
        Some(rig),
        &[
            ("ADBE Anchor Point", v2(10.0, 10.0)),
            ("ADBE Position", v2(20.0, 0.0)),
            ("ADBE Scale", v2(50.0, 50.0)),
        ],
    );
    let line = layer(h, "Line", Some(rig), &[]);
    let contents = h.add(Some(line), NodeKind::Group, "ADBE Root Vectors Group");
    h.property(contents, "ADBE Vector Shape", Val::Path(Box::new(wedge())));
    layer(
        h,
        "Deep",
        None,
        &[("ADBE Anchor Point", Val::Vector(vec![0.0, 0.0, 0.0]))],
    );
}

/// The language's attribute names, as the test host knows them.
fn attribute(name: &str) -> Option<&'static str> {
    Some(match name {
        "transform" => "ADBE Transform Group",
        "effect" => "ADBE Effect Parade",
        "position" => "ADBE Position",
        "opacity" => "ADBE Opacity",
        "rotation" => "ADBE Rotate Z",
        "scale" => "ADBE Scale",
        "anchorPoint" => "ADBE Anchor Point",
        "content" => "ADBE Root Vectors Group",
        "text" => "ADBE Text Properties",
        "sourceText" => "ADBE Text Document",
        _ => return None,
    })
}

impl Host for TestHost {
    fn project(&self) -> NodeId {
        0
    }
    fn seed(&self, node: NodeId) -> u64 {
        self.seeds.get(&node).copied().unwrap_or(u64::from(node))
    }
    fn kind(&self, node: NodeId) -> NodeKind {
        self.nodes[node as usize].kind.unwrap()
    }
    fn up(&self, node: NodeId) -> Option<NodeId> {
        self.nodes[node as usize].up
    }
    fn child(&self, node: NodeId, select: Select<'_>) -> Option<NodeId> {
        let children = &self.nodes[node as usize].children;
        let named = |name: &str| {
            children
                .iter()
                .copied()
                .find(|&c| self.nodes[c as usize].name == name)
        };
        match select {
            Select::Index(i) => children.get(usize::try_from(i - 1).ok()?).copied(),
            Select::Name(name) => named(name),
            Select::Attribute(name) => match (self.kind(node), attribute(name)) {
                (_, Some(match_name)) if named(match_name).is_some() => named(match_name),
                (NodeKind::Layer, Some(match_name)) => {
                    let transform = named("ADBE Transform Group")?;
                    let props = &self.nodes[transform as usize].children;
                    props
                        .iter()
                        .copied()
                        .find(|&c| self.nodes[c as usize].name == match_name)
                }
                _ => None,
            },
        }
    }
    fn link(&self, node: NodeId, name: &str) -> Option<NodeId> {
        match name {
            "parent" => self.nodes[node as usize].parent,
            "source" => self.nodes[node as usize].source,
            _ => None,
        }
    }
    fn attribute(&self, node: NodeId, name: &str) -> Option<Val> {
        let n = &self.nodes[node as usize];
        match name {
            "name" if n.kind != Some(NodeKind::Project) => Some(Val::Text(n.name.clone())),
            _ => n.attributes.get(name).cloned(),
        }
    }
    fn value_at(&self, node: NodeId, time: f64, own: bool) -> std::result::Result<Val, Missing> {
        let n = &self.nodes[node as usize];
        if n.pending && !own {
            return Err(Missing::Pending(node));
        }
        if let Some(v) = &n.value {
            return Ok(v.clone());
        }
        let keys = &n.keys;
        let lerp = |a: &Val, b: &Val, u: f64| match (a, b) {
            (Val::Number(a), Val::Number(b)) => Val::Number(a + (b - a) * u),
            (Val::Vector(a), Val::Vector(b)) => {
                Val::Vector(a.iter().zip(b).map(|(a, b)| a + (b - a) * u).collect())
            }
            _ => a.clone(),
        };
        if time <= keys[0].0 {
            return Ok(keys[0].1.clone());
        }
        for w in keys.windows(2) {
            if time <= w[1].0 {
                return Ok(lerp(&w[0].1, &w[1].1, (time - w[0].0) / (w[1].0 - w[0].0)));
            }
        }
        Ok(keys.last().unwrap().1.clone())
    }
    fn constant(&self, node: NodeId, own: bool) -> bool {
        let n = &self.nodes[node as usize];
        n.value.is_some() && (own || !n.pending)
    }
    fn key_count(&self, node: NodeId) -> usize {
        self.nodes[node as usize].keys.len()
    }
    /// CONTROLS is not measured yet; Title covers `[time, extents, 30, 40]`.
    fn rect_at(
        &self,
        layer: NodeId,
        time: f64,
        extents: bool,
    ) -> std::result::Result<[f64; 4], Missing> {
        match self.nodes[layer as usize].name.as_str() {
            "CONTROLS" => Err(Missing::Unmeasured),
            _ => Ok([time, f64::from(u8::from(extents)), 30.0, 40.0]),
        }
    }
    fn key(&self, node: NodeId, n: usize) -> Option<(f64, Val)> {
        self.nodes[node as usize]
            .keys
            .get(n.checked_sub(1)?)
            .cloned()
    }
}

fn engine(dialect: Dialect) -> (Engine, Ids) {
    let (host, ids) = project();
    (Engine::new(host, dialect, Limits::default()).unwrap(), ids)
}

fn eval(source: &str, this: NodeId, time: f64) -> std::result::Result<Run, Failure> {
    eval_in(Dialect::Modern, source, this, time)
}

fn eval_in(
    dialect: Dialect,
    source: &str,
    this: NodeId,
    time: f64,
) -> std::result::Result<Run, Failure> {
    let (mut engine, _) = engine(dialect);
    let compiled = engine.compile(source, dialect).unwrap();
    engine.run(compiled.program, this, time)
}

fn ids() -> Ids {
    project().1
}

fn value(run: std::result::Result<Run, Failure>) -> Val {
    run.unwrap().value
}

#[test]
fn a_control_link_reads_the_control() {
    let source = r#"thisComp.layer("CONTROLS").effect("Color_01")("ADBE Color Control-0001")"#;
    assert_eq!(
        value(eval(source, ids().opacity, 0.5)),
        Val::Vector(vec![0.0, 0.0, 0.0, 1.0])
    );
}

#[test]
fn arrays_add_as_the_language_says() {
    let p = ids().position;
    assert_eq!(value(eval("value + [10, 1]", p, 1.0)), v2(510.0, 301.0));
    assert_eq!(value(eval("value + 10", p, 1.0)), v2(510.0, 300.0));
    assert_eq!(value(eval("value * 2", p, 1.0)), v2(1000.0, 600.0));
    assert_eq!(value(eval("[1, 2] - [1]", p, 1.0)), v2(0.0, 2.0));
    assert_eq!(value(eval("'a' + 1", p, 1.0)), Val::Text("a1".into()));
    assert_eq!(
        value(eval(
            "thisComp.layer(\"Title\").transform.scale + [1, 1]",
            p,
            0.5
        )),
        v2(51.0, 51.0)
    );
}

#[test]
fn the_corpus_easing_script_eases_out() {
    let source = include_str!("easing-script.js");
    let p = ids().position;
    // Between the first two keys, out-expo from 0 to 500 (and 0 to 300) over 1 s.
    let expected =
        |t: f64, from: f64, by: f64| by * 1.000_976 * (1.0 - 2f64.powf(-10.0 * t)) + from;
    match value(eval(source, p, 0.25)) {
        Val::Vector(v) => {
            assert!((v[0] - expected(0.25, 0.0, 500.0)).abs() < 1e-9, "{v:?}");
            assert!((v[1] - expected(0.25, 0.0, 300.0)).abs() < 1e-9, "{v:?}");
        }
        other => panic!("{other:?}"),
    }
    // On a key, the key's value.
    assert_eq!(value(eval(source, p, 2.0)), v2(800.0, 300.0));
}

#[test]
fn a_bounce_after_the_last_key_settles() {
    let source =
        "n = 0; if (numKeys > 0) { n = nearestKey(time).index; if (key(n).time > time) n--; }
        t = n == 0 ? 0 : time - key(n).time;
        if (n > 0 && t < 1) { v = velocityAtTime(key(n).time - thisComp.frameDuration / 10);
          value + v * 0.05 * Math.sin(3 * t * 2 * Math.PI) / Math.exp(4 * t); } else value";
    let o = ids().opacity;
    let after = |t: f64| match value(eval(source, o, t)) {
        Val::Number(n) => n,
        other => panic!("{other:?}"),
    };
    assert!(after(1.05) > 100.0, "it overshoots");
    assert!((after(1.99) - 100.0).abs() < 0.5, "and settles");
    assert_eq!(after(0.5), 50.0);
}

#[test]
fn loops_repeat_the_keys() {
    let o = ids().opacity;
    let at = |s: &str, t: f64| match value(eval(s, o, t)) {
        Val::Number(n) => n,
        other => panic!("{other:?}"),
    };
    assert!((at("loopOut()", 1.25) - 25.0).abs() < 1e-9);
    assert!((at("loopOut('pingpong')", 1.25) - 75.0).abs() < 1e-9);
    assert!((at("loopOut('offset')", 1.25) - 125.0).abs() < 1e-9);
    assert!((at("loopOut('continue')", 1.5) - 150.0).abs() < 1e-3);
    assert!((at("loopIn()", -0.25) - 75.0).abs() < 1e-9);
    assert_eq!(at("loopOut()", 0.5), 50.0);
}

#[test]
fn a_legacy_else_on_one_line_runs() {
    let source = "x = thisComp.layer(\"CONTROLS\").effect(\"Shadows ON/OFF\")(\"ADBE Checkbox Control-0001\");\nif (x == 1) 100 else 0";
    assert_eq!(
        value(eval_in(Dialect::Legacy, source, ids().opacity, 0.0)),
        Val::Number(100.0)
    );
}

#[test]
fn legacy_aliases_exist_only_for_legacy_projects() {
    let o = ids().opacity;
    assert_eq!(
        value(eval_in(Dialect::Legacy, "this_comp.width", o, 0.0)),
        Val::Number(1920.0)
    );
    assert!(matches!(
        eval("this_comp.width", o, 0.0),
        Err(Failure::Error(_))
    ));
}

#[test]
fn nothing_a_run_sets_survives_it() {
    let (mut engine, ids) = engine(Dialect::Modern);
    let program = engine
        .compile("if (time > 1) { z = 5; position = 3; } typeof z == 'undefined' ? position[0] : z + position", Dialect::Modern)
        .unwrap()
        .program;
    let at = |e: &mut Engine, t: f64| e.run(program, ids.opacity, t).unwrap().value;
    assert_eq!(at(&mut engine, 2.0), Val::Number(8.0));
    assert_eq!(at(&mut engine, 0.5), Val::Number(250.0));
}

#[test]
fn reading_an_unbaked_expression_waits_for_it_even_in_a_try() {
    let r = ids().rotation;
    let o = ids().opacity;
    assert_eq!(
        eval("thisComp.layer('Title').transform.rotation + 1", o, 0.0),
        Err(Failure::Pending(r))
    );
    assert_eq!(
        eval(
            "try { thisComp.layer('Title').transform.rotation } catch (e) { 7 }",
            o,
            0.0
        ),
        Err(Failure::Pending(r))
    );
    // Its own value is the one under its expression.
    assert_eq!(value(eval("value + 1", r, 0.0)), Val::Number(1.0));
}

#[test]
fn runs_are_deterministic_and_sandboxed() {
    let o = ids().opacity;
    assert_eq!(
        value(eval("typeof Date", o, 0.0)),
        Val::Text("undefined".into())
    );
    assert_eq!(
        value(eval("Math.sin(1)", o, 0.0)),
        Val::Number(libm::sin(1.0))
    );
    assert!(matches!(
        eval("while (true) {}", o, 0.0),
        Err(Failure::Error(_))
    ));
    let wiggled = eval("wiggle(2, 30)", ids().position, 0.7).unwrap();
    assert!(wiggled.approximate);
    assert_eq!(eval("wiggle(2, 30)", ids().position, 0.7).unwrap(), wiggled);
    assert!(!eval("value", o, 0.7).unwrap().approximate);
    assert_eq!(eval("random()", o, 0.3), eval("Math.random()", o, 0.3));
}

/// Runs `source` on the position, whose seed is `seed` where given.
fn eval_seeded(source: &str, seed: Option<u64>) -> Run {
    let (host, ids) = project();
    let mut host = Rc::try_unwrap(host).ok().unwrap();
    if let Some(seed) = seed {
        host.seeds.insert(ids.position, seed);
    }
    let mut engine = Engine::new(Rc::new(host), Dialect::Modern, Limits::default()).unwrap();
    let compiled = engine.compile(source, Dialect::Modern).unwrap();
    engine.run(compiled.program, ids.position, 0.7).unwrap()
}

#[test]
fn random_numbers_and_noise_follow_the_hosts_seed_not_the_node_id() {
    let position = u64::from(ids().position);
    for source in ["wiggle(2, 30)", "random()", "seedRandom(3, true); random()"] {
        let by_id = eval_seeded(source, None);
        assert_eq!(eval_seeded(source, Some(position)), by_id, "{source}");
        assert_ne!(eval_seeded(source, Some(position + 40)), by_id, "{source}");
    }
}

#[test]
fn posterize_time_holds_values_between_steps() {
    let o = ids().opacity;
    assert_eq!(
        value(eval("posterizeTime(4); value", o, 0.6)),
        Val::Number(50.0)
    );
}

#[test]
fn a_layer_has_its_name_and_index() {
    let o = ids().opacity;
    assert_eq!(
        value(eval("thisLayer.name", o, 0.0)),
        Val::Text("Title".into())
    );
    assert_eq!(
        value(eval("thisComp.layer(1).name + index", o, 0.0)),
        Val::Text("CONTROLS2".into())
    );
    assert_eq!(value(eval("position[1]", o, 1.0)), Val::Number(300.0));
    assert_eq!(
        value(eval("thisProperty.propertyGroup(1).name", o, 0.0)),
        Val::Text("ADBE Transform Group".into())
    );
}

#[test]
fn a_value_that_is_not_one_is_an_error() {
    assert!(matches!(
        eval("undefined", ids().opacity, 0.0),
        Err(Failure::Error(_))
    ));
    assert!(matches!(
        eval("throw new Error('x')", ids().opacity, 0.0),
        Err(Failure::Error(_))
    ));
}

/// A call that finds no function names what it called, as written, even
/// on a later line and with arithmetic rewritten before it.
#[rstest::rstest]
#[case::a_layer_method(
    "var a = 1;\nvar b = a + 2;\nthisComp.layer(\"Title\").sampleImage([0, 0])",
    "thisComp.layer(\"Title\").sampleImage"
)]
#[case::a_bare_name("var f = 3;\nf(1)", "f")]
#[case::inside_a_function("function g(h) {\n  return h(2);\n}\ng(5)", "h")]
fn a_call_that_finds_no_function_names_the_callee(#[case] source: &str, #[case] callee: &str) {
    let Err(Failure::Error(error)) = eval(source, ids().opacity, 0.0) else {
        panic!("{source} should fail");
    };
    assert!(
        error.contains(&format!("`{callee}` is not a callable function")),
        "{error}"
    );
}

/// The node of the path on the rig's "Line".
fn line_path() -> NodeId {
    let (host, _) = project();
    (0..host.nodes.len() as NodeId)
        .find(|&n| host.nodes[n as usize].name == "ADBE Vector Shape")
        .unwrap()
}

/// The path on the rig's "Line": three points, its first with tangents.
fn wedge() -> Shape {
    Shape {
        points: vec![[0.0, 0.0], [30.0, 0.0], [30.0, 40.0]],
        in_tangents: vec![[-5.0, 2.0], [0.0, 0.0], [0.0, 0.0]],
        out_tangents: vec![[5.0, -2.0], [0.0, 0.0], [0.0, 0.0]],
        closed: true,
    }
}

/// `value`'s numbers, rounded to a millionth, so a turn's rounding goes.
fn rounded(value: Val) -> Vec<f64> {
    let Val::Vector(v) = value else {
        panic!("{value:?} is not a vector");
    };
    v.iter().map(|n| (n * 1e6).round() / 1e6 + 0.0).collect()
}

/// A point moves through every layer it is under, and back: Card's anchor
/// lands at Rig's place for it, and Line, under Rig too, reads it in its
/// own space.
#[rstest::rstest]
#[case::to_comp("thisComp.layer(\"Card\").toComp([10, 10])", &[100.0, 90.0])]
#[case::its_anchor("var c = thisComp.layer(\"Card\"); c.toComp(c.transform.anchorPoint)", &[100.0, 90.0])]
#[case::from_comp("fromComp([100, 90])", &[20.0, 0.0])]
#[case::round_trip("fromComp(thisComp.layer(\"Card\").toComp([3, 4]))", &[16.5, -3.0])]
#[case::to_world("thisComp.layer(\"Card\").toWorld([10, 10, 0])", &[100.0, 90.0, 0.0])]
#[case::a_direction("thisComp.layer(\"Card\").toCompVec([10, 0])", &[0.0, 10.0])]
#[case::a_3d_layer_in_the_world("thisComp.layer(\"Deep\").toWorld([1, 2, 3])", &[1.0, 2.0, 3.0])]
fn layer_space_follows_the_parents(#[case] source: &str, #[case] expected: &[f64]) {
    assert_eq!(rounded(value(eval(source, line_path(), 0.0))), expected);
}

#[test]
fn a_3d_layer_in_its_comp_cannot_be_known() {
    assert!(matches!(
        eval("thisComp.layer(\"Deep\").toComp([0, 0, 0])", line_path(), 0.0),
        Err(Failure::Unknown(what)) if what.contains("camera")
    ));
}

/// The connector line's expression: a path through two layers' places
/// in the line's own space, with a corner between them.
#[test]
fn create_path_gives_a_path() {
    let source = "var p1 = thisLayer.fromComp(thisComp.layer(\"Card\").toComp([10, 10]));\n\
                  var p2 = thisLayer.fromComp([120, 50]);\n\
                  createPath([p1, [p1[0], p2[1]], p2], inTangents = [], outTangents = [[1, 2]], isClosed = false)";
    let Val::Path(shape) = value(eval(source, line_path(), 0.0)) else {
        panic!("not a path");
    };
    let round = |p: &[[f64; 2]]| -> Vec<[f64; 2]> {
        p.iter()
            .map(|q| q.map(|n| (n * 1e6).round() / 1e6 + 0.0))
            .collect()
    };
    assert_eq!(
        round(&shape.points),
        vec![[20.0, 0.0], [20.0, -10.0], [0.0, -10.0]]
    );
    assert_eq!(shape.in_tangents, vec![[0.0, 0.0]; 3]);
    assert_eq!(shape.out_tangents, vec![[1.0, 2.0], [0.0, 0.0], [0.0, 0.0]]);
    assert!(!shape.closed);
    let Val::Path(square) = value(eval("createPath()", line_path(), 0.0)) else {
        panic!("not a path");
    };
    assert_eq!(square.points.len(), 4);
    assert!(square.closed);
}

/// A path is read whole, made anew from its parts, and at a time.
#[rstest::rstest]
#[case::whole("value")]
#[case::the_property("thisProperty")]
#[case::at_a_time("thisProperty.valueAtTime(0)")]
#[case::from_its_parts(
    "createPath(thisProperty.points(), value.inTangents(), thisProperty.outTangents(0), value.isClosed())"
)]
#[case::one_made(
    "var made = createPath(value.points(), value.inTangents(), value.outTangents()); createPath(made.points(), made.inTangents(), made.outTangents())"
)]
fn a_path_is_read(#[case] source: &str) {
    assert_eq!(
        value(eval(source, line_path(), 0.0)),
        Val::Path(Box::new(wedge()))
    );
}

/// Along a square of 100 px: by its length, turning at each corner, and
/// held at the ends of what is open.
#[rstest::rstest]
#[case::a_side("createPath().pointOnPath(0.125)", &[50.0, 0.0])]
#[case::a_corner_on("createPath().pointOnPath(0.375)", &[100.0, 50.0])]
#[case::half("createPath().pointOnPath()", &[100.0, 100.0])]
#[case::closed("createPath().pointOnPath(1)", &[0.0, 0.0])]
#[case::way("createPath().tangentOnPath(0.375)", &[0.0, 1.0])]
#[case::across("createPath().normalOnPath(0.375)", &[-1.0, 0.0])]
#[case::open("createPath([[0, 0], [30, 40]], [], [], false).pointOnPath(2)", &[30.0, 40.0])]
#[case::no_length("createPath([[7, 8]], [], [], false).pointOnPath(0.3)", &[7.0, 8.0])]
#[case::a_property("thisProperty.pointOnPath(1, 0)", &[0.0, 0.0])]
fn a_path_is_followed_by_its_length(#[case] source: &str, #[case] expected: &[f64]) {
    assert_eq!(rounded(value(eval(source, line_path(), 0.0))), expected);
}

#[test]
fn a_point_of_a_path_places_a_layer() {
    let source = "thisProperty.points()[2]";
    assert_eq!(
        value(eval(source, line_path(), 0.0)),
        Val::Vector(vec![30.0, 40.0])
    );
}

#[test]
fn an_encoded_script_is_reported() {
    let (mut engine, _) = engine(Dialect::Legacy);
    let error = engine
        .compile("eval(\"@JSXBIN@ES@2.1@MyBn0\")", Dialect::Legacy)
        .unwrap_err();
    assert!(error.message.contains("encoded"), "{}", error.message);
}

#[test]
fn a_run_knows_whether_it_gives_one_value_at_every_time() {
    let Ids {
        opacity, rotation, ..
    } = ids();
    let cases = [
        // What it reads never changes.
        ("value * 2", rotation, true),
        (
            r#"thisComp.layer("CONTROLS").effect("Shadows ON/OFF")(1) * 100"#,
            rotation,
            true,
        ),
        ("thisLayer.inPoint + thisComp.frameDuration", opacity, true),
        ("loopOut() + smooth()", rotation, true),
        ("posterizeTime(4); value", rotation, true),
        ("seedRandom(3, true); random(10)", rotation, true),
        // A keyed value read at a time of its own never changes either.
        ("valueAtTime(0.5) + key(1).value", opacity, true),
        // What it reads changes with time.
        ("time", rotation, false),
        ("delete time; time", rotation, false),
        ("var time = 2; time", rotation, false),
        ("value + time * 0", rotation, false),
        ("timeToFrames()", rotation, false),
        ("value", opacity, false),
        ("velocity", opacity, false),
        ("loopOut()", opacity, false),
        ("posterizeTime(4); value", opacity, false),
        (
            r#"thisComp.layer("Title").transform.scale[0]"#,
            rotation,
            false,
        ),
        ("random()", rotation, false),
        ("seedRandom(3, false); random(10)", rotation, false),
        ("wiggle(2, 10)", rotation, false),
        ("sourceRectAtTime === undefined ? 0 : 1", rotation, true),
    ];
    for (source, this, constant) in cases {
        let run = eval(source, this, 0.6).unwrap_or_else(|f| panic!("{source}: {f:?}"));
        assert_eq!(run.constant, constant, "{source}");
    }
}

#[test]
fn a_run_that_waits_is_not_taken_as_constant() {
    let o = ids().opacity;
    let source = "try { thisLayer.transform.rotation } catch (e) { 1 }";
    assert_eq!(eval(source, o, 0.0), Err(Failure::Pending(ids().rotation)));
}

#[test]
fn an_expression_selector_reads_its_part() {
    let (mut engine, ids) = engine(Dialect::Modern);
    let source = "[selectorValue[0] * textIndex / textTotal, 0, 0]";
    let compiled = engine.compile(source, Dialect::Modern).unwrap();
    engine.set_part(Some((3, 4)));
    let run = engine.run(compiled.program, ids.position, 0.0).unwrap();
    assert_eq!(run.value, Val::Vector(vec![75.0, 0.0, 0.0]));
    assert!(run.constant);
}

#[test]
fn outside_an_expression_selector_a_part_cannot_be_known() {
    let (mut engine, ids) = engine(Dialect::Modern);
    let compiled = engine.compile("textIndex", Dialect::Modern).unwrap();
    engine.set_part(None);
    let failure = engine.run(compiled.program, ids.position, 0.0);
    assert!(
        matches!(&failure, Err(Failure::Unknown(what)) if what.contains("expression selector")),
        "{failure:?}"
    );
}

#[test]
fn a_layer_rectangle_reads_its_time_and_extents() {
    let ids = ids();
    // As a method of a layer and as the bare function of the layer the
    // expression is on, at the run's time by default.
    let run = |source: &str| value(eval(source, ids.rotation, 0.25));
    assert_eq!(
        run(
            r#"var r = thisComp.layer("Title").sourceRectAtTime(2, true); [r.left, r.top, r.width, r.height]"#
        ),
        Val::Vector(vec![2.0, 1.0, 30.0, 40.0])
    );
    assert_eq!(
        run("var r = sourceRectAtTime(); [r.left, r.top]"),
        Val::Vector(vec![0.25, 0.0])
    );
    assert_eq!(run("sourceRectAtTime(1, false).top"), Val::Number(0.0));
    assert!(matches!(
        eval(
            r#"thisComp.layer("CONTROLS").sourceRectAtTime().width"#,
            ids.rotation,
            0.0
        ),
        Err(Failure::Unmeasured)
    ));
}

/// `substr` as ECMA-262 Annex B.2.2.1 gives it, which both of the
/// original's engines have and the embedded one lacks.
#[test]
fn substr_follows_annex_b() {
    let o = ids().opacity;
    let text = |source: &str| match value(eval(source, o, 0.0)) {
        Val::Text(t) => t,
        other => panic!("{source}: not text: {other:?}"),
    };
    for (source, want) in [
        ("'abcdef'.substr(2, 3)", "cde"),
        // A negative start counts from the end, and stops at the start.
        ("'abcdef'.substr(-2)", "ef"),
        ("'abcdef'.substr(-10, 2)", "ab"),
        ("'abcdef'.substr(-Infinity, 2)", "ab"),
        // A start past the end gives nothing.
        ("'abcdef'.substr(10)", ""),
        ("'abcdef'.substr(Infinity)", ""),
        // NaN is 0, fractions are cut toward 0, strings are numbers.
        ("'abcdef'.substr(NaN, 2)", "ab"),
        ("'abcdef'.substr(1.9, 2.9)", "bc"),
        ("'abcdef'.substr(-1.9)", "f"),
        ("'abcdef'.substr('1', '2')", "bc"),
        // A length left out or undefined runs to the end; any other is
        // clamped between 0 and the length.
        ("'abcdef'.substr(2)", "cdef"),
        ("'abcdef'.substr(2, undefined)", "cdef"),
        ("'abcdef'.substr(2, NaN)", ""),
        ("'abcdef'.substr(2, -1)", ""),
        ("'abcdef'.substr(0, Infinity)", "abcdef"),
        ("'abcdef'.substr(4, 10)", "ef"),
        ("'abcdef'.substr()", "abcdef"),
        ("''.substr(0, 1)", ""),
        // Any value is a string first.
        ("String.prototype.substr.call(12345, 1, 2)", "23"),
        // It counts code units, as every string method does.
        ("String('\\uD83D\\uDE00x'.substr(1).length)", "2"),
        // A built-in method: two arguments, not enumerated.
        ("String(String.prototype.substr.length)", "2"),
        (
            "var k = []; for (var p in 'ab') k.push(p); k.join(',')",
            "0,1",
        ),
    ] {
        assert_eq!(text(source), want, "{source}");
    }
    for source in [
        "String.prototype.substr.call(null, 0)",
        "String.prototype.substr.call(undefined, 0)",
    ] {
        assert!(
            matches!(eval(source, o, 0.0), Err(Failure::Error(e)) if e.contains("TypeError")),
            "{source}"
        );
    }
}

/// m547's typing titles, in a legacy project, call `substr(0, n)` bare on
/// source text, and its reference shows the text typed out.
#[test]
fn legacy_source_text_reaches_its_string_methods_by_name() {
    let ids = ids();
    let legacy = |source: &str, this: NodeId| eval_in(Dialect::Legacy, source, this, 0.0);
    assert_eq!(
        value(legacy("n = 7;\r\nsubstr(0, n) + \"_\"", ids.text)),
        Val::Text("Awesome_".into())
    );
    assert_eq!(
        value(legacy("toUpperCase().split(' ')[1]", ids.text)),
        Val::Text("CREATIVE".into())
    );
    // An expression may still name its own.
    assert_eq!(
        value(legacy("var slice = 3; slice + 1", ids.text)),
        Val::Number(4.0)
    );
    // Not on a value that is not text, and not in the modern engine.
    assert!(matches!(
        legacy("substr(0, 1)", ids.opacity),
        Err(Failure::Error(e)) if e.contains("substr is not defined")
    ));
    assert!(matches!(
        eval("substr(0, 1)", ids.text, 0.0),
        Err(Failure::Error(e)) if e.contains("substr is not defined")
    ));
    assert_eq!(
        value(eval("value.substr(0, 7)", ids.text, 0.0)),
        Val::Text("Awesome".into())
    );
}

/// A template types its title out with `t.slice(0, n)` on another layer's
/// source text, read as a property: source text is a string object there.
#[test]
fn source_text_read_as_a_property_is_a_string_object() {
    let ids = ids();
    let text = "var t = thisLayer.text.sourceText;";
    for (source, expected) in [
        ("t.slice(0, 7)", Val::Text("Awesome".into())),
        ("t.length", Val::Number(23.0)),
        ("t[1]", Val::Text("w".into())),
        ("t.toUpperCase().split(' ')[2]", Val::Text("ASSETS".into())),
        ("t + '_'", Val::Text("Awesome creative assets_".into())),
        (
            "t.slice(0, t.length * 0.5) + '|'",
            Val::Text("Awesome cre|".into()),
        ),
        ("t.toString()", Val::Text("Awesome creative assets".into())),
        ("t == 'Awesome creative assets' ? 1 : 0", Val::Number(1.0)),
        ("t.numKeys", Val::Number(0.0)),
    ] {
        assert_eq!(
            value(eval(&format!("{text} {source}"), ids.opacity, 0.0)),
            expected,
            "{source}"
        );
    }
}

#[test]
fn legacy_control_flow_keeps_earlier_expression_result_and_flags_empty() {
    let ids = ids();
    let legacy = |source: &str| eval_in(Dialect::Legacy, source, ids.opacity, 0.0);
    // Pattern from legacy multi-branch effects where no `else` follows.
    let multi_if = "option = 0;\nif (option == 0) { 100 }\nif (option == 1) { -100 }";
    assert_eq!(value(legacy(multi_if)), Val::Number(100.0));
    // Modern dialect still yields `undefined` (not a value).
    assert!(matches!(
        eval(multi_if, ids.opacity, 0.0),
        Err(Failure::Error(msg)) if msg.contains("undefined")
    ));
    // Array division inside conditional branches (e.g. colour presets).
    let colour_if = "list = 2;\nif (list == 1) { rgb = [255, 64, 0, 0] / 255 }\nif (list == 2 || list == 3) { rgb = [255, 0, 0, 0] / 255 }\nif (list == 7) { [0, 0, 0, 1] }";
    assert_eq!(
        value(legacy(colour_if)),
        Val::Vector(vec![1.0, 0.0, 0.0, 0.0])
    );
    // An unentered single `if` still yields `undefined`.
    assert!(matches!(
        legacy("if (false) { 100 }"),
        Err(Failure::Error(msg)) if msg.contains("undefined")
    ));

    let (mut engine, _) = engine(Dialect::Legacy);
    assert!(
        engine
            .compile("//mainRule:MC,duplicate:false", Dialect::Legacy)
            .unwrap()
            .empty
    );
    assert!(!engine.compile("1;", Dialect::Legacy).unwrap().empty);
}

#[test]
fn a_layer_reads_its_source_link() {
    let ids = ids();
    assert_eq!(
        value(eval("thisLayer.source.name", ids.opacity, 0.0)),
        Val::Text("Main".into())
    );
    assert_eq!(
        value(eval(
            "comp(source.name).layer('Title').name",
            ids.opacity,
            0.0
        )),
        Val::Text("Title".into())
    );
}

#[test]
fn a_throw_from_a_call_leaves_the_engine_as_it_found_it() {
    // Each throw that unwound calls used to leave their values on the
    // engine's stack, and after a few hundred every run failed (D228).
    let (mut engine, ids) = engine(Dialect::Modern);
    let throws = engine
        .compile("thisComp.layer('Nope').index", Dialect::Modern)
        .unwrap()
        .program;
    let nested = engine
        .compile("(function () { throw new Error('x'); })()", Dialect::Modern)
        .unwrap()
        .program;
    let reads = engine
        .compile("thisComp.layer('Title').index", Dialect::Modern)
        .unwrap()
        .program;
    for _ in 0..2000 {
        let Err(Failure::Error(message)) = engine.run(throws, ids.opacity, 0.0) else {
            panic!("the missing layer is an error");
        };
        // The place is the expression's own, not the guard's.
        assert!(message.contains("(expression:1:15)"), "{message}");
        assert!(engine.run(nested, ids.opacity, 0.0).is_err());
        assert!(engine.run(reads, ids.opacity, 0.0).is_ok());
    }
}

#[test]
fn a_source_cannot_close_the_guard() {
    let (mut engine, _) = engine(Dialect::Modern);
    let error = engine
        .compile("1 } catch (e) { 2 } {", Dialect::Modern)
        .unwrap_err();
    assert_eq!(error.kind, Kind::Syntax);
}

#[test]
fn a_comment_on_the_last_line_keeps_the_value() {
    assert_eq!(
        value(eval("var a = 2;\na * 3 // six", ids().opacity, 0.0)),
        Val::Number(6.0)
    );
}
