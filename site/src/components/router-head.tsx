import { component$ } from "@builder.io/qwik";
import { useDocumentHead, useLocation } from "@builder.io/qwik-city";
import { site } from "../../site.config";
import { shareCard } from "~/content/share-card";
import { asset } from "~/content/asset";

/** The page's head: title, description, canonical link, Open Graph, Twitter Card and JSON-LD. */
export const RouterHead = component$(() => {
  const head = useDocumentHead();
  const loc = useLocation();
  const pathname = loc.url.pathname;
  const url = new URL(pathname, site.origin).href;
  const title = head.title
    ? head.title.startsWith(site.name)
      ? head.title
      : `${head.title} – ${site.name}`
    : site.name;
  const rawDesc = (head.meta.find((m) => m.name === "description")?.content as string | undefined)?.trim();
  const description = rawDesc || site.tagline;
  const robots =
    (head.meta.find((m) => m.name === "robots")?.content as string | undefined) ||
    "index, follow, max-image-preview:large, max-snippet:-1, max-video-preview:-1";
  const isNoIndex = robots.includes("noindex");
  // The share card: the site's one card (`site.ogImage`), unless the page names its own `og:image`; then its type,
  // size and alt come from the page too, never from the default card (scripts/check-seo.mjs checks them on the file).
  const prop = (p: string) => head.meta.find((m) => m.property === p)?.content as string | undefined;
  const ownImage = prop("og:image");
  const card = ownImage
    ? {
        url: new URL(ownImage, site.origin).href,
        type: prop("og:image:type"),
        width: prop("og:image:width"),
        height: prop("og:image:height"),
        alt: prop("og:image:alt"),
      }
    : shareCard();
  const ogType = pathname.startsWith("/docs/") ? "article" : "website";

  const managedNames = new Set(["description", "robots"]);
  const managedProps = new Set([
    "og:image",
    "og:image:secure_url",
    "og:image:type",
    "og:image:width",
    "og:image:height",
    "og:image:alt",
  ]);
  const extraMeta = head.meta.filter(
    (m) => !(m.name && managedNames.has(m.name)) && !(m.property && managedProps.has(m.property)),
  );

  return (
    <>
      <title>{title}</title>
      <meta name="viewport" content="width=device-width, initial-scale=1" />
      <meta name="description" content={description} />
      <meta name="robots" content={robots} />
      <meta name="color-scheme" content="dark" />
      <meta name="theme-color" content="#000000" />
      {!isNoIndex && <link rel="canonical" href={url} />}
      {/* The icon (src/brand/index.ts), one link per file, each with its content version so a new icon is a new URL:
          the ICO keeps 16, 32 and 48 px at the root, the 32 and 48 px PNGs are the ICO's own entries, the SVG comes
          last so browsers that read SVG prefer it, and the manifest names the 192 and 512 px PNGs. */}
      <link rel="icon" href={asset("/favicon.ico")} sizes="16x16 32x32 48x48" />
      <link rel="icon" type="image/png" sizes="32x32" href={asset("/icons/favicon-32.png")} />
      <link rel="icon" type="image/png" sizes="48x48" href={asset("/icons/favicon-48.png")} />
      <link rel="icon" type="image/svg+xml" sizes="any" href={asset("/favicon.svg")} />
      <link rel="apple-touch-icon" sizes="180x180" href={asset("/apple-touch-icon.png")} />
      <link rel="manifest" href={asset("/site.webmanifest")} />
      <meta property="og:type" content={ogType} />
      <meta property="og:locale" content="en_US" />
      <meta property="og:site_name" content={site.name} />
      <meta property="og:title" content={title} />
      <meta property="og:description" content={description} />
      <meta property="og:url" content={url} />
      <meta property="og:image" content={card.url} />
      {card.url.startsWith("https:") && <meta property="og:image:secure_url" content={card.url} />}
      {card.type && <meta property="og:image:type" content={card.type} />}
      {card.width && <meta property="og:image:width" content={String(card.width)} />}
      {card.height && <meta property="og:image:height" content={String(card.height)} />}
      {card.alt && <meta property="og:image:alt" content={card.alt} />}
      <meta name="twitter:card" content="summary_large_image" />
      <meta name="twitter:title" content={title} />
      <meta name="twitter:description" content={description} />
      <meta name="twitter:image" content={card.url} />
      {card.alt && <meta name="twitter:image:alt" content={card.alt} />}
      {/* a docs page holds its first paint until its content is parsed, so a page change never shows a half page */}
      {pathname.startsWith("/docs/") && <link rel="expect" href="#content" {...{ blocking: "render" }} />}
      {extraMeta.map((m) => (
        <meta key={m.key} {...m} />
      ))}
      {head.links.map((l) => (
        <link key={l.key} {...l} />
      ))}
      {head.scripts.map((s) => (
        <script key={s.key} {...s.props} dangerouslySetInnerHTML={s.script} />
      ))}
    </>
  );
});
