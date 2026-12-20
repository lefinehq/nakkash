// Checks the built site in `dist/`: every link and asset a page points at
// inside the site exists, every `#anchor` is a heading or element on the
// page it names, and the files a static host needs are there (the 404
// page, the sitemap, the search index, `llms.txt`). Links that leave the site are not
// fetched: the build stays offline. The build already fails on a broken
// link inside the Markdown (`src/content/docs.ts`); this catches what the
// layout and the generated pages link to.
import { existsSync, readFileSync, readdirSync, statSync } from "node:fs";
import { join, posix, relative } from "node:path";

const DIST = new URL("../dist/", import.meta.url).pathname;

function htmlFiles(dir) {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) return htmlFiles(path);
    return entry.name.endsWith(".html") ? [path] : [];
  });
}

/** The site path a file is served at: `docs/index.html` is `/docs/`. */
function routeOf(file) {
  const rel = relative(DIST, file).split("\\").join("/");
  return "/" + rel.replace(/(^|\/)index\.html$/, "$1");
}

/** The file a site path is served from, if there is one. */
function fileFor(path) {
  const clean = decodeURIComponent(path);
  const candidates = clean.endsWith("/")
    ? [join(DIST, clean, "index.html")]
    : [join(DIST, clean), join(DIST, clean, "index.html"), join(DIST, `${clean}.html`)];
  return candidates.find((c) => existsSync(c) && statSync(c).isFile());
}

const pages = new Map();
for (const file of htmlFiles(DIST)) {
  const html = readFileSync(file, "utf8");
  const ids = new Set(
    [...html.matchAll(/\sid=(?:"([^"]+)"|'([^']+)'|([^\s"'=<>`]+))/g)].map((m) => m[1] ?? m[2] ?? m[3]),
  );
  pages.set(file, { route: routeOf(file), html, ids });
}

const problems = [];
let links = 0;
for (const [file, page] of pages) {
  // Script and style bodies are not links.
  const html = page.html.replace(/<script[\s\S]*?<\/script>/g, "");
  // Double-quoted, single-quoted or bare attribute values.
  for (const m of html.matchAll(/\s(?:href|src)=(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+))/g)) {
    const target = (m[1] ?? m[2] ?? m[3]).replace(/&amp;/g, "&");
    if (/^(https?:|mailto:|data:|\/\/)/.test(target)) continue;
    links++;
    const [pathPart, hash] = target.split("#");
    let targetFile = file;
    if (pathPart !== "") {
      const path = pathPart.startsWith("/")
        ? pathPart
        : posix.join(posix.dirname(page.route.endsWith("/") ? `${page.route}x` : page.route), pathPart);
      targetFile = fileFor(path.split("?")[0]);
      if (!targetFile) {
        problems.push(`${page.route}: ${target} does not exist`);
        continue;
      }
    }
    if (hash && targetFile.endsWith(".html")) {
      const ids = pages.get(targetFile)?.ids;
      if (ids && !ids.has(decodeURIComponent(hash))) {
        problems.push(`${page.route}: ${target}: no element #${hash}`);
      }
    }
  }
}

// A title render (`data-tt`, components/site/title.tsx) names its files by slug; behaviour/titles.js builds the
// URLs, so they are not in any href or src: every one of the three must be in the build.
let titleFiles = 0;
for (const [, page] of pages) {
  for (const m of page.html.matchAll(/\sdata-tt="([^"]+)"/g)) {
    for (const ext of ["webm", "mp4", "png"]) {
      titleFiles++;
      if (!existsSync(join(DIST, "titles", `${m[1]}.${ext}`))) problems.push(`${page.route}: the title render titles/${m[1]}.${ext} does not exist`);
    }
  }
}

for (const required of ["404.html", "sitemap.xml", "pagefind/pagefind.js", "robots.txt", "llms.txt", "og.png", "site.webmanifest"]) {
  if (!existsSync(join(DIST, required))) problems.push(`dist/${required} is missing`);
}

// SEO checks: every indexable page carries a canonical link, non-empty description,
// Open Graph + large Twitter card image, and valid Schema.org JSON-LD; sitemap excludes noindex routes.
function tagAttrs(tag) {
  const out = {};
  for (const m of tag.matchAll(/\s([a-zA-Z_:][\w:.-]*)(?:=(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+)))?/g)) {
    out[m[1].toLowerCase()] = m[2] ?? m[3] ?? m[4] ?? "";
  }
  return out;
}

const sitemapXml = existsSync(join(DIST, "sitemap.xml")) ? readFileSync(join(DIST, "sitemap.xml"), "utf8") : "";
let jsonLdPages = 0;
for (const [, page] of pages) {
  const head = page.html.match(/<head\b[^>]*>([\s\S]*?)<\/head>/i)?.[1] ?? "";
  const metas = [...head.matchAll(/<meta\b[^>]*>/gi)].map((m) => tagAttrs(m[0]));
  const linksHead = [...head.matchAll(/<link\b[^>]*>/gi)].map((m) => tagAttrs(m[0]));
  const robots = metas.find((a) => a.name?.toLowerCase() === "robots")?.content ?? "";
  const isNoIndex = /\bnoindex\b/i.test(robots);
  if (isNoIndex) {
    if (sitemapXml.includes(`${page.route}</loc>`)) {
      problems.push(`dist/sitemap.xml lists noindex route ${page.route}`);
    }
    continue;
  }
  const canonical = linksHead.find((a) => a.rel?.toLowerCase() === "canonical")?.href ?? "";
  if (!/^https?:\/\//i.test(canonical)) {
    problems.push(`${page.route}: missing canonical link`);
  }
  const desc = metas.find((a) => a.name?.toLowerCase() === "description")?.content?.trim() ?? "";
  if (!desc) problems.push(`${page.route}: missing or empty meta description`);
  const ogImg = metas.find((a) => a.property?.toLowerCase() === "og:image")?.content ?? "";
  if (!/^https?:\/\/.+\/og\.png$/i.test(ogImg)) {
    problems.push(`${page.route}: missing og:image pointing at /og.png`);
  }
  const twCard = metas.find((a) => a.name?.toLowerCase() === "twitter:card")?.content ?? "";
  if (twCard !== "summary_large_image") {
    problems.push(`${page.route}: twitter:card must be summary_large_image`);
  }
  const ld = head.match(/<script\b[^>]*type=["']?application\/ld\+json["']?[^>]*>([\s\S]*?)<\/script>/i)?.[1];
  if (!ld) {
    problems.push(`${page.route}: missing application/ld+json structured data`);
  } else {
    try {
      JSON.parse(ld);
      jsonLdPages++;
    } catch (err) {
      problems.push(`${page.route}: invalid application/ld+json (${err.message})`);
    }
  }
}

const design = await import("./check-design.mjs");
const report = design.checkDesign({ DIST, pages, problems });

if (problems.length) {
  console.error(`The built site has ${problems.length} problem(s):\n  ${problems.join("\n  ")}`);
  process.exit(1);
}
console.log(`Site check: ${pages.size} pages (${jsonLdPages} with JSON-LD), ${links} internal links and assets and ${titleFiles} title render files, all present.`);
console.log(`Design check: ${report}`);
