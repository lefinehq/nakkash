//! The bake itself: the engine run over the project, in order, at every
//! frame each expression's layer shows (see [`super`]).

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use nakkash_expr::{
    Dialect, Engine, Failure, Host, Limits, Missing, NodeId, Program, STACK_SIZE, Shape, Val,
};

use super::host::{Baked, Lent, ProjectHost, ReadAt, Target};
use super::{Bake, Bakes, Layouts, MAX_DEPTH, Sampled, Samples, UNMEASURED, address, dialect};
use crate::model::{Composition, ItemKind, Path, Project, Property, Stream, Value, Vertex, along};
use crate::parts;

/// The most frames one expression is evaluated at.
const MAX_FRAMES: usize = 100_000;

/// How often one run may wait on another expression before it is stopped.
const MAX_WAITS: usize = 10_000;

/// Why an evaluation stopped without a value.
#[derive(Debug, Clone, PartialEq)]
enum Stop {
    /// It cannot be baked, with why.
    Failed(String),
    /// It read a rectangle not measured yet, which a later pass may have.
    Unmeasured,
}

impl Stop {
    /// Why, as a report says it.
    fn why(self) -> String {
        match self {
            Stop::Failed(why) => why,
            Stop::Unmeasured => UNMEASURED.into(),
        }
    }
}

/// [`super::bake_with`], with the engine.
pub(super) fn bake_all(project: &Project, root: Option<u32>, layouts: &Layouts) -> Bakes {
    let spawned = std::thread::scope(|scope| {
        std::thread::Builder::new()
            .name("nakkash-bake".into())
            .stack_size(STACK_SIZE)
            .spawn_scoped(scope, || bake_here(project, root, layouts))
            .map(|handle| handle.join())
    });
    match spawned {
        Ok(Ok(bakes)) => bakes,
        Ok(Err(_)) => Bakes {
            stopped: Some("the expression engine stopped with an internal error".into()),
            ..Bakes::default()
        },
        Err(error) => Bakes {
            stopped: Some(format!("no thread for the expression engine: {error}")),
            ..Bakes::default()
        },
    }
}

/// [`bake`], on the current thread.
fn bake_here(project: &Project, root: Option<u32>, layouts: &Layouts) -> Bakes {
    let (host, targets) = ProjectHost::new(project, layouts);
    let spans = spans(project, root);
    let targets: Vec<Target<'_>> = targets
        .into_iter()
        .filter(|t| spans.contains_key(&t.item))
        .collect();
    if targets.is_empty() {
        return Bakes::default();
    }
    let host = Rc::new(host);
    let dialect = dialect(&project.expression_engine);
    let engine = match Engine::new(host.clone(), dialect, Limits::default()) {
        Ok(engine) => engine,
        Err(error) => {
            return Bakes {
                stopped: Some(error.to_string()),
                ..Bakes::default()
            };
        }
    };
    let mut baker = Baker {
        host,
        engine,
        dialect,
        sources: targets
            .iter()
            .map(|t| {
                (
                    t.node,
                    t.property
                        .expression
                        .as_ref()
                        .map(|e| e.text.clone())
                        .unwrap_or_default(),
                )
            })
            .collect(),
        programs: HashMap::new(),
        repairs: HashMap::new(),
        active: HashSet::new(),
        approximate: HashSet::new(),
        spans,
    };
    let (selectors, targets): (Vec<&Target<'_>>, Vec<&Target<'_>>) = targets
        .iter()
        .partition(|t| t.property.match_name == parts::AMOUNT);
    let mut unsettled = std::collections::BTreeSet::new();
    let by_property = targets
        .iter()
        .map(|target| {
            let (bake, waits) = baker.target(target);
            if waits && target.content {
                unsettled.insert((target.item, target.layer.id));
            }
            (address(target.property), bake)
        })
        .collect();
    let by_part = selectors
        .iter()
        .map(|target| (address(target.property), baker.parts(target)))
        .collect();
    Bakes {
        by_property,
        by_part,
        stopped: None,
        asks: baker.host.asks.take(),
        unsettled,
    }
}

