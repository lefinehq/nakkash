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

/** The four commands of the loop; each shows the first two lines of its proof. */
const lines = (...ids: string[]) => ids.map((id) => PROOF_LOOP.find((l) => l.id === id)!);
export const LOOP = [
  { title: "Write", icon: "terminal-window", say: "The agent writes a small scene file: canvas, layers, keys.", lines: [{ id: "", kind: "in" as const, value: "$ cp examples/launch.json launch.json" }] },
  { title: "Check", icon: "list-checks", say: "The check measures the scene without drawing it and answers in numbers, with the fix.", lines: lines("loop.check", "loop.check.out") },
  { title: "Edit", icon: "sliders-horizontal", say: "An edit changes one value and is saved only while the scene stays valid.", lines: lines("loop.fix", "loop.fix.out") },
  { title: "Render", icon: "film-strip", say: "Frames are drawn on every core and encoded in order as they are drawn.", lines: lines("loop.render", "loop.render.out") },
];

/** Codecs and imports; an entry with an id holds a digit and is in the ledger. */
export const SPEC = {
  renders: [["codec.h264", "H.264"], ["", "HEVC"], ["", "ProRes"], ["codec.av1", "AV1"], ["", "PNG"]] as [string, string][],
  imports: [".aep", ".mogrt", ".ai", ".pdf", ".eps"],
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
  { group: "Commands", label: "Copy: render the first example", copy: "nakkash render examples/launch.json --out launch.mp4", icon: "terminal-window", hint: "nakkash render" },
  { group: "Commands", label: "Copy: check a scene", copy: "nakkash check examples/launch.json", icon: "list-checks", hint: "nakkash check" },
  { group: "Commands", label: "Copy: run from the repository", copy: "cargo run -q -p nakkash-cli -- render examples/launch.json", icon: "code", hint: "cargo run" },
  ...extra,
];

/** What the detail view and the palette need to know about each scene. */
export const filmsData = () => SCENES.map(({ id, title, path, size, dur, blurb }) => ({ id, title, path, size, dur, blurb }));
