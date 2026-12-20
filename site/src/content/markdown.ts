/**
 * Markdown to HTML, at build time: headings get the anchors the
 * repository's own links use, code is highlighted, tables scroll on small
 * screens. Links are resolved by the caller (`docs.ts`), between parsing
 * and rendering, once every page's anchors are known.
 */
import MarkdownIt, { type MarkdownIt as Markdown, type Token } from "markdown-it";
import GithubSlugger from "github-slugger";
import { createHighlighter, type Highlighter } from "shiki";

const LANGS = ["json", "rust", "sh", "toml", "ts", "yaml", "diff"] as const;
const ALIASES: Record<string, string> = {
  bash: "sh",
  shell: "sh",
  console: "sh",
  jsonc: "json",
  rs: "rust",
};

let highlighter: Highlighter | undefined;

/** The highlighter, created once per build. */
export async function prepareHighlighter(): Promise<void> {
  highlighter ??= await createHighlighter({
    themes: ["github-light", "github-dark"],
    langs: [...LANGS],
  });
}

function escapeHtml(text: string): string {
  return text
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

/** What a code block's header says when the fence names no title. */
const LABELS: Record<string, string> = {
  sh: "Terminal",
  json: "JSON",
  rust: "Rust",
  toml: "TOML",
  ts: "TypeScript",
  yaml: "YAML",
  diff: "Diff",
  text: "Output",
  "": "Text",
};

/**
 * A fence's info string: the language, then optional `title="…"`,
 * `tab="…"` and line ranges to highlight, `{1,3-4}`. GitHub reads only
 * the language, so the repository's Markdown stays plain there.
 */
export function fenceInfo(info: string) {
  const lang = info.trim().split(/\s+/)[0] ?? "";
  const title = info.match(/title="([^"]+)"/)?.[1];
  const tab = info.match(/tab="([^"]+)"/)?.[1];
  const lines = new Set<number>();
  for (const part of info.match(/\{([\d,\s-]+)\}/)?.[1].split(",") ?? []) {
    const [a, b] = part.split("-").map((x) => Number(x.trim()));
    for (let i = a; i <= (b || a); i++) lines.add(i);
  }
  return { lang, title, tab, lines };
}

/**
 * How each line of a terminal session reads, for the docs' terminal treatment (presentation only: the text is
 * untouched, a class per line says what it is). A shell fence is all commands: each line is a command (`cmd`), the
 * line after one ending in a backslash continues it (`cont`), `#` starts a comment (`cmt`). A plain fence is a session only
 * when a line starts with the prompt the author typed (`$ `): those lines are commands (`own`: the `$` is theirs),
 * the rest output (`out`). Anything else is not a session (`null`).
 */
export function sessionLines(text: string, lang: string): string[] | null {
  const name = ALIASES[lang] ?? lang;
  const lines = text.split("\n");
  const shell = name === "sh";
  if (!shell && !((name === "text" || name === "") && lines.some((l) => l.startsWith("$ ")))) return null;
  let cont = false;
  return lines.map((l) => {
    let kind: string;
    if (!l.trim()) kind = "blank";
    else if (cont) kind = "cont";
    else if (shell) kind = l.trimStart().startsWith("#") ? "cmt" : "cmd";
    else kind = l.startsWith("$ ") ? "cmd own" : "out";
    cont = (kind === "cmd" || kind === "cmd own" || kind === "cont") && /\\\s*$/.test(l);
    return kind;
  });
}