/// What one run of an expression gave.
struct Ran {
    /// Its value.
    value: Val,
    /// Whether it gives that value at every time.
    constant: bool,
    /// The evaluations under way it rests on.
    rests: HashSet<ReadAt>,
}

/// The bake's state over one project.
struct Baker {
    host: Rc<ProjectHost>,
    engine: Engine,
    dialect: Dialect,
    /// Each expression's source, by node.
    sources: HashMap<NodeId, String>,
    /// Each expression compiled (with whether it is empty/comment-only), or
    /// why it did not compile.
    programs: HashMap<NodeId, Result<(Program, bool), String>>,
    /// The legacy forms repaired in each, by node.
    repairs: HashMap<NodeId, Vec<String>>,
    /// The evaluations under way, by node and time, to find cycles.
    active: HashSet<ReadAt>,
    /// The expressions that used noise or randomness.
    approximate: HashSet<NodeId>,
    /// The span of each comp the scene shows, by item id.
    spans: HashMap<u32, (f64, f64)>,
}

impl Baker {
    /// One property's bake, over the frames its layer shows, and whether it
    /// waits for a rectangle not measured yet.
    fn target(&mut self, target: &Target<'_>) -> (Bake, bool) {
        let source = self.sources.get(&target.node).cloned().unwrap_or_default();
        if let Ok((_, true)) = self.program(target.node) {
            self.host
                .baked
                .borrow_mut()
                .insert(target.node, Baked::Empty);
            let bake = Bake {
                source,
                dialect: self.dialect,
                repairs: self.repairs.get(&target.node).cloned().unwrap_or_default(),
                empty: true,
                outcome: Err(String::new()),
            };
            return (bake, false);
        }
        let outcome = self.samples(target);
        let waits = matches!(outcome, Err(Stop::Unmeasured));
        let bake = Bake {
            source,
            dialect: self.dialect,
            repairs: self.repairs.get(&target.node).cloned().unwrap_or_default(),
            empty: false,
            outcome: outcome.map_err(Stop::why),
        };
        (bake, waits)
    }

    /// An expression selector's amount, evaluated for each part of its
    /// layer's text at the frames its layer shows.
    fn parts(&mut self, target: &Target<'_>) -> Result<Vec<Samples>, String> {
        let counted = parts::count(&target.layer.properties, target.property)?;
        let total = u32::try_from(counted.total)
            .map_err(|_| "its text has more parts than the bake takes".to_owned())?;
        let samples = (1..=total)
            .map(|index| {
                self.engine.set_part(Some((index, total)));
                self.samples_of_part(target)
            })
            .collect();
        self.engine.set_part(None);
        samples
    }

    /// [`Baker::samples`] for one part of an expression selector: each run
    /// is the part's own, so none is remembered for other reads.
    fn samples_of_part(&mut self, target: &Target<'_>) -> Result<Samples, String> {
        let span = self
            .spans
            .get(&target.item)
            .copied()
            .unwrap_or((0.0, target.comp.duration));
        let times = frames(target, span)?;
        let mut values = Vec::with_capacity(times.len());
        let mut constant = false;
        for &time in &times {
            let ran = self.run(target.node, time, 0).map_err(Stop::why)?;
            // One number chooses the part along every axis.
            let value = match ran.value {
                Val::Number(n) => Val::Vector(vec![n; 3]),
                other => other,
            };
            values.push(value);
            if ran.constant {
                values.resize(times.len(), values[0].clone());
                constant = true;
                break;
            }
        }
        let template = target.property.value.value_at(times[0]);
        Ok(Samples {
            values: sampled(
                target.property,
                self.host.unit(target.node),
                &template,
                &times,
                &values,
            )?,
            times,
            approximate: self.approximate.contains(&target.node),
            constant,
            reads_own: self.host.own_reads.borrow().contains(&target.node),
        })
    }

