import { component$, useSignal, useVisibleTask$ } from "@builder.io/qwik";
import { EDITOR_SCENES } from "~/content/site";
import { Icon } from "./icon";

const Scrub = () => (
  <div class="scrub" id="scrub" role="slider" aria-label="Time" tabIndex={-1}>
    <div class="scrub-span" id="scrub-span" />
    <div class="scrub-fill" />
    <div class="scrub-thumb" />
  </div>
);

/**
 * The live editor (d2b's editor A): nakkash's engine compiled to
 * WebAssembly, drawing in four workers. The markup is static; the engine,
 * its worker and `behaviour/live.js` load only when the player first comes
 * into view. It is a tool on the page (`data-tool`): its buttons are the
 * tool's own, not the page's actions.
 */
export const LiveEditor = component$(() => {
  const player = useSignal<HTMLElement>();
  // eslint-disable-next-line qwik/no-use-visible-task -- the engine draws into canvases in workers.
  useVisibleTask$(async () => {
    const { start } = await import("~/behaviour/live.js");
    if (player.value) start(player.value);
  });
  return (
    <div class="win ed ed-a" id="player" data-ed="a" data-tool ref={player}>
      <div class="p-stage" id="stage" tabIndex={0} aria-label="Live engine output">
        <canvas id="hero-cv" width={960} height={540} aria-hidden="true" />
        <div class="p-load" id="p-load">
          <span class="spin" />
        </div>
        <div class="p-flash" id="p-flash" />
        <div class="t-box" id="tbox" />
        <div class="glyph glass" id="glyph" />
        <label class="t-edit glass" id="tedit">
          <Icon n="text-aa" />
          <input id="field-in" value="Every letter" maxLength={24} spellcheck={false} autoComplete="off" aria-label="Text of the layer" />
        </label>
        <div class="prog">
          <i />
        </div>
      </div>
      <div class="peek glass" id="peek">
        {[0, 1, 2].map((i) => (
          <button key={i} class="tile press" data-i={i} aria-label={`Use variant ${i + 1}`}>
            <canvas width={384} height={216} />
            <kbd class="kbd">{i + 1}</kbd>
          </button>
        ))}
      </div>
      <div class="bar glass q" id="bar">
        <button class="icon press" id="play" aria-label="Pause">
          <Icon n="pause" />
        </button>
        <Scrub />
        <span class="tc tnum" id="tc" />
        <span class="sep" />
        <div class="scene-wrap">
          <button class="scene-btn press" id="scene-btn" aria-haspopup="menu" aria-expanded="false">
            <span id="scene-name">{EDITOR_SCENES[0][1]}</span>
            <Icon n="caret-down" />
          </button>
          <div class="menu glass" id="scene-menu" role="menu" hidden>
            {EDITOR_SCENES.map(([id, t], i) => (
              <button key={id} class="mi" role="menuitemradio" data-v={id} aria-checked={i === 0 ? "true" : "false"} data-on={i === 0 ? "" : undefined}>
                {t}
                <Icon n="check" />
              </button>
            ))}
          </div>
        </div>
        <button class="btn ghost sm undo press" id="undo" hidden aria-label="Undo">
          <Icon n="clock-counter-clockwise" />
          <kbd class="kbd">Z</kbd>
        </button>
        <button class="btn primary sm vary press" id="vary">
          <Icon n="shuffle" />
          <span>Vary</span>
          <kbd class="kbd">V</kbd>
        </button>
      </div>
    </div>
  );
});
