//! The agent skills in the repository's `skills/` folder, built into the
//! binary so `nakkash skill install` works without a checkout. Each file is
//! read at build time; a test keeps this list equal to the folder, so a
//! file added there and not here fails it.

/// One file of a skill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct File {
    /// Its path inside the skill's folder, with `/` between parts, such as
    /// `SKILL.md`.
    pub path: &'static str,
    /// Its text, as the repository has it.
    pub text: &'static str,
}

/// An agent skill: a folder named after the skill, holding its `SKILL.md`
/// and any files that page links to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Skill {
    /// The skill's name: its folder's name, and the `name` its `SKILL.md`
    /// declares.
    pub name: &'static str,
    /// Its files, `SKILL.md` first.
    pub files: &'static [File],
}

/// A [`Skill`] named `$name` whose files are read from
/// `skills/$name/<file>` at build time.
macro_rules! skill {
    ($name:literal: $($file:literal),+ $(,)?) => {
        Skill {
            name: $name,
            files: &[$(File {
                path: $file,
                text: include_str!(concat!(
                    env!("NAKKASH_SKILLS_DIR"),
                    "/",
                    $name,
                    "/",
                    $file
                )),
            }),+],
        }
    };
}

/// Every skill the binary carries, in the order they are installed.
pub static SKILLS: &[Skill] = &[
    // Writing a video from scratch: the loop and the limits `check` holds.
    skill!("nakkash": "SKILL.md"),
    // Directing a film from an open brief: the argument, the cuts, the pace.
    skill!(
        "nakkash-film":
        "SKILL.md",
        "LICENSE.txt",
        "cuts/advancing-matte.json",
        "cuts/focus.json",
        "cuts/light-on-contact.json",
        "cuts/moving-bands.json",
        "cuts/open-a-seam.json",
        "cuts/passing-pictures.json",
        "cuts/resolution-cut.json",
        "cuts/shape-transfer.json",
        "references/argument.md",
        "references/cuts.md",
        "references/review.md",
    ),
    // From the project in the folder, or a website, to a launch video.
    skill!("nakkash-launch": "SKILL.md", "LICENSE.txt"),
    // Known film shots as ready scenes, and the script that places them.
    skill!(
        "nakkash-shots":
        "SKILL.md",
        "LICENSE.txt",
        "package.json",
        "place.ts",
        "shots/before-after.json",
        "shots/card-fan.json",
        "shots/crane-rise.json",
        "shots/cursor-tour.json",
        "shots/filter-to-one.json",
        "shots/gather.json",
        "shots/layers-apart.json",
        "shots/letter-window.json",
        "shots/lockup.json",
        "shots/read-along.json",
        "shots/retype.json",
        "shots/row-to-card.json",
        "shots/rows-land.json",
        "shots/side-glide.json",
        "shots/snap-zoom.json",
        "shots/strip-away.json",
        "shots/tape-stop.json",
        "shots/theme-sweep.json",
        "shots/thumb-slide.json",
        "shots/tilt-up.json",
        "shots/title-to-label.json",
        "shots/word-slot.json",
    ),
    // A small table to a chart film, with numbers that agree with it.
    skill!(
        "nakkash-data":
        "SKILL.md",
        "LICENSE.txt",
        "chart.ts",
        "charts/bars.json",
        "charts/count.json",
        "charts/line.json",
        "charts/pair.json",
        "charts/race.json",
        "charts/share.json",
        "charts/stairs.json",
        "data/cycle-paths.csv",
        "data/farm.csv",
        "data/heating.csv",
        "data/ice-cream.csv",
        "data/lemons.csv",
        "data/lido.csv",
        "data/trees.csv",
        "package.json",
        "src/chart.ts",
        "src/charts/bars.ts",
        "src/charts/count.ts",
        "src/charts/line.ts",
        "src/charts/pair.ts",
        "src/charts/race.ts",
        "src/charts/share.ts",
        "src/charts/stairs.ts",
        "src/format.ts",
        "src/layout.ts",
        "src/numbers.ts",
        "src/page.ts",
        "src/table.ts",
        "src/tracks.ts",
        "src/type.ts",
    ),
    // Effects made from words, laid on their frames, and the mix.
    skill!(
        "nakkash-sound":
        "SKILL.md",
        "LICENSE.txt",
        "earshot.ts",
        "master.ts",
        "package.json",
        "sound.ts",
    ),
    // Filling a template through an instance, without reading the scene.
    skill!("nakkash-template": "SKILL.md"),
];

/// The names of every skill, for the command line to offer.
pub fn names() -> impl Iterator<Item = &'static str> {
    SKILLS.iter().map(|skill| skill.name)
}

/// The skills called `names`, in the order of [`SKILLS`] and each once;
/// every skill when `names` is empty. A name no skill has is left out, as
/// the command line only takes the names [`names`] gives.
pub fn chosen(names: &[String]) -> Vec<&'static Skill> {
    SKILLS
        .iter()
        .filter(|skill| names.is_empty() || names.iter().any(|name| name == skill.name))
        .collect()
}

#[cfg(test)]
#[path = "../../../tests/unit/commands/skill/embedded.rs"]
mod tests;
