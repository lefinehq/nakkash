import { component$, useSignal, useVisibleTask$ } from "@builder.io/qwik";
import { FILMS, REELS, media, type Film } from "~/content/showcase";
import { Icon } from "./icon";

/**
 * The showcase (2026-12-20): five 16:9 films and four 9:16 reels made with
 * nakkash, mixed (Fatih: "karışık", the reels keep their height, the names
 * never wrap; the top film not wide, 2026-12-20). Two rows, each a pair of
 * reels and a stack of films (three, then two), the reels as tall as the stack (styles: the
 * showcase block in site.css). A card shows its poster first;
 * `behaviour/showcase.js` loads and plays its loop while it is in view
 * (never under reduced motion), and a click opens the 1080p cut.
 */
const F = Object.fromEntries([...FILMS, ...REELS].map((f) => [f.id, f]));

export const Showcase = component$(() => {
  const root = useSignal<HTMLElement>();
  // eslint-disable-next-line qwik/no-use-visible-task -- plays the loops in view and opens the window.
  useVisibleTask$(async () => {
    const { startShowcase } = await import("~/behaviour/showcase.js");
    if (root.value) startShowcase(root.value, [...FILMS, ...REELS].map((f) => ({ ...f, ...media(f) })));
  });
  const card = (f: Film, cls: string) => {
    const m = media(f);
    return (
      <a key={f.id} class={cls} style={{ "--ar": f.tall ? "0.5625" : "1.7778" }} href={m.full} data-sc={f.id} aria-label={`${f.title}, ${f.kind}. Play the film`}>
        <span class="sc-m">
          <video data-src={m.loop} poster={m.poster} muted loop playsInline preload="none" disablePictureInPicture aria-hidden="true" width={f.tall ? 540 : 960} height={f.tall ? 960 : 540} />
          <span class="sc-play" aria-hidden="true">
            <Icon n="play" />
          </span>
        </span>
        <span class="sc-cap">
          <b>{f.title}</b>
          <span>{f.kind}</span>
        </span>
      </a>
    );
  };
  return (
    <div class="sc-mix" ref={root} data-tt-in="each">
      <div class="sc-row three">
        {card(F["wj-json"], "sc-card tall")}
        <div class="sc-stack">
          {card(F.koma, "sc-card")}
          {card(F.velo, "sc-card")}
          {card(F.solis, "sc-card")}
        </div>
        {card(F["wj-native"], "sc-card tall")}
      </div>
      <div class="sc-row flip">
        <div class="sc-stack">
          {card(F.lumen, "sc-card")}
          {card(F.forma, "sc-card")}
        </div>
        {card(F["wj-check"], "sc-card tall")}
        {card(F["wj-agents"], "sc-card tall")}
      </div>
    </div>
  );
});
