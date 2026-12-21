// The search and share checks on the built site, run by check-site.mjs (and planted by guard-selftest.mjs).
//
// Every indexable page carries a canonical link, a description and the large share card, and its card tags tell
// the truth about the file: the card is a file in the build, its `?v=` is the file's content version, and its
// declared type and size are the file's own. Every indexable page has exactly one JSON-LD script, a graph whose
// nodes each appear once, and the nodes a search engine turns into rich results carry what those need: an
// application needs real ratings or reviews (so the site describes nakkash as source code instead), a video its
// name, thumbnail and upload date, and a video's duration is its file's. Every indexable page links one icon set,
// each link once, at the file's content version, of the type and sizes the file has (the Apple icon 180x180), and the
// manifest's icons, with a 192 and a 512 px PNG, are what it says. The sitemap lists exactly the indexable pages.
import { createHash } from "node:crypto";
import { existsSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";

function tagAttrs(tag) {
  const out = {};
  for (const m of tag.matchAll(/\s([a-zA-Z_:][\w:.-]*)(?:=(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+)))?/g)) {
    out[m[1].toLowerCase()] = (m[2] ?? m[3] ?? m[4] ?? "").replace(/&amp;/g, "&").replace(/&quot;/g, '"');
  }
  return out;
}

/** The type of an image file from its first bytes, and its size in pixels (JPEG and PNG). */
export function imageInfo(buf) {
  if (buf.length > 24 && buf.readUInt32BE(0) === 0x89504e47) {
    return { type: "image/png", width: buf.readUInt32BE(16), height: buf.readUInt32BE(20) };
  }
  if (buf.length > 4 && buf[0] === 0xff && buf[1] === 0xd8) {
    // walk the markers to the first start-of-frame, which holds the height and the width
    let i = 2;
    while (i + 9 < buf.length) {
      if (buf[i] !== 0xff) return { type: "image/jpeg" };
      const marker = buf[i + 1];
      if (marker === 0xff) { i++; continue; }
      if (marker === 0x01 || (marker >= 0xd0 && marker <= 0xd9)) { i += 2; continue; }
      const sof = marker >= 0xc0 && marker <= 0xcf && ![0xc4, 0xc8, 0xcc].includes(marker);
      if (sof) return { type: "image/jpeg", height: buf.readUInt16BE(i + 5), width: buf.readUInt16BE(i + 7) };
      i += 2 + buf.readUInt16BE(i + 2);
    }
    return { type: "image/jpeg" };
  }
  if (buf.length > 12 && buf.toString("latin1", 0, 4) === "RIFF" && buf.toString("latin1", 8, 12) === "WEBP") return { type: "image/webp" };
  return { type: "unknown" };
}

/** An icon file's type and the sizes it holds: a PNG's one size, an ICO's entries, `any` for an SVG. */
export function iconInfo(buf) {
  if (buf.length > 6 && buf.readUInt32BE(0) === 0x00000100) {
    const n = buf.readUInt16LE(4);
    const sizes = Array.from({ length: n }, (_, i) => `${buf[6 + 16 * i] || 256}x${buf[7 + 16 * i] || 256}`);
    return { type: "image/x-icon", sizes: [...new Set(sizes)].sort() };
  }
  if (/^\s*(<\?xml[^>]*>\s*)?<svg\b/.test(buf.toString("utf8", 0, 200))) return { type: "image/svg+xml", sizes: ["any"] };
  const info = imageInfo(buf);
  return { type: info.type, sizes: info.width ? [`${info.width}x${info.height}`] : [] };
}

/** An MP4's length in seconds, from its movie header (`moov/mvhd`), or undefined. */
export function mp4Seconds(buf) {
  const boxes = (start, end) => {
    const out = [];
    for (let i = start; i + 8 <= end; ) {
      let size = buf.readUInt32BE(i);
      const type = buf.toString("latin1", i + 4, i + 8);
      let head = 8;
      if (size === 1) { size = Number(buf.readBigUInt64BE(i + 8)); head = 16; }
      if (size === 0) size = end - i;
      if (size < head) break;
      out.push({ type, body: i + head, end: Math.min(i + size, end) });
      i += size;
    }
    return out;
  };
  const moov = boxes(0, buf.length).find((b) => b.type === "moov");
  const mvhd = moov && boxes(moov.body, moov.end).find((b) => b.type === "mvhd");
  if (!mvhd) return undefined;
  const v1 = buf[mvhd.body] === 1;
  const scale = buf.readUInt32BE(mvhd.body + (v1 ? 20 : 12));
  const length = v1 ? Number(buf.readBigUInt64BE(mvhd.body + 24)) : buf.readUInt32BE(mvhd.body + 16);
  return scale ? length / scale : undefined;
}

