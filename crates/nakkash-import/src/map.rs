//! From a decoded [`Project`] to a scene ([D32]): one composition becomes the
//! scene, every composition it draws becomes an entry of `comps`, and every
//! layer, shape, effect and text animator becomes the scene's own, through
//! the tables in `rows`. The scene is built as JSON and read back with
//! [`parse_document`], so an import never yields a scene the format rejects;
//! the [`Mapping`] says what was mapped, defaulted, ignored or not supported.
//!
//! [D32]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D032-one-format-for-authored-and-imported-scenes.md

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;

use nakkash_format::{Address, Diagnostic, Document, Kind, Result, parse_document};
use serde_json::{Map, Value as Json, json};

use serde::Serialize;

use crate::bake::{Ask, Layouts};
use crate::format::{EffectSpace, Layered, TextSize};
use crate::model::{ComposedLine, Composition, Item, ItemKind, Layer, LayerKind, Project};
use crate::template::Control;

mod curves;
mod cycle;
mod expressions;
mod fonts;
mod footage;
mod grade;
mod gradient;
mod hue;
mod ids;
mod items;
pub(crate) mod keys;
mod layer;
mod levels;
mod light;
mod masks;
mod panel;
mod parts;
mod report;
mod roles;
mod rows;
pub(crate) use rows::{BLOAT_CENTER, SHADOW_SNAP};
mod slots;
pub(crate) mod sources;
mod text;
mod variable;

pub use fonts::{Hang, Line};
pub(crate) use footage::holds_one_picture;
pub use footage::{STILL_EXTENSIONS, file_name};
pub use report::{
    ControlReport, Counts, ExpressionReport, Finding, Mapping, MediaKind, MediaReport, Named,
    Outcome, PanelReport,
};
pub use sources::Sources;
pub use variable::{TOLERANCE, Variables};

use ids::Ids;
use keys::num;

/// What to import.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Options {
    /// The composition that becomes the scene, by name, or by item id when
    /// no composition has that name; by default the one composition no
    /// other draws.
    pub comp: Option<String>,
    /// Font files and folders for the scene's `fonts`, relative to where the
    /// scene will be saved.
    pub fonts: Vec<String>,
    /// The footage files found on disk: for each path the project stores,
    /// the path an image layer names, relative to where the scene will be
    /// saved or absolute. A still or clip the map lacks is reported as not
    /// found.
    pub footage: BTreeMap<String, String>,
    /// What the caller read of each found clip, by the path the project
    /// stores: a clip in a codec with a decoder becomes a video layer, one
    /// in another is reported by its codec, and one missing here is
    /// reported as video footage.
    pub videos: BTreeMap<String, Video>,
    /// What the caller read of each found sound file, by the path the
    /// project stores: a sound in a format with a decoder becomes an audio
    /// layer, one in another is reported by its format, and one missing
    /// here is reported as a format the import cannot read.
    pub sounds: BTreeMap<String, Sound>,
    /// What the caller read of each found vector footage file, by the path
    /// the project stores ([D70]): one it could read becomes an image layer
    /// drawn from its outlines, with what it holds that cannot be drawn
    /// reported, and one it could not is reported by its format.
    ///
    /// [D70]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D070-vector-footage-is-drawn-from-its-outlines.md
    pub vectors: BTreeMap<String, Vector>,
    /// Leave the scene's values as the project gives them: no slots for
    /// its words, palette, media and length ([D77]), only those its
    /// controls make. Off by default.
    ///
    /// [D77]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D077-every-imported-template-names-what-a-designer-would-vary.md
    pub plain: bool,
    /// The panel of a template, in place of the one the project came from
    /// ([`Layered::panel`]): its controls become slots, and the
    /// composition it was made from is the scene unless `comp` names
    /// another.
    pub panel: Vec<Control>,
    /// The rectangles of layers' content measured in the scene an earlier
    /// import wrote, which expressions read (`sourceRectAtTime`); what they
    /// read and this lacks is in [`Import::unmeasured`].
    pub layouts: Layouts,
}

/// What a found clip is, as the caller read it from the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Video {
    /// The name of its codec, as reports say it (`H.264`).
    pub codec: String,
    /// Whether a video layer can decode it.
    pub decodes: bool,
}

