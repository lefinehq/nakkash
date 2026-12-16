/**
 * Serves the repository's `docs/media` folder at `/media/`: read in place
 * while developing, and written into the client build. The files are never
 * copied into the site's source.
 * The site's gallery and chapters read their films from here
 * (`src/content/media.ts`).
 */
import { createReadStream, readdirSync, readFileSync, statSync } from "node:fs";
import { extname, join, relative, resolve } from "node:path";
import type { Plugin } from "vite";

const TYPES: Record<string, string> = {
  ".gif": "image/gif",
  ".png": "image/png",
  ".jpg": "image/jpeg",
  ".svg": "image/svg+xml",
  ".mp4": "video/mp4",
  ".webp": "image/webp",
  ".webm": "video/webm",
  ".json": "application/json",
};

function files(dir: string): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const path = join(dir, entry.name);
    return entry.isDirectory() ? files(path) : [path];
  });
}

export function repoMedia(): Plugin {
  const repo = resolve(process.env.NAKKASH_REPO_ROOT ?? "..");
  const root = resolve(repo, "docs/media");
  let ssr = false;
  return {
    name: "nakkash-repo-media",
    configResolved(config) {
      ssr = Boolean(config.build.ssr);
    },
    configureServer(server) {
      server.middlewares.use("/media", (req, res, next) => {
        const url = decodeURIComponent(req.url ?? "").split("?")[0];
        const path = resolve(root, `.${url}`);
        if (!path.startsWith(root)) return next();
        try {
          if (!statSync(path).isFile()) return next();
        } catch {
          return next();
        }
        res.setHeader("Content-Type", TYPES[extname(path)] ?? "application/octet-stream");
        createReadStream(path).pipe(res);
      });
    },
    generateBundle() {
      if (ssr) return;
      for (const path of files(root)) {
        this.emitFile({
          type: "asset",
          fileName: `media/${relative(root, path).split("\\").join("/")}`,
          source: readFileSync(path),
        });
      }
    },
  };
}