    fn samples(&mut self, target: &Target<'_>) -> Result<Samples, Stop> {
        let span = self
            .spans
            .get(&target.item)
            .copied()
            .unwrap_or((0.0, target.comp.duration));
        let times = frames(target, span).map_err(Stop::Failed)?;
        let mut values = Vec::with_capacity(times.len());
        let mut constant = false;
        let mut unmeasured = false;
        for &time in &times {
            // A frame that waits for a rectangle does not stop the others,
            // so this pass asks for every rectangle they read.
            match self.evaluate(target.node, time, 0) {
                Ok(value) => values.push(value),
                Err(Stop::Unmeasured) => unmeasured = true,
                Err(stop) => return Err(stop),
            }
            if let Some(Baked::Constant(value)) = self.host.baked.borrow().get(&target.node) {
                values.resize(times.len(), value.clone());
                constant = true;
                break;
            }
        }
        if unmeasured {
            return Err(Stop::Unmeasured);
        }
        let template = target.property.value.value_at(times[0]);
        Ok(Samples {
            values: sampled(
                target.property,
                self.host.unit(target.node),
                &template,
                &times,
                &values,
            )
            .map_err(Stop::Failed)?,
            times,
            approximate: self.approximate.contains(&target.node),
            constant,
            reads_own: self.host.own_reads.borrow().contains(&target.node),
        })
    }

    /// The value of the expression on `node` at `time`, evaluating the
    /// expressions it waits on first.
    /// An expression that waits for a rectangle is not remembered as
    /// failed: each read of it runs it again, and asks for the rectangle at
    /// the time it is read.
    ///
    /// One that is read again while it is evaluated gives its value beneath
    /// the expression ([D449]). What rests on such a value is lent until the
    /// outermost evaluation ends, so each property is baked from its own.
    ///
    /// [D449]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D449-a-cycle-of-expressions-reads-the-value-beneath.md
    fn evaluate(&mut self, node: NodeId, time: f64, depth: usize) -> Result<Val, Stop> {
        let bits = time.to_bits();
        match self.host.baked.borrow().get(&node) {
            Some(Baked::Values(values)) => {
                if let Some(value) = values.get(&bits) {
                    return Ok(value.clone());
                }
            }
            Some(Baked::Constant(value)) => return Ok(value.clone()),
            Some(Baked::Empty) => return self.own_value(node, time),
            Some(Baked::Failed(why)) => return Err(Stop::Failed(why.clone())),
            None => {}
        }
        if let Ok((_, true)) = self.program(node) {
            self.host.baked.borrow_mut().insert(node, Baked::Empty);
            return self.own_value(node, time);
        }
        let read = (node, bits);
        if self.active.contains(&read) {
            let value = self.own_value(node, time)?;
            self.lend(read, value.clone(), HashSet::from([read]));
            return Ok(value);
        }
        if depth > MAX_DEPTH {
            return Err(Stop::Failed(format!(
                "expressions wait on one another more than {MAX_DEPTH} deep"
            )));
        }
        self.active.insert(read);
        let result = self.run(node, time, depth);
        self.active.remove(&read);
        if self.active.is_empty() {
            self.host.lent.borrow_mut().clear();
        }
        let mut baked = self.host.baked.borrow_mut();
        match result {
            Ok(Ran {
                value, mut rests, ..
            }) if rests.iter().any(|on| self.active.contains(on)) => {
                rests.retain(|on| self.active.contains(on));
                self.lend(read, value.clone(), rests);
                Ok(value)
            }
            Ok(Ran {
                value,
                constant: true,
                ..
            }) => {
                baked.insert(node, Baked::Constant(value.clone()));
                Ok(value)
            }
            Ok(Ran { value, .. }) => {
                if let Baked::Values(values) = baked
                    .entry(node)
                    .or_insert_with(|| Baked::Values(HashMap::new()))
                {
                    values.insert(bits, value.clone());
                }
                Ok(value)
            }
            Err(Stop::Failed(why)) => {
                baked.insert(node, Baked::Failed(why.clone()));
                Err(Stop::Failed(why))
            }
            Err(Stop::Unmeasured) => Err(Stop::Unmeasured),
        }
    }

