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

for (const required of ["404.html", "sitemap.xml", "pagefind/pagefind.js", "robots.txt", "llms.txt", "site.webmanifest"]) {
  if (!existsSync(join(DIST, required))) problems.push(`dist/${required} is missing`);
}

// Search and share: canonical links, descriptions, the share card against its file, one JSON-LD graph per page
// with what rich results need, and a sitemap of exactly the indexable pages (check-seo.mjs).
const seo = await import("./check-seo.mjs");
const seoReport = seo.checkSeo({ DIST, pages, problems });

const design = await import("./check-design.mjs");
const report = design.checkDesign({ DIST, pages, problems });

if (problems.length) {
  console.error(`The built site has ${problems.length} problem(s):\n  ${problems.join("\n  ")}`);
  process.exit(1);
}
console.log(`Site check: ${pages.size} pages, ${links} internal links and assets and ${titleFiles} title render files, all present.`);
console.log(`SEO check: ${seoReport}`);
console.log(`Design check: ${report}`);
