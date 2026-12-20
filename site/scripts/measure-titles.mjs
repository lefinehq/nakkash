// Measures the title renders in public/titles/ (R2, picked 2026-12-19: our palette, rendered by nakkash; since the
// black ground its extrusion is graphite, take G1, the others in reports/nakkash-landing/qwik-port/theme/) and writes
// src/content/titles.json, which <Title> reads to size and place each video box. `pnpm build` runs it with --check,
// which fails when the JSON no longer matches the PNGs, so a re-render cannot ship with stale boxes.
//
//   node scripts/measure-titles.mjs --from <manifest.json>   first import: take after/sparks/codec from the render's manifest
//   node scripts/measure-titles.mjs                          re-measure, keeping after/sparks/codec from titles.json
//   node scripts/measure-titles.mjs --check                  fail if titles.json differs from a fresh measurement
//   node scripts/measure-titles.mjs --timing                 also re-time the entrances from the WebM files (needs ffmpeg)
//
// Every number is in the render's own pixels, measured on the final-frame PNG (the frame the video holds):
// - ink:   the box of every pixel at least half opaque: the letters' faces and their extrusion;
// - glow:  the box of every pixel above alpha 3/255: ink plus the halo, the most the video ever draws at rest;
// - lines: each run of rows holding a letter face (opaque and bright), as [top, bottom]; its height is the line's
//          visible type size, which the page sets against the old Geist heading's cap height;
// - ref:   the reference line, the shortest line at least 40 % of the tallest (shorter ones are kickers such as
//          "RENDER YOUR"); the page scales a title so this line's height equals the old heading's cap height.
// The entrance's timing, in seconds into the video, keys the page's neighbours to it (behaviour/titles.js). It is
// measured on the decoded WebM (--timing, ffmpeg's libvpx-vp9 keeps the alpha) and carried over by the other modes:
// - start:  the first frame whose ink (alpha >= 128) covers more than 2 % of the final frame's: the letters appear;
// - settle: the first frame from which the ink overlaps the final frame's by at least 95 % (IoU) to the end.
import { readFileSync, writeFileSync } from "node:fs";
import { inflateSync } from "node:zlib";
import { spawnSync } from "node:child_process";

const SITE = new URL("..", import.meta.url).pathname;
const MEDIA = `${SITE}public/titles/`;
const OUT = `${SITE}src/content/titles.json`;

/** An 8-bit RGBA, non-interlaced PNG to { w, h, px } (the only kind the renders write). */
export function decodePng(buf) {
  if (buf.readUInt32BE(0) !== 0x89504e47) throw new Error("not a PNG");
  let o = 8, w = 0, h = 0;
  const idat = [];
  while (o < buf.length) {
    const len = buf.readUInt32BE(o), type = buf.toString("ascii", o + 4, o + 8), data = buf.subarray(o + 8, o + 8 + len);
    if (type === "IHDR") {
      w = data.readUInt32BE(0); h = data.readUInt32BE(4);
      if (data[8] !== 8 || data[9] !== 6 || data[12] !== 0) throw new Error("only 8-bit RGBA, non-interlaced PNGs");
    } else if (type === "IDAT") idat.push(data);
    else if (type === "IEND") break;
    o += 12 + len;
  }
  const raw = inflateSync(Buffer.concat(idat)), stride = w * 4, px = new Uint8Array(w * h * 4);
  for (let y = 0; y < h; y++) {
    const f = raw[y * (stride + 1)], src = raw.subarray(y * (stride + 1) + 1, (y + 1) * (stride + 1));
    for (let x = 0; x < stride; x++) {
      const a = x >= 4 ? px[y * stride + x - 4] : 0, b = y ? px[(y - 1) * stride + x] : 0, c = x >= 4 && y ? px[(y - 1) * stride + x - 4] : 0;
      let v = src[x];
      if (f === 1) v += a;
      else if (f === 2) v += b;
      else if (f === 3) v += (a + b) >> 1;
      else if (f === 4) { const p = a + b - c, pa = Math.abs(p - a), pb = Math.abs(p - b), pc = Math.abs(p - c); v += pa <= pb && pa <= pc ? a : pb <= pc ? b : c; }
      px[y * stride + x] = v & 255;
    }
  }
  return { w, h, px };
}