/** Highlighted code, one `.line` span per line, marked lines `.hl`, session lines classed by `sessionLines`. */
export function highlight(code: string, lang: string, marked = new Set<number>()): string {
  const name = ALIASES[lang] ?? lang;
  const known = (LANGS as readonly string[]).includes(name);
  const text = code.replace(/\n$/, "");
  const kinds = sessionLines(text, lang);
  const ln = (i: number) => (kinds ? kinds[i].split(" ").map((k) => `ln-${k}`) : []);
  if (highlighter && known) {
    return highlighter.codeToHtml(text, {
      lang: name,
      themes: { light: "github-light", dark: "github-dark" },
      defaultColor: false,
      transformers: [
        {
          line(node, line) {
            if (marked.has(line)) this.addClassToHast(node, "hl");
            for (const c of ln(line - 1)) this.addClassToHast(node, c);
          },
        },
      ],
    });
  }
  const lines = text
    .split("\n")
    .map((l, i) => {
      const cls = ["line", ...(marked.has(i + 1) ? ["hl"] : []), ...ln(i)].join(" ");
      // the author's own prompt gets its own span, so a terminal can colour it; the line's text stays the same
      const body = kinds?.[i] === "cmd own" ? `<span class="pr">$ </span>${escapeHtml(l.slice(2))}` : escapeHtml(l);
      return `<span class="${cls}">${body}</span>`;
    })
    .join("\n");
  return `<pre class="shiki plain"><code>${lines}</code></pre>`;
}

const COPY =
  '<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" aria-hidden="true"><rect x="5" y="5" width="8.5" height="8.5" rx="1.5"/><path d="M10.5 3.5v-.5A1.5 1.5 0 0 0 9 1.5H3A1.5 1.5 0 0 0 1.5 3v6A1.5 1.5 0 0 0 3 10.5h.5"/></svg>';
// the word beside the icon shows only in the docs trial's takes that carry it (?dx=1, styles/docs-dx.css)
const copyButton = `<button type="button" class="code-copy" data-copy aria-label="Copy the code">${COPY}<span class="code-copy-t">Copy</span></button>`;

/**
 * The docs trial's (?dx) frame around a terminal: `.code-bg` is the colour panel a take may set the terminal on
 * (its light is painted into it later, absolutely placed, so nothing moves), `.code-term` the terminal itself. With
 * no trial both lay out as nothing (`display: none` and `display: contents`, styles/docs.css), so the block is as it was.
 */
const BG = '<span class="code-bg" aria-hidden="true"></span>';

/** A code block: a header with its file name or language and a copy button. */
export function codeBlock(code: string, info: string): string {
  const f = fenceInfo(info);
  const name = ALIASES[f.lang] ?? f.lang;
  const label = f.title ?? LABELS[name] ?? name.toUpperCase();
  const kind = f.title ? "file" : name === "sh" ? "terminal" : name === "text" ? "output" : "code";
  const session = sessionLines(code.replace(/\n$/, ""), f.lang) ? " data-session" : "";
  return `<figure class="code code-${kind}" data-lang="${escapeHtml(name)}"${session}>${BG}<div class="code-term term"><figcaption><span class="code-label">${escapeHtml(label)}</span>${copyButton}</figcaption>${highlight(code, f.lang, f.lines)}</div></figure>`;
}

let tabGroup = 0;

/** Adjacent fences that each name a `tab` become one block with tabs. */
export function tabbedBlock(fences: { code: string; info: string }[]): string {
  const g = ++tabGroup;
  const tabs = fences.map((x) => fenceInfo(x.info).tab!);
  const slug = (t: string) => t.toLowerCase().replace(/[^a-z0-9]+/g, "-");
  const head = tabs
    .map((t, i) => `<button type="button" role="tab" id="tab-${g}-${i}" data-tab="${escapeHtml(slug(t))}" aria-controls="panel-${g}-${i}" aria-selected="${i === 0}" tabindex="${i === 0 ? 0 : -1}">${escapeHtml(t)}</button>`)
    .join("");
  const panels = fences
    .map((x, i) => {
      const f = fenceInfo(x.info);
      return `<div class="code-panel" role="tabpanel" id="panel-${g}-${i}" aria-labelledby="tab-${g}-${i}"${i ? " hidden" : ""}>${highlight(x.code, f.lang, f.lines)}</div>`;
    })
    .join("");
  const session = fences.every((x) => sessionLines(x.code.replace(/\n$/, ""), fenceInfo(x.info).lang)) ? " data-session" : "";
  return `<figure class="code code-tabs" data-tabs${session}>${BG}<div class="code-term term"><figcaption><span role="tablist" class="code-tablist">${head}</span>${copyButton}</figcaption>${panels}</div></figure>`;
}

