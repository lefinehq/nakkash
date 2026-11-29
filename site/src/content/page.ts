/**
 * What a route loader returns: a page and its neighbours, or the sidebar.
 * Server-side only, called from route loaders at build time.
 */
import { loadDocs, neighbours, type NavGroup, type NavItem } from "./docs";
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
  const page: Page = {
    route: doc.route,
    title: doc.title,
    status: status ? doc.status : undefined,
    date: status ? doc.date : undefined,
    description: doc.description,
    toc: doc.toc,
    html: doc.html,
    editUrl: doc.editUrl,
    sourceUrl: doc.sourceUrl,
    search: doc.search,
    group,
    ...neighbours(order, navRoute ?? route),
  };
  return page;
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
