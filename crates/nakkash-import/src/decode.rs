//! Walks the chunk tree into a [`Project`]: the only place that knows which
//! chunk goes where. A list is read as the desktop tool reads it, by name,
//! scanning forward from the last chunk read
//! ([spec](https://github.com/forticheprod/aep_parser/blob/main/docs/file_format.md#listitem));
//! every chunk the scan passes over is counted in [`Project::skipped`].

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};

use nakkash_format::{Diagnostic, Kind, Place, Result, Sequence};

use crate::format::{Format, Opened};
use crate::map::file_name;
use crate::model::{
    AlphaMode, Child, Color, CompMarker, Composition, EffectDefinition, ExpressionEngine, Footage,
    Item, ItemKind, Layer, MotionBlur, Project, Renderer, Source, Span, Stream, Switches, Value,
    Version,
};
use crate::record::{
    self, Alias, Cdta, Head, Idta, Ldta, Nhed, PlaceholderOpti, Prin, Ratio, Record, SolidOpti,
    Sspc, text,
};
use crate::rifx::{self, Chunk, Name};

mod effect;
mod gradient;
mod panel;
mod property;
mod text;

/// The root folder of the project's items.
const FOLD: Name = Name::list(b"Fold");
/// One item.
const ITEM: Name = Name::list(b"Item");
/// A folder's contents.
const SFDR: Name = Name::list(b"Sfdr");
/// One layer of a composition.
const LAYR: Name = Name::list(b"Layr");
/// A composition's 3D renderer.
const PRIN: Name = Name::list(b"PRin");
/// A composition's marker layer, which holds its own markers.
const SECL: Name = Name::list(b"SecL");
/// A footage source.
const PIN: Name = Name::list(b"Pin ");
/// A file path, around its `alas`.
const ALS2: Name = Name::list(b"Als2");
/// A UTF-8 string, such as the name after an `idta`.
const UTF8: Name = Name::chunk(b"Utf8");
/// An importer's record, read as [`SolidOpti`] or [`PlaceholderOpti`].
const OPTI: Name = Name::chunk(b"opti");
/// The expression engine's name, in a `Utf8` child.
const EXEN: Name = Name::list(b"ExEn");

/// The path of the root list in diagnostics; the paths below it leave it out.
const ROOT: &str = "RIFX";

/// How deep lists may nest before the file is refused, so a crafted file
/// cannot exhaust the stack.
const MAX_DEPTH: usize = 128;

/// The `.aep` format.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Aep;

impl Format for Aep {
    fn extension(&self) -> &'static str {
        ".aep"
    }

    fn recognises(&self, file: &[u8]) -> bool {
        file.starts_with(ROOT.as_bytes())
    }

    fn open(&self, file: &[u8]) -> Result<Box<dyn Opened>> {
        Ok(Box::new(decode(file)?))
    }
}

/// Reads a whole `.aep` file into a [`Project`].
///
/// # Errors
/// A diagnostic, with the chunk path, when the file is not a RIFX project, a
/// chunk runs past the end of its list, or a required record is missing or
/// too short to read.
pub fn decode(file: &[u8]) -> Result<Project> {
    let root = rifx::read(file)?;
    let decoder = Decoder::default();
    decoder.base.set(file.as_ptr().addr());
    let mut scan = Scan::new(
        &decoder,
        root.chunks().map_err(|d| d.at(Place::other(ROOT)))?,
        ROOT.into(),
        0,
    )?;
    let head: Head = scan.record()?;
    decoder.wrapped_text.set(head.major >= Head::WRAPPED_TEXT);
    let depth = scan.optional::<Nhed>()?.map(|nhed| nhed.depth);
    // Files from before the choice of engine have no `ExEn` and use the legacy one.
    let expression_engine = match scan.list(EXEN)? {
        Some(mut exen) => exen.find(UTF8).map_or(ExpressionEngine::ExtendScript, |c| {
            ExpressionEngine::named(&text(c.body))
        }),
        None => ExpressionEngine::ExtendScript,
    };
    if let Some(efdg) = scan.list(effect::EFDG)? {
        decoder.effect_table(efdg)?;
    }
    let mut fold = scan.require_list(FOLD)?;
    let mut items = decoder.items(&mut fold, None)?;
    name_layers(&mut items);
    drop((fold, scan));
    Ok(Project {
        version: Version {
            major: head.major,
            minor: head.minor,
        },
        platform: head.platform().into(),
        bits_per_channel: depth.and_then(|d| Nhed::BITS.get(usize::from(d)).copied()),
        items,
        effects: decoder.effects.into_inner(),
        expression_engine,
        skipped: decoder.skipped.into_inner(),
    })
}

