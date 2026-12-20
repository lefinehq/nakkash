import { component$, useSignal, useVisibleTask$ } from "@builder.io/qwik";
import { Icon } from "./icon";
import { EdgeLight } from "./edge-light";
import { LOOP } from "~/content/site";

/** A terminal line: the prompt, the command and its arguments, each run carrying its own spaces so the line's text is the ledger value. */
const Line = ({ l }: { l: (typeof LOOP)[number]["lines"][number] }) => {
  if (l.kind !== "in") {
    return (
      <span class="ln ln-out" data-n={l.id || undefined}>
        {l.value}
      </span>
    );
  }
  const [, cmd, rest] = l.value.match(/^\$ (\S+)(.*)$/)!;
  return (
    <span class="ln ln-in" data-n={l.id || undefined}>
      <span class="tk-p">{"$ "}</span>
      <span class="tk-c">{cmd}</span>
      <span class="tk">{rest}</span>
    </span>
  );
};

/**
 * The loop section's panel (picked 2026-12-19: f3c with per-step docs, delight/loop-ab/left3/f3c-docs/d4). One
 * terminal on the dither frame: the four commands are its sidebar (a tablist), the top bar carries the active
 * step's line, the docs page for that step and Replay, the body types the steps.
 *
 * Everything is in the page as rendered: the four commands with their lines, the four docs links and every proof
 * line (with its ledger id). Before the behaviour loads, and without scripts, the panel shows the last two steps
 * with the render step active. `behaviour/loop.js`, loaded when the panel comes into view, runs the loop (the
 * T3g sweep and its glow trail, hover and focus showing one step, Replay, pausing off screen) and loads
 * `behaviour/loop-light.js`, the light behind the active command.
 */
export const Loop = component$(() => {
  const root = useSignal<HTMLElement>();
  // eslint-disable-next-line qwik/no-use-visible-task -- the loop types into the DOM and measures it.
  useVisibleTask$(async () => {
    if (!root.value) return;
    const { wireLoop } = await import("~/behaviour/loop.js");
    wireLoop(root.value);
  });
  const last = LOOP.length - 1;
  return (
    <div class="lo" data-row={last} data-tt-in="follow" ref={root}>
      {/* T2d: the pillar stands on the card's top edge (components/site/edge-light.tsx, styles/light.css) */}
      <EdgeLight spot="loop" />
      <div class="lo-frame">
        <div class="lo-bg" aria-hidden="true">
          <canvas class="lo-dither" />
        </div>
        <div class="lo-term term">
          <div class="lo-side">
            <div class="lo-tabs" role="tablist" aria-label="The loop" aria-orientation="vertical">
              <i class="lo-hl" aria-hidden="true" />
              {LOOP.map((s, k) => (
                <div key={s.cmd} class={k === last ? "lo-row on" : "lo-row"}>
                  <button
                    type="button"
                    role="tab"
                    class="lo-tab"
                    id={`loop-t${k}`}
                    aria-controls="loop-out"
                    aria-selected={k === last}
                    tabIndex={k === last ? 0 : -1}
                    data-k={k}
                  >
                    <span class="lo-x">
                      <code>{s.cmd}</code>
                      <span class="lo-verb" aria-hidden="true">
                        {s.verb}
                      </span>
                      <span class="lo-say">{s.say}</span>
                    </span>
                  </button>
                </div>
              ))}
            </div>
          </div>
          <div class="lo-bar">
            {/* the active step's line again, for the eye: the tab already carries it for readers */}
            <div class="lo-line" aria-hidden="true">
              {LOOP.map((s) => (
                <p key={s.cmd}>{s.say}</p>
              ))}
            </div>
            <span class="lo-docs">
              {LOOP.map((s) => (
                <a key={s.cmd} href={s.docs.href}>
                  <span>{s.docs.label}</span>
                  <Icon n="arrow-right" />
                  <span class="lo-glow" aria-hidden="true">
                    {s.docs.label}
                  </span>
                </a>
              ))}
            </span>
            <button type="button" class="lo-replay">
              <Icon n="clock-counter-clockwise" />
              <span>Replay</span>
            </button>
          </div>
          <pre class="lo-pre" id="loop-out" role="tabpanel" aria-labelledby={`loop-t${last}`} tabIndex={0} data-tool>
            <span class="lo-log">
              {LOOP.map((s, k) => (
                <span key={s.cmd} class={k < last - 1 ? "lo-g hid" : k === last ? "lo-g shown cur" : "lo-g shown past"} data-row={k}>
                  {s.lines.map((l) => (
                    <Line key={l.value} l={l} />
                  ))}
                </span>
              ))}
            </span>
          </pre>
        </div>
      </div>
    </div>
  );
});
