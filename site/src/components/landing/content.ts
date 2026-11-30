/**
 * The landing page's words, commands and films, in one place.
 *
 * Every command and output line here was run with the `nakkash` binary and
 * copied as it printed; every fact in the specifications is stated in the
 * repository's own documents (named beside each). Films are nakkash renders
 * of the scene files named with them.
 */
import { site } from "../../../site.config";

export const repoFile = (path: string) => `${site.repo}/blob/${site.branch}/${path}`;

export const links = {
  start: "/docs/guide/getting-started/",
  install: "/docs/guide/install/",
  forAgents: "/docs/guide/for-agents/",
  fromScratch: "/docs/guide/from-scratch/",
  editsAndChecks: "/docs/design/edits-and-checks/",
  sceneFormat: "/docs/design/scene-format/",
  cli: "/docs/reference/cli/",
  compatibility: "/docs/compatibility/",
  docs: "/docs/",
  skill: repoFile("skills/nakkash/SKILL.md"),
  templateSkill: repoFile("skills/nakkash-template/SKILL.md"),
  changelog: repoFile("CHANGELOG.md"),
  licence: `${site.repo}#licence`,
  repo: site.repo,
};

export const hero = {
  title: ["Motion graphics", "your agent can edit"],
  lead: "Open-source engine in Rust. One-line edits, checks in numbers, native renders, no browser.",
};

/**
 * The hero film: `public/scenes/reel.json`, rendered by nakkash as it is. Three of its
 * shots are the repository examples taken in as compositions, two are drawn in it.
 */
export const reel = {
  scene: "/scenes/reel.json",
  credit: ["reel.json", "29 KB", "504 frames", "five shots, one file"],
};

type Out = { ok?: string; rest: string };

/** The loop an agent runs, on `examples/launch.json` (291 bytes). */
export const loop: { step: string; cmd: string; out: Out[] }[] = [
  { step: "Check", cmd: "nakkash check launch.json", out: [{ ok: "OK", rest: " 12" }] },
  { step: "Edit", cmd: `nakkash edit launch.json 'title text="Hello, motion"'`, out: [{ ok: "OK", rest: " 10" }] },
  { step: "Ask", cmd: "nakkash at launch.json 1s title", out: [{ rest: "title x=960 y=260 w=633.42 h=116.16" }] },
  {
    step: "Render",
    cmd: "nakkash render launch.json --out launch.mp4",
    out: [{ rest: "150 frames written to launch.mp4 (H.264, web, 1920x1080, 30 fps, 5 s)" }],
  },
];

/** `docs/guide/getting-started.md`, last paragraphs; the CLI reference (`--log-format`). */
export const contract = ["exit 0 clean", "1 error", "2 unusable input", "--log-format json"];

export type Chapter = { id: string; n: string; noun: string; title: string; text: string };

export const chapters: Chapter[] = [
  {
    id: "scene",
    n: "01",
    noun: "Scene",
    title: "A film is a file",
    text: "Layers, keys and curves, written as JSON. The reel above is one 29 KB file.",
  },
  {
    id: "check",
    n: "02",
    noun: "Check",
    title: "Problems, in numbers",
    text: "It names the layer, the frames, how far off it is, and the edit that fixes it.",
  },
  {
    id: "edit",
    n: "03",
    noun: "Edit",
    title: "One line, one change",
    text: "Change a value by its path. The rest of the file stays as written.",
  },
  {
    id: "query",
    n: "04",
    noun: "Query",
    title: "Ask without rendering",
    text: "Where a layer is at any moment, in pixels, from the file alone.",
  },
];

/** The `plot` layer of the reel's data shot, as `public/scenes/reel.json` holds it. */
export const sceneExcerpt = `{"id": "plot", "shapes": [{"group": [
  {"path": "M201,530 L413,410 L625,460 L837,290 …"},
  {"trim": 0, "anim": {"end": [
    [44, 0, "cubic(.45,0,.2,1)"], [68, 1]]}},
  {"stroke": "$madder", "width": 18,
   "cap": "round", "join": "round"}]}]}`;

/** `check6`: the brand film's scene before and after the fix that check printed. */
export const checkRun = {
  cmd: "nakkash check film.json",
  error: { code: "E offscreen", rest: " title 0-719f +309px" },
  fix: `title at="775 300"`,
  after: "OK 23",
};

/** `edit6`: three edits to one scene, a check after each. */
export const editRun = [
  { cmd: `nakkash edit film.json title text="Make it yours."`, out: "OK 20" },
  { cmd: "nakkash edit film.json $field=#FFB21E", out: "OK 20" },
  { cmd: "nakkash check film.json", out: "OK 23" },
];

/** `nakkash at title-card.json 1s title`, drawn over frame 30 of the same scene's render. */
export const atRun = {
  cmd: "nakkash at title-card.json 1s title",
  out: "title x=960 y=500 w=1046.31 h=145.2",
  box: { x: 960, y: 500, w: 1046.31, h: 145.2, cw: 1920, ch: 1080 },
};

export type Work = { id: string; title: string; path: string; length: string; aspect: "wide" | "tall" };

/** Renders of the repository's examples (`examples/README.md`). */
export const works: Work[] = [
  { id: "camera-depth", title: "Camera and depth", path: "examples/advanced/camera-depth.json", length: "8 s", aspect: "wide" },
  { id: "social-916", title: "Social, 9:16", path: "examples/social-916.json", length: "9 s", aspect: "tall" },
  { id: "kinetic-type", title: "Kinetic type", path: "examples/advanced/kinetic-type.json", length: "10 s", aspect: "wide" },
  { id: "shape-mark", title: "Shape mark", path: "examples/advanced/shape-mark.json", length: "7 s", aspect: "wide" },
  { id: "title-card", title: "Title card", path: "examples/title-card.json", length: "4 s", aspect: "wide" },
];

/** Each row's source: install.md, faq.md, compatibility.md, the skills, README. */
export const specs: [string, string][] = [
  ["Output", "H.264, HEVC and ProRes 4444 on macOS; AV1 on Linux; PNG frames"],
  ["Rendering", "On the CPU, with no browser and no GPU. The same scene, version, system and CPU give the same pixels"],
  ["Input", "JSON scene files. .aep and .mogrt import is in development"],
  ["Agents", "Two agent skills, plain-text reports, exit codes, JSON logs"],
  ["Platforms", "macOS and Linux. Build from source; binaries are planned"],
  ["Code", "Rust, 28 crates, one binary. Apache-2.0 or MIT"],
];

export type Tab = { id: string; label: string; note?: string; lines: string[] };

export const startTabs: Tab[] = [
  {
    id: "agent",
    label: "Your agent",
    note: "Give your agent a skill, then a brief: the first writes a film, the second fills a template.",
    lines: ["skills/nakkash/SKILL.md", "skills/nakkash-template/SKILL.md"],
  },
  {
    id: "cli",
    label: "Command line",
    lines: [
      "git clone https://github.com/lefinehq/nakkash.git",
      "cd nakkash",
      "cargo build --release --locked -p nakkash-cli",
      "./target/release/nakkash render examples/launch.json --out launch.mp4",
    ],
  },
  {
    id: "project",
    label: "Desktop project",
    lines: ["nakkash import project.aep --out scene.json", "nakkash check scene.json", "nakkash render scene.json --out film.mp4"],
  },
];
