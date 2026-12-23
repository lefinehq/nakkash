//! From the file's elements to the [`Project`] model: which element holds
//! what. Objects, parameters and behaviours are matched by their numbers and
//! codes, since their names are in the language the application ran in.

use std::collections::{BTreeMap, HashMap};

use roxmltree::{Document, Node as Element};

use super::kinds;
use super::model::{
    Extra, File, Key, Kind, LinkPart, Marker, Node, Outline, Param, Plugin, Point, Problem,
    Project, Published, Run, Style, Target, Text, Timing, Track, Widget, WidgetKind,
};
use super::value::{self, number, whole};
use crate::model::Color;
use crate::xml::Reach;

/// The most objects, or parameters, inside one another. The deepest file at
/// hand nests 47 objects.
const DEEPEST: usize = 128;
/// The most problems named one by one.
const MAX_PROBLEMS: usize = 1000;

/// A parameter with this set is switched off, and with it the part of its
/// object it stands for: an outline, a shadow.
const OFF: u64 = 0x8000;

/// The parameter that holds the words of a text.
const WORDS: [u64; 2] = [2, 369];
/// The parameter that holds the styles of a text's paragraphs.
const PARAGRAPHS: [u64; 2] = [2, 354];
/// The parameter that is the value of a control.
const CONTROL: [u64; 2] = [2, 100];
/// The parameters of a file that say how large it is.
const FILE_SIZE: [[u64; 2]; 2] = [[2, 114], [2, 115]];

/// The elements of an object that say nothing of its picture: how it is
/// shown in the panels, and what is worked out from the rest.
const PANEL: [&str; 16] = [
    "aspectRatio",
    "baseFlags",
    "copyFlags",
    "crawlMarginsCached",
    "flags",
    "foldFlags",
    "host",
    "isNamed",
    "isShapeStyle",
    "locked",
    "paragraphMarginsCached",
    "presetName",
    "previewHeight",
    "previewWidth",
    "scrollMarginsCached",
    "validTracks",
];
/// More of them, which say what is read elsewhere or changes nothing.
const KNOWN: [&str; 14] = [
    "affecting",
    "creationDuration",
    "linkedobjects",
    "mediaID",
    "missingDynamicRangeType",
    "numberOfPages",
    "numberOfTracks",
    "referencedObjectID",
    "region",
    "relativeURL",
    "snapshot",
    "textPathModified",
    "material",
    "sourceParentChannelRef",
];

/// Reads the whole file.
pub(super) fn decode(document: &Document<'_>) -> Project {
    let root = document.root_element();
    let kinds = root
        .all("factory")
        .filter_map(|factory| {
            let name = factory.text_of("description").unwrap_or("unnamed");
            let code = factory.attribute("uuid").unwrap_or_default();
            Some((factory.attribute("id")?, kinds::kind(code, name)))
        })
        .collect();
    let mut reader = Reader {
        kinds,
        places: 0,
        params: 0,
        at: Vec::new(),
        problems: Vec::new(),
        skipped: BTreeMap::new(),
    };
    let scene = root.child("scene");
    let settings = scene.and_then(|scene| scene.child("sceneSettings"));
    let setting = |name: &str| number(settings?.text_of(name)?);
    let side = |name: &str, usual: u32| {
        setting(name)
            .filter(|side| (1.0..=f64::from(u32::MAX)).contains(side))
            .map_or(usual, |side| side.round() as u32)
    };
    let rate = setting("frameRate").filter(|rate| (0.1..=1000.0).contains(rate));
    let rate = rate.unwrap_or_else(|| {
        reader.problem("the frame rate, which does not read (taken as 30)");
        30.0
    });
    // Rates a thousandth slow are kept as the whole one and a flag.
    let slowed = setting("NTSC").is_some_and(|flag| flag != 0.0) && rate.fract() == 0.0;
    let color = settings.and_then(|settings| settings.child("backgroundColor"));
    let part = |name: &str| {
        let part = color.and_then(|color| number(color.attribute(name)?));
        part.unwrap_or(0.0).clamp(0.0, 1.0)
    };
    let nodes = scene
        .into_iter()
        .flat_map(|scene| scene.children().filter(Element::is_element))
        .filter_map(|element| reader.object(element))
        .collect();
    let published = scene
        .and_then(|scene| scene.child("publishSettings"))
        .into_iter()
        .flat_map(|settings| settings.all("target"))
        .filter_map(|target| {
            Some(Published {
                name: target.attribute("name").unwrap_or_default().to_owned(),
                object: whole(target.attribute("object")?)?,
                channel: value::channel(target.attribute("channel").unwrap_or_default()),
            })
        })
        .collect();
    let markers = scene
        .and_then(|scene| scene.child("timemarkerset"))
        .into_iter()
        .flat_map(|set| set.all("timemarker"))
        .filter_map(|marker| {
            Some(Marker {
                time: value::time(marker.text_of("inpoint")?)?,
                kind: marker.text_of("type").and_then(whole).unwrap_or_default(),
            })
        })
        .collect();
    Project {
        version: root.text_of("displayversion").map(str::to_owned),
        size: [side("width", 1920), side("height", 1080)],
        frame_rate: match slowed {
            true => rate * 1000.0 / 1001.0,
            false => rate,
        },
        frames: setting("duration").unwrap_or(0.0).clamp(0.0, 1e9),
        pixel_aspect: setting("pixelAspectRatio")
            .filter(|aspect| (0.01..=100.0).contains(aspect))
            .unwrap_or(1.0),
        background: Color {
            r: part("red"),
            g: part("green"),
            b: part("blue"),
            a: 1.0,
        },
        background_mode: setting("backgroundMode").unwrap_or(0.0) as i64,
        published,
        markers,
        nodes,
        places: reader.places,
        params: reader.params,
        problems: reader.problems,
        skipped: reader.skipped,
    }
}

