import { component$ } from "@builder.io/qwik";
import type { DocumentHead } from "@builder.io/qwik-city";

export default component$(() => (
  <main id="content" class="notfound">
    <div class="wrap">
      <div class="rail notfound-in">
        <p class="label">// not found</p>
        <h1>There is no page at this address.</h1>
        <p class="lead">It may have moved when a document was renamed. Search the docs, or start again from one of these.</p>
        <p class="acts">
          <a class="btn btn-line" href="/docs/">Documentation</a>
          <a class="btn btn-line" href="/docs/reference/cli/">Command line</a>
          <a class="btn btn-line" href="/">Home</a>
        </p>
      </div>
    </div>
  </main>
));

export const head: DocumentHead = {
  title: "Page not found",
  meta: [{ name: "robots", content: "noindex" }],
};
