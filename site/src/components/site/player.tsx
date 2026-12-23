import { component$, useSignal, useVisibleTask$ } from "@builder.io/qwik";
import { FILMS, hero } from "~/content/showcase";
import { Icon } from "./icon";

/**
 * The hero's showreel (2026-12-20, Fatih: "Gerçek videolar oynasın"): the five showcase films, one after another,
 * in the window the live editor used to fill (same box, same top edge, so the edge light still sits on it). The
 * page carries only the first film's poster, an image and the page's first paint; `behaviour/player.js` makes the
 * videos after load, plays them muted and inline, pauses them off screen and, under reduced motion or Save-Data,
 * leaves the poster with a play button. It is a tool on the page (`data-tool`): its buttons are the player's own.
 */
export const HeroPlayer = component$(() => {
  const player = useSignal<HTMLElement>();
  const films = FILMS.map((f) => ({ id: f.id, title: f.title, still: f.still ?? 0, ...hero(f) }));
  const first = films[0];
  // eslint-disable-next-line qwik/no-use-visible-task -- the films play from script (no autoplay attribute) once the page has loaded.
  useVisibleTask$(async () => {
    const { startPlayer } = await import("~/behaviour/player.js");
    if (player.value) startPlayer(player.value, films);
  });
  return (
    <div class="win ed ed-a" id="player" data-tool ref={player}>
      <div class="p-stage" id="stage" tabIndex={0} role="group" aria-roledescription="video player" aria-label={`Films made with nakkash, now ${first.title}`}>
        <img
          class="p-poster"
          id="p-poster"
          src={first.poster}
          srcset={`${first.poster} 960w, ${first.posterWide} 1600w`}
          sizes="(max-width: 760px) 100vw, 1132px"
          width={1600}
          height={900}
          alt=""
          fetchPriority="high"
          decoding="async"
        />
        <div class="p-flash" id="p-flash" />
        <button class="p-big glass press" id="p-big" type="button" aria-label="Play the films" hidden>
          <Icon n="play" />
        </button>
        <div class="glyph glass" id="glyph" />
        <div class="prog">
          <i />
        </div>
      </div>
      <div class="bar glass q" id="bar">
        <button class="icon press" id="play" type="button" aria-label="Play">
          <Icon n="play" />
        </button>
        <div class="scrub" id="scrub" role="slider" aria-label="Time" aria-valuemin={0} aria-valuemax={100} aria-valuenow={0} tabIndex={-1}>
          <div class="scrub-fill" />
          <div class="scrub-thumb" />
        </div>
        <span class="tc tnum" id="tc" />
        <span class="sep" />
        <div class="scene-wrap">
          <button class="scene-btn press" id="scene-btn" type="button" aria-haspopup="menu" aria-expanded="false" aria-label={`Film: ${first.title}`}>
            <span id="scene-name">{first.title}</span>
            <Icon n="caret-down" />
          </button>
          <div class="menu glass" id="scene-menu" role="menu" hidden>
            {films.map((f, i) => (
              <button key={f.id} type="button" class={i === 0 ? "mi is-on" : "mi"} role="menuitemradio" data-v={f.id} aria-checked={i === 0 ? "true" : "false"}>
                {f.title}
                <Icon n="check" />
              </button>
            ))}
          </div>
        </div>
      </div>
    </div>
  );
});