/// The walk over the file's elements.
struct Reader<'d> {
    /// The kinds of object by their numbers in this file.
    kinds: HashMap<&'d str, Kind>,
    /// How many objects were read.
    places: usize,
    /// How many parameters.
    params: usize,
    /// The names of the objects around the one that is read.
    at: Vec<String>,
    problems: Vec<Problem>,
    skipped: BTreeMap<String, usize>,
}

impl<'d> Reader<'d> {
    /// Notes `what` of the object that is read.
    fn problem(&mut self, what: impl Into<String>) {
        if self.problems.len() < MAX_PROBLEMS {
            self.problems.push(Problem {
                at: match self.at.is_empty() {
                    true => "project".to_owned(),
                    false => self.at.join("/"),
                },
                what: what.into(),
            });
        }
    }

    fn skip(&mut self, name: &str) {
        *self.skipped.entry(name.to_owned()).or_default() += 1;
    }

    /// The object `element` is, when it is one.
    fn object<'a>(&mut self, element: Element<'a, 'd>) -> Option<Node>
    where
        'd: 'a,
    {
        let own = element
            .attribute("factoryID")
            .and_then(|id| self.kinds.get(id))
            .cloned();
        let kind = match element.tag_name().name() {
            // Those that are of one kind only do not say so.
            "layer" | "group" => Kind::Group,
            "footage" => Kind::Media,
            "clip" => Kind::Clip,
            "audio" | "audioTrack" => Kind::Audio,
            "scenenode" | "behavior" | "filter" | "mask" => {
                own.unwrap_or_else(|| Kind::Other("unnamed".to_owned()))
            }
            _ => return None,
        };
        let name = element.attribute("name").unwrap_or_default().to_owned();
        if self.at.len() >= DEEPEST {
            self.problem(format!("objects nested deeper than {DEEPEST} (left out)"));
            return None;
        }
        self.at.push(name.clone());
        let place = self.places;
        self.places += 1;
        let mut node = Node {
            id: element.attribute("id").and_then(whole),
            name,
            enabled: element.text_of("enabled") != Some("0"),
            timing: self.timing(element),
            params: self.params(element, 0),
            extra: Extra::None,
            children: Vec::new(),
            behaviors: Vec::new(),
            filters: Vec::new(),
            masks: Vec::new(),
            place,
            kind,
        };
        node.extra = self.extra(element, &node);
        for inner in element.children().filter(Element::is_element) {
            let tag = inner.tag_name().name();
            let list = match tag {
                "scenenode" | "layer" | "group" | "clip" | "audioTrack" => &mut node.children,
                "behavior" => &mut node.behaviors,
                "filter" => &mut node.filters,
                "mask" => &mut node.masks,
                "parameter" | "timing" | "enabled" => continue,
                "style" | "styleRun" | "paragraphStyle" if node.kind == Kind::Text => continue,
                "pathURL" | "missingWidth" | "missingHeight" | "missingDuration" => continue,
                "channelBehavior" | "expressionChannels" | "dynamicChannelIDSet" => continue,
                tag if PANEL.contains(&tag) || KNOWN.contains(&tag) => continue,
                tag => {
                    self.skip(tag);
                    continue;
                }
            };
            list.extend(self.object(inner));
        }
        self.at.pop();
        Some(node)
    }

    /// When `element` shows.
    fn timing(&mut self, element: Element<'_, 'd>) -> Option<Timing> {
        let timing = element.child("timing")?;
        let time = |name: &str| value::time(timing.attribute(name)?);
        let read = (time("in"), time("out"), time("offset"));
        let (Some(start), Some(last), Some(offset)) = read else {
            self.problem("when it shows, which does not read (all along)");
            return None;
        };
        Some(Timing {
            start,
            last,
            offset,
        })
    }

