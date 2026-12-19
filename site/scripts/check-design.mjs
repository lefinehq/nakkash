// The design guard, run by `check-site.mjs` on the built site. It was
// written for direction A (`site/DESIGN.md`); on 2026-12-19 the site moved
// to the picked d2b look, and the rules d2b legitimately breaks were
// narrowed, each where it is checked below ("d2b:"). It fails the build on:
//
// - a line drawn any way but a hairline token: a CSS border whose value is
//   not `0`/`none` or `var(--hair…)`, a `border-color` that is not a line
//   token, an outline outside focus;
// - a box-shadow layer that leaves the d2b lighting system: a ring wider
//   than a hairline outside focus, a shadow token that is not one, or a
//   colour outside the site's one hue (neutral greys, white and black are
//   in; any other hue is out);
// - Inter anywhere the site sets type: CSS (`font-family`, `font`,
//   `@font-face`), inline styles, canvas fonts in scripts, font files;
// - a mono face outside a code surface: JetBrains Mono (`var(--mono)`, or any
//   monospace family) set by a rule whose selector does not name a terminal
//   (`.term`), a `pre`, a `code` or a `[data-tool]`, or by an inline style;
// - "·" or "•" anywhere in the built pages' bodies but the repository's
//   own Markdown (the doc body and the headings taken from it, marked
//   `data-authored`, where "·" is a multiplication sign);
// - on the landing: 350 words or more, more than 45 on the first screen
//   (`data-first-screen`), an h1 line (split at `<br>`) outside 2–7 words
//   or more than two lines, a subline (`p.lead` or `p[data-lead]`, now
//   optional) over 24; terminal and tool text (`data-tool`) is real output, counted apart;
// - a digit on the landing outside a `data-n` element (a key label in
//   `<kbd>` is a key, not a figure), a `data-n` element whose text is not
//   its ledger entry, a ledger entry whose source file is missing or does
//   not hold the value, or, for a count of files, whose files are missing
//   or whose value is not how many there are (`/numbers.json`);
// - a frame inside a frame (`data-frame`), a card inside a card;
// - more than one primary action on a page: every element marked
//   `data-primary` or styled `.primary` outside a tool (`data-tool`) must
//   lead to the same place; a primary-styled link without `data-primary`
//   is itself a fault, so the style cannot slip past the marker;
// - a navy colour outside the tokens (2026-12-19, the black ground): a dark,
//   blue-tinted colour (OKLCH lightness under 0.32, chroma over 0.015, hue
//   225°–295°, the old ground #03050E and its surfaces) anywhere but a custom
//   property of `:root` (src/styles/tokens.css): in a CSS declaration, an
//   inline style, the `theme-color` meta tag or a script's colour string.
//   Navy that stays on purpose is a token there, with its reason beside it;
// - a video without a poster or with `autoplay`;
// - a title shown as a render (an image of text, `data-tt-for`, see
//   components/site/title.tsx) that is not `aria-hidden`, or whose real
//   heading (an h1 or h2 with the same `data-title`) is not in the page:
//   the render is decoration, the heading is what readers and search get.
//   Its videos are made by behaviour/titles.js, not in the page, so the
//   poster rule does not reach them: an entrance starts from an empty frame
//   and has no still to show before it plays (the final frame is the
//   reduced-motion and no-script stand-in).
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
// d2b: the shadow tokens. `--lip` is the inset light along a control's top.
const SHADOW_TOKEN = /^var\(--(lift|mark-bar|lip)\)$/;
const INTER = /(^|[\s,"'(])inter(\s+variable|\s+display)?(["'\s,)]|$)/i;
// 2026-12-19: mono is in, on code surfaces only. The loop's terminal sets its
// commands, its top bar and its output in JetBrains Mono; every other word on
// the site stays Geist. A rule may set a mono family only when each of its
// selectors names a code surface: the terminal (`.term`), a `pre`, a `code`
// or a `[data-tool]`. `@font-face` declares the face and is not a use of it.
const MONO = /jetbrains mono|var\(--mono\)|(^|[\s,"'(])(ui-)?monospace([\s,"')]|$)/i;
const CODE_SURFACE = /(^|[\s>+~(,])(pre|code)(?![\w-])|\[data-tool\]|\.term(?![\w-])/;

let inter = 0;
let mono = 0;

// ---------------------------------------------------------------- navy
// 2026-12-19: the ground went from navy (#03050E, surfaces #060914 to
// #0A0F1E, blue hairlines) to black. A navy colour written outside the
// tokens is the old ground leaking back: a dark (OKLCH L < 0.32), blue-tinted
// (C > 0.015, hue 225°–295°) colour. Neutral graphite (#0E0F13, C 0.009;
// the icon tile #16171D, C 0.012) and the lights in the hue (L 0.5 and up)
// are not navy. The tokens are the custom properties of `:root`.
const COLOUR = /#[0-9a-f]{3,8}\b|(?:rgba?|oklch)\([^)]*\)/gi;
function navy(c) {
  const lch = oklch(c.toLowerCase().replace(/,/g, " "));
  return !!lch && lch[0] < 0.32 && lch[1] > 0.015 && lch[2] >= 225 && lch[2] <= 295;
}
const navyIn = (value) => (value.match(COLOUR) ?? []).filter(navy);

// ------------------------------------------------------------ shadows
// d2b: direction A allowed two shadow tokens and no rings ("cells have no
// shadow"). d2b's surfaces are lit instead: a hairline drawn as a 1 px
// inset ring, the `--lip` along the top, inner light and outer glow in the
// one hue, a soft black under what floats. So a box-shadow is now read
// layer by layer, and a layer fails when it is
// - a ring (no offset, no blur, a spread) wider than 1 px outside focus
//   unless it is a halo: a faint tint (alpha at most a quarter, 0.255 to
//   allow for hex rounding of 0x40; `--h-12` is one),
//   the glow d2b puts around a field being edited or the scrub's thumb;
//   an opaque wide ring is a line thicker than a hairline;
// - a lone `var(--…)` that is not a shadow token;
// - in a colour off the one hue: chroma over 0.035 with a hue outside
//   215°–270° (OKLCH). Line, hue and accent tokens are in by name.

/** sRGB or OKLCH text to [L, C, H]; null when it cannot be read. */
function oklch(c) {
  c = c.trim();
  let m = c.match(/^oklch\(\s*([\d.]+)(%?)\s+([\d.]+)\s+([\d.]+)/);
  if (m) return [Number(m[1]) / (m[2] ? 100 : 1), Number(m[3]), Number(m[4])];
  let rgb;
  if ((m = c.match(/^#([0-9a-f]{3,8})$/))) {
    let h = m[1];
    if (h.length <= 4) h = [...h].map((x) => x + x).join("");
    rgb = [0, 2, 4].map((i) => parseInt(h.slice(i, i + 2), 16) / 255);
  } else if ((m = c.match(/^rgba?\(\s*([\d.]+)[\s,]+([\d.]+)[\s,]+([\d.]+)/))) {
    rgb = [m[1], m[2], m[3]].map((x) => Number(x) / 255);
  } else if (/^(white|black|transparent)$/.test(c)) return [0, 0, 0];
  else return null;
  const lin = rgb.map((v) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4));
  const l = Math.cbrt(0.4122214708 * lin[0] + 0.5363325363 * lin[1] + 0.0514459929 * lin[2]);
  const mm = Math.cbrt(0.2119034982 * lin[0] + 0.6806995451 * lin[1] + 0.1073969566 * lin[2]);
  const s = Math.cbrt(0.0883024619 * lin[0] + 0.2817188376 * lin[1] + 0.6299787005 * lin[2]);
  const L = 0.2104542553 * l + 0.793617785 * mm - 0.0040720468 * s;
  const a = 1.9779984951 * l - 2.428592205 * mm + 0.4505937099 * s;
  const b = 0.0259040371 * l + 0.7827717662 * mm - 0.808675766 * s;
  return [L, Math.hypot(a, b), ((Math.atan2(b, a) * 180) / Math.PI + 360) % 360];
}

const HUE_TOKEN = /^var\(--(line|line-2|hue|hue-hi|hue-deep|h-\d\d|acc|acc-d|acc-ink|bg|ink|ink-2|ink-3|fill|fill-2|focus)\)$/;

/** A colour's alpha, from `#rrggbbaa`, `/ a` in rgb() or oklch(), or a `--h-NN` token; 1 when opaque or unknown. */
function alphaOf(c) {
  if (!c) return 1;
  let m;
  if ((m = c.match(/^var\(--h-(\d\d)\)$/))) return Number(m[1]) / 100;
  if ((m = c.match(/^#[0-9a-f]{6}([0-9a-f]{2})$/i))) return parseInt(m[1], 16) / 255;
  if ((m = c.match(/^#[0-9a-f]{3}([0-9a-f])$/i))) return parseInt(m[1] + m[1], 16) / 255;
  if ((m = c.match(/\/\s*([\d.]+)(%?)\s*\)$/))) return Number(m[1]) / (m[2] ? 100 : 1);
  return 1;
}

function shadowFault(value, focus) {
  const v = value.replace(/\s*!important$/, "").trim();
  if (v === "none") return null;
  const layers = v.split(/,(?![^(]*\))/).map((x) => x.trim());
  for (const layer of layers) {
    if (/^var\(--[\w-]+\)$/.test(layer)) {
      if (!SHADOW_TOKEN.test(layer)) return `${layer} is not a shadow token`;
      continue;
    }
    const colour = layer.match(/(var\(--[\w-]+\)|#[0-9a-f]{3,8}\b|(?:rgba?|oklch)\([^)]*\)|\b(?:white|black|transparent)\b)/)?.[0];
    const lengths = layer.replace(colour ?? "", "").replace(/\binset\b/, "").trim().split(/\s+/).filter(Boolean).map((x) => parseFloat(x));
    const [x = 0, y = 0, blur = 0, spread = 0] = lengths;
    if (!x && !y && !blur && spread > 1 && !focus && !(alphaOf(colour) <= 0.255)) return `a ${spread}px ring, wider than a hairline, outside focus`;
    if (!colour) continue;
    if (colour.startsWith("var(")) {
      if (!HUE_TOKEN.test(colour)) return `${colour} is not a line, hue or accent token`;
      continue;
    }
    const lch = oklch(colour);
    if (!lch) return `a colour the guard cannot read (${colour})`;
    if (lch[1] > 0.035 && (lch[2] < 215 || lch[2] > 270)) return `a colour off the site's one hue (${colour}, hue ${Math.round(lch[2])})`;
  }
  return null;
}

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
      // the tokens, and the code highlighter's light-theme colours (`--shiki-light`, for a light page the site never shows)
      if (!(prop.startsWith("--") && selector === ":root") && prop !== "--shiki-light") {
        for (const c of navyIn(value)) {
          problems.push(`${where}: a navy colour outside the tokens (${selector} { ${prop}: ${c} }); the ground is black, use a token from tokens.css`);
          count++;
        }
      }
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
      if (prop === "box-shadow") {
        const why = shadowFault(value, focus);
        if (why) {
          problems.push(`${where}: ${why} (${selector} { box-shadow: ${value} })`);
          count++;
        }
      }
      if ((prop === "font-family" || prop === "font") && INTER.test(value)) {
        problems.push(`${where}: Inter in ${selector} { ${prop}: ${value} }; the site is set in Geist`);
        inter++;
      }
      if ((prop === "font-family" || prop === "font") && MONO.test(value) && !selector.startsWith("@font-face")) {
        const outside = selector.split(/,(?![^(]*\))/).map((x) => x.trim()).filter((x) => !CODE_SURFACE.test(x));
        if (outside.length) {
          problems.push(`${where}: mono outside a code surface (${outside.join(", ")} { ${prop}: ${value} }); mono sets only a terminal, pre, code or [data-tool]`);
          mono++;
        }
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
  mono = 0;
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

  // --------------------------------------------- navy outside the CSS
  for (const [file, page] of pages) {
    for (const m of page.html.matchAll(/<meta[^>]+name="theme-color"[^>]*>/g)) {
      const c = m[0].match(/content="([^"]*)"/)?.[1] ?? "";
      if (navy(c)) problems.push(`${rel(file)}: a navy theme-color (${c}); the ground is black`);
    }
  }
  for (const file of allFiles(DIST)) {
    if (!file.endsWith(".js") || rel(file).startsWith("engine/")) continue;
    for (const m of readFileSync(file, "utf8").matchAll(/["'`](#[0-9a-f]{6}|rgba?\([\d\s.,/]+\))["'`]/gi)) {
      if (navy(m[1])) problems.push(`${rel(file)}: a navy colour in a script (${m[1]}); the ground is black, read it from a token`);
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
    const targets = new Set();
    const headings = new Set();
    const renders = [];
    walk(page.html, {
      onElement(tag, attrs, stack) {
        if ((tag === "h1" || tag === "h2") && attrs["data-title"]) headings.add(attrs["data-title"]);
        if ("data-tt-for" in attrs) {
          renders.push(attrs["data-tt-for"]);
          if (attrs["aria-hidden"] !== "true") problems.push(`${page.route}: the title render for "${attrs["data-tt-for"]}" is not aria-hidden; it is decoration over a real heading`);
        }
        if ("data-frame" in attrs && stack.some((e) => "data-frame" in e.attrs)) {
          problems.push(`${page.route}: a frame inside a frame (${tag}.${attrs.class ?? ""})`);
        }
        if ("data-card" in attrs && stack.some((e) => "data-card" in e.attrs)) {
          problems.push(`${page.route}: a card inside a card`);
        }
        // d2b: the same action may be offered more than once (the nav's
        // "Get started", the hero's and the closing "Your first render"
        // all lead to the first-render guide); what counts is how many
        // places the primaries lead to. The live editor's own buttons sit
        // inside its `data-tool` and are the tool's, not the page's.
        const styled = /(^|\s)primary(\s|$)/.test(attrs.class ?? "");
        if (("data-primary" in attrs || styled) && !stack.some((e) => "data-tool" in e.attrs) && !("data-tool" in attrs)) {
          if (styled && !("data-primary" in attrs)) problems.push(`${page.route}: a primary-styled ${tag} without data-primary`);
          targets.add(attrs.href ?? `${tag} ${attrs.id ?? attrs.class}`);
        }
        if (tag === "video") {
          if (!attrs.poster) problems.push(`${page.route}: a video without a poster`);
          if ("autoplay" in attrs) problems.push(`${page.route}: a video with autoplay; behaviour/docs.ts plays films when seen`);
        }
      },
    });
    for (const r of renders) if (!headings.has(r)) problems.push(`${page.route}: the title render for "${r}" has no h1 or h2 with data-title="${r}" in the page`);
    if (targets.size > 1) problems.push(`${page.route}: primaries lead to ${targets.size} places (${[...targets].join(", ")}); a page has one primary action`);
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
    if (e.files) {
      const missing = e.files.filter((f) => !existsSync(join(REPO, f)));
      if (missing.length) problems.push(`numbers ledger: ${id} counts files that do not exist: ${missing.join(", ")}`);
      if (String(e.files.length) !== e.value) problems.push(`numbers ledger: ${id} = "${e.value}" but lists ${e.files.length} files`);
      continue;
    }
    // a derived value (2026-12-19; the Engine readout had one, "2.4 ms a frame, on average", until the l3 port): its number must be the quotient of the
    // two entries it names, to the value's own decimals; the inputs keep their own checks
    if (e.derive) {
      const [a, b] = e.derive.split("/").map((x) => entries[x.trim()]);
      const num = (v) => Number(String(v).match(/[\d.]+/)?.[0]);
      const shown = String(e.value).match(/[\d.]+/)?.[0] ?? "";
      const places = (shown.split(".")[1] ?? "").length;
      if (!a || !b) problems.push(`numbers ledger: ${id} derives from an entry that does not exist (${e.derive})`);
      else if ((num(a.value) / num(b.value)).toFixed(places) !== shown) problems.push(`numbers ledger: ${id} = "${e.value}" but ${e.derive} is ${num(a.value) / num(b.value)}`);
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
  const h1 = [""];
  const lead = [];
  walk(html, {
    onElement(tag, attrs, stack) {
      // d2b: the h1 is two short lines; a <br> starts the next one.
      if (tag === "br" && stack.some((e) => e.tag === "h1")) h1.push("");
    },
    onText(text, stack) {
      const inBody = stack.some((e) => e.tag === "body");
      if (!inBody) return;
      const n = words(text);
      if (stack.some((e) => "data-tool" in e.attrs)) tool += n;
      else {
        total += n;
        if (stack.some((e) => "data-first-screen" in e.attrs)) first += n;
      }
      if (stack.some((e) => e.tag === "h1")) h1[h1.length - 1] += ` ${text}`;
      if (stack.some((e) => e.tag === "p" && (/\blead\b/.test(e.attrs.class ?? "") || "data-lead" in e.attrs))) lead.push(text);
      const owner = [...stack].reverse().find((e) => "data-n" in e.attrs);
      if (owner) owner.text += text;
      else if (/\d/.test(text) && !stack.some((e) => e.tag === "kbd")) {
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
  // d2b: the picked headline is "Write a scene. / Watch it render as you
  // type.", nine words in two lines. The cap now holds per line (2 to 7
  // words, at most two lines) instead of 3 to 7 for the whole h1.
  const h1Lines = h1.map(words).filter((n) => n > 0);
  const h1Words = h1Lines.reduce((a, b) => a + b, 0);
  if (h1Lines.length === 0 || h1Lines.length > 2 || h1Lines.some((n) => n < 2 || n > 7)) {
    problems.push(`landing: the h1's lines have ${h1Lines.join(" and ") || 0} words; one or two lines of 2 to 7`);
  }
  // d2b: the picked subline is two sentences, 23 words (what nakkash is,
  // then that the window is the engine); the cap moved from 15 to 24.
  const leadWords = words(lead.join(" "));
  // 2026-12-19: Fatih removed the hero's subline; the meta description keeps
  // the words. 2026-12-20: the title's second line ("Watch it render as you
  // type.") left with the subtitle renders, so the h1 is "Write a scene.". A
  // subline stays optional, and capped when there is one.
  if (leadWords > 24) problems.push(`landing: the subline has ${leadWords} words; at most 24`);

  return `landing ${total} words and ${tool} of tool output (first screen ${first}, h1 ${h1Words} in ${h1Lines.length} lines, subline ${leadWords}), ${traced} numerals traced to the ledger, ${borders} off-token lines, ${inter} Inter, ${mono} mono outside code, ${dots} dots.`;
}