/// Gives each layer without a name of its own the name of the item it shows.
fn name_layers(items: &mut [Item]) {
    let names: HashMap<u32, String> = items.iter().map(|i| (i.id, i.name.clone())).collect();
    items
        .iter_mut()
        .filter_map(|item| match &mut item.kind {
            ItemKind::Composition(composition) => Some(&mut composition.layers),
            _ => None,
        })
        .flatten()
        .filter(|layer| layer.name.is_empty())
        .for_each(|layer| {
            layer.name = layer
                .source
                .and_then(|id| names.get(&id))
                .cloned()
                .unwrap_or_default();
        });
}

/// What the whole walk shares.
#[derive(Default)]
struct Decoder {
    /// Whether names are `Utf8` chunks inside their wrapper, as from
    /// [`Head::WRAPPED_TEXT`] on, rather than NUL-terminated bytes.
    wrapped_text: Cell<bool>,
    /// The address of the file's first byte, so a chunk's place in the file
    /// is its address less this.
    base: Cell<usize>,
    /// The chunks passed over so far, by name.
    skipped: RefCell<BTreeMap<String, usize>>,
    /// The effect definitions read so far, by match name.
    effects: RefCell<BTreeMap<String, EffectDefinition>>,
}

impl Decoder {
    /// Counts chunks called `names` as skipped.
    fn skip(&self, names: impl IntoIterator<Item = Name>) {
        let mut skipped = self.skipped.borrow_mut();
        names
            .into_iter()
            .for_each(|name| *skipped.entry(name.to_string()).or_default() += 1);
    }
    /// The text of a wrapper chunk such as `tdsn` or `pdnm`: a `Utf8` inside
    /// it from [`Head::WRAPPED_TEXT`] on, NUL-terminated bytes before.
    ///
    /// # Errors
    /// A diagnostic when the wrapper's children cannot be read.
    fn wrapped_text(&self, scan: &Scan<'_, '_>, chunk: Chunk<'_>) -> Result<String> {
        if !self.wrapped_text.get() {
            return Ok(text(chunk.body));
        }
        let mut inner = scan.open(chunk, scan.child_path(chunk.name))?;
        Ok(inner
            .find(UTF8)
            .map(|utf8| text(utf8.body))
            .unwrap_or_default())
    }

    /// The items of a folder list, each folder followed by its contents.
    fn items(&self, folder_list: &mut Scan<'_, '_>, folder: Option<u32>) -> Result<Vec<Item>> {
        let nested = folder_list
            .lists(ITEM)
            .map(|item| self.item(item?, folder))
            .collect::<Result<Vec<_>>>()?;
        Ok(nested.concat())
    }

    /// One item (and, for a folder, its contents), or none for an item type
    /// the reader does not know.
    /// ([spec](https://github.com/forticheprod/aep_parser/blob/main/docs/file_format.md#listitem)).
    fn item(&self, mut scan: Scan<'_, '_>, folder: Option<u32>) -> Result<Vec<Item>> {
        let idta: Idta = scan.record()?;
        let name = scan.find(UTF8).map(|c| text(c.body)).unwrap_or_default();
        let item = |name: String, kind| Item {
            id: idta.id,
            name,
            folder,
            kind,
        };
        match idta.kind {
            Idta::FOLDER => {
                let contents = match scan.list(SFDR)? {
                    Some(mut list) => self.items(&mut list, Some(idta.id))?,
                    None => Vec::new(),
                };
                Ok([vec![item(name, ItemKind::Folder)], contents].concat())
            }
            Idta::COMPOSITION => {
                let composition = self.composition(&mut scan)?;
                Ok(vec![item(name, ItemKind::Composition(composition))])
            }
            Idta::FOOTAGE => {
                let (footage, own_name) = self.footage(scan.require_list(PIN)?)?;
                let name = if name.is_empty() { own_name } else { name };
                Ok(vec![item(name, ItemKind::Footage(footage))])
            }
            _ => {
                self.skip([ITEM]);
                Ok(Vec::new())
            }
        }
    }