/// What a found vector footage file is, as the caller read it ([D70]).
///
/// [D70]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D070-vector-footage-is-drawn-from-its-outlines.md
#[derive(Debug, Clone, PartialEq)]
pub struct Vector {
    /// The name of its format, as reports say it (`PDF`).
    pub format: String,
    /// Whether it could be read; the rest is empty when not.
    pub reads: bool,
    /// The width and height of its page, in the page's units.
    pub page: [f64; 2],
    /// The bounds of its artwork, `[x, y, width, height]` from the page's
    /// top-left corner, y down, when the file records them.
    pub art: Option<[f64; 4]>,
    /// What it holds that the scene cannot draw, as reports say it.
    pub unsupported: Vec<String>,
}

/// What a found sound file is, as the caller read it from its first bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sound {
    /// The name of its format, as reports say it (`MP3`).
    pub format: String,
    /// Whether an audio layer can decode it.
    pub decodes: bool,
}

/// An imported scene and what the import did.
#[derive(Debug)]
pub struct Import {
    /// The scene as JSON, as `parse_document` read it.
    pub json: Json,
    /// The scene, read.
    pub document: Document,
    /// What was mapped, defaulted, ignored or not supported.
    pub mapping: Mapping,
    /// The layout the project stored for each text layer it wrote, to hold
    /// the scene's own layout against.
    pub texts: Vec<StoredText>,
    /// The texts that hang by the top of their lines, by where each is
    /// written in the scene, with how much of that height is above its
    /// anchor: [`Import::size_by_line`] moves them there.
    pub hung: BTreeMap<Address, Hang>,
    /// How far right and down the anchors of texts have moved since the
    /// project said where they are, in px of the layer, for how they hang in
    /// the fonts they are set in ([`Import::size_by_line`],
    /// [`Import::stand_aside`]): what is measured of a text lies as far from
    /// where the project has it.
    pub settled: BTreeMap<Address, [f64; 2]>,
    /// How much of its width each text that stands between two ways to align
    /// is moved by, once it is sized: [`Import::stand_aside`] moves them.
    pub aside: BTreeMap<Address, f64>,
    /// Every font the scene's text is set in, by PostScript name, with where
    /// each is used: what [`Import::substitute_fonts`] may replace.
    pub fonts: BTreeMap<String, Vec<String>>,
    /// What the sizes of the scene's text measure. A scene's are ems, so
    /// those of a [`TextSize::Line`] are first made ems, by
    /// [`Import::size_by_line`].
    pub text_size: TextSize,
    /// Where the scene holds values the project stores, and how each goes
    /// back: what an export writes ([D45]).
    ///
    /// [D45]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D045-export-patches-the-project-it-came-from.md
    pub sources: Sources,
    /// The rectangles of layers' content its expressions read that
    /// [`Options::layouts`] lacks: measured in this scene and given to the
    /// next import, they let those expressions bake.
    pub unmeasured: Vec<Unmeasured>,
    /// The files its project's own file held, by name: whoever imports it
    /// saves them where the scene finds them.
    pub embedded: Vec<String>,
}

/// A rectangle of a layer's content an expression read, not measured yet.
#[derive(Debug, Clone, PartialEq)]
pub struct Unmeasured {
    /// What was read.
    pub ask: Ask,
    /// Where the layer is written in the scene ([`Address::written`]);
    /// none when the scene leaves it out.
    pub layer: Option<Address>,
    /// Whether every expression of the layer's content baked: what the
    /// scene draws of it will not change when other rectangles are
    /// measured.
    pub settled: bool,
}

/// The lines a project laid one text layer out in, at its first text.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StoredText {
    /// Where the layer is written in the scene: `title`, or
    /// `scene.comps.card.layers[title]` for a composition's
    /// ([`Address::written`]).
    pub layer: Address,
    /// Its lines, in the layer's coordinates.
    pub lines: Vec<ComposedLine>,
}

/// Imports `project` as a scene.
///
/// # Errors
/// A diagnostic when the composition to import cannot be chosen (none or
/// several draw no other, or `options.comp` names none), or, as a bug in
/// the import, when the scene it wrote is not a valid scene.
pub fn import(project: &Project, options: &Options) -> Result<Import> {
    import_layered(&Layered::of(project), options)
}

