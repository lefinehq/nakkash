//! Builds `.prproj` projects for the tests, object by object, laid out as
//! the reader expects them, so each test states only what it is about. The
//! `EX.` before a match name stands for the two letters of whoever hosts the
//! effect.

use std::fmt::Write as _;
use std::io::Write as _;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use flate2::Compression;
use flate2::write::GzEncoder;

/// The clock's ticks in one second.
pub(crate) const TICKS: f64 = 254_016_000_000.0;

/// `seconds` in ticks, as a file writes them.
pub(crate) fn ticks(seconds: f64) -> String {
    format!("{:.0}", seconds * TICKS)
}

/// A link to the object `id`, as the element `tag`.
pub(crate) fn link(tag: &str, id: u32) -> String {
    format!("<{tag} ObjectRef=\"{id}\"/>")
}

/// Links to the objects `ids`, numbered, as elements `tag`.
fn links(tag: &str, ids: &[u32]) -> String {
    ids.iter()
        .enumerate()
        .fold(String::new(), |mut all, (i, id)| {
            write!(all, "<{tag} Index=\"{i}\" ObjectRef=\"{id}\"/>").expect("a string");
            all
        })
}

/// `body` in the element `tag`.
pub(crate) fn element(tag: &str, body: impl AsRef<str>) -> String {
    format!("<{tag}>{}</{tag}>", body.as_ref())
}

/// Bytes as a packed value.
pub(crate) fn packed(bytes: &[u8]) -> String {
    STANDARD.encode(bytes)
}

/// `json` as older files keep it: a byte count, then UTF-16.
pub(crate) fn spelled(json: &str) -> Vec<u8> {
    let units: Vec<u8> = json.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut blob = (units.len() as u64).to_le_bytes().to_vec();
    blob.extend(units);
    blob
}

/// An outline of corners at `points`, as a shape keeps it.
pub(crate) fn corners(points: &[[f32; 2]], closed: bool) -> Vec<u8> {
    let mut blob = 2_u32.to_le_bytes().to_vec();
    blob.extend((points.len() as u32).to_le_bytes());
    for [x, y] in points {
        blob.extend(0_u32.to_le_bytes());
        for n in [x, y, x, y, x, y] {
            blob.extend(n.to_le_bytes());
        }
    }
    blob.push(u8::from(closed));
    blob
}

/// A project being written.
#[derive(Default)]
pub(crate) struct File {
    objects: String,
    last: u32,
}

/// What a clip on a track is, past its place and source.
#[derive(Default)]
pub(crate) struct Settings {
    /// Its components, the topmost first.
    pub(crate) components: Vec<u32>,
    /// Elements of its chain, beside its components.
    pub(crate) chain: String,
    /// Elements of the settings picture and sound share.
    pub(crate) clip: String,
    /// Elements of the picture's settings.
    pub(crate) picture: String,
    /// Elements of the item on the track.
    pub(crate) item: String,
}

impl File {
    /// Adds the object `tag` holding `body`, and gives its number.
    pub(crate) fn add(&mut self, tag: &str, body: impl AsRef<str>) -> u32 {
        self.classed(tag, "", body)
    }

    /// As [`File::add`], the object of the class `class`.
    pub(crate) fn classed(&mut self, tag: &str, class: &str, body: impl AsRef<str>) -> u32 {
        self.last += 1;
        write!(
            self.objects,
            "<{tag} ObjectID=\"{}\" ClassID=\"{class}\">{}</{tag}>",
            self.last,
            body.as_ref()
        )
        .expect("a string");
        self.last
    }

    /// Adds text to the file as it is.
    pub(crate) fn raw(&mut self, text: &str) {
        self.objects.push_str(text);
    }

    /// The source of a media item at `path`, of `size` px, lasting `seconds`.
    pub(crate) fn media(&mut self, path: &str, size: [u32; 2], seconds: f64) -> u32 {
        self.media_with(path, size, seconds, "")
    }

