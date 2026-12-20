import { component$ } from "@builder.io/qwik";
import { routeLoader$, type DocumentHead } from "@builder.io/qwik-city";
import { DocPage } from "~/components/doc-page";
import { pageAt, sidebarNav } from "~/content/page";
import { docJsonLd, jsonLdScript } from "~/content/seo";

export const usePage = routeLoader$(async () => (await pageAt("/docs/"))!);
export const useSections = routeLoader$(async () => {
  const nav = await sidebarNav();
  const pick = (routes: string[]) =>
    routes.map((r) => nav.flatMap((g) => g.items).find((i) => i.route === r)).filter((i): i is NonNullable<typeof i> => !!i);
  return [
    { label: "start", title: "Start", items: pick(["/docs/guide/install/", "/docs/guide/first-render/", "/docs/guide/getting-started/"]) },
    { label: "agents", title: "Hand it to an agent", items: pick(["/docs/guide/for-agents/", "/docs/guide/from-scratch/", "/docs/guide/fill-a-template/"]) },
    { label: "reference", title: "Look it up", items: pick(["/docs/reference/cli/", "/docs/design/scene-format/", "/docs/reference/scene-catalogue/", "/docs/compatibility/"]) },
    { label: "films", title: "See what it makes", items: pick(["/docs/guide/gallery/", "/docs/examples/showcase/", "/docs/examples/advanced/"]) },
  ].filter((s) => s.items.length);
});

export default component$(() => {
  const page = usePage();
  const sections = useSections();
  return (
    <DocPage page={page.value}>
      <section class="doc-home" aria-label="Sections" data-pagefind-ignore>
        {sections.value.map((s) => (
          <div class="doc-home-cell" key={s.label}>
            <p class="label">// {s.label}</p>
            <h2>{s.title}</h2>
            <ul>
              {s.items.map((i) => (
                <li key={i.route}>
                  <a href={i.route}>{i.title}</a>
                </li>
              ))}
            </ul>
          </div>
        ))}
      </section>
    </DocPage>
  );
});

export const head: DocumentHead = ({ resolveValue }) => {
  const page = resolveValue(usePage);
  const description =
    page.description ||
    "Guides, CLI reference, JSON scene format specification, and examples for nakkash, the open-source motion graphics engine in Rust.";
  return {
    title: "Documentation",
    meta: [{ name: "description", content: description }],
    scripts: [
      jsonLdScript(
        docJsonLd({
          title: "Documentation",
          description,
          route: "/docs/",
          group: "Guide",
        }),
      ),
    ],
  };
};
