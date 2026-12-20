// Proves the design guard catches what it is for: plants one fault of each
// kind into a copy of the built landing and fails unless the guard reports
// every one of them, and reports nothing on the copy before planting.
// Run after the build (`pnpm build` runs it).
import { cpSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { checkDesign } from "./check-design.mjs";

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
    plant: (d) => edit(d, (h) => h.replace("Write a scene.", "Write a scene with far more words than the cap.")),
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
if (failed) {
  console.error(`Guard self-test: ${failed} planted fault(s) not caught.`);
  process.exit(1);
}
console.log(`Guard self-test: all ${plants.length} planted faults caught, the clean landing passes.`);