    /// As [`File::media`], its item also holding `more`.
    pub(crate) fn media_with(
        &mut self,
        path: &str,
        size: [u32; 2],
        seconds: f64,
        more: &str,
    ) -> u32 {
        let still = if seconds == 0.0 {
            "<IsStill>true</IsStill>"
        } else {
            ""
        };
        let stream = self.add(
            "VideoStream",
            format!(
                "<FrameRect>0,0,{},{}</FrameRect><FrameRate>{}</FrameRate><Duration>{}</Duration>{still}",
                size[0],
                size[1],
                ticks(1.0 / 25.0),
                ticks(seconds)
            ),
        );
        self.last += 1;
        let id = self.last;
        write!(
            self.objects,
            "<Media ObjectUID=\"media-{id}\">{}<FilePath>{path}</FilePath>{more}</Media>",
            link("VideoStream", stream)
        )
        .expect("a string");
        self.add(
            "VideoMediaSource",
            format!(
                "<OriginalDuration>{}</OriginalDuration><MediaSource><Media ObjectURef=\"media-{id}\"/></MediaSource>",
                ticks(seconds)
            ),
        )
    }

    /// The source of a sound at `path`, lasting `seconds`.
    pub(crate) fn sound(&mut self, path: &str, seconds: f64) -> u32 {
        let stream = self.add("AudioStream", element("Duration", ticks(seconds)));
        self.last += 1;
        let id = self.last;
        write!(
            self.objects,
            "<Media ObjectUID=\"media-{id}\">{}<FilePath>{path}</FilePath></Media>",
            link("AudioStream", stream)
        )
        .expect("a string");
        self.add(
            "AudioMediaSource",
            format!("<MediaSource><Media ObjectURef=\"media-{id}\"/></MediaSource>"),
        )
    }

    /// The source of a graphic of `size` px.
    pub(crate) fn graphic(&mut self, size: [u32; 2]) -> u32 {
        // `GRFV`, as a number.
        self.media("1196574294", size, 0.0)
    }

    /// The source that shows the sequence `uid`.
    pub(crate) fn nested(&mut self, uid: &str) -> u32 {
        self.add(
            "VideoSequenceSource",
            format!("<SequenceSource><Sequence ObjectURef=\"{uid}\"/></SequenceSource>"),
        )
    }

    /// A parameter of a component: its number, the code of its control, and
    /// its one value.
    pub(crate) fn still(&mut self, id: u32, control: u32, value: &str) -> u32 {
        self.param(
            id,
            control,
            &element("StartKeyframe", format!("0,{value},0,0,0,0,0,0")),
        )
    }

    /// A parameter with keys, each as the file writes it.
    pub(crate) fn keyed(&mut self, id: u32, control: u32, keys: &[String]) -> u32 {
        self.param(
            id,
            control,
            &element("Keyframes", format!("{};", keys.join(";"))),
        )
    }

    /// A parameter of a component holding `body`.
    pub(crate) fn param(&mut self, id: u32, control: u32, body: &str) -> u32 {
        self.add(
            "VideoComponentParam",
            format!(
                "<ParameterID>{id}</ParameterID><ParameterControlType>{control}</ParameterControlType>{body}"
            ),
        )
    }

    /// A parameter that keeps `bytes`.
    pub(crate) fn blob(&mut self, id: u32, bytes: &[u8]) -> u32 {
        self.add(
            "ArbVideoComponentParam",
            format!(
                "<ParameterID>{id}</ParameterID><StartKeyframeValue Encoding=\"base64\">{}</StartKeyframeValue>",
                packed(bytes)
            ),
        )
    }

    /// A component of picture called `match_name` with `params`.
    pub(crate) fn component(&mut self, match_name: &str, params: &[u32]) -> u32 {
        self.component_with(match_name, params, "", &[])
    }

