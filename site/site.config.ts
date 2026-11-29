/**
 * The one configuration of the documentation site: where it is served,
 * where the repository lives, and the sidebar.
 *
 * The sidebar lists pages by their repository path. A page's title comes
 * from its own first heading, so renaming a document renames its entry.
 * Every Markdown file under `docs/` must be listed here or sit under one of
 * the `indexed` folders, which get a generated index page instead of one
 * entry per file; the build fails on a document that is neither, so a new
 * document cannot go missing from the site.
 *
 * Entries that are not Markdown files are pages the site generates from
 * code: `cli` from the command tree, `scene-catalogue` from the scene
 * format's tables (see `src/content/generated.ts`).
 */

export const site = {
  name: "nakkash",
  tagline:
    "An open-source, AI-native engine for programmable motion graphics and video.",
  /** Scheme and host only; the canonical links and the sitemap use it. */
  origin: process.env.SITE_ORIGIN ?? "https://nakkash.pages.dev",
  repo: "https://github.com/lefinehq/nakkash",
  /** The branch the site is built from, and the one source links point at. */
  branch: "development",
};

/** A generated page, keyed by its route under `/docs/`. */
export type Generated = { generated: "cli" | "scene-catalogue"; title: string };

/** A sidebar entry: a repository path to a Markdown file, or a generated page. */
export type Entry = string | Generated;

export type Group = {
  title: string;
  entries: Entry[];
};

export const sidebar: Group[] = [
  {
    title: "Guide",
    entries: [
      "docs/README.md",
      "docs/guide/install.md",
      "docs/guide/first-render.md",
      "docs/guide/getting-started.md",
      "docs/guide/from-scratch.md",
      "docs/guide/fill-a-template.md",
      "docs/guide/gallery.md",
      "examples/README.md",
      "examples/advanced/README.md",
      "examples/showcase/README.md",
      "docs/guide/faq.md",
      "docs/guide/troubleshooting.md",
    ],
  },
  {
    title: "Reference",
    entries: [
      { generated: "cli", title: "Command line" },
      "docs/design/scene-format.md",
      { generated: "scene-catalogue", title: "Scene catalogue" },
      "docs/compatibility.md",
      "docs/glossary.md",
    ],
  },
  {
    title: "Design",
    entries: [
      "docs/design/overview.md",
      "docs/design/scope.md",
      "docs/design/edits-and-checks.md",
      "docs/design/rendering.md",
      "docs/design/features.md",
      "docs/design/variants.md",
      "docs/design/quality.md",
      "docs/design/roadmap.md",
      "docs/design/decisions.md",
      "docs/design/aep-import.md",
      "docs/design/aep-evidence.md",
    ],
  },
  {
    title: "Plans",
    entries: ["docs/research", "docs/plans"],
  },
];

/**
 * Folders whose documents are listed on a generated index page (the
 * folder's own route) instead of in the sidebar. `search: false` keeps a
 * folder's pages out of the search index.
 */
export const indexed: Record<
  string,
  { title: string; lead: string; search: boolean }
> = {
  "docs/research": {
    title: "Research",
    lead: "Dated research notes: the measurements and surveys behind the design. Each keeps the numbers as they were measured on its date.",
    search: true,
  },
  "docs/plans": {
    title: "Plans",
    lead: "Dated implementation plans, one per slice of work, written before the work began. They record how each part was built and why; the design documents and the decisions say how nakkash works now. Plans before 2026-11-17 use the project's earlier name, motion.",
    search: false,
  },
};

/**
 * Repository Markdown that is published as a page besides `docs/`: the
 * example READMEs, which hold the examples' descriptions.
 */
export const extraPages = [
  "examples/README.md",
  "examples/advanced/README.md",
  "examples/showcase/README.md",
];