/// Imports `layered` as a scene, as [`import`] does, its report going on
/// from what its format already reported.
pub(crate) fn import_layered(layered: &Layered<'_>, options: &Options) -> Result<Import> {
    let project = layered.project.as_ref();
    let given = match options.panel.is_empty() {
        true => layered.panel.as_ref(),
        false => options.panel.as_slice(),
    };
    let made_from = match (&options.comp, given.is_empty()) {
        (None, false) => panel_composition(project),
        _ => None,
    };
    let root = match made_from {
        Some(root) => root,
        None => {
            root(project, options.comp.as_deref()).map_err(|error| with_reasons(error, layered))?
        }
    };
    let own = layered.panels.iter().find(|(item, _)| *item == root.0.id);
    let panel = match own {
        Some((_, own)) if given.is_empty() => own.as_slice(),
        _ => given,
    };
    let bakes = crate::bake::bake_with(project, Some(root.0.id), &options.layouts);
    let files = footage::Files {
        found: &options.footage,
        videos: &options.videos,
        sounds: &options.sounds,
        vectors: &options.vectors,
    };
    let mut walk = Walk::new(project, files, &bakes);
    walk.effects = layered.effects;
    let drawn = match layered.notes.is_empty() && layered.expressions.is_empty() {
        true => HashSet::new(),
        false => drawn(project, root.0.id),
    };
    for note in &layered.notes {
        if note.item.is_none_or(|item| drawn.contains(&item)) {
            walk.mapping.unsupported(&note.at, note.what.clone());
        }
    }
    let evaluated = layered.expressions.iter();
    walk.mapping.expressions.extend(
        evaluated
            .filter(|evaluated| drawn.contains(&evaluated.item))
            .map(|evaluated| evaluated.report.clone()),
    );
    let mut json = walk.scene(root, options, panel);
    let sources = Sources(
        sources::extract(&mut json)
            .into_iter()
            .filter_map(|(path, index)| {
                let writable = walk.sources.get(index)?.clone();
                Some(sources::Source { path, writable })
            })
            .collect(),
    );
    let parts = project
        .items
        .iter()
        .filter_map(|item| match &item.kind {
            ItemKind::Composition(composition) => composition.part_of.map(|_| item.id),
            _ => None,
        })
        .collect();
    let made = match options.plain {
        true => {
            variable::unmark(&mut json);
            variable::Variables::default()
        }
        false => variable::make(
            &mut json,
            &variable::Known {
                media: &walk.media,
                layer_names: &walk.layer_names,
                comp_names: &walk.comp_names,
                comp_items: &walk.comp_items,
                parts: &parts,
                layer_items: &walk.layer_items,
                texts: &walk.texts,
            },
        ),
    };
    walk.mapping.variables = made;
    let mut document = read_back(&json)?;
    let offered = walk
        .mapping
        .panel
        .as_ref()
        .map(|panel| panel.ids.clone())
        .unwrap_or_default()
        .into_iter()
        .filter(|id| json["slots"][id.as_str()].get("text").is_some())
        .collect::<Vec<_>>();
    let unmeasured = bakes
        .asks
        .iter()
        .map(|ask| Unmeasured {
            ask: *ask,
            layer: walk.places.get(&(ask.comp, ask.layer)).cloned(),
            settled: !bakes.unsettled.contains(&(ask.comp, ask.layer)),
        })
        .chain(layered.texts.iter().map(|text| Unmeasured {
            ask: text.ask,
            layer: walk.places.get(&(text.ask.comp, text.ask.layer)).cloned(),
            settled: true,
        }))
        .collect();
    walk.mapping.roles = roles::propose(&document, &walk.named_roles, &offered);
    // A template's logo, palette and type are what its user replaces, so
    // the import locks nothing; a designer locks a master ([D77]).
    //
    // [D77]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D077-every-imported-template-names-what-a-designer-would-vary.md
    if !walk.mapping.roles.is_empty() {
        json["roles"] = roles::written(&walk.mapping.roles);
        document = read_back(&json)?;
    }
    Ok(Import {
        json,
        document,
        mapping: walk.mapping,
        texts: match layered.stores_lines {
            true => walk.texts,
            false => Vec::new(),
        },
        hung: walk.hung,
        settled: BTreeMap::new(),
        aside: BTreeMap::new(),
        fonts: walk.fonts,
        text_size: layered.text_size,
        sources,
        unmeasured,
        embedded: layered.embedded.iter().map(|f| f.name.clone()).collect(),
    })
}