    /// As [`File::component`], with more settings and masks.
    pub(crate) fn component_with(
        &mut self,
        match_name: &str,
        params: &[u32],
        settings: &str,
        masks: &[u32],
    ) -> u32 {
        self.add(
            "VideoFilterComponent",
            format!(
                "<MatchName>{match_name}</MatchName><Component>{settings}<Params>{}</Params></Component><SubComponents>{}</SubComponents>",
                links("Param", params),
                links("SubComponent", masks)
            ),
        )
    }

    /// The volume of a sound at `level`, whose first parameter is `first`.
    pub(crate) fn volume(&mut self, first: &str, level: &str) -> u32 {
        let first = self.add("AudioComponentParam", element("Name", first));
        let level = self.add(
            "AudioComponentParam",
            element("StartKeyframe", format!("0,{level},0,0,0,0,0,0")),
        );
        self.add(
            "AudioFilterComponent",
            format!(
                "<FilterMatchName>Internal Volume Stereo</FilterMatchName><AudioComponent><Component><Params>{}</Params></Component></AudioComponent>",
                links("Param", &[first, level])
            ),
        )
    }

    /// A clip of picture showing `source` from `span[0]` to `span[1]`.
    pub(crate) fn clip(&mut self, name: &str, source: u32, span: [f64; 2], with: Settings) -> u32 {
        self.placed("Video", name, source, span, &with)
    }

    /// A clip of sound.
    pub(crate) fn heard(&mut self, name: &str, source: u32, span: [f64; 2], with: Settings) -> u32 {
        self.placed("Audio", name, source, span, &with)
    }

    fn placed(
        &mut self,
        kind: &str,
        name: &str,
        source: u32,
        [start, end]: [f64; 2],
        with: &Settings,
    ) -> u32 {
        let clip = self.add(
            &format!("{kind}Clip"),
            format!(
                "<Clip>{}{}</Clip>{}",
                link("Source", source),
                with.clip,
                with.picture
            ),
        );
        let sub = self.add(
            "SubClip",
            format!("{}{}", element("Name", name), link("Clip", clip)),
        );
        let chain = self.add(
            &format!("{kind}ComponentChain"),
            element(
                "ComponentChain",
                element("Components", links("Component", &with.components)),
            ) + &with.chain,
        );
        // A clip at the very start leaves its start out.
        let from = match start == 0.0 {
            true => String::new(),
            false => element("Start", ticks(start)),
        };
        self.add(
            &format!("{kind}ClipTrackItem"),
            format!(
                "<ClipTrackItem><ComponentOwner>{}</ComponentOwner><TrackItem>{from}<End>{}</End></TrackItem>{}{}</ClipTrackItem>",
                link("Components", chain),
                ticks(end),
                link("SubClip", sub),
                with.item
            ),
        )
    }

    /// A track of `clips`, numbered `id` over the sequence.
    pub(crate) fn track(&mut self, id: u32, clips: &[u32], transitions: &[u32], more: &str) -> u32 {
        self.add(
            "VideoClipTrack",
            format!(
                "<ClipTrack><Track><ID>{id}</ID>{more}</Track><ClipItems><TrackItems>{}</TrackItems></ClipItems><TransitionItems><TrackItems>{}</TrackItems></TransitionItems></ClipTrack>",
                links("TrackItem", clips),
                links("TrackItem", transitions)
            ),
        )
    }

    /// A transition called `match_name`.
    pub(crate) fn transition(
        &mut self,
        match_name: &str,
        [start, end]: [f64; 2],
        more: &str,
    ) -> u32 {
        self.add(
            "VideoTransitionTrackItem",
            format!(
                "<TransitionTrackItem><TrackItem><Start>{}</Start><End>{}</End></TrackItem><MatchName>{match_name}</MatchName></TransitionTrackItem>{more}",
                ticks(start),
                ticks(end)
            ),
        )
    }