export const md: Markdown = new MarkdownIt({
  html: true,
  linkify: false,
  typographer: false,
});

md.renderer.rules.fence = (tokens, idx) => {
  const t = tokens[idx];
  const tabbed = (k: number) => tokens[k]?.type === "fence" && /tab="/.test(tokens[k].info);
  if (!tabbed(idx)) return codeBlock(t.content, t.info);
  if (tabbed(idx - 1)) return "";
  const group = [];
  for (let k = idx; tabbed(k); k++) group.push({ code: tokens[k].content, info: tokens[k].info });
  return tabbedBlock(group);
};

// GitHub's alerts (`> [!NOTE]`) become callouts.
const ALERTS: Record<string, string> = { NOTE: "Note", TIP: "Tip", IMPORTANT: "Important", WARNING: "Warning", CAUTION: "Caution" };
md.core.ruler.after("block", "alerts", (state) => {
  const tokens = state.tokens;
  for (let i = 0; i < tokens.length; i++) {
    if (tokens[i].type !== "blockquote_open") continue;
    const inline = tokens[i + 2];
    const m = inline?.type === "inline" ? inline.content.match(/^\[!(NOTE|TIP|IMPORTANT|WARNING|CAUTION)\]\s*/) : null;
    if (!m) continue;
    tokens[i].attrSet("class", `callout callout-${m[1].toLowerCase()}`);
    tokens[i].attrSet("data-label", ALERTS[m[1]]);
    inline.content = inline.content.slice(m[0].length);
  }
});

md.renderer.rules.table_open = () => '<div class="table-wrap"><table>\n';
md.renderer.rules.table_close = () => "</table></div>\n";
// A link to the heading itself, after its text; the title (h1) has none.
md.renderer.rules.heading_close = (tokens, idx) => {
  const id = tokens[idx - 2]?.attrGet("id");
  const tag = tokens[idx].tag;
  const anchor =
    id && tag !== "h1"
      ? `<a class="anchor" href="#${id}" aria-label="Link to this section"></a>`
      : "";
  return `${anchor}</${tag}>\n`;
};

/** The plain text of an inline token: what a slug and a title are made of. */
export function inlineText(token: Token | undefined): string {
  if (!token?.children) return token?.content ?? "";
  return token.children
    .filter((c: Token) => c.type === "text" || c.type === "code_inline")
    .map((c: Token) => c.content)
    .join("");
}

export type Heading = { level: number; id: string; text: string };

/**
 * Gives every heading the id GitHub would give it, so links written for the
 * repository (`decisions/D018-naming-rule.md`) land on the site too.
 */
export function anchorHeadings(tokens: Token[]): Heading[] {
  const slugger = new GithubSlugger();
  const headings: Heading[] = [];
  for (let i = 0; i < tokens.length; i++) {
    const token = tokens[i];
    if (token.type !== "heading_open") continue;
    const inline = tokens[i + 1];
    const text = inlineText(inline);
    const id = slugger.slug(text);
    token.attrSet("id", id);
    headings.push({ level: Number(token.tag.slice(1)), id, text });
  }
  return headings;
}

/** Every link and image token, at any depth, with the attribute it targets. */
export function* linkTargets(
  tokens: Token[],
): Generator<{ token: Token; attr: "href" | "src" }> {
  for (const token of tokens) {
    if (token.type === "link_open") yield { token, attr: "href" };
    if (token.type === "image") yield { token, attr: "src" };
    if (token.children) yield* linkTargets(token.children);
  }
}