    /// Lends `value` as what `read` gives, resting on `rests`.
    fn lend(&self, read: ReadAt, value: Val, rests: HashSet<ReadAt>) {
        let lent = Lent { value, rests };
        self.host.lent.borrow_mut().insert(read, lent);
    }

    /// `node`'s own value at `time`, bypassing its expression.
    fn own_value(&self, node: NodeId, time: f64) -> Result<Val, Stop> {
        self.host
            .value_at(node, time, true)
            .map_err(|why| match why {
                Missing::Unmeasured => Stop::Unmeasured,
                Missing::Unknown(what) => {
                    Stop::Failed(format!("it reads {what}, which the import cannot know"))
                }
                Missing::Pending(_) => {
                    Stop::Failed("it waited on a value no read asked for".into())
                }
            })
    }

    /// Runs `node`'s expression at `time` until nothing it reads waits:
    /// what it gave.
    fn run(&mut self, node: NodeId, time: f64, depth: usize) -> Result<Ran, Stop> {
        let (program, _) = self.program(node).map_err(Stop::Failed)?;
        for _ in 0..MAX_WAITS {
            self.host.demand.set(None);
            self.host.rests.borrow_mut().clear();
            let outer = self.host.running.replace(Some(node));
            let ran = self.engine.run(program, node, time);
            self.host.running.set(outer);
            match ran {
                Ok(run) => {
                    if run.approximate {
                        self.approximate.insert(node);
                    }
                    return Ok(Ran {
                        value: run.value,
                        constant: run.constant,
                        rests: self.host.rests.take(),
                    });
                }
                Err(Failure::Pending(_)) => {
                    let Some((other, at)) = self.host.demand.take() else {
                        return Err(Stop::Failed(
                            "it waited on a value no read asked for".into(),
                        ));
                    };
                    match self.evaluate(other, at, depth + 1) {
                        Ok(_) => {}
                        Err(Stop::Unmeasured) => return Err(Stop::Unmeasured),
                        Err(Stop::Failed(why)) => {
                            return Err(Stop::Failed(format!(
                                "it reads another expression, which could not be baked ({why})"
                            )));
                        }
                    }
                }
                Err(Failure::Unknown(what)) => {
                    return Err(Stop::Failed(format!(
                        "it reads {what}, which the import cannot know"
                    )));
                }
                Err(Failure::Unmeasured) => return Err(Stop::Unmeasured),
                Err(Failure::Error(error)) => {
                    return Err(Stop::Failed(format!("it fails: {error}")));
                }
            }
        }
        Err(Stop::Failed(format!(
            "it waited on other expressions more than {MAX_WAITS} times"
        )))
    }

    /// `node`'s expression, compiled the first time it is needed.
    fn program(&mut self, node: NodeId) -> Result<(Program, bool), String> {
        if let Some(compiled) = self.programs.get(&node) {
            return compiled.clone();
        }
        let source = self.sources.get(&node).cloned().unwrap_or_default();
        let compiled = match self.engine.compile(&source, self.dialect) {
            Ok(compiled) => {
                if !compiled.repairs.is_empty() {
                    self.repairs.insert(node, compiled.repairs);
                }
                Ok((compiled.program, compiled.empty))
            }
            Err(error) => Err(error.message),
        };
        self.programs.insert(node, compiled.clone());
        compiled
    }
}

