/**
 * Paths in the repository, and how a repository path becomes a route.
 * Server-side only: the site is built inside the repository, in `site/`.
 */
import { existsSync, statSync } from "node:fs";
import { join, posix, resolve } from "node:path";
import { site } from "../../site.config";

/** The repository's root: the site's parent folder, unless overridden. */
export const REPO_ROOT = resolve(
  process.env.NAKKASH_REPO_ROOT ?? join(process.cwd(), ".."),
);

/** The absolute path of a repository path. */
export function abs(repoPath: string): string {
  return join(REPO_ROOT, repoPath);
}

export function exists(repoPath: string): boolean {
  return existsSync(abs(repoPath));
}

export function isDir(repoPath: string): boolean {
  return exists(repoPath) && statSync(abs(repoPath)).isDirectory();
}

/** Where `docs/media` is served. */
export const MEDIA_PREFIX = "/media/";

/**
 * The route of a Markdown file: `docs/README.md` is `/docs/`,
 * `docs/design/scene-format.md` is `/docs/design/scene-format/`, and a
 * README elsewhere is its folder (`examples/advanced/README.md` is
 * `/docs/examples/advanced/`).
 */
export function routeOf(repoPath: string): string {
  let rest = repoPath.startsWith("docs/")
    ? repoPath.slice("docs/".length)
    : repoPath;
  rest = rest.replace(/(^|\/)README\.md$/, "").replace(/\.md$/, "");
  return rest === "" ? "/docs/" : `/docs/${rest}/`;
}

/** The route of a folder with a generated index (`docs/plans`). */
export function folderRoute(folder: string): string {
  return routeOf(`${folder}/x.md`).replace(/x\/$/, "");
}

/** A repository path resolved against the folder of `from`. */
export function resolveFrom(from: string, target: string): string {
  return posix.normalize(posix.join(posix.dirname(from), target));
}

/** The source link of a repository file or folder. */
export function sourceUrl(repoPath: string): string {
  const kind = isDir(repoPath) ? "tree" : "blob";
  return `${site.repo}/${kind}/${site.branch}/${repoPath.replace(/\/$/, "")}`;
}

export function editUrl(repoPath: string): string {
  return `${site.repo}/edit/${site.branch}/${repoPath}`;
}

