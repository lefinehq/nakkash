// The design guard, run by `check-site.mjs` on the built site. It fails
// the build on what direction A (`site/DESIGN.md`) rules out:
//
// - a line drawn any way but a hairline token: a CSS border whose value is
//   not `0`/`none` or `var(--hair…)`, a `border-color` that is not a line
//   token, an outline outside focus, a box-shadow that is not a token
//   (`--lift`, `--mark-bar`) or is a ring;
// - Inter anywhere the site sets type: CSS (`font-family`, `font`,
//   `@font-face`), inline styles, canvas fonts in scripts, font files;
// - "·" or "•" anywhere in the built pages' bodies but the repository's
//   own Markdown (the doc body and the headings taken from it, marked
//   `data-authored`, where "·" is a multiplication sign);
// - on the landing: 350 words or more, more than 45 on the first screen
//   (`data-first-screen`), an h1 outside 3–7 words, a subline over 15;
//   terminal and tool text (`data-tool`) is real output, counted apart;
// - a digit on the landing outside a `data-n` element, a `data-n` element
//   whose text is not its ledger entry, a ledger entry whose source file is
//   missing or does not hold the value (`/numbers.json`);
// - a frame inside a frame (`data-frame`), a card inside a card;
// - more than one primary action on a page, a video without a poster or
//   with `autoplay` (films are played by `src/motion.ts` when seen).
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { join, relative } from "node:path";

const VOID = new Set("area base br col embed hr img input link meta source track wbr".split(" "));
const RAW = new Set(["script", "style", "template", "noscript"]);

