// Post-processes `dist/sitemap.xml` after `qwik build`:
// - strips any route marked `noindex` in its built HTML (e.g. historical `docs/plans/`, `404`),
//   preventing "Submitted URL marked noindex" warnings in search consoles;
// - sorts routes deterministically and assigns clean priority/changefreq hints.
// No <lastmod>: the build date is not when a page changed, and a date that is always today teaches crawlers to
// ignore it (check-seo.mjs fails a sitemap that carries one).
import { existsSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { join, relative } from "node:path";

const DIST = new URL("../dist/", import.meta.url).pathname;
const SITEMAP = join(DIST, "sitemap.xml");

if (!existsSync(SITEMAP)) {
  console.error("enhance-sitemap: dist/sitemap.xml is missing");
  process.exit(1);
}

function htmlFiles(dir) {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const p = join(dir, entry.name);
    if (entry.isDirectory()) return htmlFiles(p);
    return entry.name.endsWith(".html") ? [p] : [];
  });
}

function routeOf(file) {
  const rel = relative(DIST, file).split("\\").join("/");
  return "/" + rel.replace(/(^|\/)index\.html$/, "$1");
}

function attrsOf(tag) {
  const out = {};
  for (const m of tag.matchAll(/\s([a-zA-Z_:][\w:.-]*)(?:=(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+)))?/g)) {
    out[m[1].toLowerCase()] = m[2] ?? m[3] ?? m[4] ?? "";
  }
  return out;
}

const noindex = new Set();
for (const file of htmlFiles(DIST)) {
  const html = readFileSync(file, "utf8");
  for (const m of html.matchAll(/<meta\b[^>]*>/gi)) {
    const a = attrsOf(m[0]);
    if (a.name?.toLowerCase() === "robots" && /\bnoindex\b/i.test(a.content ?? "")) {
      noindex.add(routeOf(file));
      break;
    }
  }
}

const raw = readFileSync(SITEMAP, "utf8");
const locs = [...raw.matchAll(/<loc>([^<]+)<\/loc>/g)].map((m) => m[1].trim());

function metaFor(pathname) {
  if (pathname === "/") return { priority: "1.0", changefreq: "weekly" };
  if (
    pathname === "/docs/" ||
    pathname.startsWith("/docs/guide/") ||
    pathname.startsWith("/docs/reference/") ||
    pathname.startsWith("/docs/examples/")
  ) {
    return { priority: "0.8", changefreq: "weekly" };
  }
  if (pathname.startsWith("/docs/design/decisions/") || pathname.startsWith("/docs/research/")) {
    return { priority: "0.5", changefreq: "monthly" };
  }
  return { priority: "0.7", changefreq: "monthly" };
}

const kept = [];
const seen = new Set();
for (const loc of locs) {
  const u = new URL(loc);
  if (seen.has(u.href)) continue;
  seen.add(u.href);
  if (noindex.has(u.pathname) || u.pathname === "/404.html" || u.pathname === "/404/") continue;
  const { priority, changefreq } = metaFor(u.pathname);
  kept.push({ loc: u.href, pathname: u.pathname, priority, changefreq });
}

kept.sort((a, b) => Number(b.priority) - Number(a.priority) || a.pathname.localeCompare(b.pathname));

const xml =
  `<?xml version="1.0" encoding="UTF-8"?>\n` +
  `<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n` +
  kept
    .map(
      (u) =>
        `  <url><loc>${u.loc}</loc><changefreq>${u.changefreq}</changefreq><priority>${u.priority}</priority></url>`,
    )
    .join("\n") +
  `\n</urlset>\n`;

writeFileSync(SITEMAP, xml, "utf8");
console.log(`Sitemap: ${kept.length} indexable URLs (${locs.length - kept.length} noindex excluded).`);
