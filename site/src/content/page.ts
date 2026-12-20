/**
 * What a route loader returns: a page and its neighbours, or the sidebar.
 * Server-side only, called from route loaders at build time.
 */
import { loadDocs, neighbours, type NavGroup, type NavItem } from "./docs";
import { gallery } from "./media";
import type { Heading } from "./markdown";

export type Page = {
  route: string;
  title: string;
  status?: string;
  date?: string;
  description: string;
  toc: Heading[];
  html: string;
  editUrl: string;
  sourceUrl: string;
  search: boolean;
  group?: string;
  prev?: NavItem;
  next?: NavItem;
};

export async function pageAt(route: string): Promise<Page | undefined> {
  const { byRoute, nav, order } = await loadDocs();
  const doc = byRoute.get(route);
  if (!doc) return undefined;
  // A page in an indexed folder sits under its folder's entry.
  const navRoute = doc.folder
    ? order.find((i) => i.route !== "/docs/" && doc.route.startsWith(i.route))?.route
    : route;
  const navGroup = nav.find((g) => g.items.some((i) => i.route === navRoute));
  const group = navGroup?.title;
  // The status line shows only where the group asks for it.
  const status = navGroup?.status ?? false;
  const isGallery = doc.route === "/docs/guide/gallery/";
  const page: Page = {
    route: doc.route,
    title: doc.title,
    status: status ? doc.status : undefined,
    date: status ? doc.date : undefined,
    description: isGallery
      ? "Five flagship motion films and four vertical reels rendered natively by nakkash."
      : doc.description,
    toc: isGallery
      ? [
          { level: 2, id: "showcase-films", text: "Showcase films" },
          { level: 2, id: "short-reels", text: "Short reels" },
          { level: 2, id: "render-one-yourself", text: "Render one yourself" },
        ]
      : doc.toc,
    html: filmsForGifs(doc.html),
    editUrl: doc.editUrl,
    sourceUrl: doc.sourceUrl,
    search: doc.search,
    group,
    ...neighbours(order, navRoute ?? route),
  };
  return page;
}

/**
 * A GIF from `docs/media` that has a film beside it (`media.ts`) is shown
 * as that film: a poster, then H.264 that plays in view, at a fraction of
 * the GIF's weight. GitHub keeps showing the GIF.
 */
function filmsForGifs(html: string): string {
  const films = new Map(gallery().filter((f) => f.mp4).map((f) => [f.id, f]));
  return html.replace(/<img src="\/media\/[\w-]+\/([\w-]+)\.gif" alt="([^"]*)"[^>]*>/g, (all, id: string, alt: string) => {
    const f = films.get(id);
    if (!f) return all;
    return `<video class="doc-film" data-film="view" muted loop playsinline preload="none" poster="${f.poster}" width="${f.w}" height="${f.h}" aria-label="${alt}">${f.webm ? `<source src="${f.webm}" type="video/webm">` : ""}<source src="${f.mp4}" type="video/mp4"></video>`;
  });
}

export async function sidebarNav(): Promise<NavGroup[]> {
  return (await loadDocs()).nav;
}

/** Every route under `/docs/` but the docs home, for static generation. */
export async function docRoutes(): Promise<string[]> {
  const { byRoute } = await loadDocs();
  return [...byRoute.keys()]
    .filter((r) => r !== "/docs/")
    .map((r) => r.slice("/docs/".length, -1));
}