    /// The parameters right in `element`, `depth` deep.
    fn params(&mut self, element: Element<'_, 'd>, depth: usize) -> Vec<Param> {
        if depth >= DEEPEST {
            self.problem(format!(
                "parameters nested deeper than {DEEPEST} (left out)"
            ));
            return Vec::new();
        }
        element
            .children()
            .filter(|inner| inner.has_tag_name("parameter"))
            .filter_map(|inner| self.param(inner, depth))
            .collect()
    }

    fn param(&mut self, element: Element<'_, 'd>, depth: usize) -> Option<Param> {
        let id = element.attribute("id").and_then(whole)?;
        let name = element.attribute("name").unwrap_or_default().to_owned();
        let flags = element.attribute("flags").or(element.text_of("flags"));
        let place = self.params;
        self.params += 1;
        // The keys are in a curve; a few files have them right here.
        let curve = element.child("curve").unwrap_or(element);
        let value = curve
            .attribute("value")
            .or(element.attribute("value"))
            .and_then(number);
        let keys = self.keys(curve, &name);
        let value = value.or_else(|| keys.first().map(|key| key.value));
        let value = value.map(|value| Track {
            value,
            keys,
            after: curve
                .text_of("postExtrapolation")
                .and_then(whole)
                .filter(|code| *code != 0),
        });
        let text = ["font", "text"]
            .into_iter()
            .find_map(|name| element.child(name))
            .map(|text| text.text().unwrap_or_default().to_owned());
        Some(Param {
            id,
            name,
            off: flags.and_then(whole::<u64>).unwrap_or(0) & OFF != 0,
            value,
            default: curve
                .attribute("default")
                .or(element.attribute("default"))
                .and_then(number),
            text,
            outline: self.outline(element),
            params: self.params(element, depth + 1),
            place,
        })
    }

    /// The keys in `curve`, which the parameter called `name` has.
    fn keys(&mut self, curve: Element<'_, 'd>, name: &str) -> Vec<Key> {
        let mut unread = 0_usize;
        let mut keys: Vec<Key> = curve
            .children()
            .filter(|key| key.has_tag_name("keypoint"))
            .filter_map(|key| {
                let read = |name: &str| number(key.text_of(name)?);
                let handle = |time: &str, value: &str| match (read(time), read(value)) {
                    (None, None) => None,
                    (time, value) => Some([time.unwrap_or(0.0), value.unwrap_or(0.0)]),
                };
                let at = key.text_of("time").and_then(value::time);
                let (Some(time), Some(value)) = (at, read("value")) else {
                    unread += 1;
                    return None;
                };
                Some(Key {
                    time,
                    value,
                    code: key.attribute("interpolation").and_then(whole),
                    before: handle("inputTangentTime", "inputTangentValue"),
                    after: handle("outputTangentTime", "outputTangentValue"),
                })
            })
            .collect();
        if unread > 0 {
            self.problem(format!(
                "{unread} keys of `{name}` whose time or value does not read (left out)"
            ));
        }
        keys.sort_by(|a, b| a.time.total_cmp(&b.time));
        // Of two at one time the later in the file counts.
        keys.reverse();
        keys.dedup_by(|a, b| a.time == b.time);
        keys.reverse();
        keys
    }

    /// The outline drawn by hand that `element` holds.
    fn outline(&mut self, element: Element<'_, 'd>) -> Option<Outline> {
        let (across, up) = (element.child("curve_X")?, element.child("curve_Y")?);
        let mut side = |axis: Element<'_, 'd>| -> Vec<[Track; 3]> {
            let points: Vec<_> = axis
                .children()
                .filter(|vertex| vertex.has_tag_name("vertex"))
                .filter_map(|vertex| vertex.child("vertex_folder"))
                .map(|folder| self.params(folder, 0))
                .collect();
            points
                .into_iter()
                .map(|mut params| {
                    [2, 4, 5].map(|id| {
                        let param = params.iter_mut().find(|param| param.id == id);
                        let track = param.and_then(|param| param.value.take());
                        track.unwrap_or_else(|| Track::still(0.0))
                    })
                })
                .collect()
        };
        let (across, up) = (side(across), side(up));
        if across.len() != up.len() {
            self.problem("an outline with points that lack a side (left out)");
        }
        let points: Vec<Point> = across
            .into_iter()
            .zip(up)
            .map(|([x, into_x, out_x], [y, into_y, out_y])| Point {
                at: [x, y],
                into: [into_x, into_y],
                out: [out_x, out_y],
            })
            .collect();
        (!points.is_empty()).then(|| Outline {
            closed: element.text_of("closed") == Some("1"),
            points,
        })
    }

