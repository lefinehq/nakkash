/**
 * The words and links of the d2b pages (home, gallery, nav), in one place.
 * Copy is nakkash's own, as the picked preview had it; numbers come from
 * the ledger (`numbers.ts`) and are shown inside `data-n` elements.
 */
import { site } from "../../site.config";
import { LOOP as PROOF_LOOP } from "./numbers";
import { SCENES } from "./scenes";

export const GITHUB = site.repo;
export const CHANGELOG = `${site.repo}/blob/${site.branch}/CHANGELOG.md`;
/** Where "Get started" and "Your first render" lead: one action, one page. */
export const START = "/docs/guide/first-render/";
export const GALLERY = "/gallery/";

/** A nav item: Phosphor fill icon, title, line under it (may hold a ledger number), link. */
export type NavItem = { icon: string; title: string; say: string; n?: { id: string; before?: string; after?: string }; href: string };

export const MENUS: { id: string; name: string; items: NavItem[] }[] = [
  {
    id: "product",
    name: "Product",
    items: [
      { icon: "play-circle", title: "Live editor", say: "Edit a scene in this tab", href: "/#player" },
      { icon: "squares-four", title: "Scenes", say: "", n: { id: "scenes.count", after: " scene files" }, href: GALLERY },
      { icon: "repeat", title: "Agent loop", say: "Check, edit, render", href: "/#loop" },
      { icon: "cpu", title: "Engine", say: "One Rust build", href: "/#engine" },
    ],
  },
  {
    id: "res",
    name: "Resources",
    items: [
      { icon: "book-open", title: "Docs", say: "Guides and the scene format", href: "/docs/" },
      { icon: "list-checks", title: "Changelog", say: "What changed in each release", href: CHANGELOG },
      { icon: "github-logo", title: "GitHub", say: "", n: { id: "github.stars", before: "Source, issues, ", after: " stars" }, href: GITHUB },
      { icon: "terminal-window", title: "Agent skills", say: "nakkash skill install", href: "/docs/guide/for-agents/" },
    ],
  },
];

export const STARS = "25";

/**
 * The loop section (components/site/loop.tsx, picked 2026-12-19 as f3c with per-step docs): four commands, each
 * with one line of what it does, the page of the docs that covers it, and the first two lines of its proof as the
 * terminal shows them. `verb` names the command where the full one does not fit (the 390 px chips).
 */
type LoopLine = { id: string; kind: "in" | "out" | "fix"; value: string };
const lines = (...ids: string[]): LoopLine[] => ids.map((id) => PROOF_LOOP.find((l) => l.id === id)!);
const CLI = "/docs/reference/cli/";
export const LOOP: { cmd: string; verb: string; say: string; docs: { label: string; href: string }; lines: LoopLine[] }[] = [
  { cmd: "cp examples/advanced/kinetic-type.json", verb: "cp", say: "A scene file: canvas, layers, keys.", docs: { label: "first-render guide", href: START }, lines: [{ id: "", kind: "in", value: "$ cp examples/advanced/kinetic-type.json ." }] },
  { cmd: "nakkash check", verb: "check", say: "Measures without drawing, answers with the fix.", docs: { label: "check docs", href: `${CLI}#check` }, lines: lines("loop.check", "loop.check.out") },
  { cmd: "nakkash edit", verb: "edit", say: "Changes one value, kept only while valid.", docs: { label: "edit docs", href: `${CLI}#edit` }, lines: lines("loop.fix", "loop.fix.out") },
  { cmd: "nakkash render", verb: "render", say: "Draws on every core, encodes in order.", docs: { label: "render docs", href: `${CLI}#render` }, lines: lines("loop.render", "loop.render.out") },
];

/** Codecs and imports; an entry with an id holds a digit and is in the ledger. */
/**
 * The Engine section's cards (picked 2026-12-19: E4 after Remotion's "What makes Remotion good?", with p2's live thumbs, g5's
 * glass and scanlines, m-a's filmstrip and w1's light; reports/nakkash-landing/delight/engine-ab). Facts that are not numbers come
 * from the docs, cited per line; every numeral on the cards is a numbers-ledger entry.
 */
