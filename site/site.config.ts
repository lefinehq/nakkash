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
  origin: process.env.SITE_ORIGIN || "https://nakkash.lefine.ai",
  repo: "https://github.com/lefinehq/nakkash",
  /** The branch the site is built from, and the one source links point at. */
  branch: "development",
  /**
   * The share card of every page (Open Graph, the large summary card and the structured data's image): one
   * image for the whole site, which has one dark look. The file is served as made, under `public/media/`, so
   * pages ask for it with its content version (`asset()`): a new card is a new URL. The type and the size are
   * the file's own; `scripts/check-seo.mjs` fails the build when they stop matching it.
   */
  ogImage: {
    path: "/media/og.jpg",
    type: "image/jpeg",
    width: 1200,
    height: 630,
    alt: "\"Write a scene.\" in white over a band of light on a black horizon, with the nakkash wordmark below.",
  },
  author: {
    name: "Lefine",
    url: "https://lefine.ai",
  },
};

/** A generated page, keyed by its route under `/docs/`. */
export type Generated = { generated: "cli" | "scene-catalogue"; title: string };

/**
 * A page listed under its own title, for a document whose first heading
 * reads the same as another entry's.
 */
export type Titled = { path: string; title: string };

/**
 * A sidebar entry: a repository path to a Markdown file, the same with a
 * title of its own, or a generated page.
 */
export type Entry = string | Titled | Generated;

export type Group = {
  title: string;
  entries: Entry[];
  /**
   * Whether the pages show their status line (`Status: Draft · date`).
   * Every document carries one, as the repository's writing rules ask; it
   * matters where a document records a design or a plan, not on the guide
   * and the reference, which say how things are.
   */
  status?: boolean;
};

export const sidebar: Group[] = [
  {
    title: "Guide",
    entries: [
      { path: "docs/README.md", title: "Overview" },
      "docs/guide/install.md",
      "docs/guide/first-render.md",
      "docs/guide/getting-started.md",
      "docs/guide/for-agents.md",
      "docs/guide/from-scratch.md",
      "docs/guide/sdk.md",
      "docs/guide/fill-a-template.md",
      "docs/guide/trace.md",
      "docs/guide/gallery.md",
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
    status: true,
    entries: [
      "docs/design/overview.md",
      "docs/design/scope.md",
      "docs/design/edits-and-checks.md",
      "docs/design/rendering.md",
      "docs/design/features.md",
      "docs/design/illustration-features.md",
      "docs/design/variants.md",
      "docs/design/quality.md",
      "docs/design/roadmap.md",
      "docs/design/decisions.md",
      "docs/design/aep-import.md",
      "docs/design/aep-evidence.md",
      "docs/design/prproj-import.md",
      "docs/design/fcpxml-import.md",
      "docs/design/motn-import.md",
      "docs/design/comp-import.md",
      "docs/design/drp-import.md",
      "docs/design/lottie-import.md",
      "docs/design/draft-export.md",
    ],
  },
  {
    title: "Plans",
    status: true,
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
 * Folders of numbered records, one file per record, that a listed page
 * owns: the decisions are `docs/design/decisions/D073-….md`, owned by
 * `docs/design/decisions.md`. Each record is a page of its own under the
 * owner's route, titled by its first heading (a record keeps the heading
 * it has among the others, `### D73. …`). The owner's page lists the
 * records, numbered, in a table where its `marker` line is; each row
 * carries the anchor the record had when the records were one page
 * (`#d73-the-project-is-named-nakkash`), so old links still land.
 */
export const records: Record<string, { owner: string; marker: string }> = {
  "docs/design/decisions": {
    owner: "docs/design/decisions.md",
    marker: "<!-- decision records -->",
  },
};

/**
 * Repository Markdown that is published as a page besides `docs/`: the
 * example READMEs, which hold the examples' descriptions.
 */
export const extraPages = [
  "examples/showcase/README.md",
];
