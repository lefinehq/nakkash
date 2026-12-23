/**
 * Markdown to HTML, at build time: headings get the anchors the
 * repository's own links use, code is highlighted, tables scroll on small
 * screens. Links are resolved by the caller (`docs.ts`), between parsing
 * and rendering, once every page's anchors are known.
 */
import MarkdownIt, { type MarkdownIt as Markdown, type Token } from "markdown-it";
import GithubSlugger from "github-slugger";
import { createHighlighter, type Highlighter, type ThemeRegistration } from "shiki";
import { formatCode, type Formatted } from "./format";

const LANGS = ["json", "rust", "sh", "toml", "ts", "yaml", "diff"] as const;
const ALIASES: Record<string, string> = {
  bash: "sh",
  shell: "sh",
  console: "sh",
  jsonc: "json",
  rs: "rust",
};

let highlighter: Highlighter | undefined;

/**
 * The docs' syntax colours, at build time (no highlighting script in the page): a TextMate theme whose "colours" are
 * the names of the site's code tokens (`--c-*`, styles/tokens.css). `tokenLines` turns each into a class (`c-cmd`),
 * so the page carries classes, not colours, and the palette lives in one place. Shell: the command, its options, its
 * arguments (paths apart, below), quoted strings, operators, variables, comments. JSON: keys, strings, numbers and
 * literals, punctuation. Rust: keywords, functions and macros, types, numbers, strings, comments, punctuation.
 */
const THEME: ThemeRegistration = {
  name: "nakkash",
  type: "dark",
  colors: { "editor.foreground": "var(--c-ink)", "editor.background": "var(--c-bg)" },
  tokenColors: [
    { settings: { foreground: "var(--c-ink)" } },
    { scope: ["punctuation", "meta.brace", "meta.attribute"], settings: { foreground: "var(--c-punct)" } },
    { scope: ["comment", "punctuation.definition.comment"], settings: { foreground: "var(--c-cmt)" } },
    { scope: ["entity.name.command", "entity.name.function.call.shell", "support.function.builtin.shell"], settings: { foreground: "var(--c-cmd)" } },
    { scope: ["constant.other.option"], settings: { foreground: "var(--c-flag)" } },
    { scope: ["string.unquoted"], settings: { foreground: "var(--c-arg)" } },
    { scope: ["string.quoted", "punctuation.definition.string"], settings: { foreground: "var(--c-str)" } },
    { scope: ["support.type.property-name", "punctuation.support.type.property-name"], settings: { foreground: "var(--c-key)" } },
    { scope: ["constant.numeric", "constant.language", "constant.character"], settings: { foreground: "var(--c-num)" } },
    { scope: ["keyword.operator"], settings: { foreground: "var(--c-op)" } },
    { scope: ["variable.other.assignment", "variable.other.normal", "variable.parameter"], settings: { foreground: "var(--c-var)" } },
    { scope: ["keyword", "storage", "keyword.other", "keyword.declaration", "keyword.control"], settings: { foreground: "var(--c-kw)" } },
    { scope: ["entity.name.function", "support.function"], settings: { foreground: "var(--c-fn)" } },
    { scope: ["entity.name.type", "support.type", "entity.name.namespace"], settings: { foreground: "var(--c-type)" } },
    { scope: ["markup.inserted"], settings: { foreground: "var(--c-str)" } },
    { scope: ["markup.deleted"], settings: { foreground: "var(--c-err)" } },
  ],
};

/** The highlighter, created once per build. */
export async function prepareHighlighter(): Promise<void> {
  highlighter ??= await createHighlighter({
    themes: [THEME],
    langs: [...LANGS],
  });
}

/**
 * Highlighted lines: each line's tokens as spans with their colour's class (`var(--c-cmd)` becomes `c-cmd`; the base
 * colour gets no span). A shell argument that names a path or a file (a `/` or a `.ext` in it) is `c-path`.
 */
