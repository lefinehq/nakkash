//! Projects of timelines for the tests of `src/drp`, written by hand: the
//! elements of their files, and the bytes some of them hold in digits.

use ruzstd::encoding::{CompressionLevel, compress_to_vec};

use super::tests::archive;

/// `bytes` in hexadecimal digits.
pub(super) fn digits(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// `numbers` in digits, each eight bytes from the lowest.
pub(super) fn reals(numbers: &[f64]) -> String {
    let bytes: Vec<u8> = numbers.iter().flat_map(|n| n.to_le_bytes()).collect();
    digits(&bytes)
}

/// The size of a frame in digits.
pub(super) fn size([width, height]: [u64; 2]) -> String {
    digits(&[width.to_be_bytes(), height.to_be_bytes()].concat())
}

/// The value of a field of a message.
pub(super) enum Value {
    Number(u64),
    Real(f64),
    Bytes(Vec<u8>),
}

fn number(mut n: u64) -> Vec<u8> {
    let mut bytes = Vec::new();
    while n > 0x7F {
        bytes.push((n & 0x7F) as u8 | 0x80);
        n >>= 7;
    }
    bytes.push(n as u8);
    bytes
}

/// The message of `fields`.
pub(super) fn message(fields: &[(u64, Value)]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for (field, value) in fields {
        let (written, value) = match value {
            Value::Number(n) => (0, number(*n)),
            Value::Real(n) => (1, n.to_le_bytes().to_vec()),
            Value::Bytes(inner) => (2, [number(inner.len() as u64), inner.clone()].concat()),
        };
        bytes.extend(number(field << 3 | written));
        bytes.extend(value);
    }
    bytes
}

fn kept(mark: u8, body: &[u8]) -> Vec<u8> {
    let size = u32::try_from(body.len() + 1).expect("short");
    [&2_u32.to_be_bytes()[..], &size.to_be_bytes(), &[mark], body].concat()
}

/// `message` as it is kept unpacked.
pub(super) fn plain(message: &[u8]) -> Vec<u8> {
    kept(0x80, message)
}

/// `message` as it is kept packed.
pub(super) fn packed(message: &[u8]) -> Vec<u8> {
    kept(
        0x81,
        &compress_to_vec(message, CompressionLevel::Uncompressed),
    )
}

/// What a parameter is set to.
pub(super) enum Set<'a> {
    Real(f64),
    Choice(u64),
    Text(&'a str),
    Plugin(&'a str),
    Switch(bool),
    Pair([f64; 2]),
    /// By keys.
    Keys,
    /// Not at all: it is at its usual value.
    Usual,
}

/// The message of filters, each a kind and its parameters by their numbers.
pub(super) fn filters(filters: &[(u64, &[(u64, Set<'_>)])]) -> Vec<u8> {
    let filter = |(kind, parameters): &(u64, &[(u64, Set<'_>)])| {
        let mut fields = vec![(1, Value::Number(*kind))];
        fields.extend(parameters.iter().map(|(number, set)| {
            let value = |field, value| {
                let value = message(&[(field, value)]);
                (3, Value::Bytes(message(&[(1, Value::Bytes(value))])))
            };
            let set = match set {
                Set::Real(n) => Some(value(2, Value::Real(*n))),
                Set::Choice(n) => Some(value(4, Value::Number(*n))),
                Set::Switch(on) => Some(value(5, Value::Number(u64::from(*on)))),
                Set::Pair(pair) => {
                    let pair = pair.iter().flat_map(|n| n.to_be_bytes()).collect();
                    Some(value(7, Value::Bytes(pair)))
                }
                Set::Text(text) => Some(value(3, Value::Bytes(text.as_bytes().to_vec()))),
                Set::Plugin(name) => {
                    let state = message(&[(2, Value::Bytes(name.as_bytes().to_vec()))]);
                    Some((3, Value::Bytes(message(&[(2, Value::Bytes(state))]))))
                }
                Set::Keys => Some((10, Value::Bytes(Vec::new()))),
                Set::Usual => None,
            };
            let number = (1, Value::Number(*number));
            let parameter: Vec<(u64, Value)> = [number].into_iter().chain(set).collect();
            (9, Value::Bytes(message(&parameter)))
        }));
        (1, Value::Bytes(message(&fields)))
    };
    message(&filters.iter().map(filter).collect::<Vec<_>>())
}

/// The element of what clips of `[start, length]`, in seconds, are laid out
/// on, whose tracks name it `id` and `-tracks`.
pub(super) fn sequence(
    tag: &str,
    id: &str,
    frame: [u64; 2],
    rate: f64,
    extents: [f64; 2],
) -> String {
    format!(
        "<{tag} DbId=\"{id}\"><Name>{id}</Name><Sequence><Sm2Sequence DbId=\"{id}-tracks\">\
         <FrameRate>{}</FrameRate><Resolution>{}</Resolution><MediaExtents>{}</MediaExtents>\
         </Sm2Sequence></Sequence></{tag}>",
        reals(&[rate]),
        size(frame),
        reals(&extents),
    )
}

/// A timeline of 200x100 at 10 a second, from the second 3600 on.
pub(super) fn timeline(id: &str, seconds: f64) -> String {
    sequence("Sm2MpTimelineClip", id, [200, 100], 10.0, [3600.0, seconds])
}

/// The element of the file `/media/<id>`, of `frames` at `rate` a second,
/// with a sound where `sounds`.
pub(super) fn file(id: &str, frame: [u64; 2], frames: u32, rate: f64, sounds: bool) -> String {
    use super::tests::{Entry, table};
    let path = message(&[
        (1, Value::Bytes(b"/media".to_vec())),
        (2, Value::Bytes(id.as_bytes().to_vec())),
    ]);
    let time = table(&[
        ("NumFrames", Entry::Number(frames)),
        ("FrameRate", Entry::Bytes(&rate.to_le_bytes())),
    ]);
    let sides = frame.map(u64::to_be_bytes).concat();
    let geometry = table(&[("Resolution", Entry::Bytes(&sides))]);
    let sound = match sounds {
        true => "<EmbeddedAudioVec><Element><BtAudioInfo/></Element></EmbeddedAudioVec>",
        false => "",
    };
    format!(
        "<Sm2MpVideoClip DbId=\"{id}\"><Name>{id}</Name><Video><BtVideoInfo><Clip>{}</Clip>\
         <Time>{}</Time><Geometry>{}</Geometry></BtVideoInfo></Video>{sound}</Sm2MpVideoClip>",
        digits(&packed(&path)),
        digits(&time),
        digits(&geometry),
    )
}

/// The element of the sound `/media/<id>`, `seconds` long.
pub(super) fn sound(id: &str, seconds: u32) -> String {
    use super::tests::{Entry, table};
    let path = message(&[
        (1, Value::Bytes(b"/media".to_vec())),
        (2, Value::Bytes(id.as_bytes().to_vec())),
    ]);
    let first = table(&[
        ("Duration", Entry::Number(seconds * 100)),
        ("SampleRate", Entry::Number(100)),
    ]);
    format!(
        "<Sm2MpAudioClip DbId=\"{id}\"><Name>{id}</Name><EmbeddedAudioVec><Element><BtAudioInfo>\
         <Clip>{}</Clip><TracksBA>{}</TracksBA></BtAudioInfo></Element></EmbeddedAudioVec></Sm2MpAudioClip>",
        digits(&plain(&path)),
        digits(&table(&[("0", Entry::Bytes(&first))])),
    )
}

/// A clip that shows `media` over `[start, frames, in]`, with `more`
/// elements.
pub(super) fn clip(media: &str, [start, frames, from]: [i64; 3], more: &str) -> String {
    format!(
        "<Element><Sm2TiVideoClip><Name>{media}</Name><Start>{start}</Start>\
         <Duration>{frames}</Duration><In>{from}</In><MediaRef>{media}</MediaRef>{more}\
         </Sm2TiVideoClip></Element>"
    )
}

/// The element that sets a clip by `set`, each a kind and its parameters.
pub(super) fn set(set: &[(u64, &[(u64, Set<'_>)])]) -> String {
    format!(
        "<EffectFiltersBA>{}</EffectFiltersBA>",
        digits(&packed(&filters(set)))
    )
}

/// The element that says a clip shows the angle `angle`.
pub(super) fn shows(angle: &str) -> String {
    let inner = message(&[(3, Value::Bytes(angle.as_bytes().to_vec()))]);
    let fields = plain(&message(&[(1, Value::Bytes(inner))]));
    format!("<FieldsBlob>{}</FieldsBlob>", digits(&fields))
}

/// The element that says a track holds the angle `angle`.
pub(super) fn holds(angle: &str) -> String {
    use super::tests::{Entry, table};
    let fields = table(&[("AngleId", Entry::Text(angle))]);
    format!("<FieldsBlob>{}</FieldsBlob>", digits(&fields))
}

/// A transition called `name` over `[start, frames]`.
pub(super) fn transition(name: &str, [start, frames]: [i64; 2]) -> String {
    format!(
        "<Element><Sm2TiTransition><PrettyType>{name}</PrettyType><Start>{start}</Start>\
         <Duration>{frames}</Duration></Sm2TiTransition></Element>"
    )
}

/// The element of a transition over `[start, frames]` whose filter has the
/// number `kind` and `parameters`.
pub(super) fn passing(kind: u64, over: [i64; 2], parameters: &[(u64, Set<'_>)]) -> String {
    let more = format!("{}</Sm2TiTransition>", set(&[(kind, parameters)]));
    transition("Transition", over).replace("</Sm2TiTransition>", &more)
}

/// A track of pictures, 0, or of sounds, 1, of the timeline `of`.
pub(super) fn track(of: &str, kind: u8, items: &[String], more: &str) -> String {
    format!(
        "<Sm2TiTrack><Sequence>{of}-tracks</Sequence><Type>{kind}</Type>{more}\
         <Items>{}</Items></Sm2TiTrack>",
        items.concat()
    )
}

/// The project with `media` and `tracks`.
pub(super) fn film(media: &[String], tracks: &[String]) -> Vec<u8> {
    let pool = format!("<Folder>{}</Folder>", media.concat());
    let tracks = format!("<Container>{}</Container>", tracks.concat());
    archive(&[
        ("project.xml", b"<Project/>"),
        ("MediaPool/MpFolder.xml", pool.as_bytes()),
        ("SeqContainer/one.xml", tracks.as_bytes()),
    ])
}

/// The versions of a grade, each its id and whether it corrects anything,
/// of which `active` is.
pub(super) fn grade(active: &str, versions: &[(&str, bool)]) -> String {
    let version = |(id, corrects): &(&str, bool)| {
        format!(
            "<Element><ListMgt::LmVersion DbId=\"{id}\"><HasCorrection>{corrects}</HasCorrection>\
             <Body>00</Body></ListMgt::LmVersion></Element>"
        )
    };
    let versions: String = versions.iter().map(version).collect();
    format!(
        "<pLmVerTable><ListMgt::LmVersionTable><pActive>{active}</pActive><Locals>{versions}</Locals>\
         </ListMgt::LmVersionTable></pLmVerTable>"
    )
}
