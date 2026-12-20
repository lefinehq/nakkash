/**
 * Structured data (Schema.org JSON-LD) for search engines and AI indexers.
 *
 * Emits a connected `@graph` per page:
 * - Home (`/`): Organization, WebSite, and SoftwareApplication.
 * - Docs (`/docs/...`): Organization, WebSite, TechArticle, BreadcrumbList,
 *   and (on `/docs/guide/faq/`) FAQPage derived directly from the Markdown HTML.
 */
import type { DocumentHeadValue } from "@builder.io/qwik-city";
import { site } from "../../site.config";

const ORIGIN = site.origin.replace(/\/$/, "");
const ORG_ID = `${ORIGIN}/#org`;
const SITE_ID = `${ORIGIN}/#website`;
const OG_IMAGE = `${ORIGIN}${site.ogImage}`;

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

/** Home page Schema.org graph: Organization + WebSite + SoftwareApplication. */
export function homeJsonLd(description: string): Record<string, unknown> {
  return {
    "@context": "https://schema.org",
    "@graph": [
      orgNode(),
      websiteNode(),
      {
        "@type": "SoftwareApplication",
        "@id": `${ORIGIN}/#software`,
        name: site.name,
        applicationCategory: "MultimediaApplication",
        applicationSubCategory: "Motion Graphics Engine",
        operatingSystem: "macOS, Linux",
        softwareVersion: "1.0.0",
        url: `${ORIGIN}/`,
        downloadUrl: `${site.repo}/releases/latest`,
        codeRepository: site.repo,
        license: `${site.repo}/blob/${site.branch}/LICENSE-MIT`,
        image: OG_IMAGE,
        description,
        isAccessibleForFree: true,
        offers: {
          "@type": "Offer",
          price: "0",
          priceCurrency: "USD",
        },
        keywords: [
          "motion graphics engine",
          "programmable video",
          "Rust video renderer",
          "JSON scene format",
          "CLI video rendering",
          "AI motion graphics",
        ],
        author: { "@id": ORG_ID },
        publisher: { "@id": ORG_ID },
      },
    ],
  };
}

/** Documentation page Schema.org graph: TechArticle + BreadcrumbList (+ FAQPage). */
export function docJsonLd(opts: {
  title: string;
  description: string;
  route: string;
  group?: string;
  date?: string;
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
      image: OG_IMAGE,
      inLanguage: "en",
      ...(opts.group ? { articleSection: opts.group } : {}),
      ...(opts.date ? { dateModified: opts.date } : {}),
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
