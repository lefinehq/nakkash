//! A scene that is one sheet: a picture on a plane in space that another
//! pushes out and that is twisted, under one light from afar ([D474]). It is
//! an effect on the picture, which has a camera and a light of its own.
//!
//! [D474]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D474-a-drawing-on-a-sheet-in-space.md

use super::effect::affect;
use super::glitch::parameters;
use super::place::{Move, Spot, number};
use super::scene::{DEEPEST, EYE, MOVE, SHARP, SHINE};
use super::{Lowering, Picture};
use crate::channel::Kind;
use crate::model::{Group, Stream, Value as Kept};
use crate::nodes::graph::{Id, Source};
use crate::nodes::model::Value;

/// The model's sheet.
pub(super) const SHEET: &str = "Sheet";

/// What the scene of one sheet is made of.
#[derive(Default)]
struct Parts {
    plane: Option<Id>,
    /// What pushes it out, and what twists that.
    pushed: Option<Id>,
    twisted: Option<Id>,
    light: Option<Id>,
    /// The inputs that were followed to them.
    wires: Vec<(Id, String)>,
}

impl Lowering<'_> {
    /// The picture `id` takes of the scene of `root`, `size` px large and
    /// with its light on where it is `lit`, where that is one sheet.
    pub(super) fn sheeted(
        &mut self,
        id: Id,
        root: Id,
        size: [f64; 2],
        lit: bool,
    ) -> Option<Picture> {
        let mut parts = Parts::default();
        if !self.parts(root, &mut parts, 0) {
            return None;
        }
        let plane = parts.plane?;
        // A flat one stands in a scene as any picture does.
        parts.pushed.or(parts.twisted)?;
        if lit != parts.light.is_some() {
            return None;
        }
        let picture = self.wired(plane, "MaterialInput")?;
        let wide = picture.size[0];
        let zoom = size[1] / 2.0 / libm::tan(EYE.1.to_radians() / 2.0);
        let unit = zoom / EYE.0;
        // Its wires have been followed.
        for (id, name) in &parts.wires {
            self.seen(*id, &[name]);
        }
        let still = |n: f64| Stream::Static(Kept::Number(n));
        let named = |name: &str| format!("{MOVE}{name}");
        let grown = self.number(plane, &named("Scale.X"), 1.0);
        self.seen(
            plane,
            &[&named("ScaleLock"), &named("Scale.Y"), &named("Scale.Z")],
        );
        let across = self.fixed(plane, "SurfacePlaneInputs.SubdivisionWidth", 1.0);
        let down = self.fixed(plane, "SurfacePlaneInputs.SubdivisionHeight", across);
        // What else than a picture it gives.
        let others: Vec<String> = self
            .graph
            .tool(plane)
            .inputs
            .iter()
            .map(|input| input.name.clone())
            .filter(|name| {
                let last = name.rsplit('.').next().unwrap_or_default();
                ["Nest", "MaterialIDNest", "MaterialID", "ObjectID"].contains(&last)
            })
            .collect();
        self.asked.entry(plane).or_default().extend(others);
        // The plane is as wide as a unit, times its scale.
        let scale = self.stream(&[&grown.scaled(unit / wide, 0.0)], Kind::Numbers, number);
        let mut made = vec![
            ("Scale", scale),
            ("Distance", still(zoom)),
            ("Zoom", still(zoom)),
            ("Columns", still(across)),
            ("Rows", still(down)),
        ];
        let mut map = None;
        if let Some(pushed) = parts.pushed {
            for (part, name, usual) in [("Relief", "Scale", 1.0), ("Lift", "Bias", 0.0)] {
                let far = self.number(pushed, name, usual).scaled(unit, 0.0);
                made.push((part, self.stream(&[&far], Kind::Numbers, number)));
            }
            let level = self.wired(pushed, "Input");
            map = match level {
                Some(level) => {
                    let level = self.blackened(pushed, level);
                    self.single(pushed, level).layers.pop()
                }
                None => None,
            };
            if map.is_none() {
                made.retain(|(part, _)| *part != "Relief");
            }
        }
        if let Some(twisted) = parts.twisted {
            let turn = self.number(twisted, "Amount", 0.0).scaled(360.0, 0.0);
            made.push(("Twist", self.stream(&[&turn], Kind::Numbers, number)));
            self.seen(twisted, &["Axis", "Bender"]);
        }
        match parts.light {
            None => made.push(("Lighting", still(1.0))),
            Some(light) => {
                self.lit_by(light, &mut made);
                let shine = "MtlStdInputs.Specular.Intensity";
                made.push(("Shine", still(self.fixed(plane, shine, SHINE).max(0.0))));
                let sharp = "MtlStdInputs.Specular.Exponent";
                made.push(("Sharp", still(self.fixed(plane, sharp, SHARP).max(0.0))));
            }
        }
        if let Some(map) = &mut map {
            // A map is no picture of its own.
            map.switches.enabled = false;
            made.push(("Map", Stream::Static(Kept::Layer(map.id))));
        }
        // The camera looks at the middle of it.
        let picture = match picture.size == size {
            true => picture,
            false => self.moved(id, picture, &Move::to(Spot::middle()), size),
        };
        let mut picture = self.single(id, picture);
        affect(&mut picture, Group::new(SHEET, parameters(SHEET, made)));
        picture.layers.extend(map);
        let picture = Picture {
            size,
            layers: picture.layers,
            single: None,
        };
        Some(self.whole(id, picture, true))
    }

    /// How the light `light` from afar falls, as the sheet's parameters.
    fn lit_by(&mut self, light: Id, made: &mut Vec<(&'static str, Stream)>) {
        let named = |name: &str| format!("{MOVE}{name}");
        let strength = self.number(light, "Intensity", 1.0);
        let [up, right] = ["X", "Y"].map(|axis| {
            let turn = self.number(light, &named(&format!("Rotate.{axis}")), 0.0);
            // It comes from behind the way it looks: turned down it is above.
            turn.scaled(if axis == "X" { -1.0 } else { 1.0 }, 0.0)
        });
        let parts = ["Red", "Green", "Blue"].map(|part| self.number(light, part, 1.0));
        made.push(("Up", self.stream(&[&up], Kind::Numbers, number)));
        made.push(("Right", self.stream(&[&right], Kind::Numbers, number)));
        made.push((
            "Light",
            self.stream(&parts.each_ref(), Kind::Straight, super::fill::color),
        ));
        made.push(("Diffuse", self.stream(&[&strength], Kind::Numbers, number)));
        // Light from afar comes from no place, and casts shadows only where
        // the scene does.
        let others: Vec<String> = self
            .graph
            .tool(light)
            .inputs
            .iter()
            .map(|input| input.name.clone())
            .filter(|name| {
                name.starts_with("ShadowLightInputs3D.")
                    || name.starts_with(&named("Translat"))
                    || *name == named("Rotate.Z")
            })
            .collect();
        self.asked.entry(light).or_default().extend(others);
    }

    /// Finds what the scene of `id` is made of; `false` where that is not
    /// one sheet that stands in the middle.
    fn parts(&self, id: Id, parts: &mut Parts, deep: usize) -> bool {
        if deep >= DEEPEST {
            return false;
        }
        let tool = self.graph.tool(id);
        // What a file leaves out is as by default, which is known for none
        // of what shapes the sheet.
        let states = |name: &str| self.graph.input(id, name).is_some();
        let stated = |name: &str| match self.graph.source(id, name) {
            Source::Value(Value::Number(number)) => Some(*number),
            _ => None,
        };
        let moved = |but: &[&str]| {
            tool.inputs.iter().any(|input| {
                input.name.strip_prefix(MOVE).is_some_and(|name| {
                    !but.iter().any(|known| name.starts_with(known))
                        && !matches!(name, "Nest" | "ScaleLock")
                })
            })
        };
        for input in &tool.inputs {
            if input.name.starts_with("SceneInput") || tool.kind == "PipeRouter" {
                parts.wires.push((id, input.name.clone()));
            }
        }
        let next = |name: &str| match self.graph.source(id, name) {
            Source::Tool(port) => Some(port.tool),
            _ => None,
        };
        let first = |place: &mut Option<Id>| place.replace(id).is_none();
        if tool.off {
            return false;
        }
        match tool.kind.as_str() {
            "Merge3D" if !moved(&[]) => {
                parts.wires.push((id, "PassThroughLights".into()));
                let mut inputs = tool
                    .inputs
                    .iter()
                    .filter(|input| input.name.starts_with("SceneInput"));
                inputs
                    .all(|input| next(&input.name).is_none_or(|id| self.parts(id, parts, deep + 1)))
            }
            "PipeRouter" => next("Input").is_some_and(|id| self.parts(id, parts, deep + 1)),
            // Along its length alone, and after what pushes it out.
            "Bender3D" if !moved(&[]) && parts.pushed.is_none() => {
                let twists = matches!(
                    self.graph.source(id, "Bender"),
                    Source::Value(Value::Choice(kind)) if kind == "Twist"
                );
                twists
                    && stated("Axis") == Some(0.0)
                    && states("Amount")
                    && first(&mut parts.twisted)
                    && next("SceneInput").is_some_and(|id| self.parts(id, parts, deep + 1))
            }
            "Displace3D" if !moved(&[]) => {
                states("Scale")
                    && first(&mut parts.pushed)
                    && next("SceneInput").is_some_and(|id| self.parts(id, parts, deep + 1))
            }
            "ImagePlane3D" => {
                !moved(&["Scale."])
                    && stated("Transform3DOp.ScaleLock") != Some(0.0)
                    && states("SurfacePlaneInputs.SubdivisionWidth")
                    && !states("SceneInput")
                    && first(&mut parts.plane)
            }
            "LightDirectional" => {
                !states("Transform3DOp.UseTarget")
                    && !states("SceneInput")
                    && first(&mut parts.light)
            }
            _ => false,
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/nodes/layers/sheet.rs"]
mod tests;
