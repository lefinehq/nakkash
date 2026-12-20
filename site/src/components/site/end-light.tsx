import { component$, useSignal, useVisibleTask$ } from "@builder.io/qwik";
import { LIGHT } from "~/content/light";

/**
 * The light at the end of the home page: the T2d "end" render, a beam rising out of a planet horizon (content/light.ts).
 * On wide screens it stands beside the closing call, on its right; on phones it sits under the button, before the footer
 * (styles/site.css, "the end of the home page"). Decoration: hidden from assistive technology, no pointer.
 *
 * The page carries the poster only, lazy, at the render's half size. `behaviour/end-light.js` makes the 6 s loop once
 * the page has loaded and the light is near the screen, plays it while seen and fades it in over the poster once it
 * plays; under reduced motion it never makes it, and the poster stays.
 */
export const EndLight = component$(() => {
  const el = useSignal<HTMLElement>();
  // On document ready, not on sight: the module waits for the page's load itself, then loads the loop 150 px before it is seen.
  // eslint-disable-next-line qwik/no-use-visible-task -- the loop is made, played and paused from the DOM.
  useVisibleTask$(async () => {
    if (!el.value) return;
    const { wireEndLight } = await import("~/behaviour/end-light.js");
    wireEndLight(el.value, LIGHT);
  }, { strategy: "document-ready" });
  return (
    <div class="end-light" aria-hidden="true" ref={el}>
      <picture>
        <source srcset={LIGHT.poster} type="image/webp" />
        <img src={LIGHT.fallback} alt="" width={LIGHT.w / 2} height={LIGHT.h / 2} decoding="async" loading="lazy" />
      </picture>
    </div>
  );
});
