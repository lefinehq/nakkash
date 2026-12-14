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

/** A code block as HTML, highlighted when its language is known. */
export function highlight(code: string, lang: string): string {
  const name = ALIASES[lang] ?? lang;
  const known = (LANGS as readonly string[]).includes(name);
  if (highlighter && known) {
    return highlighter.codeToHtml(code.replace(/\n$/, ""), {
      lang: name,
      themes: { light: "github-light", dark: "github-dark" },
      defaultColor: false,
    });
  }
  return `<pre class="shiki plain"><code>${escapeHtml(code.replace(/\n$/, ""))}</code></pre>`;
}

export const md: Markdown = new MarkdownIt({
  html: true,
  linkify: false,
  typographer: false,
  highlight: (code, lang) => highlight(code, lang.trim().split(/\s+/)[0] ?? ""),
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
