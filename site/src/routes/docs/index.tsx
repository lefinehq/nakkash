import { component$ } from "@builder.io/qwik";
import { routeLoader$, type DocumentHead } from "@builder.io/qwik-city";
import { DocPage } from "~/components/doc-page";
import { pageAt } from "~/content/page";

export const usePage = routeLoader$(async () => (await pageAt("/docs/"))!);

export default component$(() => {
  const page = usePage();
  return <DocPage page={page.value} />;
});

export const head: DocumentHead = ({ resolveValue }) => {
  const page = resolveValue(usePage);
  return {
    title: "Documentation",
    meta: [{ name: "description", content: page.description }],
  };
};