/// The times of the frames `target`'s layer shows within `span` of its
/// comp, in the comp's seconds, increasing, whichever way the layer runs.
fn frames(target: &Target<'_>, (from, to): (f64, f64)) -> Result<Vec<f64>, String> {
    let fps = target.comp.frame_rate;
    if fps.is_nan() || fps <= 0.0 {
        return Err("its comp has no frame rate".into());
    }
    let (shows, ends) = target.layer.shown();
    let start = shows.max(from).max(0.0);
    let end = ends.min(to).min(target.comp.duration);
    // Frames from the first the layer shows to the last before it ends.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to 0..MAX_FRAMES"
    )]
    let (first, last) = (
        (start * fps - 1e-9).ceil().max(0.0) as usize,
        ((end * fps - 1e-9).ceil() - 1.0).max(0.0) as usize,
    );
    let last = last.max(first);
    if last - first >= MAX_FRAMES {
        return Err(format!("its layer shows more than {MAX_FRAMES} frames"));
    }
    #[expect(clippy::cast_precision_loss, reason = "frame numbers far below 2^52")]
    Ok((first..=last).map(|f| f as f64 / fps).collect())
}

/// The span of each comp's time the scene shows, by item id: the root's
/// whole duration, and in each comp a layer of it shows, the times the
/// layer shows it at, through its start and stretch. A layer that remaps
/// time may show any of its comp. Without a root, every comp's whole
/// duration.
fn spans(project: &Project, root: Option<u32>) -> HashMap<u32, (f64, f64)> {
    let comps: HashMap<u32, &Composition> = project
        .items
        .iter()
        .filter_map(|item| match &item.kind {
            ItemKind::Composition(comp) => Some((item.id, comp)),
            _ => None,
        })
        .collect();
    let Some(root) = root else {
        return comps
            .iter()
            .map(|(&id, c)| (id, (0.0, c.duration)))
            .collect();
    };
    let mut spans = HashMap::new();
    let Some(comp) = comps.get(&root) else {
        return spans;
    };
    spans.insert(root, (0.0, comp.duration));
    let mut queue = vec![root];
    // Each comp's span only grows, within its duration, so this ends; the
    // bound only guards against a bug.
    let mut rounds = 0;
    while let Some(id) = queue.pop() {
        rounds += 1;
        if rounds > 100_000 {
            break;
        }
        let (Some(&(from, to)), Some(comp)) = (spans.get(&id), comps.get(&id)) else {
            continue;
        };
        for layer in &comp.layers {
            let Some(inner) = layer.source.and_then(|s| comps.get(&s).map(|c| (s, c))) else {
                continue;
            };
            let (shows, ends) = layer.shown();
            let (shown_from, shown_to) = (shows.max(from), ends.min(to));
            if shown_from >= shown_to {
                continue;
            }
            let remaps = layer
                .properties
                .properties()
                .any(|p| p.match_name == "ADBE Time Remapping" && remaps(p));
            let (a, b) = match remaps || layer.stretch == 0.0 {
                true => (0.0, inner.1.duration),
                false => {
                    let protected = inner.1.protected_time(layer.stretch);
                    let local = |t: f64| match &protected {
                        Some(knots) => along(knots, t - layer.start_time),
                        None => (t - layer.start_time) / layer.stretch,
                    };
                    let (a, b) = (local(shown_from), local(shown_to));
                    (a.min(b).max(0.0), a.max(b).min(inner.1.duration))
                }
            };
            if a >= b {
                continue;
            }
            let grown = match spans.get(&inner.0) {
                Some(&(x, y)) => (x.min(a), y.max(b)),
                None => (a, b),
            };
            if spans.get(&inner.0) != Some(&grown) {
                spans.insert(inner.0, grown);
                queue.push(inner.0);
            }
        }
    }
    spans
}

