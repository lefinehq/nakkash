//! Scenes: letters that stand in space among lights, seen by a camera
//! ([D458]). A scene is a composition of its own, whose layers are in space;
//! what holds several of them is a null they hang from.
//!
//! The file counts up and towards the eye, and a layer down and away from
//! it, so a scene is turned half round about the axis across: a turn about
//! that stays, and those about the other two go the other way.
//!
//! [D458]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D458-scenes-of-letters-and-lights-in-space.md

use super::computed::Wants;
use super::place::number;
use super::{Lowering, Picture, group_of, transform_of};
use crate::channel::{Channel, Kind};
use crate::layered::{own_ball, own_camera, own_light, own_solid};
use crate::model::{
    AutoOrient, Child, Color, Group, Layer, LayerKind, LightType, Property, Stream, Value as Kept,
};
use crate::nodes::graph::{Id, Source};

/// The most tools of a scene wired behind one another that are followed.
pub(super) const DEEPEST: usize = 64;
/// How far from the middle of a scene the eye is that a file states none
/// for, and how many degrees of it that sees from the foot to the top.
pub(super) const EYE: (f64, f64) = (2.0, 45.0);
/// How near to it what a scene shows starts, where the file states none: no
/// farther than this is cut in the originals.
const NEAR: f64 = 0.05;
/// How near to the eye what comes to it is whole, and how near it is gone,
/// where a tool that fades it states neither.
const FADES: (f64, f64) = (1.0, 0.05);
/// How many degrees a spot light's cone is wide, and how many it fades over
/// past its edge, where the file states neither.
const CONE: (f64, f64) = (30.0, 1.0);
/// How strong the highlights of a material are and how tight, where the
/// file states neither.
pub(super) const SHINE: f64 = 1.0;
pub(super) const SHARP: f64 = 50.0;
/// How far the side of a cylinder is from its axis and how high it is, in
/// the file's units, where it states neither.
const CYLINDER: (f64, f64) = (1.0, 2.0);
/// How far the surface of a ball is from its middle, and how long a side of a
/// flat sheet is, in the file's units, where it states neither.
const BALL: f64 = 1.0;
const SHEET: f64 = 1.0;
/// How far before a camera the picture it holds up stands, where the file
/// does not say.
const HELD: f64 = 5.0;
/// How much of its light a light's shadows take, how fine a picture they are
/// drawn from and by how many of its steps down a surface is let off its own,
/// where the file states none: measured.
const SHADOWS: (f64, f64, f64) = (0.5, 1024.0, 10.0);
/// How strong those of letters are, and of their walls and bevel.
const SHINES: [&str; 2] = ["SpecularIntensity", "SpecularIntensityBevel"];
/// What starts the name of what moves a tool of a scene.
pub(super) const MOVE: &str = "Transform3DOp.";
/// The lights, and what each is as a layer.
const LIGHTS: [(&str, LightType); 4] = [
    ("LightAmbient", LightType::Ambient),
    ("LightDirectional", LightType::Parallel),
    ("LightPoint", LightType::Point),
    ("LightSpot", LightType::Spot),
];

/// A scene as it is put together.
struct Scene {
    layers: Vec<Layer>,
    /// The middle of the picture, where the scene's is, in px.
    middle: [f64; 2],
    /// How many px one of the file's units is where the scene's middle is.
    unit: f64,
    /// Whether its lights are on.
    lit: bool,
    /// Whether they cast shadows.
    shadows: bool,
    /// What the camera holds up before it, behind all that stands there.
    held_up: Vec<Layer>,
    /// Whether it has anything whose shadow is not drawn.
    shadowless: bool,
    /// The camera it is seen by, where it holds one.
    eye: Option<Layer>,
    /// How near to the camera it starts to show, in its units.
    near: f64,
    /// How far from the camera it is whole and how far it is gone, in its
    /// units, where it fades.
    fades: Option<[Channel; 2]>,
}

/// How letters are solid, in px.
struct Solid {
    /// How deep they are, their bevel's depth with it.
    depth: Stream,
    /// How far towards the eye their front is, at each moment.
    front: Channel,
    /// How far their bevel widens them, and how deep it is.
    wide: f64,
    bevel: f64,
    /// Whether the edge of their back is bevelled as that of their front.
    behind: bool,
    /// What the walls and the bevel are of, where that is not theirs.
    side: Option<Side>,
}

/// What the walls and the bevel of solid letters are of.
#[derive(Clone)]
struct Side {
    color: Kept,
    /// The colour of its highlights, as a share of the letters' strength.
    shine: Kept,
    sharp: f64,
}