    /// A sequence of `size` px at 25 frames a second with the tracks of
    /// picture `video` and of sound `audio`.
    pub(crate) fn sequence(
        &mut self,
        uid: &str,
        name: &str,
        size: [u32; 2],
        video: &[u32],
        audio: &[u32],
    ) {
        let group = |tracks: &[u32]| {
            format!(
                "<TrackGroup><FrameRate>{}</FrameRate><Tracks>{}</Tracks></TrackGroup>",
                ticks(1.0 / 25.0),
                links("Track", tracks)
            )
        };
        let picture = self.add(
            "VideoTrackGroup",
            format!(
                "{}<FrameRect>0,0,{},{}</FrameRect>",
                group(video),
                size[0],
                size[1]
            ),
        );
        let sound = self.add("AudioTrackGroup", group(audio));
        write!(
            self.objects,
            "<Sequence ObjectUID=\"{uid}\"><Name>{name}</Name><TrackGroups>{}{}</TrackGroups></Sequence>",
            element("TrackGroup", link("Second", picture)),
            element("TrackGroup", link("Second", sound))
        )
        .expect("a string");
    }

    /// A sequence `Main` of 200 by 100 px with one track of `clips`.
    pub(crate) fn main(&mut self, clips: &[u32]) {
        let track = self.track(1, clips, &[], "");
        self.sequence("main", "Main", [200, 100], &[track], &[]);
    }

    /// The project's XML.
    pub(crate) fn xml(&self) -> String {
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" ?>\n<PremiereData Version=\"3\"><Project ObjectID=\"p\" Version=\"40\"/>{}</PremiereData>",
            self.objects
        )
    }

    /// The project's file, compressed.
    pub(crate) fn bytes(&self) -> Vec<u8> {
        gzip(self.xml().as_bytes())
    }

    /// The project as the reader reads it.
    pub(crate) fn read(&self) -> super::Project {
        super::read(self.xml().as_bytes()).expect("a project")
    }
}

/// `bytes` compressed.
pub(crate) fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(bytes).expect("memory");
    encoder.finish().expect("memory")
}

