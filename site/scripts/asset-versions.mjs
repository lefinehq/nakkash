// Writes src/content/asset-versions.json: a short content hash for every file under public/titles/, public/media/ and
// public/icons/, and for the icon files browsers also look for at the root (FILES).
// Those files keep their names (no hash in them) and are cached (public/_headers, and browsers keep icons long), so a
// re-render under the same name would show the old file for a while. The site asks for them through `asset()` (src/content/asset.ts),
// which appends `?v=<hash>`: a changed file is a new URL, an unchanged one stays cached.
//
// `pnpm build` and `pnpm dev` run it first; the JSON is generated, not committed (.gitignore).
import { createHash } from "node:crypto";
import { readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { join, relative } from "node:path";

const SITE = new URL("..", import.meta.url).pathname;
const PUBLIC = join(SITE, "public");
const OUT = join(SITE, "src/content/asset-versions.json");
const ROOTS = ["titles", "media", "icons"];
/** Root files the head links with their version: the icon set (router-head.tsx) and the manifest that names it. */
const FILES = ["favicon.ico", "favicon.svg", "apple-touch-icon.png", "site.webmanifest"];

const walk = (dir) => readdirSync(dir).flatMap((n) => {
  const p = join(dir, n);
  return statSync(p).isDirectory() ? walk(p) : n.startsWith(".") ? [] : [p];
});
const versions = {};
for (const root of ROOTS) {
  for (const file of walk(join(PUBLIC, root)).sort()) {
    versions[`/${relative(PUBLIC, file)}`] = createHash("sha256").update(readFileSync(file)).digest("hex").slice(0, 10);
  }
}
for (const name of FILES) {
  versions[`/${name}`] = createHash("sha256").update(readFileSync(join(PUBLIC, name))).digest("hex").slice(0, 10);
}
writeFileSync(OUT, `${JSON.stringify(versions, null, 1)}\n`);
console.log(`Asset versions: ${Object.keys(versions).length} files under ${ROOTS.map((r) => `public/${r}/`).join(", ")} and ${FILES.length} at the root.`);
