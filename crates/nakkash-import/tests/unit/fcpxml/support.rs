//! Builds `.fcpxml` projects for the tests, element by element, so each
//! test states only what it is about.

use super::{Project, read};

/// A project's file: its resources, and one project with a spine.
#[derive(Debug, Clone, Default)]
pub(crate) struct File {
    /// Resources besides the ones every file has.
    pub(crate) resources: String,
    /// What is on the spine of the project.
    pub(crate) spine: String,
    /// Attributes of the project's sequence.
    pub(crate) sequence: &'static str,
}

/// The resources every file has: a frame of 200 by 100 px at 25 frames a
/// second, a clip as large ten seconds long, `a`, one half as large whose
/// clock starts at an hour, `b`, a still, `still`, and a sound, `s`.
const RESOURCES: &str = r#"
<format id="main" frameDuration="100/2500s" width="200" height="100"/>
<format id="half" frameDuration="100/2500s" width="100" height="50"/>
<format id="none" name="FFVideoFormatRateUndefined" width="400" height="400"/>
<asset id="a" name="a" start="0s" duration="10s" hasVideo="1" hasAudio="1" format="main">
  <media-rep kind="proxy-media" src="file:///proxy/a.mov"/>
  <media-rep kind="original-media" src="file:///shoot/a%20b.mov"/>
</asset>
<asset id="b" name="b" start="3600s" duration="10s" hasVideo="1" format="half" src="file://localhost/shoot/b.mov"/>
<asset id="still" name="still" start="0s" duration="0s" hasVideo="1" format="none" src="still.png"/>
<asset id="s" name="s" start="0s" duration="60s" hasAudio="1" src="file:///shoot/s.wav"/>
<effect id="dissolve" name="Cross Dissolve" uid="FxPlug:4731E73A-8DAC-4113-9A30-AE85B1761265"/>
<effect id="fade" name="Audio Crossfade" uid="FFAudioTransition"/>
<effect id="title" name="Basic Title" uid=".../Titles.localized/Basic Title.moti"/>
<effect id="custom" name="Custom" uid=".../Generators.localized/Solids.localized/Custom.localized/Custom.motn"/>
<effect id="blur" name="Gaussian" uid=".../Effects.localized/Blur.localized/Gaussian.localized/Gaussian.moef"/>
"#;

impl File {
    /// A file whose project has `spine`.
    pub(crate) fn of(spine: impl Into<String>) -> File {
        File {
            spine: spine.into(),
            ..File::default()
        }
    }

    /// The same with `resources` too.
    pub(crate) fn with(mut self, resources: impl AsRef<str>) -> File {
        self.resources += resources.as_ref();
        self
    }

    /// The file's text.
    pub(crate) fn xml(&self) -> String {
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE fcpxml>\n\n<fcpxml version=\"1.13\">\
             <resources>{RESOURCES}{}</resources><library><event name=\"Event\"><project name=\"Main\">\
             <sequence format=\"main\" {}><spine>{}</spine></sequence></project></event></library></fcpxml>",
            self.resources, self.sequence, self.spine
        )
    }

    /// The file, read.
    pub(crate) fn read(&self) -> Project {
        read(self.xml().as_bytes()).expect("a project")
    }
}

/// A `media` resource whose sequence, as large as the project's, has
/// `spine`.
pub(crate) fn compound(id: &str, name: &str, spine: &str) -> String {
    format!(
        "<media id=\"{id}\" name=\"{name}\"><sequence format=\"main\" duration=\"4s\">\
         <spine>{spine}</spine></sequence></media>"
    )
}

/// A project with one of most things in it.
pub(crate) fn full() -> File {
    File::of(
        r#"
<asset-clip ref="a" name="Opening" offset="0s" start="1s" duration="2s" audioStart="0s" audioDuration="3s">
  <note>first</note>
  <conform-rate scaleEnabled="0"/>
  <adjust-transform position="10 -5" rotation="90">
    <param name="scale"><keyframeAnimation>
      <keyframe time="1s" value="0.5 0.5" curve="linear"/><keyframe time="2s" value="1 1"/>
    </keyframeAnimation></param>
  </adjust-transform>
  <adjust-blend amount="0.8" mode="4 (Multiply)"/>
  <adjust-volume amount="-6dB">
    <param name="amount"><fadeIn type="linear" duration="1s"/></param>
  </adjust-volume>
  <title ref="title" name="Hello" lane="2" offset="1s" start="3600s" duration="1s">
    <param name="Position" key="9999/1/100/101" value="0 -30"/>
    <text><text-style ref="ts1">Hello </text-style><text-style ref="ts1" bold="1">there</text-style></text>
    <text-style-def id="ts1"><text-style font="Helvetica" fontSize="24" fontColor="1 0 0 1" alignment="center"/></text-style-def>
  </title>
  <asset-clip ref="s" lane="-1" offset="1s" duration="5s"/>
  <marker start="1.5s" duration="1/25s" value="Look here"/>
  <keyword start="0s" duration="1s" value="b-roll"/>
  <filter-video ref="blur" name="Gaussian"/>
</asset-clip>
<transition name="Cross Dissolve" offset="1.5s" duration="1s">
  <filter-video ref="dissolve" name="Cross Dissolve"/><filter-audio ref="fade" name="Audio Crossfade"/>
</transition>
<clip name="Joined" offset="2s" start="5s" duration="3s">
  <adjust-crop mode="trim"><trim-rect left="10" bottom="5"/></adjust-crop>
  <timeMap><timept time="0s" value="0s" interp="linear"/><timept time="10s" value="5s" interp="linear"/></timeMap>
  <video ref="b" offset="0s" start="3600s" duration="10s"><audio ref="s" lane="-1" offset="3600s" duration="10s"/></video>
  <spine lane="1" offset="6s"><gap offset="0s" duration="1s"/><video ref="still" offset="1s" duration="1s"/></spine>
</clip>
<ref-clip ref="inner" offset="5s" duration="2s"/>
<mc-clip ref="cameras" offset="7s" duration="1s">
  <mc-source angleID="one" srcEnable="video"/><mc-source angleID="two" srcEnable="audio"/>
</mc-clip>
"#,
    )
    .with(compound(
        "inner",
        "Inner",
        r#"<video ref="custom" name="Colour" offset="0s" start="3600s" duration="4s">
<param name="Color" key="9999/10008/10006/2/1/1" value="0.2 0.4 0.6"/></video>"#,
    ))
    .with(
        r#"<media id="cameras" name="Cameras"><multicam format="main" tcStart="0s">
<mc-angle name="Left" angleID="one"><asset-clip ref="a" offset="0s" duration="4s"/></mc-angle>
<mc-angle name="Right" angleID="two"><asset-clip ref="b" offset="0s" start="3601s" duration="4s"/></mc-angle>
</multicam></media>"#,
    )
}
