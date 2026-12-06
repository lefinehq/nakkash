/**
 * The documents: every Markdown file under `docs/` and the example READMEs,
 * read from the repository at build time and rendered once. There is no
 * copy: the site is the repository's own files.
 *
 * Every relative link and image is resolved here. A link to a published
 * document becomes its route, with its anchor checked against that page's
 * headings; `docs/media` becomes `/media/`; any other file in the
 * repository becomes its source link. A link to something that does not
 * exist fails the build, listing every such link at once.
 *
 * A folder of records (`docs/design/decisions/`) is a page per record and
 * a table of them on the page that owns the folder (`records` in
 * `site.config.ts`).
 */
import { readFileSync, readdirSync } from "node:fs";
import { posix } from "node:path";
import GithubSlugger from "github-slugger";
import type { Token } from "markdown-it";
import {
  extraPages,
  indexed,
  records,
  sidebar,
  site,
  type Entry,
} from "../../site.config";
import {
  anchorHeadings,
  inlineText,
  md,
  prepareHighlighter,
  linkTargets,
  type Heading,
} from "./markdown";
import {
  abs,
  editUrl,
  exists,
  folderRoute,
  isDir,
  MEDIA_PREFIX,
  resolveFrom,
  routeOf,
  sourceUrl,
} from "./repo";
import { generatedDocs, generatedPages } from "./generated";

export type Doc = {
  /** The repository path, such as `docs/design/scene-format.md`. */
  path: string;
  route: string;
  title: string;
  /** `Draft`, `Accepted`, `Planned`… from the document's status line. */
  status?: string;
  date?: string;
  description: string;
  toc: Heading[];
  ids: Set<string>;
  html: string;
  editUrl: string;
  sourceUrl: string;
  /** Whether the page goes into the search index. */
  search: boolean;
  /** The indexed folder or folder of records it sits in, if any. */
  folder?: string;
};

export type NavItem = { title: string; route: string; children?: NavItem[] };
export type NavGroup = { title: string; items: NavItem[]; status: boolean };

/** The repository path an entry lists, if it lists a file or folder. */
function entryPath(entry: Entry): string | undefined {
  if (typeof entry === "string") return entry;
  return "path" in entry ? entry.path : undefined;
}

type Parsed = Omit<Doc, "html"> & { tokens: Token[] };

function walk(dir: string): string[] {
  const out: string[] = [];
  for (const entry of readdirSync(abs(dir), { withFileTypes: true })) {
    const path = `${dir}/${entry.name}`;
    if (entry.isDirectory()) out.push(...walk(path));
    else if (entry.name.endsWith(".md")) out.push(path);
  }
  return out.sort();
}

const STATUS = /^Status:\s*([^·]+?)\s*(?:·\s*(.+))?$/;

function folderOf(path: string): string | undefined {
  return Object.keys(indexed).find((f) => path.startsWith(`${f}/`));
}

/** The folder of records a file is a record of, if any. */
function recordsOf(path: string): string | undefined {
  return Object.keys(records).find(
    (f) => path.startsWith(`${f}/`) && !path.slice(f.length + 1).includes("/"),
  );
}

function parse(path: string): Parsed {
  const source = readFileSync(abs(path), "utf8");
  const tokens = md.parse(source, { path });
  const toc = anchorHeadings(tokens);

  let status: string | undefined;
  let date: string | undefined;
  let title = "";
  let description = "";
  const record = recordsOf(path);
  // The status line and the title are shown in the page's header, so they
  // leave the body. A record's title is its first heading, of any level.
  for (let i = 0; i < tokens.length; i++) {
    const t = tokens[i];
    if (t.type === "paragraph_open" && !status && !title) {
      const m = STATUS.exec(tokens[i + 1].content.trim());
      if (m) {
        status = m[1].trim();
        date = m[2]?.trim();
        tokens.splice(i, 3);
        i--;
        continue;
      }
    }
    if (t.type === "heading_open" && (t.tag === "h1" || record) && !title) {
      title = inlineText(tokens[i + 1]);
      tokens.splice(i, 3);
      i--;
      continue;
    }
    if (t.type === "paragraph_open" && title && !description) {
      description = inlineText(tokens[i + 1]).replace(/\s+/g, " ").trim();
    }
  }
  if (!title) throw new Error(`${path}: no title (a first-level heading)`);
  if (description.length > 200) {
    description = `${description.slice(0, 197).replace(/\s+\S*$/, "")}…`;
  }
  const folder = folderOf(path) ?? record;
  // A record's title heading left the body with its anchor.
  const body = record ? toc.slice(1) : toc;
  return {
    path,
    route: routeOf(path),
    title,
    status,
    date,
    description,
    toc: body.filter((h) => h.level === 2 || h.level === 3),
    ids: new Set(body.map((h) => h.id)),
    editUrl: editUrl(path),
    sourceUrl: sourceUrl(path),
    search: folder && !record ? indexed[folder].search : true,
    folder,
    tokens,
  };
}

