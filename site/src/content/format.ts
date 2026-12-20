/**
 * Code blocks are formatted at build time, before they are highlighted (Fatih: "formatter lazım"; the scene
 * examples put each layer on one long line, so their blocks scrolled far sideways).
 *
 * - JSON is parsed and printed again. A value stays on one line when it fits the block's width (`WIDTH` columns,
 *   the docs' body at 1440 px less the terminal's padding, at 14 px JetBrains Mono); otherwise its
 *   members go one per line. Keys keep the order they were written in, and every string and number keeps its exact
 *   text (the parser below never turns a literal into a value), so `1.50` stays `1.50`. The result must parse to
 *   the same value as the source or the source is kept. A fragment of members or of values one after another is
 *   formatted inside the braces or brackets it implies (`formatJson`). A block that does not parse (an illustrative
 *   fragment with `…`, a comment, values with no comma between them), or that highlights lines by number, is left
 *   as written.
 * - Rust, TOML and YAML keep their text; only the indentation is normalised (tabs to four spaces, the common
 *   indent removed).
 * - Shell and plain text are left as written (a long command is split only where its author put a `\`).
 */

/**
 * The columns a line may take: the body is 582 px wide at 1440 (1152 px of column, less the 264 px rail, the 224 px
 * outline and 2 x 40 px of padding), a terminal's lines keep 24 px on each side, and JetBrains Mono at 14 px sets
 * 8.4 px a character: (582 - 48) / 8.4 = 63.6, rounded down, less one for a closing comma.
 */
export const WIDTH = 62;

export type Formatted = { code: string; did?: "json" | "indent"; skipped?: string };

type Node = { t: "obj"; e: [string, Node][] } | { t: "arr"; e: Node[] } | { t: "lit"; raw: string };

/** A strict JSON parser that keeps each literal's text and each object's key order. Throws on anything else. */
function parse(src: string): Node {
  let i = 0;
  const ws = () => {
    while (i < src.length && " \t\n\r".includes(src[i])) i++;
  };
  const fail = (what: string): never => {
    throw new Error(`${what} at ${i}`);
  };
  const str = () => {
    const m = /^"(?:[^"\\\u0000-\u001f]|\\(?:["\\/bfnrt]|u[0-9a-fA-F]{4}))*"/.exec(src.slice(i));
    if (!m) fail("string");
    i += m![0].length;
    return m![0];
  };
  const value = (): Node => {
    ws();
    const c = src[i];
    if (c === "{") {
      i++;
      const e: [string, Node][] = [];
      ws();
      if (src[i] === "}") return i++, { t: "obj", e };
      for (;;) {
        ws();
        const k = str();
        ws();
        if (src[i++] !== ":") fail("colon");
        e.push([k, value()]);
        ws();
        if (src[i] === ",") i++;
        else if (src[i] === "}") return i++, { t: "obj", e };
        else fail("object");
      }
    }
    if (c === "[") {
      i++;
      const e: Node[] = [];
      ws();
      if (src[i] === "]") return i++, { t: "arr", e };
      for (;;) {
        e.push(value());
        ws();
        if (src[i] === ",") i++;
        else if (src[i] === "]") return i++, { t: "arr", e };
        else fail("array");
      }
    }
    if (c === '"') return { t: "lit", raw: str() };
    const m = /^(?:-?(?:0|[1-9]\d*)(?:\.\d+)?(?:[eE][+-]?\d+)?|true|false|null)/.exec(src.slice(i));
    if (!m) fail("value");
    i += m![0].length;
    return { t: "lit", raw: m![0] };
  };
  const v = value();
  ws();
  if (i !== src.length) fail("trailing text");
  return v;
}

/** The value on one line: `{"a": 1, "b": [1, 2]}`. */
function flat(n: Node): string {
  if (n.t === "lit") return n.raw;
  if (n.t === "arr") return `[${n.e.map(flat).join(", ")}]`;
  return `{${n.e.map(([k, v]) => `${k}: ${flat(v)}`).join(", ")}}`;
}

/** The value printed at `indent`, its first line starting after `used` columns. */
function print(n: Node, indent: string, used: number): string {
  const one = flat(n);
  if (n.t === "lit" || used + one.length + 1 <= WIDTH || !n.e.length) return one;
  const inner = indent + "  ";
  if (n.t === "arr") return `[\n${n.e.map((v) => inner + print(v, inner, inner.length)).join(",\n")}\n${indent}]`;
  return `{\n${n.e.map(([k, v]) => `${inner}${k}: ${print(v, inner, inner.length + k.length + 2)}`).join(",\n")}\n${indent}}`;
}

/** The common indentation removed and tabs made four spaces, the lines otherwise as written. */
function dedent(code: string): string {
  const lines = code.replace(/\t/g, "    ").split("\n");
  const pad = Math.min(...lines.filter((l) => l.trim()).map((l) => l.length - l.trimStart().length));
  return pad > 0 && Number.isFinite(pad) ? lines.map((l) => l.slice(pad)).join("\n") : lines.join("\n");
}

/**
 * JSON as the docs write it: a whole value, or a fragment of one: members (`"anim":{…}, "in":"…"`) or values one
 * after another (`{…},\n{…}`), a trailing comma allowed. A fragment is parsed inside the braces or brackets it
 * implies and printed without them, members or values one per line. Returns the text, or why it was left alone.
 */
function formatJson(text: string): string | { skipped: string } {
  const trail = /,\s*$/.test(text) ? "," : "";
  const body = trail ? text.replace(/,\s*$/, "") : text;
  const tries: [string, string, string][] = [["", "", "value"], ["[", "]", "values"], ["{", "}", "members"]];
  let first = "";
  for (const [open, close, kind] of tries) {
    let tree: Node;
    try {
      tree = parse(open + body + close);
    } catch (e) {
      first ||= (e as Error).message;
      continue;
    }
    let out: string;
    if (kind === "value") out = print(tree, "", 0);
    else if (tree.t === "arr") out = tree.e.map((v) => print(v, "", 0)).join(",\n");
    else if (tree.t === "obj") out = tree.e.map(([k, v]) => `${k}: ${print(v, "", k.length + 2)}`).join(",\n");
    else continue;
    // never change meaning: the printed text must parse to the same value, keys in the same order
    const same = JSON.stringify(JSON.parse(open + out + close)) === JSON.stringify(JSON.parse(open + body + close));
    if (!same) return { skipped: "would change the value" };
    return out + trail;
  }
  return { skipped: `does not parse (${first})` };
}

/**
 * A fence's code, formatted for the page. `lang` is the fence's language after aliases; an unnamed fence that opens
 * like JSON is tried as JSON; `marked` says whether the fence highlights lines by number.
 */
export function formatCode(code: string, lang: string, marked: boolean): Formatted {
  const text = code.replace(/\n$/, "");
  const json = lang === "json" || (lang === "" && /^\s*[[{]/.test(text));
  if (json) {
    if (marked) return { code, skipped: "highlights lines by number" };
    const out = formatJson(text.trim());
    if (typeof out !== "string") return { code, skipped: out.skipped };
    return out === text ? { code } : { code: out + "\n", did: "json" };
  }
  if (lang === "rust" || lang === "toml" || lang === "yaml") {
    const out = dedent(text);
    return out === text ? { code } : { code: out + "\n", did: "indent" };
  }
  return { code };
}