    /// A composition's settings
    /// ([spec](https://github.com/forticheprod/aep_parser/blob/main/docs/file_format.md#cdta)).
    fn composition(&self, scan: &mut Scan<'_, '_>) -> Result<Composition> {
        let cdta: Cdta = scan.record()?;
        let duration = cdta.duration.value();
        let [r, g, b] = cdta.background.map(|channel| f64::from(channel) / 255.0);
        Ok(Composition {
            width: cdta.width,
            height: cdta.height,
            pixel_aspect: cdta.pixel_aspect.value(),
            frame_rate: cdta.frame_rate,
            duration,
            background: Color { r, g, b, a: 1.0 },
            motion_blur: match &cdta.shutter {
                Some(shutter) => MotionBlur {
                    on: cdta.flags & 0x08 != 0,
                    angle: f64::from(shutter.angle),
                    phase: f64::from(shutter.phase),
                    samples: u32::try_from(shutter.samples).unwrap_or(16),
                },
                None => MotionBlur {
                    on: cdta.flags & 0x08 != 0,
                    ..MotionBlur::default()
                },
            },
            work_area: Span {
                start: cdta.work_start.value(),
                end: match cdta.work_end.num {
                    Cdta::TO_END => duration,
                    _ => cdta.work_end.value(),
                },
            },
            renderer: match scan.list(PRIN)? {
                Some(mut prin) => prin.optional::<Prin>()?.map(|prin| Renderer {
                    match_name: prin.match_name,
                    name: prin.name,
                }),
                None => None,
            },
            layers: scan
                .lists(LAYR)
                .map(|layer| self.layer(layer?))
                .collect::<Result<_>>()?,
            markers: match scan.list(SECL)? {
                Some(secl) => comp_markers(&self.layer(secl)?),
                None => Vec::new(),
            },
            part_of: None,
            panel: match scan.list(panel::CIF3)? {
                Some(cif3) => self.panel(cif3)?,
                None => Vec::new(),
            },
        })
    }

    /// One layer: its record and its name
    /// ([spec](https://github.com/forticheprod/aep_parser/blob/main/docs/file_format.md#ldta)).
    fn layer(&self, mut scan: Scan<'_, '_>) -> Result<Layer> {
        let ldta: Ldta = scan.record()?;
        let name = scan.find(UTF8).map(|c| text(c.body)).unwrap_or_default();
        let stretch = Ratio {
            num: ldta.stretch_num,
            den: ldta.stretch_den,
        }
        .value();
        let start_time = ldta.start.value();
        let timing = property::Timing {
            start: start_time,
            stretch,
        };
        let id = |id: u32| (id != 0 && id != u32::MAX).then_some(id);
        let kind: crate::model::LayerKind = ldta.kind.into();
        Ok(Layer {
            id: ldta.id,
            name,
            kind,
            light_type: (kind == crate::model::LayerKind::Light).then(|| ldta.light_type.into()),
            source: id(ldta.source),
            parent: id(ldta.parent),
            in_point: start_time + ldta.in_point.value() * stretch,
            out_point: start_time + ldta.out_point.value() * stretch,
            start_time,
            stretch,
            switches: Switches {
                enabled: ldta.is_on(Ldta::ENABLED),
                audio: ldta.is_on(Ldta::AUDIO),
                three_d: ldta.is_on(Ldta::THREE_D),
                solo: ldta.is_on(Ldta::SOLO),
                shy: ldta.is_on(Ldta::SHY),
                guide: ldta.is_on(Ldta::GUIDE),
                motion_blur: ldta.is_on(Ldta::MOTION_BLUR),
                null: ldta.is_on(Ldta::NULL),
                adjustment: ldta.is_on(Ldta::ADJUSTMENT),
                collapse: ldta.is_on(Ldta::COLLAPSE),
                continuous: false,
                orient: ldta.auto_orient(),
            },
            blend_mode: ldta.blend_mode.into(),
            // A file that names matte layers and none here has no matte: the
            // kind is left from a matte that was taken off.
            track_matte: match ldta.matte_layer {
                Some(0) => crate::model::TrackMatte::None,
                _ => ldta.track_matte.into(),
            },
            matte_layer: ldta.matte_layer.and_then(id),
            properties: self.group(scan.require_list(property::TDGP)?, String::new(), timing)?,
        })
    }