export const ENGINE = {
  /** Each codec, the container it writes (docs/design/rendering.md, "Codec | Where | From | Container"; PNG frames go to a folder:
   * docs/guide/install.md) and a note from the same table (shown as the item's title). */
  renders: [
    { id: "codec.h264", name: "H.264", ext: ".mp4", note: "The default on macOS, from the system's encoder" },
    { id: "", name: "HEVC", ext: ".mp4", note: "From the system's encoder on macOS" },
    { id: "", name: "ProRes", ext: ".mov", note: "ProRes 4444 with alpha, on macOS" },
    { id: "codec.av1", name: "AV1", ext: ".mp4", note: "Compiled in; the default on Linux" },
    { id: "", name: "PNG", ext: "folder", note: "A folder of frames, with no encoding step" },
  ],
  /** The ledger entry for a container whose name has a digit. */
  extIds: { ".mp4": "container.mp4" } as Record<string, string>,
  /** The Imports card: `Star.aep` (the repository's fixture, crates/nakkash-import/tests/fixtures) as `nakkash inspect` reads it
   * (site/proof/engine-media.txt): the composition, its shape layer, the layer's group and the group's star path, each with its
   * depth in the tree, its Phosphor fill glyph and, for a name with a digit, its ledger id. */
  project: "Star.aep",
  layers: [
    { name: "Star", depth: 0, glyph: "film-strip", id: "" },
    { name: "Shape Layer 1", depth: 1, glyph: "shapes", id: "layer.shape" },
    { name: "Polystar 1", depth: 2, glyph: "squares-four", id: "layer.group" },
    { name: "Polystar Path 1", depth: 3, glyph: "bezier-curve", id: "layer.path" },
  ],
  captions: {
    /** docs/guide/getting-started.md: "the frames are encoded in order as they are drawn, with nothing else installed" */
    renders: "Encoded as the frames are drawn, with nothing else installed.",
    /** docs/guide/getting-started.md (".aep projects and .mogrt templates") and docs/compatibility.md (vector footage "drawn by
     * nakkash's own renderer") */
    imports: "After Effects projects and templates become scenes; vector artwork is drawn natively.",
    // Measured's caption is the guide's measurement itself, its numbers from the ledger (engine.frames, engine.size), so it is
    // written in components/site/engine.tsx. Its frames are the ones measured: examples/advanced/kinetic-type.json 0 to 29
    // (site/proof/engine-measure.txt). Another scene needs its own measurement and ledger entries.
  },
};

/** The live editor's scenes: the four it can load from `/engine/scenes/`. */
export const EDITOR_SCENES: [string, string][] = [
  ["kinetic-type", "Kinetic type"], ["lower-third", "Lower third"], ["styled-cards", "Styled cards"], ["stagger-wave", "Stagger wave"],
];

/** The command palette's entries (⌘K); the page adds its own sections. */
export type Cmd = { group: string; label: string; icon?: string; hint?: string; href?: string; copy?: string; event?: string };
const PAGES: [string, string, string][] = [["Home", "/", "house"], ["What you can make", GALLERY, "squares-four"], ["Docs", "/docs/", "book-open"]];
export const cmds = (sections: [string, string, string][], extra: Cmd[] = []): Cmd[] => [
  ...PAGES.map(([label, href, icon]) => ({ group: "Pages", label, href, icon })),
  ...sections.map(([label, href, icon]) => ({ group: "On this page", label, href, icon })),
  { group: "Commands", label: "Copy: render the first example", copy: "nakkash render examples/advanced/kinetic-type.json --out kinetic-type.mp4", icon: "terminal-window", hint: "nakkash render" },
  { group: "Commands", label: "Copy: check a scene", copy: "nakkash check examples/advanced/kinetic-type.json", icon: "list-checks", hint: "nakkash check" },
  { group: "Commands", label: "Copy: run from the repository", copy: "cargo run -q -p nakkash-cli -- render examples/advanced/kinetic-type.json", icon: "code", hint: "cargo run" },
  ...extra,
];

/** What the detail view and the palette need to know about each scene. */
export const filmsData = () => SCENES.map(({ id, title, path, size, dur, blurb }) => ({ id, title, path, size, dur, blurb }));
