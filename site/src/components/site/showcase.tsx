import { component$, useSignal, useVisibleTask$ } from "@builder.io/qwik";
import { FILMS, REELS, media, type Film } from "~/content/showcase";
import { Icon } from "./icon";

/**
 * The showcase (2026-12-20): five films made with nakkash, two across and
 * three under them, every card at the films' 16:9; under them the four 9:16
 * reels, four across. A card shows its poster
 * first; `behaviour/showcase.js` loads and plays its loop while it is in
 * view (never under reduced motion), and a click opens the 1080p cut in a
 * window with its controls.
 */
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
      <a key={f.id} class={cls} href={m.full} data-sc={f.id} aria-label={`${f.title}, ${f.kind}. Play the film`}>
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
    <div class="sc-wrap" ref={root} data-tt-in="each">
      <div class="sc">{FILMS.map((f, i) => card(f, i < 2 ? "sc-card wide" : "sc-card"))}</div>
      <div class="sc sc-reels">{REELS.map((f) => card(f, "sc-card tall"))}</div>
    </div>
  );
});