    /// What only an object of the kind of `node` has.
    fn extra(&mut self, element: Element<'_, 'd>, node: &Node) -> Extra {
        match node.kind {
            Kind::Text => return Extra::Text(self.text(element, node)),
            Kind::Clip => return Extra::File(file(element, node)),
            Kind::Widget => return Extra::Widget(widget(element)),
            _ => {}
        }
        if let Some(code) = element.attribute("pluginUUID") {
            return Extra::Plugin(Plugin {
                code: code.to_uppercase(),
                name: element
                    .attribute("pluginName")
                    .unwrap_or_default()
                    .to_owned(),
            });
        }
        let Some(target) = element.child("channelBehavior") else {
            return Extra::None;
        };
        let read = |element: Element<'_, 'd>, name: &str| {
            value::channel(element.text_of(name).unwrap_or_default())
        };
        Extra::Target(Target {
            channel: value::channel(target.attribute("affectingChannel").unwrap_or_default()),
            source: read(element, "sourceParentChannelRef"),
            parts: element
                .all("expressionChannels")
                .filter_map(|part| {
                    let own = |name: &str| read(part, name).first().copied();
                    Some(LinkPart {
                        source: read(part, "sourceChannelRef"),
                        to: whole(part.text_of("targetChannelID")?)?,
                        shift: own("offsetChannelRef"),
                        bounds: [own("minChannelRef"), own("maxChannelRef")],
                    })
                })
                .collect(),
        })
    }

    /// The words of the text `node` and how they are set.
    fn text(&mut self, element: Element<'_, 'd>, node: &Node) -> Text {
        let mut styles = Vec::new();
        for style in element.children().filter(|e| e.has_tag_name("style")) {
            let Some(id) = style.attribute("id").and_then(whole) else {
                self.problem("a style without a number (left out)");
                continue;
            };
            styles.push(Style {
                id,
                offset: self.timing(style).map_or(0.0, |timing| timing.offset),
                params: self.params(style, 0),
            });
        }
        let runs = element
            .children()
            .filter(|e| e.has_tag_name("styleRun"))
            .filter_map(|run| {
                Some(Run {
                    style: whole(run.attribute("style")?)?,
                    start: whole(run.attribute("offset")?)?,
                    length: whole(run.attribute("length")?)?,
                })
            })
            .collect();
        let mut paragraphs: Vec<Style> = Vec::new();
        for style in element
            .children()
            .filter(|e| e.has_tag_name("paragraphStyle"))
        {
            if let Some(id) = style.attribute("id").and_then(whole) {
                paragraphs.push(Style {
                    id,
                    params: self.params(style, 0),
                    offset: 0.0,
                });
            }
        }
        if paragraphs.is_empty() {
            // Older files have them among the parameters alone.
            let held = node.param(&PARAGRAPHS).map(|param| param.params.as_slice());
            paragraphs.extend(held.into_iter().flatten().map(|param| Style {
                id: param.id,
                params: param.params.clone(),
                offset: 0.0,
            }));
        }
        let words = node.param(&WORDS).and_then(|param| param.text.clone());
        Text {
            words: words
                .unwrap_or_default()
                .replace("\r\n", "\n")
                .replace('\r', "\n"),
            styles,
            runs,
            paragraphs,
        }
    }
}

/// The file of the clip `node`.
fn file(element: Element<'_, '_>, node: &Node) -> File {
    let read = |name: &str| number(element.text_of(name)?).filter(|n| *n > 0.0);
    let own = FILE_SIZE.map(|path| {
        let size = node.param(&path)?.value.as_ref()?.fixed()?;
        Some(size).filter(|size| *size > 0.0)
    });
    let stated = [
        own[0].or(read("missingWidth")),
        own[1].or(read("missingHeight")),
    ];
    File {
        path: element.text_of("pathURL").map(str::to_owned),
        size: match stated {
            [Some(width), Some(height)] => Some([width, height]),
            _ => None,
        },
        duration: read("missingDuration"),
    }
}

/// What the control `element` offers.
fn widget(element: Element<'_, '_>) -> Widget {
    let value = CONTROL.iter().try_fold(element, |element, id| {
        element.children().find(|inner| {
            inner.has_tag_name("parameter") && inner.attribute("id").and_then(whole) == Some(*id)
        })
    });
    Widget {
        kind: match element.text_of("affecting") {
            Some("1") => WidgetKind::Checkbox,
            Some("2") => WidgetKind::Menu,
            Some("3") => WidgetKind::Slider,
            _ => WidgetKind::Unknown,
        },
        choices: value
            .into_iter()
            .flat_map(|value| value.all("entry"))
            .filter_map(|entry| {
                let tag = whole(entry.attribute("tag")?)?;
                Some((tag, entry.attribute("name").unwrap_or_default().to_owned()))
            })
            .collect(),
    }
}

#[cfg(test)]
#[path = "../../tests/unit/motn/decode.rs"]
mod tests;