/// `error`, with what `layered` says of the whole file where it holds no
/// composition at all.
fn with_reasons(error: Diagnostic, layered: &Layered<'_>) -> Diagnostic {
    let mut items = layered.project.items.iter();
    if items.any(|item| matches!(item.kind, ItemKind::Composition(_))) {
        return error;
    }
    let whole = layered.notes.iter().filter(|note| note.item.is_none());
    let reasons: Vec<String> = whole
        .take(MAX_REASONS)
        .map(|note| format!("{}: {}", note.at, note.what))
        .collect();
    match reasons.is_empty() {
        true => error,
        false => Diagnostic {
            message: format!("{} ({})", error.message, reasons.join("; ")),
            ..error
        },
    }
}

/// The most reasons an error gives.
const MAX_REASONS: usize = 5;

/// The items a scene of the composition `root` draws, at any depth, itself
/// among them.
fn drawn(project: &Project, root: u32) -> HashSet<u32> {
    let items: HashMap<u32, &Item> = project.items.iter().map(|item| (item.id, item)).collect();
    let mut drawn = HashSet::from([root]);
    let mut open = vec![root];
    while let Some(id) = open.pop() {
        let Some(ItemKind::Composition(composition)) = items.get(&id).map(|item| &item.kind) else {
            continue;
        };
        for source in composition.layers.iter().filter_map(|layer| layer.source) {
            if drawn.insert(source) {
                open.push(source);
            }
        }
    }
    drawn
}

/// The one composition with a template panel, which the template was made
/// from.
fn panel_composition(project: &Project) -> Option<(&Item, &Composition)> {
    let mut with_panel = project.items.iter().filter_map(|item| match &item.kind {
        ItemKind::Composition(c) if !c.panel.is_empty() => Some((item, c)),
        _ => None,
    });
    let found = with_panel.next()?;
    with_panel.next().is_none().then_some(found)
}

/// The scene the import wrote, read back.
///
/// # Errors
/// An invalid diagnostic, as a bug in the import, when the format rejects it.
pub(crate) fn read_back(json: &Json) -> Result<Document> {
    parse_document(&json.to_string()).map_err(|error| {
        Diagnostic::new(
            Kind::Invalid,
            format!("the import wrote a scene the format rejects: {error}"),
        )
    })
}

/// How the composition to import is asked for, for its errors.
const COMP_EXPECTED: &str =
    "the composition to import, by name or item id (`--comp <name>`, `--comp <id>`)";

/// The composition `name` names, or else the one composition no layer
/// draws; of several, the one that holds a layer ([D416]). A name is a composition's name or, when no composition is called
/// that, its item id; a name several compositions share is refused.
///
/// [D416]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D416-an-empty-composition-is-not-a-choice.md
fn root<'p>(project: &'p Project, name: Option<&str>) -> Result<(&'p Item, &'p Composition)> {
    let compositions: Vec<(&Item, &Composition)> = project
        .items
        .iter()
        .filter_map(|item| match &item.kind {
            ItemKind::Composition(composition) => Some((item, composition)),
            _ => None,
        })
        .collect();
    if compositions.is_empty() {
        return Err(
            Diagnostic::new(Kind::Missing, "the project holds no composition to import")
                .expected("a project with at least one composition"),
        );
    }
    if let Some(name) = name {
        return named(&compositions, name);
    }
    let drawn: HashSet<u32> = compositions
        .iter()
        .flat_map(|(_, composition)| {
            let layers = composition.layers.iter().filter_map(|layer| layer.source);
            layers.chain(composition.part_of)
        })
        .collect();
    let roots: Vec<(&Item, &Composition)> = compositions
        .iter()
        .filter(|(item, _)| !drawn.contains(&item.id))
        .copied()
        .collect();
    let filled: Vec<(&Item, &Composition)> = roots
        .iter()
        .filter(|(_, composition)| !composition.layers.is_empty())
        .copied()
        .collect();
    let choices = match filled.is_empty() {
        true => roots,
        false => filled,
    };
    match choices.as_slice() {
        [root] => Ok(*root),
        [] => Err(Diagnostic::new(
            Kind::Missing,
            "every composition is drawn by another, so none is the scene",
        )
        .expected(COMP_EXPECTED)),
        several => Err(Diagnostic::new(
            Kind::Conflict,
            format!(
                "{} compositions are drawn by no other, so none is the scene: {}",
                several.len(),
                listed(several)
            ),
        )
        .expected(COMP_EXPECTED)),
    }
}