/// Whether a layer's time remapping property changes its time: it applies
/// and is keyed or has an expression; otherwise it holds its default.
fn remaps(property: &Property) -> bool {
    !property.hidden
        && (matches!(property.value, Stream::Animated(_))
            || property.expression.as_ref().is_some_and(|e| e.enabled))
}

/// The values an expression gave, as the property's own kind of value.
fn sampled(
    property: &Property,
    unit: super::host::Unit,
    template: &Value,
    times: &[f64],
    values: &[Val],
) -> Result<Sampled, String> {
    if let Value::Text(_) = template {
        return Ok(Sampled::Text(values.iter().map(text_of).collect()));
    }
    if let Value::Path(_) = template {
        return values
            .iter()
            .map(|value| match value {
                Val::Path(shape) => path_of(shape),
                _ => Err("it gives something that is not a path for a path".into()),
            })
            .collect::<Result<_, _>>()
            .map(Sampled::Paths);
    }
    let Some(own) = template.numbers() else {
        return Err("it sets a path or a value the bake does not take yet".into());
    };
    let unit_of = |i: usize| unit.get(i).copied().unwrap_or(1.0);
    let mut channels = vec![Vec::with_capacity(values.len()); own.len()];
    for (value, &time) in values.iter().zip(times) {
        let numbers = match value {
            Val::Number(n) => vec![*n],
            Val::Vector(v) => v.clone(),
            Val::Text(t) => {
                return Err(format!(
                    "it gives text ({t:?}) for a value that is not text"
                ));
            }
            Val::Marker(_) => return Err("it gives a marker for a value that is not one".into()),
            Val::Path(_) => return Err("it gives a path for a value that is not one".into()),
        };
        let own_now = property.value.value_at(time).numbers().unwrap_or_default();
        for (i, channel) in channels.iter_mut().enumerate() {
            let n = match numbers.get(i) {
                Some(n) if n.is_finite() => n / unit_of(i),
                Some(_) => return Err("it gives a value that is not a finite number".into()),
                None => own_now.get(i).copied().unwrap_or(0.0),
            };
            channel.push(n);
        }
    }
    let colour = matches!(template, Value::Color(_));
    let tolerances = (0..channels.len())
        .map(|i| if colour { 0.001 } else { 0.01 / unit_of(i) })
        .collect();
    Ok(Sampled::Numbers {
        tolerances,
        channels,
    })
}

/// A path an expression gave as the project keeps one: each tangent an
/// offset from its vertex, as both write them.
fn path_of(shape: &Shape) -> Result<Path, String> {
    let n = shape.points.len();
    if shape.in_tangents.len() != n || shape.out_tangents.len() != n {
        return Err("it gives a path whose tangents are not one per vertex".into());
    }
    let finite = |pairs: &[[f64; 2]]| pairs.iter().flatten().all(|n| n.is_finite());
    if !(finite(&shape.points) && finite(&shape.in_tangents) && finite(&shape.out_tangents)) {
        return Err("it gives a path with a number that is not finite".into());
    }
    Ok(Path {
        closed: shape.closed,
        vertices: (0..n)
            .map(|i| Vertex {
                point: shape.points[i],
                in_tangent: shape.in_tangents[i],
                out_tangent: shape.out_tangents[i],
            })
            .collect(),
    })
}

/// A value as source text shows it.
fn text_of(value: &Val) -> String {
    match value {
        Val::Text(t) => t.clone(),
        Val::Marker(marker) => marker.comment.clone(),
        Val::Path(_) => "[object Object]".into(),
        Val::Number(n) => number_text(*n),
        Val::Vector(v) => v
            .iter()
            .map(|n| number_text(*n))
            .collect::<Vec<_>>()
            .join(","),
    }
}

/// A number as the language prints it, for the values it can take here.
fn number_text(n: f64) -> String {
    if n == 0.0 {
        return "0".into();
    }
    format!("{n}")
}

#[cfg(test)]
#[path = "../../tests/unit/bake/run.rs"]
mod tests;