function decode(s) {
  return s
    .replace(/&#x([0-9a-f]+);/gi, (_, h) => String.fromCodePoint(parseInt(h, 16)))
    .replace(/&#(\d+);/g, (_, d) => String.fromCodePoint(Number(d)))
    .replace(/&nbsp;/g, " ")
    .replace(/&quot;/g, '"')
    .replace(/&apos;/g, "'")
    .replace(/&lt;/g, "<")
    .replace(/&gt;/g, ">")
    .replace(/&middot;/g, "·")
    .replace(/&bull;/g, "•")
    .replace(/&amp;/g, "&");
}

function attrsOf(s) {
  const out = {};
  for (const m of s.matchAll(/([^\s=/>]+)(?:=(?:"([^"]*)"|'([^']*)'|([^\s>]+)))?/g)) {
    out[m[1].toLowerCase()] = decode(m[2] ?? m[3] ?? m[4] ?? "");
  }
  return out;
}

/**
 * Walks an HTML page: calls `onElement(tag, attrs, stack)` for each start
 * tag and `onText(text, stack)` for each text run outside raw-text
 * elements, where `stack` holds the open ancestors' `{ tag, attrs }`.
 */
function walk(html, { onElement = () => {}, onText = () => {}, onClose = () => {} }) {
  const body = html.replace(/<!--[\s\S]*?-->/g, "");
  const stack = [];
  const re = /<(\/?)([a-zA-Z][\w:-]*)((?:[^>"']|"[^"]*"|'[^']*')*)>/g;
  let last = 0;
  let m;
  while ((m = re.exec(body))) {
    if (m.index > last) {
      const text = decode(body.slice(last, m.index));
      if (text.trim()) onText(text, stack);
    }
    last = re.lastIndex;
    const [, close, rawTag, rest] = m;
    const tag = rawTag.toLowerCase();
    if (close) {
      const i = stack.map((e) => e.tag).lastIndexOf(tag);
      if (i >= 0) {
        for (const e of stack.splice(i)) onClose(e);
      }
      continue;
    }
    const attrs = attrsOf(rest);
    if (RAW.has(tag)) {
      const end = body.indexOf(`</${tag}`, last);
      onElement(tag, attrs, stack);
      last = re.lastIndex = end < 0 ? body.length : body.indexOf(">", end) + 1;
      continue;
    }
    onElement(tag, attrs, stack);
    if (!VOID.has(tag) && !rest.trim().endsWith("/")) stack.push({ tag, attrs, text: "" });
  }
}

const words = (s) => s.split(/\s+/).filter((w) => /[\p{L}\p{N}]/u.test(w)).length;

function cssFiles(dir) {
  return readdirSync(dir, { withFileTypes: true }).flatMap((e) => {
    const p = join(dir, e.name);
    if (e.isDirectory()) return e.name === "pagefind" ? [] : cssFiles(p);
    return e.name.endsWith(".css") ? [p] : [];
  });
}

const BORDER_PROP = /^border(-(top|right|bottom|left|block|inline)(-(start|end))?)?(-(width|style))?$/;
const COLOR_PROP = /^border(-(top|right|bottom|left|block|inline)(-(start|end))?)?-color$/;
const ALLOWED = /^(0(px|rem|em)?|none|hidden)(\s|$|!)/;
const HAIR = /^var\(--hair(-[a-z]+)?\)(\s*!important)?$/;
const LINE_COLOR = /^(var\(--(line|line-d|line-strong|accent)\)|transparent|currentcolor)(\s*!important)?$/;
const SHADOW = /^(none|var\(--(lift|mark-bar)\))(\s*!important)?$/;
const INTER = /(^|[\s,"'(])inter(\s+variable|\s+display)?(["'\s,)]|$)/i;

let inter = 0;

function checkCss(css, where, problems) {
  const clean = css.replace(/\/\*[\s\S]*?\*\//g, "");
  let count = 0;
  for (const m of clean.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    const selector = m[1].trim();
    const focus = /:focus/.test(selector);
    for (const decl of m[2].split(";")) {
      const i = decl.indexOf(":");
      if (i < 0) continue;
      const prop = decl.slice(0, i).trim().toLowerCase();
      const value = decl.slice(i + 1).trim().toLowerCase();
      if (prop.startsWith("--")) continue;
      if (BORDER_PROP.test(prop) && !ALLOWED.test(value) && !HAIR.test(value) && !focus) {
        problems.push(`${where}: a line outside the hairline tokens (${selector} { ${prop}: ${value} }); use var(--hair…)`);
        count++;
      }
      if (COLOR_PROP.test(prop) && !LINE_COLOR.test(value)) {
        problems.push(`${where}: a border colour that is not a line token (${selector} { ${prop}: ${value} })`);
        count++;
      }
      if (prop === "outline" && !focus && !ALLOWED.test(value)) {
        problems.push(`${where}: an outline outside focus (${selector})`);
        count++;
      }
      if (prop === "box-shadow" && !focus && !SHADOW.test(value)) {
        problems.push(`${where}: a shadow that is not a token (${selector} { box-shadow: ${value} }); cells have no shadow`);
        count++;
      }
      if ((prop === "font-family" || prop === "font") && INTER.test(value)) {
        problems.push(`${where}: Inter in ${selector} { ${prop}: ${value} }; the site is set in Geist`);
        inter++;
      }
    }
  }
  return count;
}

function allFiles(dir) {
  return readdirSync(dir, { withFileTypes: true }).flatMap((e) => {
    const p = join(dir, e.name);
    return e.isDirectory() ? (e.name === "pagefind" ? [] : allFiles(p)) : [p];
  });
}

export function checkDesign({ DIST, pages, problems, repo }) {
  const REPO = repo ?? join(DIST, "..", "..");
  inter = 0;
  const rel = (f) => relative(DIST, f);
  let borders = 0;

  // ------------------------------------------------------------ borders
  for (const file of cssFiles(DIST)) borders += checkCss(readFileSync(file, "utf8"), rel(file), problems);
  for (const [file, page] of pages) {
    for (const m of page.html.matchAll(/<style[^>]*>([\s\S]*?)<\/style>/g)) {
      borders += checkCss(m[1], `${rel(file)} <style>`, problems);
    }
    for (const m of page.html.matchAll(/\sstyle="([^"]*)"/g)) {
      borders += checkCss(`x{${decode(m[1])}}`, `${rel(file)} style=""`, problems);
    }
  }

  // -------------------------------------------------------------- Inter
  for (const file of allFiles(DIST)) {
    if (/inter/i.test(file.split("/").pop()) && /\.(woff2?|ttf|otf)$/i.test(file)) {
      problems.push(`${rel(file)}: an Inter font file in the build`);
      inter++;
    }
    if (file.endsWith(".js")) {
      for (const m of readFileSync(file, "utf8").matchAll(/font[^;\n]{0,120}/gi)) {
        if (INTER.test(m[0].replace(/^font\w*/i, ""))) {
          problems.push(`${rel(file)}: Inter set as a font in a script ("${m[0].slice(0, 60)}")`);
          inter++;
        }
      }
    }
  }
  for (const [file, page] of pages) {
    for (const m of page.html.matchAll(/<link[^>]+href="([^"]+)"/g)) {
      if (/inter/i.test(m[1].split("/").pop()) && /font|woff|ttf/i.test(m[0])) {
        problems.push(`${rel(file)}: links an Inter font (${m[1]})`);
        inter++;
      }
    }
  }

  // --------------------------------------------- dots, frames, primaries
  let dots = 0;
  for (const [file, page] of pages) {
    // The repository's own words are exempt: the doc body, and a heading
    // taken from it (`data-authored`), where "·" is a multiplication sign.
    const html = page.html
      .replace(/<head\b[\s\S]*?<\/head>/, "")
      .replace(/data-prose[^>]*>[\s\S]*?<template data-prose-end/g, ">")
      .replace(/<(h1|a|li)\b[^>]*data-authored[^>]*>[\s\S]*?<\/\1>/g, "");
    const chrome = html
      .replace(/<script[\s\S]*?<\/script>/g, "")
      .replace(/<style[\s\S]*?<\/style>/g, "");
    const found = chrome.match(/[·•]|&middot;|&bull;|&#183;|&#xb7;|&#8226;|&#x2022;/gi) ?? [];
    if (found.length) {
      dots += found.length;
      const at = chrome.search(/[·•]|&middot;|&bull;|&#183;|&#xb7;|&#8226;|&#x2022;/i);
      problems.push(`${page.route}: ${found.length} "·"/"•" (first near "${chrome.slice(Math.max(0, at - 40), at + 10).replace(/\s+/g, " ")}"); use spacing or words`);
    }
    let primaries = 0;
    walk(page.html, {
      onElement(tag, attrs, stack) {
        if ("data-frame" in attrs && stack.some((e) => "data-frame" in e.attrs)) {
          problems.push(`${page.route}: a frame inside a frame (${tag}.${attrs.class ?? ""})`);
        }
        if ("data-card" in attrs && stack.some((e) => "data-card" in e.attrs)) {
          problems.push(`${page.route}: a card inside a card`);
        }
        if ("data-primary" in attrs) primaries++;
        if (tag === "video") {
          if (!attrs.poster) problems.push(`${page.route}: a video without a poster`);
          if ("autoplay" in attrs) problems.push(`${page.route}: a video with autoplay; motion.ts plays films when seen`);
        }
      },
    });
    if (primaries > 1) problems.push(`${page.route}: ${primaries} primary actions; a page has one`);
  }

  // ------------------------------------------------------------ landing
  const landingFile = join(DIST, "index.html");
  const ledgerFile = join(DIST, "numbers.json");
  if (!existsSync(ledgerFile)) {
    problems.push("dist/numbers.json is missing (src/routes/numbers.json)");
    return "no ledger";
  }
  const { entries } = JSON.parse(readFileSync(ledgerFile, "utf8"));
  for (const [id, e] of Object.entries(entries)) {
    const src = join(REPO, e.source);
    if (!existsSync(src)) {
      problems.push(`numbers ledger: ${id} cites ${e.source}, which does not exist`);
      continue;
    }
    const text = readFileSync(src, "utf8");
    const needle = e.quote ?? e.value;
    const escaped = JSON.stringify(needle).slice(1, -1);
    if (!text.includes(needle) && !text.includes(escaped)) {
      problems.push(`numbers ledger: ${id} = "${e.value}" is not in ${e.source}`);
    }
  }

  const html = readFileSync(landingFile, "utf8");
  let total = 0;
  let first = 0;
  let tool = 0;
  let traced = 0;
  const h1 = [];
  const lead = [];
  walk(html, {
    onText(text, stack) {
      const inBody = stack.some((e) => e.tag === "body");
      if (!inBody) return;
      const n = words(text);
      if (stack.some((e) => "data-tool" in e.attrs)) tool += n;
      else {
        total += n;
        if (stack.some((e) => "data-first-screen" in e.attrs)) first += n;
      }
      if (stack.some((e) => e.tag === "h1")) h1.push(text);
      if (stack.some((e) => e.tag === "p" && /\blead\b/.test(e.attrs.class ?? ""))) lead.push(text);
      const owner = [...stack].reverse().find((e) => "data-n" in e.attrs);
      if (owner) owner.text += text;
      else if (/\d/.test(text)) {
        problems.push(`landing: "${text.trim().slice(0, 60)}" has a digit outside the numbers ledger (data-n)`);
      }
    },
    onClose(e) {
      if (!("data-n" in e.attrs)) return;
      const id = e.attrs["data-n"];
      const entry = entries[id];
      if (!entry) problems.push(`landing: data-n="${id}" is not in the numbers ledger`);
      else if (e.text.trim() !== entry.value.trim()) {
        problems.push(`landing: data-n="${id}" shows "${e.text.trim()}", the ledger says "${entry.value}"`);
      } else traced++;
    },
  });
  if (total >= 350) problems.push(`landing: ${total} words; the page keeps under 350`);
  if (first > 45) problems.push(`landing: ${first} words on the first screen; at most 45`);
  const h1Words = words(h1.join(" "));
  if (h1Words < 3 || h1Words > 7) problems.push(`landing: the h1 has ${h1Words} words; 3 to 7`);
  const leadWords = words(lead.join(" "));
  if (leadWords > 15) problems.push(`landing: the subline has ${leadWords} words; at most 15`);

  return `landing ${total} words and ${tool} of tool output (first screen ${first}, h1 ${h1Words}, subline ${leadWords}), ${traced} numerals traced to the ledger, ${borders} off-token lines, ${inter} Inter, ${dots} dots.`;
}