export function measure({ w, h, px }) {
  const box = (test) => {
    let l = w, t = h, r = 0, b = 0;
    for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) if (test(y * w + x)) { if (x < l) l = x; if (x >= r) r = x + 1; if (y < t) t = y; if (y >= b) b = y + 1; }
    return [l, t, r, b];
  };
  const A = (i) => px[i * 4 + 3], lum = (i) => 0.299 * px[i * 4] + 0.587 * px[i * 4 + 1] + 0.114 * px[i * 4 + 2];
  const face = (i) => A(i) > 230 && lum(i) > 200;
  const lines = [];
  for (let y = 0, run = -1; y <= h; y++) {
    let on = false;
    if (y < h) for (let x = 0; x < w && !on; x++) on = face(y * w + x);
    if (on && run < 0) run = y;
    if (!on && run >= 0) { if (y - run > 8) lines.push([run, y]); run = -1; }
  }
  const hs = lines.map(([a, b]) => b - a), tall = Math.max(...hs);
  const ref = Math.min(...hs.filter((x) => x >= 0.4 * tall));
  return { w, h, ink: box((i) => A(i) >= 128), glow: box((i) => A(i) > 3), lines, ref, min: Math.min(...hs) };
}

/** The entrance's start and settle (see above), from the WebM's alpha. */
export function timing(file, w, h) {
  const r = spawnSync("ffmpeg", ["-v", "error", "-c:v", "libvpx-vp9", "-i", file, "-f", "rawvideo", "-pix_fmt", "rgba", "-"], { maxBuffer: 1 << 30 });
  if (r.status !== 0) throw new Error(`ffmpeg could not decode ${file}: ${r.stderr}`);
  const fr = w * h * 4, n = Math.floor(r.stdout.length / fr), fps = Number(/(\d+(?:\.\d+)?) fps/.exec(spawnSync("ffmpeg", ["-i", file]).stderr)?.[1] ?? 30);
  const ink = (i) => { const m = new Uint8Array(w * h); for (let p = 0; p < w * h; p++) m[p] = r.stdout[i * fr + p * 4 + 3] >= 128; return m; };
  const last = ink(n - 1), total = last.reduce((a, b) => a + b, 0);
  const cov = [], iou = [];
  for (let i = 0; i < n; i++) {
    const m = ink(i);
    let on = 0, and = 0, or = 0;
    for (let p = 0; p < m.length; p++) { on += m[p]; and += m[p] & last[p]; or += m[p] | last[p]; }
    cov.push(on / total); iou.push(and / or);
  }
  const start = cov.findIndex((c) => c > 0.02);
  let settle = n - 1;
  while (settle > 0 && iou[settle - 1] >= 0.95) settle--;
  return { start: +(start / fps).toFixed(3), settle: +(settle / fps).toFixed(3) };
}

const args = process.argv.slice(2);
const from = args.includes("--from") ? JSON.parse(readFileSync(args[args.indexOf("--from") + 1], "utf8")).titles : null;
const old = from ? null : JSON.parse(readFileSync(OUT, "utf8"));
const keep = from
  ? Object.fromEntries(Object.entries(from).map(([k, t]) => [k, { after: t.after, sparks: !!t.sparks, codec: t.mp4_codec, alpha: !!t.mp4_alpha, start: undefined, settle: undefined }]))
  : Object.fromEntries(Object.entries(old.titles).map(([k, t]) => [k, { after: t.after, sparks: t.sparks, codec: t.codec, alpha: t.alpha, start: t.start, settle: t.settle }]));
const titles = {};
for (const [slug, k] of Object.entries(keep)) {
  const m = measure(decodePng(readFileSync(`${MEDIA}${slug}.png`)));
  if (args.includes("--timing") || from) Object.assign(k, timing(`${MEDIA}${slug}.webm`, m.w, m.h));
  titles[slug] = { ...m, ...Object.fromEntries(Object.entries(k).filter(([, v]) => v !== undefined)) };
}
const json = `${JSON.stringify({ note: "Written by scripts/measure-titles.mjs from public/titles/*.png; do not edit by hand.", titles }, null, 1)}\n`;
if (args.includes("--check")) {
  if (readFileSync(OUT, "utf8") !== json) {
    console.error("src/content/titles.json is stale: the title PNGs changed. Run node scripts/measure-titles.mjs and commit it.");
    process.exit(1);
  }
  console.log(`Titles: ${Object.keys(titles).length} renders match src/content/titles.json.`);
} else {
  writeFileSync(OUT, json);
  console.log(`Wrote ${OUT} (${Object.keys(titles).length} titles).`);
}