impl Lowering<'_> {
    /// Makes the letters of `layer` solid as `solid` says.
    fn made_solid(layer: &mut Layer, solid: &Solid) {
        let still = |name: &str, value: Kept| Property::new(name, Stream::Static(value)).into();
        let mut own = vec![Property::new(own_solid::EXTRUDE, solid.depth.clone()).into()];
        if solid.wide > 0.0 && solid.bevel > 0.0 {
            own.push(still(own_solid::OUT, Kept::Number(solid.wide)));
            own.push(still(own_solid::BEVEL_DEPTH, Kept::Number(solid.bevel)));
            if solid.behind {
                own.push(still(own_solid::BEVEL_BACK, Kept::Number(solid.bevel)));
            }
        }
        let side = solid.side.clone();
        if let Some(Side {
            color,
            shine,
            sharp,
        }) = side
        {
            own.push(still(own_solid::SIDE, color));
            own.push(still(own_solid::SIDE_SHINE, shine));
            own.push(still(own_solid::SIDE_SHARP, Kept::Number(sharp)));
        }
        let own = Group::new(own_solid::SOLID, own);
        layer.properties.children.push(own.into());
    }

    /// What solid letters whose front stands where `front` says hang from,
    /// itself hung from `parent`: as far before it as that.
    fn before(&mut self, name: &str, front: &Channel, parent: u32) -> Layer {
        let mut null = self.null(name, Some(parent));
        let still = Channel::Still(0.0);
        let sides = [&still, &still, &front.scaled(-1.0, 0.0)];
        let place = self.stream(&sides, Kind::Straight, |v| {
            Kept::Vector3([v[0], v[1], v[2]])
        });
        transform_of(&mut null).children = vec![Property::new("ADBE Position", place).into()];
        null
    }

    /// A null of a scene called `name`, hung from `parent`.
    fn null(&mut self, name: &str, parent: Option<u32>) -> Layer {
        let mut null = self.layer(name, LayerKind::Av, self.span());
        null.switches.null = true;
        null.switches.three_d = true;
        null.parent = parent;
        null
    }

    /// How the letters of `id` are solid, on a scene whose unit is `unit`
    /// px; `None` where they are flat. All of it grows with their size.
    /// They stand on the plane of the text and come towards the eye, and
    /// past that goes a bevel, which leaves the outline as it is at the
    /// front and widens it behind; another goes back from that plane,
    /// where nothing says it does not.
    fn solidity(&mut self, id: Id, unit: f64) -> Option<Solid> {
        // This only opens the settings below it.
        self.seen(id, &["Extrusion"]);
        let size = self.fixed(id, "Size", self.usual_size()) * unit;
        let deep = self.number(id, "ExtrusionDepth", 0.0);
        let [bevel, wide] = ["BevelDepth", "BevelWidth"].map(|name| self.fixed(id, name, 0.0));
        let [bevel, wide] = [bevel, wide].map(|side| (side * size).max(0.0));
        let front = deep.scaled(size, bevel);
        if front.still().is_some_and(|front| front <= 0.0) {
            return None;
        }
        let side = (self.fixed(id, "UseOneMaterial", 1.0) == 0.0).then(|| {
            let parts = ["RedBevel", "GreenBevel", "BlueBevel"];
            let color = parts.map(|part| self.fixed(id, part, 1.0));
            let parts = [
                "SpecularRedBevel",
                "SpecularGreenBevel",
                "SpecularBlueBevel",
            ];
            let share = self.fixed(id, SHINES[1], SHINE) / self.strongest(id);
            let shine = parts.map(|part| self.fixed(id, part, 1.0) * share);
            Side {
                color: super::fill::color(&color),
                shine: super::fill::color(&shine),
                sharp: self.fixed(id, "SpecularExponentBevel", SHARP),
            }
        });
        let behind = bevel > 0.0 && wide > 0.0 && self.fixed(id, "BackBevel", 1.0) != 0.0;
        let depth = match behind {
            true => front.scaled(1.0, bevel),
            false => front.clone(),
        };
        Some(Solid {
            depth: self.stream(&[&depth], Kind::Numbers, number),
            front,
            wide,
            bevel,
            behind,
            side,
        })
    }

    /// The picture `id` takes of the scene it is wired to.
    pub(super) fn rendered(&mut self, id: Id) -> Option<Picture> {
        let size = self.size(id);
        let Source::Tool(port) = self.read(id, "SceneInput", Wants::Other) else {
            return None;
        };
        // What stretches the keys of all of it stretches its picture's.
        let (mut root, mut stretched) = (port.tool, Vec::new());
        while self.graph.tool(root).kind == "KeyStretcher" && stretched.len() < DEEPEST {
            stretched.push(root);
            match self.read(root, "Keyframes", Wants::Other) {
                Source::Tool(port) => root = port.tool,
                _ => return None,
            }
        }
        // What it draws with, how fine, and what else than a picture.
        let by = self.choice(id, "RendererType");
        let by = by.as_deref().unwrap_or("RendererSoftware").to_owned();
        let own = format!("{by}.");
        let others: Vec<String> = self
            .graph
            .tool(id)
            .inputs
            .iter()
            .map(|input| input.name.clone())
            .filter(|name| {
                let used = name.strip_prefix(&own);
                name.starts_with("Renderer") && used != Some("LightingEnabled")
            })
            .collect();
        self.asked.entry(id).or_default().extend(others);
        let on = |name: &str, lowering: &mut Self| {
            lowering.fixed(id, &format!("{by}.{name}"), 0.0) != 0.0
        };
        let lit = on("LightingEnabled", self);
        let shadows = lit && on("ShadowsEnabled", self);
        if stretched.is_empty()
            && let Some(picture) = self.sheeted(id, root, size, lit)
        {
            return Some(self.masked_by(id, picture));
        }
        let sources: Vec<Channel> = stretched.iter().map(|tool| self.stretch(*tool)).collect();
        let sources: Vec<&Channel> = sources.iter().collect();
        let mut picture = self.over(&sources, |lowering| {
            lowering.set(id, root, size, [lit, shadows])
        });
        for tool in stretched.into_iter().rev() {
            picture = self.restretched(tool, picture);
        }
        Some(self.masked_by(id, picture))
    }

    /// The scene that `root` gives as `id` sees it, a picture of `size`,
    /// with its lights on and their shadows cast as it says.
    fn set(&mut self, id: Id, root: Id, size: [f64; 2], [lit, shadows]: [bool; 2]) -> Picture {
        let zoom = size[1] / 2.0 / libm::tan(EYE.1.to_radians() / 2.0);
        let mut scene = Scene {
            layers: Vec::new(),
            middle: size.map(|side| side / 2.0),
            unit: zoom / EYE.0,
            lit,
            shadows,
            held_up: Vec::new(),
            shadowless: false,
            eye: None,
            near: NEAR,
            fades: None,
        };
        let before = self.unit.replace(scene.unit);
        self.staged(root, None, &mut scene, 0);
        self.unit = before;
        scene.layers.append(&mut scene.held_up);
        let cast = |layer: &Layer| {
            let mut groups = layer.properties.children.iter();
            groups.any(|child| matches!(child, Child::Group(g) if g.properties().any(|p| p.match_name == own_light::SHADOW)))
        };
        if scene.shadowless && scene.layers.iter().any(cast) {
            self.note(
                id,
                "the shadows of letters and of cylinders in a scene (left out)",
            );
        }
        let kinds = |scene: &Scene, kind| scene.layers.iter().any(|layer| layer.kind == kind);
        if lit && !kinds(&scene, LayerKind::Light) {
            // Without a light all of it is black, not as it is.
            let mut dark = self.layer("Dark", LayerKind::Light, self.span());
            dark.light_type = Some(LightType::Ambient);
            let none = Stream::Static(Kept::Number(0.0));
            let options = vec![Property::new("ADBE Light Intensity", none).into()];
            let options = Group::new("ADBE Light Options Group", options);
            dark.properties.children.push(options.into());
            scene.layers.push(dark);
        }
        let mut eye = scene.eye.take().unwrap_or_else(|| {
            let still = |value: f64| Stream::Static(Kept::Number(value));
            let mut eye = self.eye("Camera", still(zoom));
            let [x, y] = scene.middle;
            let place = Stream::Static(Kept::Vector3([x, y, -zoom]));
            transform_of(&mut eye).children = vec![Property::new("ADBE Position", place).into()];
            eye
        });
        let near = Channel::Still(scene.near);
        let mut depths = vec![(own_camera::NEAR, near)];
        if let Some([opaque, clear]) = scene.fades.take() {
            depths.push((own_camera::OPAQUE, opaque));
            depths.push((own_camera::CLEAR, clear));
        }
        for (name, depth) in depths {
            let depth = depth.scaled(scene.unit, 0.0);
            let depth = self.stream(&[&depth], Kind::Numbers, |v| number(&[v[0].max(0.0)]));
            group_of(&mut eye, "ADBE Camera Options Group")
                .children
                .push(Property::new(name, depth).into());
        }
        scene.layers.push(eye);
        let picture = Picture {
            size,
            layers: scene.layers,
            single: None,
        };
        self.whole(id, picture, false)
    }

    /// A camera called `name` whose picture is `zoom` px away from it.
    fn eye(&mut self, name: &str, zoom: Stream) -> Layer {
        let mut eye = self.layer(name, LayerKind::Camera, self.span());
        let options = vec![Property::new("ADBE Camera Zoom", zoom).into()];
        let options = Group::new("ADBE Camera Options Group", options);
        eye.properties.children.push(options.into());
        eye
    }

    /// What the camera `id` sees, hung from `parent`: the scene is seen by
    /// the first it holds.
    fn seen_by(&mut self, id: Id, parent: Option<u32>, scene: &mut Scene) {
        if scene.eye.is_some() {
            self.note(id, "a scene of several cameras (its first)");
            return self.unless_read(id);
        }
        // How far it sees from the foot of the picture to its top; what it
        // is said to be made of only leads to that.
        let angle = self.number(id, "AoV", EYE.1);
        let high = scene.middle[1];
        let away = |angle: f64| high / libm::tan(angle.clamp(0.1, 179.0).to_radians() / 2.0);
        let zoom = match angle.still() {
            Some(angle) => Channel::Still(away(angle)),
            None => Channel::each_frame(self.clock, super::computed::CLOSE, |frame| {
                away(angle.at(frame))
            }),
        };
        scene.near = self.fixed(id, "PerspNearClip", NEAR);
        // The picture it holds up before it, as wide as it sees there, is
        // measured as one.
        let unit = self.unit.take();
        let held = self.wired(id, "ImageInput");
        self.unit = unit;
        let held = held.map(|picture| (picture, self.number(id, "IDepth", HELD)));
        let look = (held.is_some() && scene.lit).then(|| self.material_of(id, "MtlStdInputs."));
        self.unless_read(id);
        let seen = zoom.clone();
        let zoom = self.stream(&[&zoom], Kind::Numbers, number);
        let holds = self.hung(id, parent, scene);
        let name = self.graph.tool(id).name.clone();
        if let Some((picture, away)) = held {
            let [wide, tall] = picture.size;
            if wide > 0.0 && tall > 0.0 {
                let away = away.scaled(scene.unit, 0.0);
                let across = 2.0 * scene.middle[0] / wide * 100.0;
                let grown = match (seen.still(), away.still()) {
                    (Some(zoom), _) => away.scaled(across / zoom, 0.0),
                    _ => Channel::each_frame(self.clock, super::computed::CLOSE, |frame| {
                        away.at(frame) / seen.at(frame) * across
                    }),
                };
                let item = self.item(&name, picture);
                let mut sheet = self.showing(id, item, [wide, tall]).layers.remove(0);
                sheet.switches.three_d = true;
                sheet.parent = holds;
                let at = if holds.is_some() {
                    [0.0; 2]
                } else {
                    scene.middle
                };
                let vector = |v: &[f64]| Kept::Vector3([v[0], v[1], v[2]]);
                let sides = at.map(Channel::Still);
                let place = self.stream(&[&sides[0], &sides[1], &away], Kind::Straight, vector);
                let grown = self.stream(&[&grown], Kind::Numbers, |v| {
                    Kept::Vector3([v[0] / 100.0; 3])
                });
                let anchor = Stream::Static(Kept::Vector3([0.5, 0.5, 0.0]));
                transform_of(&mut sheet).children = vec![
                    Property::new("ADBE Anchor Point", anchor).into(),
                    Property::new("ADBE Position", place).into(),
                    Property::new("ADBE Scale", grown).into(),
                ];
                sheet.properties.children.extend(look.map(Child::from));
                scene.held_up.push(sheet);
            }
        }
        let mut eye = self.eye(&name, zoom);
        eye.parent = holds;
        let [x, y] = if holds.is_some() {
            [0.0; 2]
        } else {
            scene.middle
        };
        let place = Stream::Static(Kept::Vector3([x, y, 0.0]));
        transform_of(&mut eye).children = vec![Property::new("ADBE Position", place).into()];
        scene.eye = Some(eye);
    }

    /// Marks what else `id` states as read: it changes nothing here.
    fn unless_read(&mut self, id: Id) {
        let names: Vec<String> = self
            .graph
            .tool(id)
            .inputs
            .iter()
            .map(|input| input.name.clone())
            .filter(|name| !name.starts_with(MOVE))
            .collect();
        self.asked.entry(id).or_default().extend(names);
    }

    /// Puts what the tool `id` gives of a scene into `scene`, hung from the
    /// null `parent`.
    fn staged(&mut self, id: Id, parent: Option<u32>, scene: &mut Scene, deep: usize) {
        if deep >= DEEPEST {
            let what = format!("a scene wired more than {DEEPEST} deep (left out)");
            return self.note(id, what);
        }
        let kind = self.graph.tool(id).kind.as_str();
        let light = LIGHTS.iter().find(|(name, _)| *name == kind);
        if self.graph.tool(id).off {
            return self.staged_from(id, "SceneInput", parent, scene, deep);
        }
        match kind {
            "Merge3D" => {
                let parent = self.hung(id, parent, scene);
                let mut inputs: Vec<(u32, String)> = self
                    .graph
                    .tool(id)
                    .inputs
                    .iter()
                    .filter_map(|input| {
                        let number = input.name.strip_prefix("SceneInput")?.parse().ok()?;
                        Some((number, input.name.clone()))
                    })
                    .collect();
                inputs.sort();
                self.seen(id, &["PassThroughLights"]);
                for (_, name) in inputs {
                    self.staged_from(id, &name, parent, scene, deep);
                }
            }
            "Transform3D" => {
                let parent = self.hung(id, parent, scene);
                self.staged_from(id, "SceneInput", parent, scene, deep);
            }
            "KeyStretcher" => {
                self.note(id, "keys stretched within a scene (as they are)");
                self.staged_from(id, "Keyframes", parent, scene, deep);
            }
            // It fades what comes too near to the eye, or goes too far.
            "SoftClip" => {
                let fades = [
                    ("OpaqueDistance", FADES.0),
                    ("TransparentDistance", FADES.1),
                ]
                .map(|(name, usual)| self.number(id, name, usual));
                if scene.fades.replace(fades).is_some() || !scene.layers.is_empty() {
                    self.note(id, "a fade of a part of a scene (of all of it)");
                }
                self.staged_from(id, "SceneInput", parent, scene, deep);
            }
            "PipeRouter" => self.staged_from(id, "Input", parent, scene, deep),
            "Text3D" => self.stood_words(id, parent, scene),
            "Shape3D" => self.shaped(id, parent, scene),
            "Camera3D" => self.seen_by(id, parent, scene),
            _ => match light {
                Some((_, kind)) if scene.lit => self.light(id, *kind, parent, scene),
                Some(_) => {
                    self.asked.remove(&id);
                }
                None => {
                    self.note(id, format!("`{kind}` in a scene (left out)"));
                    self.asked.remove(&id);
                }
            },
        }
    }

    /// As [`Lowering::staged`], what the input `name` of `id` is wired to.
    fn staged_from(
        &mut self,
        id: Id,
        name: &str,
        parent: Option<u32>,
        scene: &mut Scene,
        deep: usize,
    ) {
        if let Source::Tool(port) = self.read(id, name, Wants::Other) {
            self.staged(port.tool, parent, scene, deep + 1);
        }
    }

    /// The null that what `id` holds hangs from, which stands as `id` does:
    /// `parent`, where it stands as that.
    fn hung(&mut self, id: Id, parent: Option<u32>, scene: &mut Scene) -> Option<u32> {
        let held = parent.is_some();
        let stands = self.stationed(id, held, held, [0.0; 2], scene);
        if stands.is_empty() {
            return parent;
        }
        let name = self.graph.tool(id).name.clone();
        let mut null = self.null(&name, parent);
        transform_of(&mut null).children = stands;
        let id = null.id;
        scene.layers.push(null);
        Some(id)
    }

    /// How `id` stands in what holds it, or in the picture where it is not
    /// `held`, its middle `origin` px from its own start; nothing where it
    /// `may_rest` and stands as what holds it does.
    fn stationed(
        &mut self,
        id: Id,
        may_rest: bool,
        held: bool,
        origin: [f64; 2],
        scene: &Scene,
    ) -> Vec<Child> {
        let named = |name: &str| format!("{MOVE}{name}");
        let side =
            |name: &str, usual: f64, lowering: &mut Self| lowering.number(id, &named(name), usual);
        let axes = ["X", "Y", "Z"];
        let [x, y, z] = axes.map(|axis| side(&format!("Translate.{axis}"), 0.0, self));
        let turns = axes.map(|axis| side(&format!("Rotate.{axis}"), 0.0, self));
        let about = axes.map(|axis| side(&format!("Pivot.{axis}"), 0.0, self));
        let locked = self.fixed(id, &named("ScaleLock"), 1.0) != 0.0;
        let scales = match locked {
            true => {
                let all = side("Scale.X", 1.0, self);
                self.seen(id, &[&named("Scale.Y"), &named("Scale.Z")]);
                [all.clone(), all.clone(), all]
            }
            false => axes.map(|axis| side(&format!("Scale.{axis}"), 1.0, self)),
        };
        let order = self.choice(id, &named("Rotate.RotOrder"));
        if order.is_some_and(|order| order != "XYZ") {
            self.note(id, "turns in another order than about X, Y and Z");
        }
        self.seen(id, &[&named("ScaleLock")]);
        let zero = Channel::Still(0.0);
        let one = Channel::Still(1.0);
        let at_rest = [&x, &y, &z].into_iter().all(|side| *side == zero)
            && turns.iter().chain(&about).all(|side| *side == zero)
            && scales.iter().all(|side| *side == one);
        if may_rest && at_rest {
            return Vec::new();
        }
        let unit = scene.unit;
        let middle = if held { [0.0; 2] } else { scene.middle };
        let vector = |v: &[f64]| Kept::Vector3([v[0], v[1], v[2]]);
        // A pivot moves nothing at rest.
        let shifted = |lowering: &Self, side: &Channel, pivot: &Channel, by: f64, more: f64| match (
            side.still(),
            pivot.still(),
        ) {
            (_, Some(pivot)) => side.scaled(by, pivot * by + more),
            (Some(side), None) => pivot.scaled(by, side * by + more),
            (None, None) => Channel::each_frame(lowering.clock, super::computed::CLOSE, |frame| {
                (side.at(frame) + pivot.at(frame)) * by + more
            }),
        };
        let place = [
            shifted(self, &x, &about[0], unit, middle[0]),
            shifted(self, &y, &about[1], -unit, middle[1]),
            shifted(self, &z, &about[2], -unit, 0.0),
        ];
        let anchor = [
            about[0].scaled(unit, origin[0]),
            about[1].scaled(-unit, origin[1]),
            about[2].scaled(-unit, 0.0),
        ];
        let anchor = self.stream(&anchor.each_ref(), Kind::Straight, vector);
        let place = self.stream(&place.each_ref(), Kind::Straight, vector);
        let mut found: Vec<Child> = vec![
            Property::new("ADBE Anchor Point", anchor).into(),
            Property::new("ADBE Position", place).into(),
        ];
        if scales.iter().any(|side| *side != one) {
            let scale = self.stream(&scales.each_ref(), Kind::Numbers, vector);
            found.push(Property::new("ADBE Scale", scale).into());
        }
        let [across, up, on] = turns;
        let turns = [across, up.scaled(-1.0, 0.0), on.scaled(-1.0, 0.0)];
        let names = ["ADBE Rotate X", "ADBE Rotate Y", "ADBE Rotate Z"];
        for (name, turn) in names.into_iter().zip(self.stood(&turns)) {
            if let Some(turn) = turn {
                found.push(Property::new(name, turn).into());
            }
        }
        found
    }

    /// Stands the words of `id` in `scene`, hung from `parent`.
    fn stood_words(&mut self, id: Id, parent: Option<u32>, scene: &mut Scene) {
        scene.shadowless = true;
        let half = scene.unit / 2.0;
        let stands = self.stationed(id, false, parent.is_some(), [half; 2], scene);
        let Some(picture) = self.words(id) else {
            return;
        };
        let solid = self.solidity(id, scene.unit);
        let name = self.graph.tool(id).name.clone();
        let mut null = self.null(&name, parent);
        transform_of(&mut null).children = stands;
        let mut holds = null.id;
        scene.layers.push(null);
        if let Some(solid) = &solid {
            let before = self.before(&name, &solid.front, holds);
            holds = before.id;
            scene.layers.push(before);
        }
        let look = scene.lit.then(|| self.material(id));
        for mut layer in picture.layers {
            layer.switches.three_d = true;
            if layer.parent.is_none() {
                layer.parent = Some(holds);
            }
            if let Some(solid) = &solid {
                Self::made_solid(&mut layer, solid);
            }
            layer
                .properties
                .children
                .extend(look.clone().map(Child::from));
            scene.layers.push(layer);
        }
    }

    /// Stands the shape `id` in `scene`, hung from `parent`.
    fn shaped(&mut self, id: Id, parent: Option<u32>, scene: &mut Scene) {
        let shape = self.choice(id, "Shape");
        let shape = shape.as_deref().unwrap_or("SurfacePlaneInputs");
        // How finely the original cuts it, and what else than its picture it
        // gives.
        let others: Vec<String> = self
            .graph
            .tool(id)
            .inputs
            .iter()
            .map(|input| input.name.clone())
            .filter(|name| {
                let last = name.rsplit('.').next().unwrap_or_default();
                let nests = ["Nest", "MaterialIDNest", "MaterialID", "ObjectID"];
                last.starts_with("SubdivisionLevel") || nests.contains(&last)
            })
            .collect();
        match shape {
            "SurfaceCylinderInputs" => self.rolled(id, parent, scene),
            "SurfaceSphereInputs" => self.ball(id, parent, scene),
            "SurfacePlaneInputs" => self.sheet(id, parent, scene),
            _ => {
                let what = shape
                    .trim_start_matches("Surface")
                    .trim_end_matches("Inputs");
                let what = format!("a `{what}` in a scene (left out)");
                self.note(id, what);
                self.asked.remove(&id);
                return;
            }
        }
        self.asked.entry(id).or_default().extend(others);
    }

    /// The colour of the shape `id` where no picture is on it.
    fn coat(&mut self, id: Id) -> Color {
        let [r, g, b] = ["Red", "Green", "Blue"]
            .map(|part| self.fixed(id, &format!("MtlStdInputs.Diffuse.Color.{part}"), 1.0));
        Color { r, g, b, a: 1.0 }
    }

    /// The picture on the shape `id`: what is wired to it, or a sheet of its
    /// colour, as large as `size` says.
    fn coated(&mut self, id: Id, size: [f64; 2]) -> Picture {
        // It is a picture of its own, measured as one.
        let unit = self.unit.take();
        let given = self.wired(id, "MaterialInput");
        self.unit = unit;
        given.unwrap_or_else(|| {
            let color = self.coat(id);
            self.plain(id, size, color, self.span())
        })
    }

    /// Stands the ball `id` in `scene`, hung from `parent`, or the part of it
    /// its sweep leaves ([D489]).
    ///
    /// [D489]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D489-a-sphere-may-be-swept-part-of-the-way-round.md
    fn ball(&mut self, id: Id, parent: Option<u32>, scene: &mut Scene) {
        let named = |name: &str| format!("SurfaceSphereInputs.{name}");
        let radius = self.fixed(id, &named("Radius"), BALL).max(0.0) * scene.unit;
        let [start, end] = [("StartSweep", 0.0), ("EndSweep", 360.0)]
            .map(|(name, usual)| self.number(id, &named(name), usual));
        // What the original draws leaves them out.
        self.seen(id, &[&named("StartLatitude"), &named("EndLatitude")]);
        if self.graph.wired(id, "MaterialInput") {
            self.note(id, "a picture on a ball (its colour)");
        }
        let color = super::fill::clamped(self.coat(id));
        let stands = self.stationed(id, false, parent.is_some(), [0.0; 2], scene);
        if radius <= 0.0 {
            return;
        }
        let name = self.graph.tool(id).name.clone();
        let span = self.drawn_span(id);
        let mut ball = self.layer(&name, LayerKind::Av, span);
        ball.switches.three_d = true;
        ball.parent = parent;
        transform_of(&mut ball).children = stands;
        let still = |name: &str, value: Kept| Property::new(name, Stream::Static(value)).into();
        let mut own: Vec<Child> = vec![
            still(own_ball::RADIUS, Kept::Number(radius)),
            still(own_ball::COLOR, Kept::Color(color)),
        ];
        for (name, usual, side) in [(own_ball::START, 0.0, start), (own_ball::END, 360.0, end)] {
            if side.still() != Some(usual) {
                let side = self.stream(&[&side], Kind::Numbers, number);
                own.push(Property::new(name, side).into());
            }
        }
        let own = Group::new(own_ball::BALL, own);
        ball.properties.children.push(own.into());
        if scene.lit {
            let look = self.material_of(id, "MtlStdInputs.");
            ball.properties.children.push(look.into());
        }
        scene.layers.push(ball);
    }

    /// Stands the flat sheet `id` in `scene`, hung from `parent`.
    fn sheet(&mut self, id: Id, parent: Option<u32>, scene: &mut Scene) {
        let named = |name: &str| format!("SurfacePlaneInputs.{name}");
        let wide = self.fixed(id, &named("Width"), SHEET).max(0.0);
        let high = match self.fixed(id, &named("SizeLock"), 1.0) != 0.0 {
            true => {
                self.seen(id, &[&named("Height")]);
                wide
            }
            false => self.fixed(id, &named("Height"), SHEET).max(0.0),
        };
        let stands = self.stationed(id, false, parent.is_some(), [0.0; 2], scene);
        let size = [wide, high].map(|side| side * scene.unit);
        let picture = self.coated(id, size.map(|side| side.round().max(1.0)));
        let [across, down] = picture.size;
        if wide <= 0.0 || high <= 0.0 || across <= 0.0 || down <= 0.0 {
            return;
        }
        let name = self.graph.tool(id).name.clone();
        let mut null = self.null(&name, parent);
        transform_of(&mut null).children = stands;
        // A sheet of one colour is a layer that casts a shadow; a picture is
        // not.
        let mut sheet = match (picture.single, picture.layers) {
            (_, mut layers) if layers.len() == 1 && !self.graph.wired(id, "MaterialInput") => {
                layers.remove(0)
            }
            (single, layers) => {
                scene.shadowless = true;
                let picture = Picture {
                    size: [across, down],
                    layers,
                    single,
                };
                let item = self.item(&name, picture);
                self.showing(id, item, [across, down]).layers.remove(0)
            }
        };
        sheet.switches.three_d = true;
        sheet.parent = Some(null.id);
        scene.layers.push(null);
        let still = |name: &str, value: Kept| Property::new(name, Stream::Static(value)).into();
        transform_of(&mut sheet).children = vec![
            still("ADBE Anchor Point", Kept::Vector3([0.5, 0.5, 0.0])),
            still("ADBE Position", Kept::Vector3([0.0; 3])),
            still(
                "ADBE Scale",
                Kept::Vector3([size[0] / across, size[1] / down, 1.0]),
            ),
        ];
        if scene.lit {
            let look = self.material_of(id, "MtlStdInputs.");
            sheet.properties.children.push(look.into());
        }
        scene.layers.push(sheet);
    }

    /// Stands the cylinder `id` in `scene`, hung from `parent`, whose
    /// picture goes once round it, its middle to the left ([D462]).
    ///
    /// [D462]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D462-a-3d-layer-may-be-rolled-round-a-cylinder.md
    fn rolled(&mut self, id: Id, parent: Option<u32>, scene: &mut Scene) {
        const SHAPE: &str = "SurfaceCylinderInputs";
        scene.shadowless = true;
        let side = |name: &str, usual: f64, lowering: &mut Self| {
            lowering
                .fixed(id, &format!("{SHAPE}.{name}"), usual)
                .max(0.0)
        };
        let radius = side("Radius", CYLINDER.0, self);
        let high = side("Height", CYLINDER.1, self);
        let stands = self.stationed(id, false, parent.is_some(), [0.0; 2], scene);
        let picture = self.coated(id, self.frame);
        let [wide, tall] = picture.size;
        if radius <= 0.0 || high <= 0.0 || wide <= 0.0 || tall <= 0.0 {
            return;
        }
        let name = self.graph.tool(id).name.clone();
        let mut null = self.null(&name, parent);
        transform_of(&mut null).children = stands;
        let item = self.item(&name, picture);
        let mut rolled = self.showing(id, item, [wide, tall]).layers.remove(0);
        rolled.switches.three_d = true;
        rolled.parent = Some(null.id);
        scene.layers.push(null);
        // As far round as the picture is wide; its middle in shares of its
        // sides.
        let round = wide / std::f64::consts::TAU;
        let [across, down] = [radius / round, high / tall].map(|side| side * scene.unit);
        let still = |name: &str, value: Kept| Property::new(name, Stream::Static(value)).into();
        transform_of(&mut rolled).children = vec![
            // The depth of an anchor is in shares of the height ([D507]).
            still("ADBE Anchor Point", Kept::Vector3([0.5, 0.5, round / tall])),
            still("ADBE Position", Kept::Vector3([0.0; 3])),
            still("ADBE Scale", Kept::Vector3([across, down, across])),
            still("ADBE Rotate Y", Kept::Number(90.0)),
        ];
        let own = Group::new(
            own_solid::SOLID,
            vec![still(own_solid::ROLL, Kept::Number(360.0))],
        );
        rolled.properties.children.push(own.into());
        if scene.lit {
            let look = self.material_of(id, "MtlStdInputs.");
            rolled.properties.children.push(look.into());
        }
        scene.layers.push(rolled);
    }

    /// How strong the highlights are of the strongest of the materials of
    /// `id`.
    fn strongest(&mut self, id: Id) -> f64 {
        let one = self.fixed(id, "UseOneMaterial", 1.0) != 0.0;
        let [own, side] = SHINES.map(|name| self.fixed(id, name, SHINE));
        let strongest = if one { own } else { own.max(side) };
        if strongest > 0.0 { strongest } else { 1.0 }
    }

    /// How what `id` draws answers light.
    fn material(&mut self, id: Id) -> Group {
        // As strong as the strongest of its materials, and each a share of
        // that.
        let shine = self.strongest(id);
        let share = self.fixed(id, SHINES[0], SHINE) / shine;
        let sharp = self.fixed(id, "SpecularExponent", SHARP);
        let shine_of = ["SpecularRed", "SpecularGreen", "SpecularBlue"]
            .map(|part| self.number(id, part, 1.0).scaled(share, 0.0));
        self.answering(shine, sharp, &shine_of)
    }

    /// As [`Lowering::material`], of a shape.
    fn material_of(&mut self, id: Id, group: &str) -> Group {
        let side = |name: &str| format!("{group}Specular.{name}");
        let shine = self.fixed(id, &side("Intensity"), SHINE).max(0.0);
        let sharp = self.fixed(id, &side("Exponent"), SHARP);
        let shine_of = ["Red", "Green", "Blue"]
            .map(|part| self.number(id, &side(&format!("Color.{part}")), 1.0));
        let both = self.fixed(id, &format!("{group}UseTwoSidedLighting"), 0.0) != 0.0;
        let mut look = self.answering(shine, sharp, &shine_of);
        if !both {
            // Its back is lit as its front is ([D489]).
            let none = Stream::Static(Kept::Number(0.0));
            look.children
                .push(Property::new(own_light::TWO_SIDED, none).into());
        }
        look
    }

    /// What answers light with highlights as strong as `shine` and as tight
    /// as `sharp`, of the colour `shine_of`.
    fn answering(&mut self, shine: f64, sharp: f64, shine_of: &[Channel; 3]) -> Group {
        let shine_of = self.stream(&shine_of.each_ref(), Kind::Straight, super::fill::color);
        let still = |name: &str, value: f64| {
            Property::new(name, Stream::Static(Kept::Number(value))).into()
        };
        Group::new(
            "ADBE Material Options Group",
            vec![
                still("ADBE Ambient Coefficient", 100.0),
                still("ADBE Diffuse Coefficient", 100.0),
                still("ADBE Specular Coefficient", 100.0 * shine),
                // The import doubles it.
                still("ADBE Shininess Coefficient", sharp / 2.0),
                still("ADBE Metal Coefficient", 0.0),
                Property::new(own_light::SHINE, shine_of).into(),
            ],
        )
    }

    /// How much of its light the shadows of the light `id` take, how wide
    /// their soft edge is and how far a surface is let off its own, both as
    /// shares of how wide it shines ([D488]); `None` where it casts none, as
    /// where the scene shows none.
    ///
    /// [D488]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D488-a-spot-light-casts-shadows.md
    fn shadow_of(&mut self, id: Id, shown: bool) -> Option<[f64; 3]> {
        let named = |name: &str| format!("ShadowLightInputs3D.{name}");
        // What the original draws with leaves the colour out, and what is
        // cast exactly needs no more bias.
        let left = [
            "Nest",
            "ShadowColor.Red",
            "ShadowColor.Green",
            "ShadowColor.Blue",
            "AdditiveBias",
        ];
        for name in left {
            self.seen(id, &[&named(name)]);
        }
        let casts = self.fixed(id, &named("ShadowsEnabled"), 0.0) != 0.0;
        let (dark, fine, steps) = SHADOWS;
        let dark = self.fixed(id, &named("Density"), dark).clamp(0.0, 1.0);
        let fine = self.fixed(id, &named("ShadowMapSize"), fine).max(1.0);
        let steps = self.fixed(id, &named("MultiplicativeBias"), steps).max(0.0);
        let kind = self.choice(id, &named("SoftnessType"));
        let soft = self
            .fixed(id, &named("ConstantSoftness"), 0.0)
            .clamp(0.0, 1.0);
        let soft = match kind.as_deref() {
            None | Some("None") => 0.0,
            Some("Constant") => soft,
            Some(_) => {
                if shown && casts {
                    self.note(
                        id,
                        "a shadow that is softer the farther it falls (as sharp)",
                    );
                }
                0.0
            }
        };
        (shown && casts).then_some([dark, soft, (steps / fine).min(1.0)])
    }

    /// Puts the light `id` of the kind `kind` into `scene`.
    fn light(&mut self, id: Id, kind: LightType, parent: Option<u32>, scene: &mut Scene) {
        let name = self.graph.tool(id).name.clone();
        let span = self.drawn_span(id);
        let mut light = self.layer(&name, LayerKind::Light, span);
        light.light_type = Some(kind);
        light.parent = parent;
        let strength = self.number(id, "Intensity", 1.0).scaled(100.0, 0.0);
        let strength = self.stream(&[&strength], Kind::Numbers, number);
        let parts = ["Red", "Green", "Blue"].map(|part| self.number(id, part, 1.0));
        let color = self.stream(&parts.each_ref(), Kind::Straight, super::fill::color);
        let options: Vec<Child> = vec![
            Property::new("ADBE Light Intensity", strength).into(),
            Property::new("ADBE Light Color", color).into(),
        ];
        let mut options: Vec<Child> = options;
        let mut still = |name: &str, value: f64| {
            options.push(Property::new(name, Stream::Static(Kept::Number(value))).into());
        };
        // How it fades: not, with the distance or with its square, whole a
        // unit away.
        let decay = self.fixed(id, "DecayType", 0.0);
        if decay >= 1.0 && matches!(kind, LightType::Point | LightType::Spot) {
            let [(with, _), (squared, _)] = own_light::FALLOFFS;
            let falloff = if decay < 2.0 { with } else { squared };
            still("ADBE Light Falloff Type", falloff);
            still("ADBE Light Falloff Distance", scene.unit);
        }
        if kind == LightType::Spot {
            still("ADBE Light Cone Angle", self.fixed(id, "ConeAngle", CONE.0));
            still("ADBE Light Cone Feather 2", 0.0);
            still(own_light::SPILL, self.fixed(id, "PenumbraAngle", CONE.1));
            // What this draws with leaves it out.
            self.seen(id, &["Dropoff"]);
            if let Some([dark, soft, bias]) = self.shadow_of(id, scene.shadows) {
                still(own_light::SHADOW, dark);
                still(own_light::SOFTNESS, soft);
                still(own_light::BIAS, bias);
            }
        }
        let options = Group::new("ADBE Light Options Group", options);
        light.properties.children.push(options.into());
        let held = parent.is_some();
        let mut stands = self.stationed(id, false, held, [0.0; 2], scene);
        let named = |name: &str| format!("{MOVE}{name}");
        let aims = matches!(kind, LightType::Spot | LightType::Parallel)
            && self.fixed(id, &named("UseTarget"), 0.0) != 0.0;
        if aims {
            let [x, y, z] =
                ["X", "Y", "Z"].map(|axis| self.number(id, &named(&format!("Target.{axis}")), 0.0));
            let middle = if held { [0.0; 2] } else { scene.middle };
            let (unit, vector) = (scene.unit, |v: &[f64]| Kept::Vector3([v[0], v[1], v[2]]));
            let target = [
                x.scaled(unit, middle[0]),
                y.scaled(-unit, middle[1]),
                z.scaled(-unit, 0.0),
            ];
            let target = self.stream(&target.each_ref(), Kind::Straight, vector);
            // Where it aims stands in for the point it turns about.
            stands.remove(0);
            stands.insert(0, Property::new("ADBE Anchor Point", target).into());
            light.switches.orient = AutoOrient::TowardsPoint;
        }
        transform_of(&mut light).children = stands;
        scene.layers.push(light);
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/nodes/layers/scene.rs"]
mod tests;