/// The one composition of `compositions` called `name`, or else whose item
/// id `name` is.
fn named<'p>(
    compositions: &[(&'p Item, &'p Composition)],
    name: &str,
) -> Result<(&'p Item, &'p Composition)> {
    let called: Vec<(&Item, &Composition)> = compositions
        .iter()
        .filter(|(item, _)| item.name == name)
        .copied()
        .collect();
    let by_id = || {
        let id: u32 = name.parse().ok()?;
        compositions.iter().find(|(item, _)| item.id == id).copied()
    };
    match called.as_slice() {
        [one] => Ok(*one),
        [] => by_id().ok_or_else(|| {
            Diagnostic::unknown(
                "composition",
                name,
                compositions.iter().map(|(item, _)| item.name.as_str()),
            )
        }),
        several => Err(Diagnostic::new(
            Kind::Conflict,
            format!(
                "{} compositions are called `{name}`: {}",
                several.len(),
                listed(several)
            ),
        )
        .expected("one of them by its item id (`--comp <id>`)")),
    }
}

/// `compositions` by name and item id, for an error.
fn listed(compositions: &[(&Item, &Composition)]) -> String {
    compositions
        .iter()
        .map(|(item, _)| format!("`{}` (id {})", item.name, item.id))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The walk over one project, with what it has written so far.
struct Walk<'p> {
    /// The project.
    project: &'p Project,
    /// Every item, by id.
    items: HashMap<u32, &'p Item>,
    /// The ids of the compositions met so far, by item id.
    comp_ids: HashMap<u32, String>,
    /// The scene ids of the layers of each composition being mapped, the
    /// innermost last, by project layer id, with the layer being mapped.
    layer_scopes: Vec<(HashMap<u32, String>, u32)>,
    /// The ids given out to compositions.
    taken: Ids,
    /// The compositions met but not written yet, in the order met.
    pending: Vec<u32>,
    /// The report.
    mapping: Mapping,
    /// The scene composition whose layers are being written, or none for
    /// the scene's own.
    scope: Option<String>,
    /// The stored layout of each text layer written so far.
    texts: Vec<StoredText>,
    hung: BTreeMap<Address, Hang>,
    /// What each expression selector of the text layers met counts, by its
    /// amount's address, or why that cannot be known.
    part_counts: HashMap<usize, std::result::Result<crate::parts::Counted, String>>,
    /// Where each layer written so far is, by comp item id and layer id.
    places: HashMap<(u32, u32), Address>,
    /// The fonts the text written so far is set in, with where.
    fonts: BTreeMap<String, Vec<String>>,
    /// The footage files found, and what the clips and sounds among them
    /// are.
    files: footage::Files<'p>,
    /// The project's expressions, evaluated.
    bakes: &'p crate::bake::Bakes,
    /// Where the effects of a flat layer of shapes or text run.
    effects: EffectSpace,
    /// How each value marked in the scene goes back into the project.
    sources: Vec<sources::Writable>,
    /// The item id of the composition imported as the scene.
    root: Option<u32>,
    /// The composition and layer being written.
    writing: Option<(&'p Composition, &'p Layer)>,
    /// The slots the controls read so far became, by scope.
    slots: slots::Slots,
    /// The layers named for a role so far.
    named_roles: Vec<roles::Named>,
    /// The slot of the panel control that drives each property, by what
    /// holds it.
    offered: HashMap<slots::Held, usize>,
    /// The scene ids of the masks of the layer being written that its
    /// effects follow, by the id the project gives each mask.
    mask_ids: HashMap<u32, String>,
    /// The scene id of the layer's first mask when followed, for effects whose
    /// omitted path defaults to the first mask.
    first_mask_id: Option<String>,
    /// The project's name of each layer written, by the scene composition
    /// it is in (none for the scene's own) and its id.
    layer_names: HashMap<(Option<String>, String), String>,
    /// The project's name of each scene composition, none for the scene.
    comp_names: HashMap<Option<String>, String>,
    /// The project's item id of each scene composition, none for the scene.
    comp_items: HashMap<Option<String>, u32>,
    /// The project's id of each layer written, by the scene composition it
    /// is in and its id: what slot uids are made of ([D91]).
    ///
    /// [D91]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D091-an-agent-fills-a-template-through-a-pinned-instance-a-brief.md
    layer_items: HashMap<(Option<String>, String), u32>,
    /// The footage each media layer draws, or would draw, by the number its
    /// mark holds ([`variable::MEDIA`]).
    media: Vec<variable::MediaFact>,
    /// Where the report lists each footage file met.
    media_met: HashMap<footage::MediaKey, usize>,
}