type Store = {
  docs: Map<string, Doc>;
  byRoute: Map<string, Doc>;
  nav: NavGroup[];
  order: NavItem[];
};

let store: Promise<Store> | undefined;

/** Every document, rendered; read once per build. */
export function loadDocs(): Promise<Store> {
  store ??= build();
  return store;
}

async function build(): Promise<Store> {
  await prepareHighlighter();
  const paths = [...walk("docs"), ...extraPages];
  const parsed = new Map(paths.map((p) => [p, parse(p)]));

  // Each document is in the sidebar or in an indexed folder.
  const listed = new Set(
    sidebar.flatMap((g) => g.entries).map(entryPath).filter((p) => p !== undefined),
  );
  const unplaced = paths.filter((p) => !listed.has(p) && !folderOf(p) && !recordsOf(p));
  const missing = [...listed].filter(
    (p) => !parsed.has(p as string) && !(p as string in indexed),
  );
  const problems: string[] = [
    ...unplaced.map(
      (p) => `${p}: not in the sidebar of site/site.config.ts, nor in an indexed folder`,
    ),
    ...missing.map((p) => `site/site.config.ts: ${p} does not exist`),
  ];

  const generated = generatedPages();
  problems.push(...listRecords(parsed));

  const docs = new Map<string, Doc>();
  for (const doc of parsed.values()) {
    for (const { token, attr } of linkTargets(doc.tokens)) {
      const target = String(token.attrGet(attr) ?? "");
      const resolved = resolveLink(doc.path, target, parsed);
      if ("error" in resolved) problems.push(`${doc.path}: ${resolved.error}`);
      else token.attrSet(attr, resolved.url);
      if (attr === "href" && /^https?:/.test(resolved.url ?? "")) {
        token.attrSet("rel", "noopener");
      }
      if (attr === "src") token.attrSet("loading", "lazy");
    }
    const { tokens, ...rest } = doc;
    docs.set(doc.path, {
      ...rest,
      html: md.renderer.render(tokens, md.options, { path: doc.path }),
    });
  }
  if (problems.length > 0) {
    throw new Error(
      `The documentation has ${problems.length} problem(s):\n  ${problems.join("\n  ")}`,
    );
  }

  const pages = [
    ...docs.values(),
    ...generatedDocs(),
    ...Object.keys(indexed).map((folder) => folderPage(folder, docs)),
  ];
  const byRoute = new Map(pages.map((d) => [d.route, d]));
  const nav = sidebar.map((group) => ({
    title: group.title,
    items: group.entries.map((e) => navItem(e, docs, generated)),
    status: group.status ?? false,
  }));
  const order = nav.flatMap((g) => g.items);
  return { docs, byRoute, nav, order };
}

function navItem(
  entry: Entry,
  docs: Map<string, Doc>,
  generated: { key: string; route: string }[],
): NavItem {
  if (typeof entry !== "string" && "generated" in entry) {
    const g = generated.find((x) => x.key === entry.generated)!;
    return { title: entry.title, route: g.route };
  }
  if (typeof entry !== "string") {
    return { title: entry.title, route: docs.get(entry.path)!.route };
  }
  if (entry in indexed) {
    return { title: indexed[entry].title, route: folderRoute(entry) };
  }
  const doc = docs.get(entry)!;
  return { title: doc.title, route: doc.route };
}

type Resolved = { url: string } | { error: string; url?: undefined };

