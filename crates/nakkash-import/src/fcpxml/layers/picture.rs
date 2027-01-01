//! What a clip shows, as a layer: its file, a colour, the sequence of a
//! compound or a multicam clip, or the clips joined into it.

use super::flow::Flow;
use super::rectangle::Rectangle;
use super::{Lowering, Part, Place, Stage};
use crate::fcpxml::model::{Asset, Clip, Content, Template};
use crate::fcpxml::value;
use crate::map::holds_one_picture;
use crate::model::{Color, Footage, ItemKind, Layer, LayerKind, Source};
use crate::timeline;

/// The key of the one value of the generator that fills the frame with a
/// colour. No other template has it, whatever name or path the file gives
/// the generator.
const COLOR: &str = "9999/10008/10006/2/1/1";

impl Template {
    /// The colour it fills the frame with, where that is all it does.
    pub(super) fn color(&self) -> Option<Color> {
        let param = self
            .params
            .iter()
            .find(|param| param.key.as_deref() == Some(COLOR));
        value::color(param.filter(|param| param.keys == 0)?.value.as_deref()?)
    }
}

impl Asset {
    /// How many seconds its file runs: none for a picture. An asset names one
    /// file, never a sequence of them, so what the project states for a
    /// picture is only how long a clip of it lasts unless it says otherwise.
    fn runs(&self) -> f64 {
        match self.path.as_deref().is_some_and(holds_one_picture) {
            true => 0.0,
            false => self.duration,
        }
    }
}

/// What a clip's layer shows.
pub(super) struct Shown {
    item: u32,
    /// Its size, in px.
    pub(super) size: [f64; 2],
    /// The clock of its source; none for what stands still.
    flow: Option<Flow>,
    /// The clip's sound, where the layer can play it too.
    voiced: bool,
}

impl<'p> Lowering<'p> {
    /// Shows `clip`, which plays at `place` by the clock `flow`, on `stage`.
    /// Whether its layer plays its sound too.
    pub(super) fn picture(
        &mut self,
        stage: &mut Stage<'p>,
        place: &Place<'p>,
        clip: &'p Clip,
        flow: &Flow,
    ) -> bool {
        let Some(shown) = self.shown(stage, place, clip, flow) else {
            return false;
        };
        let mut layer = Layer::new(
            self.numbers.next(),
            &place.clip.name,
            LayerKind::Av,
            place.shows(),
        );
        layer.source = Some(shown.item);
        layer.switches.enabled = place.clip.enabled;
        // A sound that starts or ends apart from its picture is a layer of
        // its own.
        let voiced = shown.voiced && place.shows() == place.plays();
        layer.switches.audio = voiced && place.clip.enabled;
        if let Some(flow) = &shown.flow {
            flow.drive(&mut layer);
        }
        let mut layer = self.placed(stage, place, layer, shown.size);
        if voiced {
            self.volume(stage, &mut layer, place, clip);
        }
        stage.layers.push((place.lanes.clone(), layer));
        voiced
    }

    /// What `clip` shows, its item added when it is new.
    fn shown(
        &mut self,
        stage: &Stage<'p>,
        place: &Place<'p>,
        clip: &'p Clip,
        flow: &Flow,
    ) -> Option<Shown> {
        match &clip.content {
            Content::Asset { id } => {
                let asset = self.project.assets.get(id).filter(|asset| asset.picture)?;
                let known = asset.size.iter().all(|side| *side > 0);
                let size = match known {
                    true => asset.size,
                    false => {
                        self.note(
                            &place.at,
                            "a picture whose size the file does not state (stretched over the \
                             frame)",
                        );
                        stage.size.map(|side| side as u32)
                    }
                };
                let first = asset.start;
                Some(Shown {
                    item: self.file(id, size),
                    size: size.map(f64::from),
                    flow: (asset.runs() > 0.0).then(|| flow.clone().read(|shows| shows - first)),
                    voiced: false,
                })
            }
            Content::Generator(template) => Some(Shown {
                item: self.generated(stage, place, template)?,
                size: stage.size,
                flow: None,
                voiced: false,
            }),
            Content::Compound { id } => {
                let whole = clip.sound.then_some(0);
                self.sequence_shown(stage, place, id, flow, Some(0), whole)
            }
            Content::Multicam { id, picture, sound } => {
                let index = self.index.get(id.as_str()).copied();
                let angle = |angle: &Option<String>| self.angle(index?, angle.as_deref()?);
                let (picture, sound) = (angle(picture), angle(sound).filter(|_| clip.sound));
                self.sequence_shown(stage, place, id, flow, picture, sound)
            }
            Content::Joined { clips } => {
                let empty =
                    |clip: &Clip| matches!(clip.content, Content::Gap) && clip.connected.is_empty();
                if clips.iter().all(empty) {
                    return None;
                }
                let (item, first) = self.joined(stage, place, clips, false);
                Some(Shown {
                    item,
                    size: stage.size,
                    flow: Some(flow.clone().read(|shows| shows - first)),
                    voiced: clip.sound,
                })
            }
            Content::Title { template, texts } => Some(Shown {
                item: self.title(stage, place, template, texts)?,
                size: stage.size,
                flow: None,
                voiced: false,
            }),
            Content::Gap
            | Content::Missing { .. }
            | Content::Storyline { .. }
            | Content::Caption { .. } => None,
        }
    }