impl<'p> Walk<'p> {
    /// A walk over `project`, with the footage `files` found for it and
    /// its expressions evaluated.
    fn new(
        project: &'p Project,
        files: footage::Files<'p>,
        bakes: &'p crate::bake::Bakes,
    ) -> Walk<'p> {
        Walk {
            project,
            items: project.items.iter().map(|item| (item.id, item)).collect(),
            comp_ids: HashMap::new(),
            layer_scopes: Vec::new(),
            taken: Ids::default(),
            pending: Vec::new(),
            mapping: Mapping::default(),
            scope: None,
            texts: Vec::new(),
            hung: BTreeMap::new(),
            part_counts: HashMap::new(),
            places: HashMap::new(),
            fonts: BTreeMap::new(),
            files,
            bakes,
            effects: EffectSpace::Placed,
            sources: Vec::new(),
            root: None,
            writing: None,
            slots: slots::Slots::default(),
            named_roles: Vec::new(),
            offered: HashMap::new(),
            mask_ids: HashMap::new(),
            first_mask_id: None,
            layer_names: HashMap::new(),
            comp_names: HashMap::new(),
            comp_items: HashMap::new(),
            layer_items: HashMap::new(),
            media: Vec::new(),
            media_met: HashMap::new(),
        }
    }

    /// Numbers `writable`, for a mark in the scene.
    fn source(&mut self, writable: sources::Writable) -> usize {
        self.sources.push(writable);
        self.sources.len() - 1
    }

    /// The scene: the root composition's canvas and layers, the compositions
    /// they draw, and the fonts.
    fn scene(
        &mut self,
        (item, root): (&'p Item, &'p Composition),
        options: &Options,
        panel: &[Control],
    ) -> Json {
        self.mapping.scene.clone_from(&item.name);
        self.root = Some(item.id);
        let scope = self.taken.give(&item.name, "scene");
        self.mapping.ids.push(Named {
            comp: None,
            name: item.name.clone(),
            id: scope.clone(),
        });
        let mut scene = Map::new();
        scene.insert("nakkash".into(), json!(1));
        scene.insert(
            "size".into(),
            json!(format!("{}x{}", root.width, root.height)),
        );
        scene.insert("fps".into(), num(root.frame_rate));
        scene.insert("dur".into(), json!(seconds(root.duration)));
        if let Some(written) = labels(root) {
            scene.insert("labels".into(), written);
        }
        let [r, g, b] = [root.background.r, root.background.g, root.background.b]
            .map(|channel| (channel * 255.0).round().clamp(0.0, 255.0) as u8);
        let mut bg = format!("#{r:02X}{g:02X}{b:02X}");
        // A format without a background leaves what is behind to show.
        let alpha = (root.background.a * 255.0).round().clamp(0.0, 255.0) as u8;
        if alpha < u8::MAX {
            let _ = write!(bg, "{alpha:02X}");
        }
        scene.insert("bg".into(), json!(bg));
        if let Some(written) = shutter(root) {
            scene.insert("shutter".into(), written);
        }
        if !options.fonts.is_empty() {
            scene.insert("fonts".into(), json!(options.fonts));
        }
        if !panel.is_empty() {
            self.offer_panel(panel);
        }
        let layers = self.layers(item.id, root, &item.name);
        let mut comps = BTreeMap::new();
        while let Some(id) = self.pending.pop() {
            let Some(Item {
                name,
                kind: ItemKind::Composition(composition),
                ..
            }) = self.items.get(&id).copied()
            else {
                continue;
            };
            let mut comp = Map::new();
            comp.insert(
                "size".into(),
                json!(format!("{}x{}", composition.width, composition.height)),
            );
            comp.insert("dur".into(), json!(seconds(composition.duration)));
            if let Some(written) = labels(composition) {
                comp.insert("labels".into(), written);
            }
            if composition.frame_rate != root.frame_rate {
                comp.insert("fps".into(), num(composition.frame_rate));
            }
            if let Some(written) = shutter(composition) {
                comp.insert("shutter".into(), written);
            }
            self.scope = Some(self.comp_ids[&id].clone());
            let layers = Json::Array(self.layers(id, composition, name));
            comps.insert(self.comp_ids[&id].clone(), (comp, layers));
        }
        // A control's slot holds what most of its reads gave, so references
        // are written once every layer is.
        let mut decided =
            std::mem::take(&mut self.slots).decide(&mut self.mapping, &mut self.sources);
        if let Some(declared) = decided.declared.remove(&None) {
            scene.insert("slots".into(), Json::Object(declared));
        }
        if !comps.is_empty() {
            let comps: Map<String, Json> = comps
                .into_iter()
                .map(|(id, (mut comp, mut layers))| {
                    slots::write_references(&mut layers, &decided);
                    if let Some(declared) = decided.declared.remove(&Some(id.clone())) {
                        comp.insert("slots".into(), Json::Object(declared));
                    }
                    comp.insert("layers".into(), layers);
                    (id, Json::Object(comp))
                })
                .collect();
            scene.insert("comps".into(), Json::Object(comps));
        }
        let mut layers = Json::Array(layers);
        slots::write_references(&mut layers, &decided);
        scene.insert("layers".into(), layers);
        Json::Object(scene)
    }

    /// The id of the composition `id`, given the first time it is met, when
    /// it is queued to be written.
    fn comp_id(&mut self, item: &Item) -> String {
        if let Some(known) = self.comp_ids.get(&item.id) {
            return known.clone();
        }
        let given = self.taken.give(&item.name, "comp");
        self.mapping.ids.push(Named {
            comp: None,
            name: item.name.clone(),
            id: given.clone(),
        });
        self.comp_ids.insert(item.id, given.clone());
        self.pending.push(item.id);
        given
    }

    /// The layers of `composition`, the item `item` called `name`, bottom
    /// first as a scene stacks them.
    fn layers(&mut self, item: u32, composition: &'p Composition, name: &str) -> Vec<Json> {
        let mut ids = Ids::default();
        self.comp_names.insert(self.scope.clone(), name.to_owned());
        self.comp_items.insert(self.scope.clone(), item);
        let given: HashMap<u32, String> = composition
            .layers
            .iter()
            .map(|layer| {
                let (role, named) = roles::named(&layer.name);
                let id = ids.give(named, "layer");
                self.layer_names
                    .insert((self.scope.clone(), id.clone()), layer.name.clone());
                self.layer_items
                    .insert((self.scope.clone(), id.clone()), layer.id);
                if let Some(role) = role {
                    self.named_roles
                        .push((role, self.scope.clone(), id.clone()));
                }
                self.mapping.ids.push(Named {
                    comp: Some(name.to_owned()),
                    name: layer.name.clone(),
                    id: id.clone(),
                });
                (layer.id, id)
            })
            .collect();
        // An effect may read only a layer the scene keeps.
        let kept = composition
            .layers
            .iter()
            .filter(|layer| !layer::is_dropped(layer, composition))
            .filter_map(|layer| Some((layer.id, given.get(&layer.id)?.clone())))
            .collect();
        self.layer_scopes.push((kept, 0));
        let layers = composition
            .layers
            .iter()
            .rev()
            .filter_map(|layer| {
                if let Some(scope) = self.layer_scopes.last_mut() {
                    scope.1 = layer.id;
                }
                // A control layer is still walked, so its controls are
                // reported and the reads of them decided.
                let written = self.layer(layer, composition, name, &given);
                match layer::is_dropped(layer, composition) {
                    true => {
                        self.mapping.ignore("layer", layer::DROPPED);
                        None
                    }
                    false => {
                        let id = given[&layer.id]
                            .parse()
                            .expect("the import writes valid ids");
                        let at = Address::written(self.scope.as_deref(), id);
                        self.places.insert((item, layer.id), at);
                        Some(written)
                    }
                }
            })
            .collect();
        self.layer_scopes.pop();
        self.renderer(composition, name);
        layers
    }

    /// Reports the renderer of `composition`, called `name`, where it has
    /// 3D layers and draws them with another renderer than the classic one,
    /// which is how the scene draws them.
    fn renderer(&mut self, composition: &Composition, name: &str) {
        let spatial = composition
            .layers
            .iter()
            .any(|layer| layer.switches.three_d || layer.kind == LayerKind::Camera);
        if let Some(renderer) = composition.renderer.as_ref().filter(|r| !r.is_classic())
            && spatial
        {
            self.mapping.unsupported(
                name,
                format!(
                    "the `{}` renderer (drawn as the classic renderer draws)",
                    renderer.name
                ),
            );
        }
    }
}

