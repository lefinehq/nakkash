import { component$ } from "@builder.io/qwik";
import type { DocumentHead } from "@builder.io/qwik-city";
import { site } from "../../site.config";

/**
 * A plain placeholder: the landing page's design comes later, from its own
 * review. Until then this page only points at the documentation.
 */
export default component$(() => {
  return (
    <main id="content" class="placeholder">
      <h1>{site.name}</h1>
      <p class="lead">{site.tagline}</p>
      <p>
        Describe a video as a small scene file. nakkash checks it, edits it and
        renders it, with no browser and nothing else to install.
      </p>
      <p class="actions">
        <a class="button primary" href="/docs/guide/install/">
          Install
        </a>
        <a class="button" href="/docs/">
          Read the docs
        </a>
        <a class="button" href={site.repo}>
          Source
        </a>
      </p>
    </main>
  );
});

export const head: DocumentHead = {
  title: "",
  meta: [{ name: "description", content: site.tagline }],
};
