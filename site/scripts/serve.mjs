// Serves the built site (dist/) the way its host does (deploy/wrangler.jsonc): index.html for a folder, 404.html when nothing
// matches, and the headers from dist/_headers (path globs with `*`). `pnpm preview` runs it on port 4185.
import { createServer } from "node:http";
import { createReadStream, existsSync, readFileSync, statSync } from "node:fs";
import { extname, join, normalize } from "node:path";

const DIST = new URL("../dist/", import.meta.url).pathname;
const PORT = Number(process.env.PORT || 4185);
const TYPES = {
  ".html": "text/html; charset=utf-8", ".js": "text/javascript; charset=utf-8", ".css": "text/css; charset=utf-8",
  ".json": "application/json", ".svg": "image/svg+xml", ".png": "image/png", ".jpg": "image/jpeg", ".mp4": "video/mp4",
  ".webm": "video/webm", ".woff2": "font/woff2", ".wasm": "application/wasm", ".txt": "text/plain; charset=utf-8",
};

// _headers: a path line, then indented "Name: value" lines.
const rules = [];
for (const line of readFileSync(join(DIST, "_headers"), "utf8").split("\n")) {
  if (!line.trim() || line.trim().startsWith("#")) continue;
  if (!/^\s/.test(line)) rules.push({ re: new RegExp(`^${line.trim().replace(/[.+?^${}()|[\]\\]/g, "\\$&").replace(/\*/g, ".*")}$`), set: [] });
  else rules.at(-1)?.set.push(line.trim().split(/:\s*/, 2));
}

createServer((req, res) => {
  const path = decodeURIComponent(new URL(req.url, "http://x").pathname);
  let file = normalize(join(DIST, path));
  if (!file.startsWith(DIST)) return res.writeHead(403).end();
  if (existsSync(file) && statSync(file).isDirectory()) {
    if (!path.endsWith("/")) return res.writeHead(308, { Location: `${path}/` }).end();
    file = join(file, "index.html");
  }
  let status = 200;
  if (!existsSync(file)) { status = 404; file = join(DIST, "404.html"); }
  const headers = { "Content-Type": TYPES[extname(file)] ?? "application/octet-stream", "Content-Length": statSync(file).size };
  for (const r of rules) if (r.re.test(path)) for (const [k, v] of r.set) headers[k] = v;
  // byte ranges, as Cloudflare serves them: Safari will not play a video from a server that ignores Range
  const size = headers["Content-Length"], range = status === 200 && /^bytes=(\d*)-(\d*)$/.exec(req.headers.range ?? "");
  headers["Accept-Ranges"] = "bytes";
  if (range && (range[1] || range[2])) {
    const start = range[1] ? Number(range[1]) : Math.max(0, size - Number(range[2])), end = range[1] && range[2] ? Math.min(size - 1, Number(range[2])) : size - 1;
    if (start >= size || start > end) return res.writeHead(416, { "Content-Range": `bytes */${size}` }).end();
    res.writeHead(206, { ...headers, "Content-Length": end - start + 1, "Content-Range": `bytes ${start}-${end}/${size}` });
    return createReadStream(file, { start, end }).pipe(res);
  }
  res.writeHead(status, headers);
  createReadStream(file).pipe(res);
}).listen(PORT, "127.0.0.1", () => console.log(`dist/ on http://127.0.0.1:${PORT}/`));