/// A time in seconds as the scene writes it.
fn seconds(value: f64) -> String {
    format!("{}s", num(value))
}

/// A composition's `labels`, one per marker within its length ([D77]):
/// named from the marker's comment, chapter or cue point, else `m1`, `m2`
/// by order, and a marker that lasts gives its end too, as `<name>_end`
/// after it. `None` when it has no marker.
///
/// [D77]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D077-every-imported-template-names-what-a-designer-would-vary.md
fn labels(composition: &Composition) -> Option<Json> {
    let mut labels = Map::new();
    let markers = composition
        .markers
        .iter()
        .filter(|m| (0.0..=composition.duration).contains(&m.time));
    for (index, marked) in markers.enumerate() {
        let marker = &marked.marker;
        let written = [&marker.comment, &marker.chapter, &marker.cue_point_name]
            .into_iter()
            .map(|text| label_name(text))
            .find(|name| !name.is_empty())
            .unwrap_or_else(|| format!("m{}", index + 1));
        let mut name = written.clone();
        let mut n = 2;
        while labels.contains_key(&name) || labels.contains_key(&format!("{name}_end")) {
            name = format!("{written}_{n}");
            n += 1;
        }
        labels.insert(name.clone(), json!(seconds(marked.time)));
        if marker.duration > 0.0 {
            labels.insert(
                format!("{name}_end"),
                json!(format!("{name}+{}", seconds(marker.duration))),
            );
        }
    }
    (!labels.is_empty()).then_some(Json::Object(labels))
}

