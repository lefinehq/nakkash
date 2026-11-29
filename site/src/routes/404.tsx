import { component$ } from "@builder.io/qwik";
import type { DocumentHead } from "@builder.io/qwik-city";

export default component$(() => {
  return (
    <main id="content" class="placeholder">
      <h1>Page not found</h1>
      <p class="lead">There is no page at this address.</p>
      <p>
        It may have moved when a document was renamed. Try the search above,
        or start from the <a href="/docs/">documentation home</a>.
      </p>
    </main>
  );
});

export const head: DocumentHead = {
  title: "Page not found",
  meta: [{ name: "robots", content: "noindex" }],
};
