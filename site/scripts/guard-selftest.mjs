// Proves the design guard catches what it is for: plants one fault of each
// kind into a copy of the built landing and fails unless the guard reports
// every one of them, and reports nothing on the copy before planting.
// Run after the build (`pnpm build` runs it).
import { cpSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { checkDesign } from "./check-design.mjs";
import { checkSeo } from "./check-seo.mjs";

const DIST = new URL("../dist/", import.meta.url).pathname;
const REPO = join(DIST, "..", "..");

function run(dir) {
  const html = readFileSync(join(dir, "index.html"), "utf8");
  const pages = new Map([[join(dir, "index.html"), { route: "/", html, ids: new Set() }]]);
  const problems = [];
  checkDesign({ DIST: dir, pages, problems, repo: REPO });
  return problems;
}

function copy() {
  const dir = mkdtempSync(join(tmpdir(), "nakkash-guard-"));
  cpSync(join(DIST, "index.html"), join(dir, "index.html"));
  cpSync(join(DIST, "numbers.json"), join(dir, "numbers.json"));
  return dir;
}

const clean = copy();
const base = run(clean);
rmSync(clean, { recursive: true });
if (base.length) {
  console.error(`Guard self-test: the unplanted landing already fails:\n  ${base.join("\n  ")}`);
  process.exit(1);
}

const plants = [
  // 2026-12-19: a derived ledger value must be the quotient it names. The landing shows none since the Engine cards' l3 port
  // dropped "2.4 ms a frame, on average", so the plant adds one: engine.draw over engine.size is not 2.4.
  {
    what: "a derived number that is not its quotient",
    plant: (d) => {
      const f = join(d, "numbers.json"), j = JSON.parse(readFileSync(f, "utf8"));
      j.entries["planted.derived"] = { ...j.entries["engine.draw"], value: "2.4 s", derive: "engine.draw / engine.size" };
      writeFileSync(f, JSON.stringify(j));
    },
    expect: /planted\.derived = .* but engine\.draw \/ engine\.size is/,
  },
  {
    what: "a border outside the hairline tokens",
    plant: (d) => writeFileSync(join(d, "x.css"), ".cell{border:1px solid #ddd}"),
    expect: /a line outside the hairline tokens/,
  },
  {
    what: "a dot separator",
    plant: (d) => edit(d, (h) => h.replace("</h1>", "</h1><p>Rust · scenes</p>")),
    expect: /"·"\/"•"/,
  },
  {
    what: "Inter as a font",
    plant: (d) => writeFileSync(join(d, "y.css"), "body{font-family:Geist,Inter,sans-serif}"),
    expect: /Inter in body/,
  },
  // mono (2026-12-19): allowed on code surfaces, a fault anywhere else
  {
    what: "mono outside a code surface",
    plant: (d) => writeFileSync(join(d, "m.css"), ".hero-copy p,.lo-term code{font:400 14px/20px var(--mono)}"),
    expect: /mono outside a code surface \(\.hero-copy p /,
  },
  {
    what: "mono in an inline style",
    plant: (d) => edit(d, (h) => h.replace("</h1>", '</h1><p style="font-family:\'JetBrains Mono\',monospace">x</p>')),
    expect: /style="".*mono outside a code surface/,
  },
  {
    what: "an unsourced number",
    plant: (d) => edit(d, (h) => h.replace("</h1>", "</h1><p>Renders 120 frames a second</p>")),
    expect: /has a digit outside the numbers ledger/,
  },
  {
    what: "a second primary button",
    plant: (d) => edit(d, (h) => h.replace("</h1>", '</h1><a class="btn btn-primary" data-primary href="/">Go</a>')),
    expect: /primaries lead to 2 places/,
  },
  // d2b (2026-12-19): the rules narrowed for the d2b port still catch what they are for.
  {
    what: "a primary-styled link without the marker",
    plant: (d) => edit(d, (h) => h.replace("</h1>", '</h1><a class="btn primary" href="/docs/guide/first-render/">Go</a>')),
    expect: /primary-styled a without data-primary/,
  },
  {
    what: "a shadow off the one hue",
    plant: (d) => writeFileSync(join(d, "z.css"), ".c{box-shadow:var(--lip),0 0 12px #ff3b30}"),
    expect: /off the site's one hue/,
  },
  {
    what: "a ring wider than a hairline",
    plant: (d) => writeFileSync(join(d, "w.css"), ".c{box-shadow:inset 0 0 0 3px var(--line)}"),
    expect: /wider than a hairline/,
  },
  {
    what: "an h1 line over seven words",
    // in the h1 itself: the share card's alt in the head says the same words
    plant: (d) => edit(d, (h) => h.replace(/(<h1\b[^>]*>[\s\S]*?)Write a scene\./, "$1Write a scene with far more words than the cap.")),
    expect: /the h1's lines have/,
  },
  {
    what: "a file count that does not match its files",
    plant: (d) => {
      const p = join(d, "numbers.json");
      const j = JSON.parse(readFileSync(p, "utf8"));
      // its own entry: since the showcase left (2026-12-20) no ledger entry counts files
      j.entries["planted.files"] = { value: "2", source: "examples/README.md", files: ["examples/launch.json"] };
      writeFileSync(p, JSON.stringify(j));
    },
    expect: /planted\.files = "2" but lists 1 files/,
  },
  {
    what: "a frame inside a frame",
    plant: (d) => edit(d, (h) => h.replace("</h1>", "</h1><div data-frame><div data-frame>x</div></div>")),
    expect: /a frame inside a frame/,
  },
  // the title renders (2026-12-19): decoration over a real heading
  {
    what: "a title render readers can see",
    plant: (d) => edit(d, (h) => h.replace(/(data-tt-for="hero"[^>]*?) aria-hidden="true"/, "$1").replace(/aria-hidden="true"([^>]*data-tt-for="hero")/, "$1")),
    expect: /render for "hero" is not aria-hidden/,
  },
  {
    what: "a title render without its heading",
    plant: (d) => edit(d, (h) => h.replace(/<h2 data-title="one-rust-build"[^>]*>[\s\S]*?<\/h2>/, "")),
    expect: /render for "one-rust-build" has no h1 or h2/,
  },
  {
    what: "a subline over 24 words",
    plant: (d) => edit(d, (h) => h.replace("</h1>", `</h1><p data-lead>${"word ".repeat(25)}</p>`)),
    expect: /the subline has 25 words/,
  },
  // the black ground (2026-12-19): navy lives only in the tokens
  {
    what: "a navy colour outside the tokens",
    plant: (d) => writeFileSync(join(d, "n.css"), ".card{background:#03050E}"),
    expect: /a navy colour outside the tokens \(\.card \{ background: #03050e \}\)/,
  },
  {
    what: "a navy colour in an inline style",
    plant: (d) => edit(d, (h) => h.replace("</h1>", '</h1><p style="background:rgb(8 12 26 / .62)">x</p>')),
    expect: /style="".*a navy colour outside the tokens/,
  },
  {
    what: "a navy colour in a script",
    plant: (d) => writeFileSync(join(d, "n.js"), "ctx.fillStyle = '#0A0F1E';"),
    expect: /a navy colour in a script \(#0A0F1E\)/,
  },
  {
    what: "a navy theme-color",
    plant: (d) => edit(d, (h) => h.replace(/<meta name="theme-color" content="[^"]*"/, '<meta name="theme-color" content="#03050E"')),
    expect: /a navy theme-color \(#03050E\)/,
  },
  {
    what: "a film without a poster",
    plant: (d) => edit(d, (h) => h.replace("</h1>", '</h1><video src="/titles/hero-1.webm"></video>')),
    expect: /a video without a poster/,
  },
];

function edit(d, f) {
  const p = join(d, "index.html");
  writeFileSync(p, f(readFileSync(p, "utf8")));
}

let failed = 0;
for (const p of plants) {
  const d = copy();
  p.plant(d);
  const found = run(d).filter((x) => p.expect.test(x));
  rmSync(d, { recursive: true });
  console.log(`  ${found.length ? "caught" : "MISSED"}  ${p.what}${found.length ? `: ${found[0].slice(0, 110)}` : ""}`);
  if (!found.length) failed++;
}
// The search and share guard (check-seo.mjs), planted the same way: the built landing passes, each lie is caught.
// It reads the card and the films from the build itself, so only the page is planted.
const landing = readFileSync(join(DIST, "index.html"), "utf8");
const runSeo = (html) => {
  const problems = [];
  checkSeo({ DIST, pages: new Map([[join(DIST, "index.html"), { route: "/", html, ids: new Set() }]]), problems, sitemap: false });
  return problems;
};
/** `html` with `f` applied to each meta tag that names `key` */
const retag = (html, key, f) => html.replace(/<meta\b[^>]*>/g, (t) => (t.includes(`"${key}"`) ? f(t) : t));
/** `html` with `f` applied to each link tag that holds `text` */
const relink = (html, text, f) => html.replace(/<link\b[^>]*>/g, (t) => (t.includes(text) ? f(t) : t));
/** `html` with `f` applied to its JSON-LD */
const reld = (html, f) => html.replace(/(<script\b[^>]*application\/ld\+json[^>]*>)([\s\S]*?)(<\/script>)/, (_, a, json, b) => {
  const data = JSON.parse(json);
  f(data["@graph"]);
  return `${a}${JSON.stringify(data).replace(/</g, "\\u003c")}${b}`;
});
const video = (graph) => graph.find((n) => n["@type"] === "VideoObject");
const seoBase = runSeo(landing);
if (seoBase.length) {
  console.error(`Guard self-test: the unplanted landing already fails the SEO check:\n  ${seoBase.join("\n  ")}`);
  process.exit(1);
}
const seoPlants = [
  { what: "a card type that is not the file's", plant: (h) => retag(h, "og:image:type", (t) => t.replace("image/jpeg", "image/png")), expect: /og:image:type is "image\/png", but the card is image\/jpeg/ },
  { what: "a card size that is not the file's", plant: (h) => retag(h, "og:image:width", (t) => t.replace('"1200"', '"1201"')), expect: /og:image size is 1201x630, but the card is 1200x630/ },
  { what: "a card URL with a stale version", plant: (h) => retag(h, "og:image", (t) => t.replace(/\?v=[0-9a-f]+/, "?v=0000000000")), expect: /has \?v=0000000000, but the file's content version is/ },
  { what: "a large card image that is not the card", plant: (h) => retag(h, "twitter:image", (t) => t.replace("/media/og.jpg", "/media/og-old.jpg")), expect: /twitter:image is not og:image/ },
  { what: "a second JSON-LD script", plant: (h) => h.replace("</head>", '<script type="application/ld+json">{}</script></head>'), expect: /2 application\/ld\+json scripts, not one/ },
  { what: "a graph node twice", plant: (h) => reld(h, (g) => g.push({ ...g[0] })), expect: /the node .* appears twice/ },
  {
    what: "an application without ratings",
    plant: (h) => reld(h, (g) => g.push({ "@type": "SoftwareApplication", "@id": "#app", name: "x", offers: { "@type": "Offer", price: "0" } })),
    expect: /an application without real ratings or reviews/,
  },
  { what: "a video without its upload date", plant: (h) => reld(h, (g) => delete video(g).uploadDate), expect: /a video without uploadDate/ },
  { what: "a video length that is not its file's", plant: (h) => reld(h, (g) => (video(g).duration = "PT30S")), expect: /duration PT30S but the file is/ },
  // the icon set (2026-12-21)
  { what: "an icon size that is not the file's", plant: (h) => relink(h, "favicon-48.png", (t) => t.replace('sizes="48x48"', 'sizes="64x64"')), expect: /link says sizes 64x64, but the file is 48x48/ },
  { what: "a second icon link of one kind", plant: (h) => h.replace("</head>", '<link rel="icon" type="image/svg+xml" sizes="any" href="/favicon.svg"></head>'), expect: /two icon image\/svg\+xml any links/ },
  { what: "a manifest link to no file", plant: (h) => relink(h, "site.webmanifest", (t) => t.replace(/href="[^"]*"/, 'href="/gone.webmanifest?v=0"')), expect: /gone\.webmanifest\?v=0 is not a file in the build/ },
];
for (const p of seoPlants) {
  const found = runSeo(p.plant(landing)).filter((x) => p.expect.test(x));
  console.log(`  ${found.length ? "caught" : "MISSED"}  ${p.what}${found.length ? `: ${found[0].slice(0, 110)}` : ""}`);
  if (!found.length) failed++;
}

if (failed) {
  console.error(`Guard self-test: ${failed} planted fault(s) not caught.`);
  process.exit(1);
}
console.log(`Guard self-test: all ${plants.length + seoPlants.length} planted faults caught, the clean landing passes.`);