/// `text` as a label name: lowercase letters and digits, the rest joined
/// by `_`, starting with a letter, at most 32 characters; empty when it
/// has no letter or digit.
fn label_name(text: &str) -> String {
    let mut name = String::new();
    for c in text.chars().flat_map(char::to_lowercase) {
        match c.is_ascii_alphanumeric() {
            true => name.push(c),
            false if !name.is_empty() && !name.ends_with('_') => name.push('_'),
            false => {}
        }
    }
    let mut name = name.trim_end_matches('_').to_owned();
    if name.starts_with(|c: char| c.is_ascii_digit()) {
        name.insert_str(0, "m_");
    }
    name.truncate(32);
    name.trim_end_matches('_').to_owned()
}

/// A composition's `shutter`, where its motion blur is on and its shutter
/// is not the scene's default ([D57]); the samples are clamped into the
/// scene's range.
///
/// [D57]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D057-motion-blur-samples-a-layer-motion-over-the-shutter.md
fn shutter(composition: &Composition) -> Option<Json> {
    let blur = composition.motion_blur;
    let default = nakkash_format::shorthand::Shutter::DEFAULT;
    let samples = blur.samples.clamp(2, 64);
    let same =
        blur.angle == default.angle && blur.phase == default.phase && samples == default.samples;
    (blur.on && !same).then(|| json!(format!("{} {} {samples}", blur.angle, blur.phase)))
}

#[cfg(test)]
#[path = "../tests/unit/map.rs"]
mod tests;