    /// A footage item's main source, and the name it gives the item
    /// ([spec](https://github.com/forticheprod/aep_parser/blob/main/docs/file_format.md#source-kinds)).
    fn footage(&self, mut pin: Scan<'_, '_>) -> Result<(Footage, String)> {
        let sspc: Sspc = pin.record()?;
        let alias = pin
            .list(ALS2)?
            .and_then(|mut als2| als2.find(Alias::NAME))
            .map(|alas| serde_json::from_slice::<Alias>(alas.body).ok());
        // An image sequence's path is its folder; what its files' names
        // hold before and after their numbers follows.
        let sequence = match &alias {
            Some(Some(alias)) if alias.target_is_folder => {
                let mut part = || pin.find(UTF8).map(|c| text(c.body)).unwrap_or_default();
                let (before, after) = (part(), part());
                sequence(
                    &alias.fullpath,
                    &before,
                    [sspc.first_file, sspc.last_file],
                    &after,
                )
            }
            _ => None,
        };
        let path = alias.map(|alias| alias.map(|alias| alias.fullpath));
        let opti = pin.find(OPTI);
        let (source, name) = match (path, opti) {
            _ if sequence.is_some() => {
                let path = sequence.unwrap_or_default();
                let name = file_name(&path).to_owned();
                (Source::Sequence { path }, name)
            }
            (Some(path), _) => {
                let name = path
                    .as_deref()
                    .map(file_name)
                    .unwrap_or_default()
                    .to_owned();
                (Source::File { path }, name)
            }
            (None, Some(opti)) if sspc.code == Sspc::SOLID => {
                let solid: SolidOpti = pin.parse(opti, ())?;
                let [a, r, g, b] = solid.argb.map(f64::from);
                (
                    Source::Solid {
                        color: Color { r, g, b, a },
                    },
                    solid.name,
                )
            }
            (None, opti) => {
                let name = opti
                    .map(|opti| pin.parse::<PlaceholderOpti>(opti, ()))
                    .transpose()?
                    .map(|record| record.name);
                (Source::Placeholder, name.unwrap_or_default())
            }
        };
        let frame_rate = match sspc.conform_rate {
            0.0 => sspc.native_rate,
            conform => conform,
        };
        let has_alpha_channel = matches!(sspc.depth, 32 | 64 | 128)
            && matches!(source, Source::File { .. } | Source::Sequence { .. });
        let alpha = if has_alpha_channel {
            match sspc.alpha_mode {
                1 => AlphaMode::Premultiplied {
                    color: sspc.premul_color,
                },
                3 => AlphaMode::Ignore,
                _ => AlphaMode::Straight,
            }
        } else {
            AlphaMode::Straight
        };
        Ok((
            Footage {
                width: sspc.width,
                height: sspc.height,
                pixel_aspect: sspc.pixel_aspect.value(),
                frame_rate,
                duration: sspc.duration.value(),
                alpha,
                source,
            },
            name,
        ))
    }
}

/// The path of the image sequence in `folder` whose files are named
/// `before`, a number from `first` to `last`, `after`, as
/// [`Source::Sequence`] keeps it; `None` when they name no picture files in
/// that folder.
fn sequence(folder: &str, before: &str, [first, last]: [u32; 2], after: &str) -> Option<String> {
    let separator = match folder.contains('\\') {
        true => '\\',
        false => '/',
    };
    let named = [before, after]
        .iter()
        .all(|part| !part.contains(['/', '\\']));
    let path = format!("{folder}{separator}{before}[{first}-{last}]{after}");
    let read = Sequence::parse(&path).is_some_and(|s| [s.first, s.last] == [first, last]);
    (named && read).then_some(path)
}

/// The children of one list, read forward by name. Chunks the scan passes
/// over, and those it never reaches, are counted as skipped.
struct Scan<'a, 'd> {
    /// The walk this list belongs to.
    decoder: &'d Decoder,
    /// The list's children.
    chunks: Vec<Chunk<'a>>,
    /// The first child not read or passed over yet.
    next: usize,
    /// Where the list is, as `LIST:Fold/LIST:Item[3]`, for diagnostics.
    path: String,
    /// How many lists enclose this one.
    depth: usize,
}

impl<'a, 'd> Scan<'a, 'd> {
    /// A scan over `chunks`, the children of the list at `path`.
    fn new(
        decoder: &'d Decoder,
        chunks: Vec<Chunk<'a>>,
        path: String,
        depth: usize,
    ) -> Result<Self> {
        match depth {
            MAX_DEPTH.. => Err(Diagnostic::new(
                Kind::Invalid,
                format!("lists nest more than {MAX_DEPTH} deep"),
            )
            .at(Place::other(path))
            .expected("a shallower project")),
            _ => Ok(Self {
                decoder,
                chunks,
                next: 0,
                path,
                depth,
            }),
        }
    }

    /// The path of a child called `name`.
    fn child_path(&self, name: impl std::fmt::Display) -> String {
        match (self.depth, self.path.as_str()) {
            (0, _) => name.to_string(),
            (_, path) => format!("{path}/{name}"),
        }
    }

