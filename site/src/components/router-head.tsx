import { component$ } from "@builder.io/qwik";
import { useDocumentHead, useLocation } from "@builder.io/qwik-city";
import { site } from "../../site.config";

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
  const ogImagePath =
    (head.meta.find((m) => m.property === "og:image")?.content as string | undefined) || site.ogImage;
  const ogImage = new URL(ogImagePath, site.origin).href;
  const ogImageAlt =
    (head.meta.find((m) => m.property === "og:image:alt")?.content as string | undefined) || site.ogImageAlt;
  const ogType = pathname.startsWith("/docs/") ? "article" : "website";

  const managedNames = new Set(["description", "robots"]);
  const managedProps = new Set(["og:image", "og:image:alt"]);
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
      <link rel="manifest" href="/site.webmanifest" />
      <link rel="icon" href="/favicon.ico" sizes="48x48" />
      <link rel="icon" type="image/svg+xml" href="/favicon.svg" />
      <link rel="apple-touch-icon" href="/apple-touch-icon.png" />
      <meta property="og:type" content={ogType} />
      <meta property="og:locale" content="en_US" />
      <meta property="og:site_name" content={site.name} />
      <meta property="og:title" content={title} />
      <meta property="og:description" content={description} />
      <meta property="og:url" content={url} />
      <meta property="og:image" content={ogImage} />
      <meta property="og:image:secure_url" content={ogImage} />
      <meta property="og:image:type" content="image/png" />
      <meta property="og:image:width" content="1200" />
      <meta property="og:image:height" content="630" />
      <meta property="og:image:alt" content={ogImageAlt} />
      <meta name="twitter:card" content="summary_large_image" />
      <meta name="twitter:title" content={title} />
      <meta name="twitter:description" content={description} />
      <meta name="twitter:image" content={ogImage} />
      <meta name="twitter:image:alt" content={ogImageAlt} />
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
