import { component$, useSignal, useVisibleTask$ } from "@builder.io/qwik";
import { EDGE } from "~/content/light";

/**
 * An edge light: a T2c/T2d render that lights the top edge of a page element as an eclipse (content/light.ts, EDGE).
 * It sits inside the element it lights (or, for the hero, inside the film window's wrap): pinned by its bottom to the
 * element's top edge and moved down by the render's below-the-edge share, 125 % of the element's width, so the drawn
 * edge stays on the real one at every width. The element paints over it (styles/light.css). Decoration: hidden from
 * assistive technology, no pointer.
 *
 * The page carries the posters only (the narrow one by `<source media>`). `behaviour/edge-light.js` makes the 8 s loop
 * after the page has loaded, once the light is near the screen, plays it while seen and fades it in over the poster;
 * it picks the narrow loop under the same breakpoint and swaps it when the width crosses it. Under reduced motion it is
 * never made, and the poster stays. By default `behaviour/gpu-light.js` draws the light live in a canvas over the
 * poster instead, from the render's own light field.
 */
export const EdgeLight = component$(({ spot, first }: { spot: keyof typeof EDGE; first?: boolean }) => {
  const el = useSignal<HTMLElement>();
  const S = EDGE[spot];
  // eslint-disable-next-line qwik/no-use-visible-task -- the loop is made, played and paused from the DOM.
  useVisibleTask$(async () => {
    const box = el.value;
    if (!box) return;
    const media = async () => {
      const { wireEdgeLight } = await import("~/behaviour/edge-light.js");
      wireEdgeLight(box, EDGE[spot]);
    };
    // the light drawn live (root.tsx sets `data-gl` unless `?gl=0`), the media path only where no GPU path draws
    if (document.documentElement.dataset.gl) {
      const { wireGpuLight } = await import("~/behaviour/gpu-light.js");
      wireGpuLight(box, { kind: spot, spec: EDGE[spot] }, media);
    } else await media();
  }, { strategy: "document-ready" });
  const style = {
    "--ar": `${S.wide.w} / ${S.wide.h}`,
    "--edge": String(S.wide.edge),
    "--ar-n": `${S.narrow.w} / ${S.narrow.h}`,
    "--edge-n": String(+S.narrow.edge.toFixed(6)),
    "--fade": `${S.fade * 100}%`,
    // the side fade, in the light's own width: the element spans its middle 80 %
    "--si": `${S.side.inset}px`,
    "--sr": `${+(S.side.ramp * 80).toFixed(4)}%`,
  };
  return (
    <div class={`el el-${spot}`} aria-hidden="true" ref={el} style={style}>
      <picture>
        <source media={S.narrow.media} srcset={S.narrow.poster} type="image/webp" />
        <source media={S.narrow.media} srcset={S.narrow.fallback} type="image/jpeg" />
        <source srcset={S.wide.poster} type="image/webp" />
        <img
          src={S.wide.fallback}
          alt=""
          width={S.wide.w / 2}
          height={S.wide.h / 2}
          decoding="async"
          {...(first ? { fetchPriority: "high" as const } : { loading: "lazy" as const })}
        />
      </picture>
    </div>
  );
});
