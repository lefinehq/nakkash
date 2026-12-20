import { component$, useSignal, useVisibleTask$ } from "@builder.io/qwik";
import { LIGHT } from "~/content/light";
import { LOOP as PROOF } from "~/content/numbers";
import { Icon } from "./icon";

/**
 * The closing call's round-2 parts (trial, 2026-12-20, removed once Fatih picks; reports/nakkash-landing/cta-footer/round2).
 * Each is shown by one take only (styles/site.css, the round-2 block), so the others pay nothing for it: the posters are CSS
 * backgrounds set under their take, and the videos and the engine are made by behaviour/closing.js when the part comes into
 * view.
 *
 * - `.end-light` (take 4, after Reflect): the T2 "end" render, a beam rising out of a horizon, under the button; the
 *   footer's top hairline cuts it at its horizon, as Reflect's footer cuts its black hole.
 *   Take 8 (round 3) shows the same light between the call and the footer's tile, its brightest row (`--hl`) on the tile.
 * - `.end-world` (take 5, after Railway's closing scene): the T2 "hero" render fills the panel; the film frame on its
 *   horizon is where launch.json plays once the command below has run.
 */
const css = (o: Record<string, string | number>) => Object.fromEntries(Object.entries(o).map(([k, v]) => [k, String(v)]));

export const ClosingLight = component$(() => {
  const el = useSignal<HTMLElement>();
  // eslint-disable-next-line qwik/no-use-visible-task -- the light's video is made and paused from the DOM.
  useVisibleTask$(async () => {
    if (!el.value) return;
    const { wireLight } = await import("~/behaviour/closing.js");
    wireLight(el.value, LIGHT.end);
  });
  const [l, t, r, b] = LIGHT.stage.face;
  return (
    <>
      <div
        class="end-light"
        aria-hidden="true"
        ref={el}
        style={css({ "--poster": `url(${LIGHT.end.poster})`, "--ar": `${LIGHT.end.w} / ${LIGHT.end.h}`, "--hz": LIGHT.end.horizon, "--hl": LIGHT.end.line })}
      />
      <div
        class="end-world"
        aria-hidden="true"
        style={css({ "--poster": `url(${LIGHT.stage.poster})`, "--still": `url(${LIGHT.still})`, "--ar": `${LIGHT.stage.w} / ${LIGHT.stage.h}`, "--fl": l, "--ft": t, "--fr": r, "--fb": b })}
      >
        <div class="ew-img">
          <div class="ew-face">
            <canvas class="ew-film" />
          </div>
        </div>
      </div>
    </>
  );
});

const line = (id: string) => PROOF.find((l) => l.id === id)!.value;

/**
 * Take 5's prompt, after Railway's: a terminal window on the world with the one command. When it comes into view
 * behaviour/closing.js types the command, runs launch.json (examples/launch.json, the file the command names) in the
 * engine, in a worker, and plays it in the film frame above; the command's real output (the numbers ledger,
 * site/proof/agent-loop.txt) shows once the film has played through. Everything is in the page as rendered: without
 * script, or with reduced motion, the lines show and the frame holds a still of the film.
 */
export const ClosingRun = component$(() => {
  const el = useSignal<HTMLElement>();
  // eslint-disable-next-line qwik/no-use-visible-task -- the prompt types into the DOM and runs the engine.
  useVisibleTask$(async () => {
    if (!el.value) return;
    const { wireRun } = await import("~/behaviour/closing.js");
    wireRun(el.value);
  });
  const cmd = line("loop.render");
  const [, verb, rest] = cmd.match(/^\$ (\S+)(.*)$/)!;
  return (
    <div class="end-run term" ref={el} data-tool>
      <div class="er-bar">
        <span class="er-tab">terminal</span>
        <button type="button" class="er-copy" data-copy={cmd.slice(2)} aria-label="Copy the command">
          <Icon n="copy" class="ic-cp" />
          <Icon n="check" class="ic-ok" />
        </button>
      </div>
      <pre class="er-out">
        <span class="er-in" data-n="loop.render" style={css({ "--n": cmd.length })}>
          <span class="tk-p">{"$ "}</span>
          <span class="tk-c">{verb}</span>
          <span class="tk">{rest}</span>
        </span>
        <span class="er-res" data-n="loop.render.out">
          {line("loop.render.out")}
        </span>
      </pre>
    </div>
  );
});
