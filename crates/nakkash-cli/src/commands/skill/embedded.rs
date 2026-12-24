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
    // Writing a video from scratch: core contract, studio stack, router, and scene syntax.
    skill!("nakkash": "SKILL.md", "references/scene-syntax.md"),
    // Pre-production creative direction, medium selection, single-world cohesion, and originality.
    skill!("nakkash-direction": "SKILL.md"),
    // Tempo, fluent camera continuity, 3-layer animation structure, and physical transition operators.
    skill!("nakkash-motion": "SKILL.md"),
    // Single-engine headless Blender 5.2 studio 3D look-development and rendering pipeline.
    skill!("nakkash-3d": "SKILL.md"),
    // Live 2x Retina interactive UI capture, active cinema footage, editorial imagery, and typography.
    skill!(
        "nakkash-media-ui": "SKILL.md",
        "scripts/capture_ui.mjs",
        "scripts/fetch_footage.py",
    ),
    // Objective 3-gate QA: nakkash check, pixel integrity telemetry, and mandatory 2-FPS playback review.
    skill!(
        "nakkash-review": "SKILL.md",
        "scripts/check_video_integrity.py",
    ),
    // Filling a template through an instance, without reading the scene.
    skill!("nakkash-template": "SKILL.md"),
    // Gradient-background loops (soft glow, light rays or edge glows), drawn from a seed and edited end to end.
    skill!(
        "nakkash-gradient-bg": "SKILL.md",
        "design.py",
        "diffstats.py",
        "edge.py",
        "gradbg.py",
        "motion_stats.py",
        "rays.py",
        "recipes/brand-exact.json",
        "recipes/edge-hero.json",
        "recipes/ember-story.json",
        "recipes/rays-dawn.json",
        "recipes/teal-mix.json",
        "recipes/violet-wide.json",
        "references/checks.md",
        "references/edge.md",
        "references/glow.md",
        "references/rays.md",
    ),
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
