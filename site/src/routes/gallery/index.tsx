import { component$, useSignal, useVisibleTask$ } from "@builder.io/qwik";
import type { DocumentHead } from "@builder.io/qwik-city";
import { Eyebrow, Icon } from "~/components/site/icon";
import { Title } from "~/components/site/title";
import { SceneCard } from "~/components/site/card";
import { SCENES, TAGS, countTag } from "~/content/scenes";

/**
 * The gallery: every scene file as a card, with filter chips and a search
 * field (d2b's gallery.html). The chips were unstyled in the preview; the
 * port gives them d2b's pill and a sliding indicator (site.css, "chips").
 */
export default component$(() => {
  const grid = useSignal<HTMLElement>();
  // eslint-disable-next-line qwik/no-use-visible-task -- the filter animates the grid's DOM.
  useVisibleTask$(async () => {
    const { start } = await import("~/behaviour/gallery.js");
    if (grid.value) start();
  });
  return (
    <main id="content" class="gal">
      <div class="gal-head">
        <Eyebrow icon="squares-four" text={`${SCENES.length} scene files`} />
        <Title level={1} slug="gallery">What you can make</Title>
        <p>Every card is a scene file in the repository.</p>
      </div>
      <div class="gal-tools">
        <label class="find">
          <Icon n="magnifying-glass" />
          <input id="find" placeholder="Filter scenes" spellcheck={false} aria-label="Filter scenes" />
        </label>
        <div class="chips" data-chips="grid" role="group" aria-label="Filter by kind">
          {TAGS.map(([k, t], i) => (
            <button key={k} class={i ? "chip press" : "chip press is-on"} data-filter={k} aria-pressed={i ? "false" : "true"}>
              {t}
              <span class="n">{countTag(k)}</span>
            </button>
          ))}
        </div>
      </div>
      <div class="grid4" id="grid" ref={grid}>
        {SCENES.map((f) => (
          <SceneCard key={f.id} f={f} />
        ))}
      </div>
      <p class="empty" id="empty" hidden>
        No scene matches. Clear the filter or press ⌘K.
      </p>
    </main>
  );
});

export const head: DocumentHead = {
  title: "What you can make",
  meta: [{ name: "description", content: "Every card is a scene file in the nakkash repository." }],
};
