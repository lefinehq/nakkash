import { component$, useSignal, useVisibleTask$ } from "@builder.io/qwik";
import { FOOT_LOCKUP, TILE_D, WORD_D, WORD_VB } from "~/brand";
import { CHANGELOG, GITHUB, START, SHOWCASE } from "~/content/site";

/**
 * The footer. Trial, 2026-12-20 (removed once Fatih picks): six takes on one markup, ported from reference sites
 * (reports/nakkash-landing/cta-footer/refs, refs2), switched by `?cf=1-6` (root.tsx sets `data-cf`, default 1):
 *   1 Tailwind (tailwindcss.com): the seam lattice closes the page; link columns between hatched gutters, a base row.
 *   2 Zed (zed.dev): a ruled grid in the column frame, the brand cell first, a giant outlined wordmark on hatching last.
 *   3 Resend (resend.com): a giant wordmark cut by the footer's top hairline, a light under the cut, columns to the right.
 * Round 2 (`?cf=4|5|6`, reports/nakkash-landing/cta-footer/round2):
 *   4 Reflect (reflect.app, a Lué Studio work): the call's light is cut by the footer's top hairline; under it a soft light,
 *     the brand left and three 211 px link columns right in a 1128 px column, 80 px down.
 *   5 Railway (railway.com): a 1160 px column on a six-up grid: a framed brand row, then the link columns, 64 px from a hairline.
 *   6 Unicorn Studio (unicorn.studio): the brand left, the columns right, then a giant wordmark in relief across the page,
 *     cut by the page's end and lit from behind by a moving light (behaviour/wordmark.js: WebGPU, else WebGL2, else the
 *     SVG below in CSS).
 * Round 3 (`?cf=7|8`, reports/nakkash-landing/cta-footer/round3), Fatih's pick of direction: lué.studio's own end, 1:1.
 *   7 Lué (lue.studio, the same end on every page of it): a centred column on the ground, no lines. The logo alone,
 *     48 px; the pill that copies (there the e-mail address, here the command), whose text swaps on a spring; three
 *     links on a 596 px row of 188 px cells; the line under them. The tile is the nav's, the links three of the columns'.
 *   8 The same, lit: the T2 beam rises out of a horizon on the tile (components/site/closing.tsx, `.end-light`).
 * One set of links for all the takes (the landing's word budget, scripts/check-design.mjs); the takes only place them.
 * Every link leads somewhere real: the home page's sections, guide and reference pages, the repository.
 */
// The third field: the link's place on round 3's row (takes 7 and 8 show those three links only, in that order).
const COLS: { name: string; links: [string, string, number?][] }[] = [
  { name: "nakkash", links: [["Live editor", "/#player"], ["Showcase", SHOWCASE], ["Agent loop", "/#loop"], ["Engine", "/#engine"]] },
  { name: "Guide", links: [["Install", "/docs/guide/install/", 1], ["First render", START], ["For agents", "/docs/guide/for-agents/"], ["Gallery", "/docs/guide/gallery/"]] },
  { name: "Reference", links: [["Command line", "/docs/reference/cli/"], ["Scene format", "/docs/design/scene-format/"], ["Changelog", CHANGELOG, 3], ["GitHub", GITHUB, 2]] },
];

/** Round 3's pill copies the command the hero's copy button copies, and shows its first two words, as the hero does. */
const CMD = "nakkash render examples/launch.json --out launch.mp4";

export const SiteFooter = component$(() => {
  const mark = useSignal<HTMLElement>();
  const pill = useSignal<HTMLElement>();
  // eslint-disable-next-line qwik/no-use-visible-task -- takes 7 and 8: the pill measures its words and swaps them on click.
  useVisibleTask$(async () => {
    if (!pill.value || !/^[78]$/.test(document.documentElement.dataset.cf ?? "")) return;
    const { wireCopyPill } = await import("~/behaviour/closing.js");
    wireCopyPill(pill.value);
  });
  // eslint-disable-next-line qwik/no-use-visible-task -- take 6 lights the wordmark on a canvas once it is seen.
  useVisibleTask$(async () => {
    if (!mark.value || document.documentElement.dataset.cf !== "6") return;
    const { wireWordmark } = await import("~/behaviour/wordmark.js");
    wireWordmark(mark.value, WORD_VB, WORD_D);
  });
  return (
  <footer class="foot" id="foot">
    <div class="ft">
      <a class="ft-logo" href="/" aria-label="nakkash home">
        <span class="lockup lk-foot" dangerouslySetInnerHTML={FOOT_LOCKUP} />
        {/* takes 7 and 8: the logo alone, as lué.studio's footer has it; the nav's key tile at 48 px */}
        <svg class="hf-tile acc ft-tile" viewBox="0 0 64 64" aria-hidden="true">
          <rect class="tb" width="64" height="64" rx="16" />
          <path class="tg" d={TILE_D} />
        </svg>
      </a>
      {/* takes 7 and 8: lué.studio's copy pill (its e-mail address there); the words swap on a spring (behaviour/closing.js) */}
      <button type="button" class="ft-pill" data-cmd={CMD} aria-label="nakkash render, copy the command" ref={pill}>
        <span class="fp-a">nakkash render</span>
        <span class="fp-b" aria-hidden="true">
          Copied
        </span>
      </button>
      <p class="ft-say">Open-source motion graphics in Rust.</p>
      {COLS.map((c) => (
        <nav class="ft-col" key={c.name} aria-label={c.name}>
          <h2 class="ft-h">{c.name}</h2>
          <ul>
            {c.links.map(([label, href, row]) => (
              <li key={label} data-row={row}>
                <a href={href}>{label}</a>
              </li>
            ))}
          </ul>
        </nav>
      ))}
      {/* the giant wordmark (takes 2, 3 and 6): the brand's W22, outlined or filled by CSS; decoration, the logo link names the site */}
      <div class="ft-mark" aria-hidden="true" ref={mark}>
        <canvas class="ft-lit" />
        <svg viewBox={WORD_VB} preserveAspectRatio="xMidYMin meet">
          {WORD_D.map((d) => (
            <path key={d} d={d} />
          ))}
        </svg>
      </div>
    </div>
  </footer>
  );
});