function resolveLink(
  from: string,
  target: string,
  parsed: Map<string, Parsed>,
): Resolved {
  if (/^[a-z][a-z0-9+.-]*:/i.test(target) || target.startsWith("//")) {
    return { url: target };
  }
  const [pathPart, hash] = splitHash(target);
  if (pathPart === "") {
    const self = parsed.get(from)!;
    if (hash && !self.ids.has(hash)) {
      return { error: `link to #${hash}: no such heading on this page` };
    }
    return { url: target };
  }
  if (pathPart.startsWith("/")) {
    return { error: `link to ${target}: use a path relative to the file` };
  }
  let path = decodeURI(resolveFrom(from, pathPart));
  if (path.startsWith("..")) {
    return { error: `link to ${target}: outside the repository` };
  }
  const suffix = hash ? `#${hash}` : "";

  // A folder with a published README is that page.
  if (isDir(path) && parsed.has(posix.join(path, "README.md"))) {
    path = posix.join(path, "README.md");
  }
  const doc = parsed.get(path);
  if (doc) {
    if (hash && !doc.ids.has(hash)) {
      return { error: `link to ${target}: ${path} has no heading #${hash}` };
    }
    return { url: doc.route + suffix };
  }
  const owner = records[path.replace(/\/$/, "")]?.owner;
  if (owner && parsed.has(owner)) return { url: parsed.get(owner)!.route + suffix };
  if (path.replace(/\/$/, "") in indexed) {
    return { url: folderRoute(path.replace(/\/$/, "")) + suffix };
  }
  if (path.startsWith("docs/media/")) {
    if (!exists(path)) return { error: `link to ${target}: no such file` };
    return { url: MEDIA_PREFIX + path.slice("docs/media/".length) };
  }
  if (exists(path)) return { url: sourceUrl(path) + suffix };
  return { error: `link to ${target}: ${path} does not exist` };
}

function splitHash(target: string): [string, string | undefined] {
  const i = target.indexOf("#");
  return i < 0 ? [target, undefined] : [target.slice(0, i), target.slice(i + 1)];
}

const escape = (s: string) =>
  s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");

/** The generated index of an indexed folder: its documents, newest first. */
function folderPage(folder: string, docs: Map<string, Doc>): Doc {
  const { title, lead } = indexed[folder];
  const rows = folderDocs(docs, folder)
    .map((d) => {
      const date = /\d{4}-\d{2}-\d{2}/.exec(posix.basename(d.path))?.[0] ?? d.date ?? "";
      return `<tr><td class="nowrap">${escape(date)}</td><td><a href="${d.route}">${escape(d.title)}</a></td><td>${escape(d.status ?? "")}</td></tr>`;
    })
    .join("");
  return {
    path: folder,
    route: folderRoute(folder),
    title,
    description: lead,
    toc: [],
    ids: new Set(),
    html: `<p>${escape(lead)}</p><div class="table-wrap"><table><thead><tr><th>Date</th><th>Document</th><th>Status</th></tr></thead><tbody>${rows}</tbody></table></div>`,
    editUrl: sourceUrl(folder),
    sourceUrl: sourceUrl(folder),
    search: false,
  };
}

/**
 * Puts the table of each folder of records on its owner's page, where the
 * marker line is, and gives the owner the records' old anchors. Returns
 * the problems: an owner that is missing or lacks the marker.
 */
function listRecords(parsed: Map<string, Parsed>): string[] {
  const problems: string[] = [];
  for (const [folder, { owner, marker }] of Object.entries(records)) {
    const page = parsed.get(owner);
    const at = page?.tokens.findIndex(
      (t) => t.type === "html_block" && t.content.trim() === marker,
    );
    if (!page || at === undefined || at < 0) {
      problems.push(`${owner}: owns ${folder} but has no line \`${marker}\``);
      continue;
    }
    const rows = [...parsed.values()]
      .filter((d) => recordsOf(d.path) === folder)
      .map((d) => {
        const m = /^D(\d+)\.\s*(.*)$/.exec(d.title);
        return { doc: d, number: m ? Number(m[1]) : Infinity, title: m ? m[2] : d.title };
      })
      .sort((a, b) => a.number - b.number || a.doc.path.localeCompare(b.doc.path))
      .map(({ doc, number, title }) => {
        // The anchor the record had on the one page all records shared.
        const id = new GithubSlugger().slug(doc.title);
        page.ids.add(id);
        const label = Number.isFinite(number) ? `D${number}` : "";
        return `<tr id="${escape(id)}"><td class="nowrap"><a href="${doc.route}">${label}</a></td><td><a href="${doc.route}">${escape(title)}</a></td></tr>`;
      })
      .join("");
    page.tokens[at].content = `<div class="table-wrap"><table><thead><tr><th>Number</th><th>Decision</th></tr></thead><tbody>${rows}</tbody></table></div>\n`;
  }
  return problems;
}

/** The page before and after `route` in sidebar order. */
export function neighbours(
  order: NavItem[],
  route: string,
): { prev?: NavItem; next?: NavItem } {
  const i = order.findIndex((item) => item.route === route);
  if (i < 0) return {};
  return { prev: order[i - 1], next: order[i + 1] };
}

/** The documents of an indexed folder, newest first. */
export function folderDocs(docs: Map<string, Doc>, folder: string): Doc[] {
  return [...docs.values()]
    .filter((d) => d.folder === folder)
    .sort((a, b) => posix.basename(b.path).localeCompare(posix.basename(a.path)));
}

export { site };