/** An ISO 8601 duration (`PT1M5S`) in seconds, or undefined. */
function durationSeconds(d) {
  const m = /^P(?:(\d+)D)?(?:T(?:(\d+)H)?(?:(\d+)M)?(?:(\d+(?:\.\d+)?)S)?)?$/.exec(d ?? "");
  if (!m || d === "P" || d === "PT") return undefined;
  return (+(m[1] ?? 0)) * 86400 + (+(m[2] ?? 0)) * 3600 + (+(m[3] ?? 0)) * 60 + +(m[4] ?? 0);
}

const DATE = /^\d{4}-\d{2}-\d{2}(T\d{2}:\d{2}(:\d{2}(\.\d+)?)?(Z|[+-]\d{2}:\d{2}))?$/;
const APPS = new Set(["SoftwareApplication", "MobileApplication", "WebApplication", "VideoGame"]);
const ARTICLES = new Set(["Article", "TechArticle", "BlogPosting", "NewsArticle"]);
const types = (n) => [].concat(n?.["@type"] ?? []);

export function checkSeo({ DIST, pages, problems, sitemap = true }) {
  const hashes = new Map();
  /** The build file a URL on the site names, checking its `?v=` against the file's content; undefined if none. */
  const siteFile = (where, url, origin) => {
    let u;
    try { u = new URL(url); } catch { problems.push(`${where}: ${url} is not an absolute URL`); return undefined; }
    if (u.origin !== origin) return undefined;
    const file = join(DIST, decodeURIComponent(u.pathname));
    if (!existsSync(file) || !statSync(file).isFile()) { problems.push(`${where}: ${url} is not a file in the build`); return undefined; }
    const v = u.searchParams.get("v");
    if (v) {
      if (!hashes.has(file)) hashes.set(file, createHash("sha256").update(readFileSync(file)).digest("hex"));
      if (!hashes.get(file).startsWith(v)) problems.push(`${where}: ${url} has ?v=${v}, but the file's content version is ${hashes.get(file).slice(0, 10)}`);
    }
    return file;
  };

  const indexable = new Set();
  const cards = new Set();
  const manifests = new Set();
  const counts = {};
  let jsonLdPages = 0;
  for (const [, page] of pages) {
    const head = page.html.match(/<head\b[^>]*>([\s\S]*?)<\/head>/i)?.[1] ?? "";
    const metas = [...head.matchAll(/<meta\b[^>]*>/gi)].map((m) => tagAttrs(m[0]));
    const linksHead = [...head.matchAll(/<link\b[^>]*>/gi)].map((m) => tagAttrs(m[0]));
    const robots = metas.find((a) => a.name?.toLowerCase() === "robots")?.content ?? "";
    if (/\bnoindex\b/i.test(robots)) continue;
    const r = page.route;
    const canonical = linksHead.find((a) => a.rel?.toLowerCase() === "canonical")?.href ?? "";
    if (!/^https?:\/\//i.test(canonical)) { problems.push(`${r}: missing canonical link`); continue; }
    indexable.add(canonical);
    const origin = new URL(canonical).origin;
    const desc = metas.find((a) => a.name?.toLowerCase() === "description")?.content?.trim() ?? "";
    if (!desc) problems.push(`${r}: missing or empty meta description`);

    // the share card: each tag once, and what the tags say is what the file is
    const all = (key, value) => metas.filter((a) => a[key]?.toLowerCase() === value).map((a) => a.content ?? "");
    const one = (key, value) => {
      const found = all(key, value);
      if (found.length > 1) problems.push(`${r}: ${value} appears ${found.length} times`);
      return found[0] ?? "";
    };
    const og = one("property", "og:image");
    const secure = one("property", "og:image:secure_url");
    const type = one("property", "og:image:type");
    const width = one("property", "og:image:width");
    const height = one("property", "og:image:height");
    const alt = one("property", "og:image:alt");
    const twCard = one("name", "twitter:card");
    const twImage = one("name", "twitter:image");
    const twAlt = one("name", "twitter:image:alt");
    if (twCard !== "summary_large_image") problems.push(`${r}: twitter:card must be summary_large_image`);
    if (!og) {
      problems.push(`${r}: missing og:image`);
    } else {
      cards.add(og);
      if (og.startsWith("https:") && secure !== og) problems.push(`${r}: og:image:secure_url is not og:image`);
      if (twImage !== og) problems.push(`${r}: twitter:image is not og:image`);
      if (!alt || twAlt !== alt) problems.push(`${r}: og:image:alt and twitter:image:alt must both say what the card shows`);
      const file = siteFile(`${r}: og:image`, og, origin);
      if (file) {
        const buf = readFileSync(file);
        const info = imageInfo(buf);
        if (type !== info.type) problems.push(`${r}: og:image:type is "${type}", but the card is ${info.type}`);
        if (`${width}x${height}` !== `${info.width}x${info.height}`) problems.push(`${r}: og:image size is ${width}x${height}, but the card is ${info.width}x${info.height}`);
        if (buf.length > 5 * 1024 * 1024) problems.push(`${r}: the card is ${buf.length} bytes, over the 5 MB a large card may be`);
        if (info.width < 300 || info.height < 157 || info.width > 4096 || info.height > 4096) problems.push(`${r}: the card is ${info.width}x${info.height}, outside 300x157 to 4096x4096`);
      }
    }

    // the icon set: one link of each kind, each a file in the build at its content version, of the type and sizes it says
    const iconLinks = linksHead.filter((a) => ["icon", "apple-touch-icon", "manifest"].includes(a.rel?.toLowerCase()));
    const kinds = new Set();
    for (const l of iconLinks) {
      const kind = [l.rel, l.type, l.sizes].filter(Boolean).join(" ");
      if (kinds.has(kind)) problems.push(`${r}: two ${kind} links`);
      kinds.add(kind);
      if (!/[?&]v=/.test(l.href ?? "")) problems.push(`${r}: the ${kind} link ${l.href} has no content version`);
      const file = siteFile(`${r}: ${kind}`, new URL(l.href ?? "", origin).href, origin);
      if (!file) continue;
      if (l.rel === "manifest") { manifests.add(file); continue; }
      const info = iconInfo(readFileSync(file));
      if (l.type && l.type !== info.type) problems.push(`${r}: the ${kind} link says ${l.type}, but the file is ${info.type}`);
      if (l.sizes && [...new Set(l.sizes.split(/\s+/))].sort().join(" ") !== info.sizes.join(" ")) problems.push(`${r}: the ${kind} link says sizes ${l.sizes}, but the file is ${info.sizes.join(" ")}`);
      if (l.rel === "apple-touch-icon" && info.sizes.join(" ") !== "180x180") problems.push(`${r}: the Apple icon is ${info.sizes.join(" ")}, not 180x180`);
    }
    for (const need of ["icon", "apple-touch-icon", "manifest"]) if (!iconLinks.some((l) => l.rel === need)) problems.push(`${r}: no ${need} link`);

    // the structured data: one script, one graph, each node once
    const scripts = [...page.html.matchAll(/<script\b[^>]*type=["']?application\/ld\+json["']?[^>]*>([\s\S]*?)<\/script>/gi)];
    if (scripts.length !== 1) { problems.push(`${r}: ${scripts.length} application/ld+json scripts, not one`); if (!scripts.length) continue; }
    let data;
    try { data = JSON.parse(scripts[0][1]); jsonLdPages++; } catch (err) { problems.push(`${r}: invalid application/ld+json (${err.message})`); continue; }
    const graph = data["@graph"] ?? [data];
    const ids = new Set();
    for (const node of graph) {
      const id = node["@id"];
      if (!id) problems.push(`${r}: a ${types(node).join("/")} node without an @id`);
      else if (ids.has(id)) problems.push(`${r}: the node ${id} appears twice`);
      ids.add(id);
    }
    const walk = (node, at) => {
      if (Array.isArray(node)) return node.forEach((n) => walk(n, at));
      if (!node || typeof node !== "object") return;
      const t = types(node);
      const where = `${r}: ${t.join("/") || "a node"}${node.name ? ` "${node.name}"` : ""}`;
      for (const k of t) counts[k] = (counts[k] ?? 0) + 1;
      if (t.some((k) => APPS.has(k))) {
        if (!node.aggregateRating && !node.review) problems.push(`${where}: an application without real ratings or reviews is an invalid rich result`);
        if (node.offers?.price === undefined) problems.push(`${where}: an application without offers.price`);
      }
      if (t.includes("VideoObject")) {
        for (const k of ["name", "thumbnailUrl", "uploadDate"]) if (!node[k]) problems.push(`${where}: a video without ${k}`);
        if (node.uploadDate && !DATE.test(node.uploadDate)) problems.push(`${where}: uploadDate "${node.uploadDate}" is not an ISO 8601 date with its time zone`);
        const secs = node.duration === undefined ? undefined : durationSeconds(node.duration);
        if (node.duration !== undefined && secs === undefined) problems.push(`${where}: duration "${node.duration}" is not an ISO 8601 duration`);
        for (const u of [].concat(node.thumbnailUrl ?? [])) siteFile(`${where} thumbnailUrl`, u, origin);
        const file = node.contentUrl && siteFile(`${where} contentUrl`, node.contentUrl, origin);
        if (file && secs !== undefined && /\.mp4$/i.test(file)) {
          const real = mp4Seconds(readFileSync(file));
          if (real === undefined) problems.push(`${where}: ${node.contentUrl} has no movie header to measure`);
          else if (Math.abs(real - secs) > 0.5) problems.push(`${where}: duration ${node.duration} but the file is ${real.toFixed(3)} s`);
        }
      }
      if (t.includes("BreadcrumbList")) {
        const items = node.itemListElement ?? [];
        if (items.length < 2) problems.push(`${where}: a breadcrumb trail of ${items.length} item(s)`);
        items.forEach((it, i) => {
          if (it.position !== i + 1 || !it.name || (!it.item && i < items.length - 1)) problems.push(`${where}: item ${i + 1} needs position ${i + 1}, a name and (unless last) an item`);
        });
      }
      if (t.includes("FAQPage")) {
        const qs = node.mainEntity ?? [];
        if (!qs.length) problems.push(`${where}: an FAQ page without questions`);
        for (const q of qs) if (!q.name || !q.acceptedAnswer?.text) problems.push(`${where}: a question without its name or answer`);
      }
      if (t.some((k) => ARTICLES.has(k)) && !node.headline) problems.push(`${where}: an article without a headline`);
      if (typeof node.image === "string") siteFile(`${where} image`, node.image, origin);
      for (const [k, v] of Object.entries(node)) if (k !== "@context" && typeof v === "object") walk(v, at);
    };
    walk(graph, r);
  }

  // the manifest: its icons are files in the build of the type and size it says, with the 192 and 512 px PNGs
  for (const file of manifests) {
    let m;
    try { m = JSON.parse(readFileSync(file, "utf8")); } catch (err) { problems.push(`${file}: not JSON (${err.message})`); continue; }
    const pngs = new Set();
    for (const ic of m.icons ?? []) {
      const f = join(DIST, decodeURIComponent(new URL(ic.src, "https://x").pathname));
      if (!existsSync(f)) { problems.push(`the manifest's icon ${ic.src} is not a file in the build`); continue; }
      const info = iconInfo(readFileSync(f));
      if (info.type !== ic.type || info.sizes.join(" ") !== ic.sizes) problems.push(`the manifest's icon ${ic.src} says ${ic.type} ${ic.sizes}, but the file is ${info.type} ${info.sizes.join(" ")}`);
      if (info.type === "image/png") pngs.add(ic.sizes);
    }
    for (const s of ["192x192", "512x512"]) if (!pngs.has(s)) problems.push(`the manifest has no ${s} PNG icon`);
  }

  // the sitemap lists exactly the indexable pages
  if (sitemap) {
    const path = join(DIST, "sitemap.xml");
    const xml = existsSync(path) ? readFileSync(path, "utf8") : "";
    const locs = new Set([...xml.matchAll(/<loc>([^<]+)<\/loc>/g)].map((m) => m[1].trim()));
    for (const u of indexable) if (!locs.has(u)) problems.push(`dist/sitemap.xml does not list the indexable page ${u}`);
    for (const u of locs) if (!indexable.has(u)) problems.push(`dist/sitemap.xml lists ${u}, which is not an indexable page`);
    if (/<lastmod>/.test(xml)) problems.push("dist/sitemap.xml carries <lastmod>: the build date is not when a page changed");
  }

  const typeList = Object.entries(counts).sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0])).map(([k, n]) => `${k} ${n}`).join(", ");
  return `${indexable.size} indexable pages, ${cards.size} share card(s) (${[...cards].join(", ")}), ${jsonLdPages} with one JSON-LD graph (${typeList}).`;
}
