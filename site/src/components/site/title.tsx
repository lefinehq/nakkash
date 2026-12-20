import { Slot, component$, useSignal, useVisibleTask$ } from "@builder.io/qwik";
import { asset } from "~/content/asset";
import data from "~/content/titles.json";

type Render = { w: number; h: number; ink: number[]; ref: number; min: number; after?: string; sparks: boolean; codec: string; alpha: boolean; start: number; settle: number };
const RENDERS = data.titles as Record<string, Render>;

/** A title's renders in public/titles/: `<slug>` alone, or `<slug>-1`, `<slug>-2`… in order (main, then subtitle). */
const rendersOf = (slug: string) =>
  Object.keys(RENDERS)
    .filter((k) => k === slug || new RegExp(`^${slug}-\\d+$`).test(k))
    .sort((a, b) => Number(a.split("-").pop()) - Number(b.split("-").pop()));

/** Custom properties as strings: a bare number must stay unitless (Qwik may add "px" to a number). */
const vars = (o: Record<string, number>) => Object.fromEntries(Object.entries(o).map(([k, v]) => [k, String(v)]));
const box = (r: Render) => vars({ "--w": r.w, "--h": r.h, "--il": r.ink[0], "--it": r.ink[1], "--ir": r.ink[2], "--ib": r.ink[3], "--ref": r.ref });

/**
 * A page or section title. With a render under public/titles/ (R2, picked
 * 2026-12-19: our palette, rendered by nakkash) the heading stays in the
 * page for readers and search, visually hidden, and a decorative,
 * aria-hidden slot shows the render: a box per video, sized and placed by
 * `styles/titles.css` from the measurements in `content/titles.json`, so it
 * holds its size before anything loads. `behaviour/titles.js`, loaded when a
 * title first comes into view, enters each title once from its final-frame
 * PNG (T3, 2026-12-20; the videos are no longer played) and keeps the sparks
 * alive. Without a render (the gallery's title) it is the Geist heading.
 */
export const Title = component$((props: { level: 1 | 2; slug: string }) => {
  const H = props.level === 1 ? "h1" : "h2";
  const renders = rendersOf(props.slug);
  const slot = useSignal<HTMLElement>();
  // eslint-disable-next-line qwik/no-use-visible-task -- the videos and the spark canvas are driven from the DOM.
  useVisibleTask$(async () => {
    if (!slot.value) return;
    const { wireTitles } = await import("~/behaviour/titles.js");
    wireTitles();
  });
  if (!renders.length) {
    return (
      <H data-title={props.slug}>
        <Slot />
      </H>
    );
  }
  const main = RENDERS[renders[0]];
  return (
    <>
      <H data-title={props.slug} class="sr">
        <Slot />
      </H>
      <div class="tt" data-tt-for={props.slug} aria-hidden="true" ref={slot} style={vars({ "--m-ref": main.ref, "--m-min": main.min, "--m-iw": main.ink[2] - main.ink[0] })}>
        {renders.map((k, i) => {
          const r = RENDERS[k];
          return (
            <div
              key={k}
              class={i ? "tt-box tt-sub" : "tt-box tt-main"}
              data-tt={k}
              data-src={asset(`/titles/${k}.png`)}
              data-after={r.after}
              data-sparks={r.sparks ? "" : undefined}
              data-mp4-type={`video/mp4; codecs="${r.codec}"`}
              data-mp4-alpha={String(r.alpha)}
              data-start={r.start}
              data-settle={r.settle}
              style={box(r)}
            >
              <noscript>
                <img src={asset(`/titles/${k}.png`)} alt="" width={r.w} height={r.h} />
              </noscript>
            </div>
          );
        })}
      </div>
    </>
  );
});