    /// The next chunk called `name`, counting the chunks before it as
    /// skipped; `None`, and nothing passed over, when there is none.
    fn find(&mut self, name: Name) -> Option<Chunk<'a>> {
        let rest = self.chunks.get(self.next..).unwrap_or_default();
        let offset = rest.iter().position(|chunk| chunk.name == name)?;
        let found = rest.get(offset).copied();
        self.decoder.skip(rest.iter().take(offset).map(|c| c.name));
        self.next += offset + 1;
        found
    }

    /// The next chunk called `name`.
    ///
    /// # Errors
    /// A [`Kind::Missing`] diagnostic when there is none.
    fn require(&mut self, name: Name) -> Result<Chunk<'a>> {
        self.find(name).ok_or_else(|| {
            Diagnostic::new(Kind::Missing, format!("no `{name}` where one is required"))
                .at(Place::other(self.path.clone()))
                .expected(format!("a `{name}` chunk"))
        })
    }

    /// Reads `chunk` as a `T`, naming its path in an error.
    fn parse<T: binrw::BinRead>(&self, chunk: Chunk<'a>, args: T::Args<'_>) -> Result<T> {
        record::parse(chunk.body, chunk.name, args)
            .map_err(|d| d.at(Place::other(self.child_path(chunk.name))))
    }

    /// The next `R` record.
    fn record<R: Record>(&mut self) -> Result<R> {
        let chunk = self.require(R::NAME)?;
        self.parse(chunk, ())
    }

    /// The next `R` record, if there is one.
    fn optional<R: Record>(&mut self) -> Result<Option<R>> {
        self.find(R::NAME)
            .map(|chunk| self.parse(chunk, ()))
            .transpose()
    }

    /// A scan over the next list called `name`, if there is one.
    fn list(&mut self, name: Name) -> Result<Option<Scan<'a, 'd>>> {
        self.find(name)
            .map(|chunk| self.open(chunk, self.child_path(name)))
            .transpose()
    }

    /// A scan over the next list called `name`.
    fn require_list(&mut self, name: Name) -> Result<Scan<'a, 'd>> {
        let chunk = self.require(name)?;
        self.open(chunk, self.child_path(name))
    }

    /// Scans over every remaining list called `name`, each with its index in
    /// its path (`LIST:Item[3]`).
    fn lists(&mut self, name: Name) -> impl Iterator<Item = Result<Scan<'a, 'd>>> {
        (0..).map_while(move |index| {
            let chunk = self.find(name)?;
            Some(self.open(chunk, self.child_path(format_args!("{name}[{index}]"))))
        })
    }

    /// The remaining children, split into runs that each start with a chunk
    /// called `separator`, such as a group's `tdmn` and the body after it.
    /// Chunks before the first separator are skipped.
    fn children(&mut self, separator: Name) -> Vec<(Chunk<'a>, Vec<Chunk<'a>>)> {
        let rest = self.chunks.get(self.next..).unwrap_or_default();
        let runs = rest
            .chunk_by(|_, next| next.name != separator)
            .filter_map(|run| match run.split_first() {
                Some((first, body)) if first.name == separator => Some((*first, body.to_vec())),
                _ => {
                    self.decoder.skip(run.iter().map(|chunk| chunk.name));
                    None
                }
            })
            .collect();
        self.next = self.chunks.len();
        runs
    }

    /// A scan over the children of `chunk`, found at `path`.
    fn open(&self, chunk: Chunk<'a>, path: String) -> Result<Scan<'a, 'd>> {
        let chunks = chunk
            .chunks()
            .map_err(|d| d.at(Place::other(path.clone())))?;
        Scan::new(self.decoder, chunks, path, self.depth + 1)
    }
}

impl Drop for Scan<'_, '_> {
    fn drop(&mut self) {
        let rest = self.chunks.get(self.next..).unwrap_or_default();
        self.decoder.skip(rest.iter().map(|c| c.name));
    }
}

/// The markers of a composition, from its marker layer: the keys of that
/// layer's marker stream, each at its time. A stream with no key holds no
/// marker.
fn comp_markers(layer: &Layer) -> Vec<CompMarker> {
    let streams = layer
        .properties
        .children
        .iter()
        .filter_map(|child| match child {
            Child::Property(p) if p.match_name == "ADBE Marker" => Some(&p.value),
            _ => None,
        });
    let mut markers: Vec<CompMarker> = streams
        .flat_map(|stream| match stream {
            Stream::Animated(keys) => keys
                .iter()
                .filter_map(|key| match &key.value {
                    Value::Marker(marker) => Some(CompMarker {
                        time: key.time,
                        marker: (**marker).clone(),
                    }),
                    _ => None,
                })
                .collect(),
            Stream::Static(_) => Vec::new(),
        })
        .collect();
    markers.sort_by(|a, b| a.time.total_cmp(&b.time));
    markers
}

#[cfg(test)]
#[path = "../tests/unit/decode.rs"]
mod tests;
