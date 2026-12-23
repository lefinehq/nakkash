/**
 * Structured data (Schema.org JSON-LD) for search engines and AI indexers.
 *
 * Emits one connected `@graph` per page, each node once:
 * - Home (`/`): Organization, WebSite, SoftwareSourceCode, and a VideoObject for each showcase film.
 * - Docs (`/docs/...`): Organization, WebSite, TechArticle, BreadcrumbList,
 *   and (on `/docs/guide/faq/`) FAQPage derived directly from the Markdown HTML.
 *
 * Only what is true and checkable goes in. The software is described as source code, not as an
 * application: an application's rich result needs real ratings or reviews, and nakkash has none to give.
 * `scripts/check-seo.mjs` checks the built graphs.
 */
import type { DocumentHeadValue } from "@builder.io/qwik-city";
import { site } from "../../site.config";
import { shareCard } from "./share-card";
import { FILMS, REELS, media, type Film } from "./showcase";

const ORIGIN = site.origin.replace(/\/$/, "");
const ORG_ID = `${ORIGIN}/#org`;
const SITE_ID = `${ORIGIN}/#website`;

/** A site path (or an absolute URL) as an absolute URL on the site's origin. */
const absolute = (path: string) => new URL(path, `${ORIGIN}/`).href;

const orgNode = () => ({
  "@type": "Organization",
  "@id": ORG_ID,
  name: site.author.name,
  url: site.author.url,
  sameAs: ["https://github.com/lefinehq"],
});

const websiteNode = () => ({
  "@type": "WebSite",
  "@id": SITE_ID,
  name: site.name,
  url: `${ORIGIN}/`,
  inLanguage: "en",
  description: site.tagline,
  publisher: { "@id": ORG_ID },
});

export type FaqItem = { question: string; answer: string };

/** Decode basic HTML entities and strip markup to plain text for JSON-LD. */
function plainText(html: string): string {
  return html
    .replace(/<[^>]+>/g, " ")
    .replace(/&nbsp;/g, " ")
    .replace(/&quot;/g, '"')
    .replace(/&#39;|&apos;/g, "'")
    .replace(/&lt;/g, "<")
    .replace(/&gt;/g, ">")
    .replace(/&amp;/g, "&")
    .replace(/\s+/g, " ")
    .trim();
}

/** Extract `<h2>` question/answer pairs from the rendered FAQ page HTML. */
export function extractFaqItems(html: string): FaqItem[] {
  const sections = html.split(/<h2\b[^>]*>/i).slice(1);
  const items: FaqItem[] = [];
  for (const section of sections) {
    const end = section.indexOf("</h2>");
    if (end < 0) continue;
    const question = plainText(section.slice(0, end)).replace(/^#\s*/, "");
    const answer = plainText(section.slice(end + 5));
    if (question && answer) items.push({ question, answer });
  }
  return items;
}

/** Seconds as an ISO 8601 duration, to the whole second (`PT12S`, `PT1M5S`). */
export function isoDuration(seconds: number): string {
  const total = Math.round(seconds);
  const m = Math.floor(total / 60);
  const s = total % 60;
  return `PT${m ? `${m}M` : ""}${s || !m ? `${s}S` : ""}`;
}

/**
 * A showcase film as the page shows it: its card's poster, the 1080p cut its card opens, and the title and line
 * the open view shows.
 */
const filmNode = (f: Film) => {
  const m = media(f);
  return {
    "@type": "VideoObject",
    "@id": `${ORIGIN}/#film-${f.id}`,
    name: f.title,
    description: f.blurb,
    thumbnailUrl: absolute(m.poster),
    contentUrl: absolute(m.full),
    uploadDate: f.published,
    duration: isoDuration(f.seconds),
    inLanguage: "en",
  };
};

/** Home page Schema.org graph: Organization + WebSite + SoftwareSourceCode + the showcase films. */
export function homeJsonLd(description: string): Record<string, unknown> {
  return {
    "@context": "https://schema.org",
    "@graph": [
      orgNode(),
      websiteNode(),
      {
        "@type": "SoftwareSourceCode",
        "@id": `${ORIGIN}/#code`,
        name: site.name,
        description,
        url: `${ORIGIN}/`,
        codeRepository: site.repo,
        programmingLanguage: { "@type": "ComputerLanguage", name: "Rust" },
        // dual-licensed: the workspace's `MIT OR Apache-2.0`, one file each at the repository's root
        license: [`${site.repo}/blob/${site.branch}/LICENSE-MIT`, `${site.repo}/blob/${site.branch}/LICENSE-APACHE`],
        image: shareCard().url,
        isAccessibleForFree: true,
        author: { "@id": ORG_ID },
        publisher: { "@id": ORG_ID },
      },
      ...[...FILMS, ...REELS].map(filmNode),
    ],
  };
}

/**
 * Documentation page Schema.org graph: TechArticle + BreadcrumbList (+ FAQPage). The article carries no date: a
 * page's status line dates its status, and pages change after it, so it is neither when the page was published
 * nor when it last changed.
 */
export function docJsonLd(opts: {
  title: string;
  description: string;
  route: string;
  group?: string;
  faq?: FaqItem[];
}): Record<string, unknown> {
  const url = `${ORIGIN}${opts.route}`;
  const crumbs: { "@type": "ListItem"; position: number; name: string; item: string }[] = [
    { "@type": "ListItem", position: 1, name: site.name, item: `${ORIGIN}/` },
    { "@type": "ListItem", position: 2, name: "Documentation", item: `${ORIGIN}/docs/` },
  ];
  if (opts.route !== "/docs/") {
    crumbs.push({
      "@type": "ListItem",
      position: 3,
      name: opts.title,
      item: url,
    });
  }

  const graph: Record<string, unknown>[] = [
    orgNode(),
    websiteNode(),
    {
      "@type": "TechArticle",
      "@id": `${url}#article`,
      headline: opts.title,
      description: opts.description,
      url,
      image: shareCard().url,
      inLanguage: "en",
      ...(opts.group ? { articleSection: opts.group } : {}),
      isPartOf: { "@id": SITE_ID },
      author: { "@id": ORG_ID },
      publisher: { "@id": ORG_ID },
    },
    {
      "@type": "BreadcrumbList",
      "@id": `${url}#breadcrumb`,
      itemListElement: crumbs,
    },
  ];

  if (opts.faq?.length) {
    graph.push({
      "@type": "FAQPage",
      "@id": `${url}#faq`,
      mainEntity: opts.faq.map((item) => ({
        "@type": "Question",
        name: item.question,
        acceptedAnswer: {
          "@type": "Answer",
          text: item.answer,
        },
      })),
    });
  }

  return {
    "@context": "https://schema.org",
    "@graph": graph,
  };
}

/** Package a Schema.org object as a Qwik DocumentHead script entry. */
export function jsonLdScript(
  data: Record<string, unknown>,
  key = "jsonld",
): NonNullable<DocumentHeadValue["scripts"]>[number] {
  return {
    key,
    props: { type: "application/ld+json" },
    // Escape `<` so JSON strings can never close a `<script>` element.
    script: JSON.stringify(data).replace(/</g, "\\u003c"),
  };
}
