import VERSIONS from "./asset-versions.json";

/**
 * A file under public/titles/, public/media/ or public/icons/, or a root icon file, as the page asks for it: its path
 * plus `?v=` and a hash of its content (scripts/asset-versions.mjs). Their names carry no hash and they are cached, so without
 * the version a re-render under the same name would show the old file. A path the map does not know is returned as is.
 */
export const asset = (path: string): string => {
  const v = (VERSIONS as Record<string, string>)[path];
  return v ? `${path}?v=${v}` : path;
};
