import { component$, useSignal, useVisibleTask$ } from "@builder.io/qwik";
import { Icon } from "./icon";
import { ENGINE } from "~/content/site";
import { entry } from "~/content/numbers";

// The import glyphs: Phosphor 2.1.1 fill (MIT, ~/assets/icons-ph/LICENSE-phosphor.txt), inlined as the nav inlines its own.
const PH = import.meta.glob<string>("../../assets/icons-ph/*-fill.svg", { query: "?raw", import: "default", eager: true });
const ph = (n: string) =>
  PH[`../../assets/icons-ph/${n}-fill.svg`].replace("<svg ", '<svg class="ix" aria-hidden="true" ').replace(' fill="currentColor"', "");

// The readout, straight from the ledger ("72 ms"): the digits count up, the unit stays put.
const [MS, UNIT] = entry("engine.ms").value.split(" ");

/** A container name, with its ledger id when it has a digit in it. */
const Ext = ({ ext }: { ext: string }) => <span class="en-ce" data-n={ENGINE.extIds[ext] || undefined}>{ext}</span>;

/**
 * The Engine section's three cards (picked 2026-12-19; reports/nakkash-landing/delight/engine-ab, the p2x/w round): after
 * Remotion's "What makes Remotion good?", each card is a square thumbnail of the product's own UI, cut by one rule (a glass panel
 * from the top-left running past the right and bottom edges, faded at both cuts) over the frame's dither light and scanlines, with
 * a title and one line under it.
 *
 * Everything is in the page as rendered: the codec menu with H.264 picked, the five imports already imported, the readout at the
 * ledger's 72 ms with its 30 frames drawn. `behaviour/engine.js`, loaded when the cards come into view, runs the thumbs (the menu
 * stepping through the codecs, the imports arriving and ticking, the count-up and the filmstrip's playhead, all paused off screen)
 * and loads `behaviour/engine-light.js`, the dither light and the masked shine on the lit text.
 */
export const Engine = component$(() => {
  const root = useSignal<HTMLElement>();
  // eslint-disable-next-line qwik/no-use-visible-task -- the thumbs are driven in the DOM and measured.
  useVisibleTask$(async () => {
    if (!root.value) return;
    const { wireEngine } = await import("~/behaviour/engine.js");
    wireEngine(root.value);
  });
  const first = ENGINE.renders[0];
  return (
    <div class="en" data-tt-in="each" ref={root}>
      <article class="en-c en-cr">
        <div class="en-th" data-tool>
          <canvas class="en-dth" aria-hidden="true" />
          <div class="en-ui en-r">
            <div class="en-chips">
              <span class="en-chip">
                <Ext ext={first.ext} />
                <Icon n="caret-down" />
              </span>
              <span class="en-chip on">
                <span class="en-cv" data-n={first.id || undefined}>{first.name}</span>
                <Icon n="caret-down" />
              </span>
            </div>
            <ul class="en-menu" aria-label="Codecs">
              <i class="en-ind" aria-hidden="true">
                <Icon n="check" />
              </i>
              {ENGINE.renders.map((r, k) => (
                <li key={r.name} class={k === 0 ? "sel" : undefined} data-ext={r.ext} title={r.note}>
                  <span class="en-lb">
                    <span data-n={r.id || undefined}>{r.name}</span>
                  </span>
                </li>
              ))}
            </ul>
          </div>
          <i class="en-fx" aria-hidden="true" />
        </div>
        <div class="en-cap">
          <h3>Renders</h3>
          <p>{ENGINE.captions.renders}</p>
        </div>
      </article>
      <article class="en-c en-ci">
        <div class="en-th" data-tool>
          <canvas class="en-dth" aria-hidden="true" />
          <div class="en-ui en-i">
            <ul aria-label="Imports">
              {ENGINE.imports.map(([ext, icon]) => (
                <li key={ext} class="on ok">
                  <span class="en-t" dangerouslySetInnerHTML={ph(icon)} />
                  <span class="en-x">{ext}</span>
                  <span class="en-ok">
                    <span dangerouslySetInnerHTML={ph("check-circle")} />
                    <span>Imported</span>
                  </span>
                </li>
              ))}
            </ul>
          </div>
          <i class="en-fx" aria-hidden="true" />
        </div>
        <div class="en-cap">
          <h3>
            Imports <em class="en-beta">Beta</em>
          </h3>
          <p>{ENGINE.captions.imports}</p>
        </div>
      </article>
      <article class="en-c en-cm">
        <div class="en-th" data-tool>
          <canvas class="en-dth" aria-hidden="true" />
          <div class="en-ui en-m">
            <p class="en-k">Draw time</p>
            <p class="en-v" data-n="engine.ms">
              {/* --dw holds the final digit count, so the unit never moves while the count runs (CLS 0) */}
              <b class="en-d" style={{ "--dw": MS.length }}>{MS}</b>
              <small>{" " + UNIT}</small>
            </p>
            <p class="en-q">
              <span data-n="engine.frames">{entry("engine.frames").value}</span> frames, <span data-n="engine.size">{entry("engine.size").value}</span>, one thread
            </p>
            <div class="en-tl" aria-hidden="true">
              <div class="en-tr">
                {Array.from({ length: 30 }, (_, k) => (
                  <i key={k} class="en-tk on" />
                ))}
              </div>
              <i class="en-ph" />
            </div>
            {ENGINE.showAverage && (
              <p class="en-ax">
                <span data-n="engine.per-frame">2.4 ms a frame, on average</span>
              </p>
            )}
          </div>
          <i class="en-fx" aria-hidden="true" />
        </div>
        <div class="en-cap">
          <h3>Measured</h3>
          <p>{ENGINE.captions.measured}</p>
        </div>
      </article>
    </div>
  );
});
