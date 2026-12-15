import { component$ } from "@builder.io/qwik";
import type { DocumentHead } from "@builder.io/qwik-city";
import { Opening } from "~/components/ui/opening";
import { Pill } from "~/components/ui/pill";

export default component$(() => {
  return (
    <main id="content" class="notfound">
      <Opening as="h1" label="Not found" title="There is no page at this address. It may have moved when a document was renamed." />
      <p class="actions">
        <Pill href="/docs/">Documentation</Pill>
        <Pill href="/">Home</Pill>
      </p>
    </main>
  );
});

export const head: DocumentHead = {
  title: "Page not found",
  meta: [{ name: "robots", content: "noindex" }],
};
