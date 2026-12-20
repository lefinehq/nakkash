import { component$ } from "@builder.io/qwik";
import {
  routeLoader$,
  type DocumentHead,
  type StaticGenerateHandler,
} from "@builder.io/qwik-city";
import { DocPage } from "~/components/doc-page";
import { AgentsStart } from "~/components/docs/agents";
import { DocsGallery } from "~/components/docs/gallery";
import { docRoutes, pageAt } from "~/content/page";
import { docJsonLd, extractFaqItems, jsonLdScript } from "~/content/seo";

export const usePage = routeLoader$(async ({ params, status }) => {
  const page = await pageAt(`/docs/${params.slug}/`);
  if (!page) status(404);
  return page ?? null;
});

export default component$(() => {
  const page = usePage();
  if (!page.value) {
    return (
      <main id="content" class="doc">
        <h1>Page not found</h1>
        <p>
          There is no document here. Start from the{" "}
          <a href="/docs/">documentation home</a>.
        </p>
      </main>
    );
  }
  const isGallery = page.value.route === "/docs/guide/gallery/";
  return (
    <DocPage page={page.value} hideProse={isGallery}>
      {page.value.route === "/docs/guide/for-agents/" && <AgentsStart />}
      {isGallery && <DocsGallery />}
    </DocPage>
  );
});

export const onStaticGenerate: StaticGenerateHandler = async () => {
  return { params: (await docRoutes()).map((slug) => ({ slug })) };
};

export const head: DocumentHead = ({ resolveValue }) => {
  const page = resolveValue(usePage);
  if (!page) {
    return {
      title: "Page not found",
      meta: [
        { name: "description", content: "There is no nakkash document at this address." },
        { name: "robots", content: "noindex, nofollow" },
      ],
    };
  }
  const description =
    page.description?.trim() || `${page.title} — nakkash motion graphics engine documentation.`;
  const meta: { name: string; content: string }[] = [{ name: "description", content: description }];
  // Historical implementation plans (`search: false` in site.config.ts) stay navigable but out of search indices.
  if (!page.search) meta.push({ name: "robots", content: "noindex, follow" });
  const faq = page.route === "/docs/guide/faq/" ? extractFaqItems(page.html) : undefined;
  return {
    title: page.title,
    meta,
    scripts: [
      jsonLdScript(
        docJsonLd({
          title: page.title,
          description,
          route: page.route,
          group: page.group,
          date: page.date,
          faq,
        }),
      ),
    ],
  };
};