/// A project with some of everything: a nested sequence, a picture with its
/// motion and opacity keyed, an effect, a graphic with a text and a shape,
/// a masked clip, an adjustment clip, a transition, a varying speed, and a
/// sound.
pub(crate) fn full() -> File {
    let mut file = File::default();
    let picture = file.media("/shoot/a.mov", [100, 50], 10.0);
    let matte = file.media_with(
        "1129270354",
        [0, 0],
        0.0,
        &format!(
            "<ImporterPrefs>{}</ImporterPrefs>",
            packed(&[255, 0, 128, 0])
        ),
    );
    let position = file.keyed(
        1,
        6,
        &[
            format!("{},0.25:0.5,0,0,0,0.1,0,0.1,1,0,0,0,0.1,0", ticks(1.0)),
            format!("{},0.75:0.5,5,0,0,0.5,0,0.5,1,0,-0.1,0,0,0", ticks(2.0)),
        ],
    );
    let scale = file.still(2, 2, "50");
    let motion = file.component("EX.ADBE Motion", &[position, scale]);
    let faded = file.keyed(
        1,
        2,
        &[
            format!("{},0,0,0,0,0,0,0", ticks(0.0)),
            format!("{},100,0,0,0,0,0,0", ticks(1.0)),
        ],
    );
    let screen = file.still(3, 7, "10");
    let mask = {
        let outline = file.blob(6, &{
            let mut blob = b"kcin".to_vec();
            blob.extend(1_u32.to_le_bytes());
            blob.extend(3_u32.to_le_bytes());
            for [x, y] in [[0.0_f32, 0.0], [1.0, 0.0], [0.5, 1.0]] {
                blob.extend(0_u32.to_le_bytes());
                [x, y, x, y, x, y]
                    .iter()
                    .for_each(|n| blob.extend(n.to_le_bytes()));
            }
            blob
        });
        let feather = file.still(7, 2, "10");
        file.component("EX.ADBE AEMask", &[outline, feather])
    };
    let opacity = file.component_with("EX.ADBE Opacity", &[faded, screen], "", &[mask]);
    let amount = file.still(1, 2, "12");
    let blur = file.component("EX.ADBE Gaussian Blur 2", &[amount]);
    let a = file.clip(
        "a.mov",
        picture,
        [0.0, 3.0],
        Settings {
            components: vec![opacity, motion, blur],
            ..Settings::default()
        },
    );
    let remapping = {
        let keys = file.add(
            "TimeComponentParam",
            element(
                "Keyframes",
                format!("{},0,6;{},4,6;", ticks(0.0), ticks(2.0)),
            ),
        );
        file.add("TimeRemapping", link("Keyframes", keys))
    };
    let b = file.clip(
        "b.mov",
        picture,
        [3.0, 5.0],
        Settings {
            clip: link("TimeRemapping", remapping),
            ..Settings::default()
        },
    );
    let dissolve = file.transition("EX.ADBE Cross Dissolve New", [2.5, 3.5], "");
    let graphic = file.graphic([200, 100]);
    let source = file.blob(1, &spelled(TEXT));
    let place = file.still(3, 6, "0.1:0.5");
    let text = file.component_with(
        "EX.ADBE Text",
        &[source, place],
        "<InstanceName>Title</InstanceName>",
        &[],
    );
    let outline = file.blob(
        1,
        &corners(&[[0.0, 0.0], [40.0, 0.0], [40.0, 20.0], [0.0, 20.0]], true),
    );
    let paints = file.blob(2, &spelled(PAINTS));
    let shape = file.component("EX.ADBE Shape", &[outline, paints]);
    let title = file.clip(
        "Graphic",
        graphic,
        [1.0, 4.0],
        Settings {
            components: vec![text, shape],
            ..Settings::default()
        },
    );
    let tinted = file.component("EX.ADBE Black &amp; White", &[]);
    let adjustment = file.clip(
        "Look",
        matte,
        [0.0, 5.0],
        Settings {
            components: vec![tinted],
            picture: element("AdjustmentLayer", "true"),
            ..Settings::default()
        },
    );
    let music = file.sound("/shoot/music.wav", 30.0);
    let volume = file.volume("Mute", "0.0889139");
    let heard = file.heard(
        "music.wav",
        music,
        [0.0, 5.0],
        Settings {
            components: vec![volume],
            clip: element("InPoint", ticks(2.0)),
            ..Settings::default()
        },
    );
    let below = file.track(1, &[a, b], &[dissolve], "");
    let above = file.track(2, &[title], &[], "");
    let look = file.track(3, &[adjustment], &[], "");
    let audio = file.track(4, &[heard], &[], "");
    file.sequence(
        "inner",
        "Inner",
        [200, 100],
        &[below, above, look],
        &[audio],
    );
    let nested = file.nested("inner");
    let ground = file.clip("Pink", matte, [0.0, 6.0], Settings::default());
    let shown = file.clip("Inner", nested, [1.0, 6.0], Settings::default());
    let ground = file.track(1, &[ground], &[], "");
    let shown = file.track(2, &[shown], &[], "");
    file.sequence("main", "Main", [400, 200], &[ground, shown], &[]);
    file
}

/// A text's document, as older files spell it: two sizes, a red first word.
pub(crate) const TEXT: &str = r#"{"mTextParam":{"mAlignment":0,"mStyleSheet":{"mText":"Big small","mFontName":{"mParamValues":[[0,"Inter-Bold"]]},"mFontSize":{"mParamValues":[[0,40],[4,20]]},"mFillColor":{"mParamValues":[[0,16711680],[4,16777215]]},"mFillVisible":{"mParamValues":[[0,true]]}}}}"#;

/// A shape's paints, as older files spell them: a blue fill.
pub(crate) const PAINTS: &str = r#"{"mStyle":{"mFillVisible":true,"mFillColor":255,"mFillColorType":0,"mLineJoinType":0,"mMiterLimit":4}}"#;