function tokenLines(text: string, lang: string): string[] {
  return highlighter!.codeToTokensBase(text, { lang: lang as never, theme: THEME }).map((line) =>
    line
      .map((t) => {
        let c = t.color?.match(/--c-([\w-]+)/)?.[1] ?? "ink";
        if (c === "arg" && /[/]|\.\w+$/.test(t.content)) c = "path";
        const body = escapeHtml(t.content);
        return c === "ink" ? body : `<span class="c-${c}">${body}</span>`;
      })
      .join(""),
  );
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

/** A line that runs one of the project's commands, after any `NAME=value` assignments. */
const COMMAND = /^(?:[A-Z_][A-Z0-9_]*=\S+\s+)*(?:nakkash|nakkash-eval|motion|cargo|git|ffmpeg|pnpm|npm|curl)(?:\s|$)/;

/**
 * How each line of a terminal session reads, for the docs' terminals (presentation only: the text is
 * untouched, a class per line says what it is). A shell fence is all commands: each line is a command (`cmd`), the
 * line after one ending in a backslash continues it (`cont`), `#` starts a comment (`cmt`). A plain fence is a session
 * when a line starts with the prompt the author typed (`$ `): those lines are commands (`own`: the `$` is theirs), the
 * rest output (`out`); or when its first line runs a project command (`COMMAND`): lines that run one are commands,
 * the rest output. Anything else is not a session (`null`).
 */
export function sessionLines(text: string, lang: string): string[] | null {
  const name = ALIASES[lang] ?? lang;
  const lines = text.split("\n");
  const shell = name === "sh";
  const plain = name === "text" || name === "";
  // a plain fence is a session when the author typed a prompt, or when its first line runs one of the project's
  // commands (`nakkash check …`, `cargo build …`, `git …`); then lines that start with a command are commands
  const runs = (l: string) => COMMAND.test(l);
  const prompted = plain && lines.some((l) => l.startsWith("$ "));
  const bare = plain && !prompted && runs(lines[0]);
  if (!shell && !prompted && !bare) return null;
  let cont = false;
  return lines.map((l) => {
    let kind: string;
    if (!l.trim()) kind = "blank";
    else if (cont) kind = "cont";
    else if (shell) kind = l.trimStart().startsWith("#") ? "cmt" : "cmd";
    else if (prompted) kind = l.startsWith("$ ") ? "cmd own" : "out";
    else kind = runs(l) ? "cmd" : "out";
    cont = (kind === "cmd" || kind === "cmd own" || kind === "cont") && /\\\s*$/.test(l);
    return kind;
  });
}

/** Highlighted code, one `.line` span per line, marked lines `.hl`, session lines classed by `sessionLines`. */
export function highlight(code: string, lang: string, marked = new Set<number>()): string {
  const name = ALIASES[lang] ?? lang;
  const text = code.replace(/\n$/, "");
  const kinds = sessionLines(text, lang);
  const lines = text.split("\n");
  // what to tokenize with: the fence's language; an unnamed fence that opens like JSON is JSON
  const grammar = (LANGS as readonly string[]).includes(name) ? name : name === "" && /^\s*[[{]/.test(text) ? "json" : null;
  let bodies: string[];
  if (!highlighter) bodies = lines.map(escapeHtml);
  else if (kinds && grammar !== "sh") {
    // a plain fence read as a session: its commands are shell, its output stays as written
    bodies = lines.map((l, i) => {
      const k = kinds[i];
      if (k === "cmd own") return `<span class="pr">$ </span>${tokenLines(l.slice(2), "sh")[0] ?? ""}`;
      if (k === "cmd" || k === "cont") return tokenLines(l, "sh")[0] ?? "";
      return escapeHtml(l);
    });
  } else if (grammar) bodies = tokenLines(text, grammar);
  else bodies = lines.map(escapeHtml);
  const html = lines
    .map((_, i) => {
      const cls = ["line", ...(marked.has(i + 1) ? ["hl"] : []), ...(kinds ? kinds[i].split(" ").map((k) => `ln-${k}`) : [])].join(" ");
      return `<span class="${cls}">${bodies[i] ?? ""}</span>`;
    })
    .join("\n");
  // the last line's width in characters, prompt included: the copy button sits on that row when the line clears it,
  // and below it when it doesn't (docs.css, `.code pre`'s margin)
  const k = kinds?.[lines.length - 1] ?? "";
  const last = lines[lines.length - 1].replace(/\t/g, "        ").length + (/\bcmd\b/.test(k) && !/\bown\b/.test(k) ? 2 : 0) + (/\bcont\b/.test(k) ? 2 : 0);
  return `<pre class="shiki${grammar ? "" : " plain"}" style="--last:${last}"><code>${html}</code></pre>`;
}

const COPY =
  '<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" aria-hidden="true"><rect x="5" y="5" width="8.5" height="8.5" rx="1.5"/><path d="M10.5 3.5v-.5A1.5 1.5 0 0 0 9 1.5H3A1.5 1.5 0 0 0 1.5 3v6A1.5 1.5 0 0 0 3 10.5h.5"/></svg>';
const copyButton = `<button type="button" class="code-copy" data-copy aria-label="Copy the code">${COPY}</button>`;

/**
 * A code block is a terminal (voidzero.dev's project terminals, picked 2026-12-20): `.code-term` is the terminal
 * itself; `.code-bg` is the colour panel a session stands on, its light painted into it later by behaviour/docs.ts
 * (absolutely placed, so nothing moves). A block that is not a session shows the terminal alone.
 */
const BG = '<span class="code-bg" aria-hidden="true"></span>';

/** What the formatter did to a block, on the block (`data-formatted`, or why not: `data-unformatted`). */
const formatAttr = (x: Formatted) =>
  x.did ? ` data-formatted="${x.did}"` : x.skipped ? ` data-unformatted="${escapeHtml(x.skipped)}"` : "";

/** A code block: a header with its file name or language and a copy button. Formatted first (`format.ts`). */
export function codeBlock(raw: string, info: string): string {
  const f = fenceInfo(info);
  const name = ALIASES[f.lang] ?? f.lang;
  const fmt = formatCode(raw, name, f.lines.size > 0);
  const code = fmt.code;
  const label = f.title ?? LABELS[name] ?? name.toUpperCase();
  const kind = f.title ? "file" : name === "sh" ? "terminal" : name === "text" ? "output" : "code";
  const session = sessionLines(code.replace(/\n$/, ""), f.lang) ? " data-session" : "";
  return `<figure class="code code-${kind}" data-lang="${escapeHtml(name)}"${session}${formatAttr(fmt)}>${BG}<div class="code-term term"><figcaption><span class="code-label">${escapeHtml(label)}</span>${copyButton}</figcaption>${highlight(code, f.lang, f.lines)}</div></figure>`;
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
      const fmt = formatCode(x.code, ALIASES[f.lang] ?? f.lang, f.lines.size > 0);
      return `<div class="code-panel" role="tabpanel" id="panel-${g}-${i}" aria-labelledby="tab-${g}-${i}"${i ? " hidden" : ""}${formatAttr(fmt)}>${highlight(fmt.code, f.lang, f.lines)}</div>`;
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

/**
 * Inline code. Short spans stay on one line; a span longer than LONG may wrap (`code.long`, docs.css): at its spaces,
 * and inside a long token at the points a reader expects, after a slash, a comma or `::`, before a dot or a bracket
 * (`<wbr>`), so a path or a command never runs out of its paragraph.
 */
const LONG = 28;
const AFTER = /(::|[/\\,;=&|_])(?=\S)/g;
const BEFORE = /(?<=[^\s\0])(?=[.([{])/g;
md.renderer.rules.code_inline = (tokens, idx) => {
  const t = tokens[idx].content;
  if (t.length <= LONG) return `<code>${escapeHtml(t)}</code>`;
  const html = t
    .split(/(\s+)/)
    .map((w) => (w.length > 12 ? w.replace(AFTER, "$1\0").replace(BEFORE, "\0") : w).split("\0").map(escapeHtml).join("<wbr>"))
    .join("");
  return `<code class="long">${html}</code>`;
};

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