    /// The angle called `id` of the sequence `index`, by its place.
    pub(super) fn angle(&self, index: usize, id: &str) -> Option<usize> {
        let angles = &self.project.sequences[index].angles;
        angles
            .iter()
            .position(|angle| angle.id.as_deref() == Some(id))
    }

    /// The angle `picture` of the sequence `id`, with its sound where `sound`
    /// is the same.
    fn sequence_shown(
        &mut self,
        stage: &Stage<'p>,
        place: &Place<'p>,
        id: &str,
        flow: &Flow,
        picture: Option<usize>,
        sound: Option<usize>,
    ) -> Option<Shown> {
        let shown = self.nested(stage, id).ok()?;
        let sequence = &self.project.sequences[shown];
        let picture = picture?;
        let size = timeline::sides(sequence.size).unwrap_or(timeline::FALLBACK_SIZE);
        Some(Shown {
            item: self.part(shown, Part::Whole(picture)),
            size: size.map(f64::from),
            flow: Some(self.of_sequence(shown, place, flow)),
            voiced: sound == Some(picture),
        })
    }

    /// The seconds the sequence `index` shows by the clock `flow` of the
    /// clip at `place` that shows it.
    pub(super) fn of_sequence(&self, index: usize, place: &Place<'p>, flow: &Flow) -> Flow {
        let sequence = &self.project.sequences[index];
        flow.clone()
            .read(|shows| sequence.since(shows, place.start))
    }

    /// The footage item of the asset `id`, `size` px large: 0 for its sound.
    pub(super) fn file(&mut self, id: &'p str, size: [u32; 2]) -> u32 {
        if let Some(item) = self.footage.get(&(id, size)) {
            return *item;
        }
        let asset = &self.project.assets[id];
        let item = self.item(
            &asset.name,
            ItemKind::Footage(Footage {
                width: size[0],
                height: size[1],
                pixel_aspect: asset.pixel_aspect,
                frame_rate: asset.frame_rate,
                duration: asset.runs(),
                alpha: crate::model::AlphaMode::Straight,
                source: Source::File {
                    path: asset.path.clone().filter(|path| !path.is_empty()),
                },
            }),
        );
        self.footage.insert((id, size), item);
        item
    }

    /// The item of the picture `template` makes, where the file states all it
    /// draws, a colour or a rectangle: it does not hold what draws any other.
    fn generated(
        &mut self,
        stage: &Stage<'p>,
        place: &Place<'p>,
        template: &'p Template,
    ) -> Option<u32> {
        if let Some(rectangle) = Rectangle::of(template) {
            return Some(self.rectangle(stage, place, &rectangle));
        }
        let Some(color) = template.color() else {
            let effect = self.project.effects.get(&template.effect);
            let name = effect.map_or("", |effect| effect.name.as_str());
            self.note(
                &place.at,
                format!("the generator `{name}`, which is not in the file (drawn as nothing)"),
            );
            return None;
        };
        Some(self.coloured(&place.clip.name, stage.size, color))
    }

    /// The item of a frame of `size` px filled with `color`.
    pub(super) fn coloured(&mut self, name: &str, size: [f64; 2], color: Color) -> u32 {
        let [width, height] = size.map(|side| side as u32);
        self.item(
            name,
            ItemKind::Footage(Footage {
                width,
                height,
                pixel_aspect: 1.0,
                frame_rate: 0.0,
                duration: 0.0,
                alpha: crate::model::AlphaMode::Straight,
                source: Source::Solid { color },
            }),
        )
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/fcpxml/layers/picture.rs"]
mod tests;
