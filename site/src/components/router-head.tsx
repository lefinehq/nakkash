import { component$ } from "@builder.io/qwik";
import { useDocumentHead, useLocation } from "@builder.io/qwik-city";
import { site } from "../../site.config";

/** The page's head: title, description, canonical link and Open Graph tags. */
export const RouterHead = component$(() => {
  const head = useDocumentHead();
  const loc = useLocation();
  const url = new URL(loc.url.pathname, site.origin).href;
  const title = head.title ? `${head.title} – ${site.name}` : site.name;
  const description =
    (head.meta.find((m) => m.name === "description")?.content as string) ??
    site.tagline;

  return (
    <>
      <title>{title}</title>
      <meta name="viewport" content="width=device-width, initial-scale=1" />
      <meta name="color-scheme" content="dark" />
      <meta name="theme-color" content="#000000" />
      <link rel="canonical" href={url} />
      <link rel="icon" href="/favicon.ico" sizes="48x48" />
      <link rel="icon" type="image/svg+xml" href="/favicon.svg" />
      <link rel="apple-touch-icon" href="/apple-touch-icon.png" />
      <meta property="og:type" content="website" />
      <meta property="og:site_name" content={site.name} />
      <meta property="og:title" content={head.title || site.name} />
      <meta property="og:description" content={description} />
      <meta property="og:url" content={url} />
      <meta name="twitter:card" content="summary" />
      <meta name="twitter:title" content={head.title || site.name} />
      <meta name="twitter:description" content={description} />
      {/* a docs page holds its first paint until its content is parsed, so a page change never shows a half page */}
      {loc.url.pathname.startsWith("/docs/") && <link rel="expect" href="#content" {...{ blocking: "render" }} />}
      {head.meta.map((m) => (
        <meta key={m.key} {...m} />
      ))}
      {head.links.map((l) => (
        <link key={l.key} {...l} />
      ))}
    </>
  );
});
