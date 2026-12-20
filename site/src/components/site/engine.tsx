import { component$, useSignal, useVisibleTask$ } from "@builder.io/qwik";
import { asset } from "~/content/asset";
import { Icon } from "./icon";
import { ENGINE } from "~/content/site";
import { entry } from "~/content/numbers";

// The layer glyphs and the project's key tile: Phosphor 2.1.1 fill (MIT, ~/assets/icons-ph/LICENSE-phosphor.txt), inlined as the
// nav inlines its own.
const PH = import.meta.glob<string>("../../assets/icons-ph/*-fill.svg", { query: "?raw", import: "default", eager: true });
const ph = (n: string) =>
  PH[`../../assets/icons-ph/${n}-fill.svg`].replace("<svg ", '<svg class="ix" aria-hidden="true" ').replace(' fill="currentColor"', "");

// The readout, straight from the ledger ("161 ms"): the figure counts up, the unit stays put.
const [MS, UNIT] = entry("engine.draw").value.split(" ");

/** A container name, with its ledger id when it has a digit in it. */
/** A card's reflected image (--rf in styles/engine.css), versioned like every file under public/media/ (content/asset.ts). */
const rf = (path: string) => ({ "--rf": `url(${asset(path)})` });
const Ext = ({ ext }: { ext: string }) => <span class="en-ce" data-n={ENGINE.extIds[ext] || undefined}>{ext}</span>;

/** The light behind a card's panels, drawn per pixel by `behaviour/engine-light.js` (the CSS bloom stands in until it draws). */
const Light = () => (
  <>
    <canvas class="en-lt" aria-hidden="true" />
    <i class="en-bloom" aria-hidden="true" />
  </>
);

/** The glass every front panel is made of: its rim where the light meets the top edge, a sheen, and the back panel reflected. */
const Glass = () => (
  <>
    <i class="en-rf" aria-hidden="true" />
    <i class="en-sheen" aria-hidden="true" />
    <i class="en-rim" aria-hidden="true" />
  </>
);

/**
 * The Engine section's three cards (picked 2026-12-19: l3, "layered panels on a bloom", from
 * reports/nakkash-landing/delight/engine-ab/lue; after Dimension's layered panels and Cryptosea's top-lit cards).
 *
 * Each card is a square of depth: one soft ice bloom far back, a dim back panel holding something nakkash really drew, and a
 * glossy front panel holding the product's own UI, catching the bloom on its top edge, the back panel faintly reflected in it.
 * - Renders: the codec menu, in front of frame 24 of `examples/showcase/velo.json` (wireframe-to-render scan beam).
 * - Imports: `Star.aep`'s layer tree as `nakkash inspect` reads it, in front of the star nakkash draws from it.
 * - Measured: the readout at the ledger's draw time, in front of the 30 frames that measurement drew (`site/proof/measured.json` 0 to 29).
 * The media and the commands that made them are in `site/proof/engine-media.txt`.
 *
 * Everything is in the page as rendered and settled: H.264 picked, the path selected, the draw time with its 30 frames drawn.
 * `behaviour/engine.js`, loaded when the cards come into view, runs them (the codec stepping, the selection stepping, the star
 * playing, the frames drawn as the count lands on 72, all paused off screen) and loads `behaviour/engine-light.js`, the light.
 */
export const Engine = component$(() => {
  const root = useSignal<HTMLElement>();
  // eslint-disable-next-line qwik/no-use-visible-task -- the cards are driven in the DOM and measured.
  useVisibleTask$(async () => {
    if (!root.value) return;
    const { wireEngine } = await import("~/behaviour/engine.js");
    wireEngine(root.value);
  });
  const first = ENGINE.renders[0];
  const last = ENGINE.layers.length - 1;
  return (
    <div class="en" data-tt-in="each" ref={root}>
      <article class="en-c en-cr" data-kind="0">
        <div class="en-th" data-tool style={rf("/media/engine/frame.webp")}>
          <Light />
          <div class="en-bk">
            <img class="en-pv" src={asset("/media/engine/frame.webp")} width={960} height={540} alt="" loading="lazy" decoding="async" />
            <i class="en-bp" aria-hidden="true" />
          </div>
          <div class="en-fp en-fr">
            <Glass />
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
              <i class="en-pill" aria-hidden="true">
                <Icon n="check" />
              </i>
              {ENGINE.renders.map((r, k) => (
                <li key={r.name} class={k === 0 ? "sel" : undefined} data-ext={r.ext} title={r.note}>
                  <span data-n={r.id || undefined}>{r.name}</span>
                </li>
              ))}
            </ul>
          </div>
        </div>
        <div class="en-cap">
          <h3>Renders</h3>
          <p>{ENGINE.captions.renders}</p>
        </div>
      </article>
      <article class="en-c en-ci" data-kind="1">
        <div class="en-th" data-tool style={rf("/media/engine/star.webp")}>
          <Light />
          <div class="en-bk">
            <video class="en-sv" src={asset("/media/engine/star.mp4")} poster={asset("/media/engine/star.webp")} width={800} height={800} muted playsInline preload="none" aria-label="Star.aep as nakkash draws it" />
          </div>
          <div class="en-fp en-fi">
            <Glass />
            <p class="en-fh">
              <span class="en-kt" dangerouslySetInnerHTML={ph("stack")} />
              <span>{ENGINE.project}</span>
            </p>
            <ul class="en-tree" aria-label="Layers">
              <i class="en-pill" aria-hidden="true" style={{ "--row": last }} />
              {ENGINE.layers.map((l, k) => (
                <li key={l.name} class={k === last ? "sel" : undefined} style={{ "--d": l.depth }}>
                  <span class="en-gy" dangerouslySetInnerHTML={ph(l.glyph)} />
                  <span data-n={l.id || undefined}>{l.name}</span>
                </li>
              ))}
            </ul>
          </div>
        </div>
        <div class="en-cap">
          <h3>
            Imports <em class="en-beta">Beta</em>
          </h3>
          <p>{ENGINE.captions.imports}</p>
        </div>
      </article>
      <article class="en-c en-cm" data-kind="2">
        <div class="en-th" data-tool style={rf("/media/engine/frames.webp")}>
          <Light />
          <div class="en-bk en-sheet" data-free aria-hidden="true">
            <div class="en-cells">
              {Array.from({ length: 30 }, (_, k) => (
                // one sprite of the 30 frames, 6 across and 5 down (public/media/engine/frames.webp)
                <i key={k} style={{ "--i": k, "background-position": `${(k % 6) * 20}% ${Math.floor(k / 6) * 25}%` }} />
              ))}
            </div>
          </div>
          <div class="en-fp en-fm">
            <Glass />
            <p class="en-v" data-n="engine.draw">
              {/* behaviour/engine.js holds the figure at its final width while it counts, so the unit never moves (CLS 0) */}
              <b class="en-d">{MS}</b>
              <small>{" " + UNIT}</small>
            </p>
            <i class="en-pb" aria-hidden="true" />
          </div>
        </div>
        <div class="en-cap">
          <h3>Measured</h3>
          <p>
            <span data-n="engine.frames">{entry("engine.frames").value}</span> frames of a <span data-n="engine.size">{entry("engine.size").value}</span> scene, drawn
            on one thread.
          </p>
        </div>
      </article>
    </div>
  );
});
