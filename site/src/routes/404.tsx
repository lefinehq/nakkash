import { component$ } from "@builder.io/qwik";
import type { DocumentHead } from "@builder.io/qwik-city";
import { Eyebrow } from "~/components/site/icon";

export default component$(() => (
  <main id="content" class="notfound">
    <section class="sec">
      <div class="sec-head">
        <Eyebrow icon="warning" text="Not found" />
        <h1>There is no page at this address.</h1>
        <p>It may have moved when a document was renamed. Search the docs, or start again from one of these.</p>
      </div>
      <div class="hero-cta center">
        <a class="btn ghost press" href="/docs/">Documentation</a>
        <a class="btn ghost press" href="/docs/reference/cli/">Command line</a>
        <a class="btn ghost press" href="/">Home</a>
      </div>
    </section>
  </main>
));

export const head: DocumentHead = {
  title: "Page not found",
  meta: [{ name: "robots", content: "noindex, nofollow" }],
};
