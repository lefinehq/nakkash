import { component$, useSignal } from "@builder.io/qwik";
import { TOOLS, ROWS, type Cell, type Label } from "~/content/compare";
import { TILE_D } from "~/brand";
import { Icon } from "./icon";
import { asset } from "~/content/asset";
import w22 from "~/brand/W22.svg?raw";

// The marks: Phosphor 2.1.1 (MIT, ~/assets/icons-ph/LICENSE-phosphor.txt), inlined as the Engine cards inline theirs.
import checkFill from "~/assets/icons-ph/check-circle-fill.svg?raw";
import checkRing from "~/assets/icons-ph/check-circle-regular.svg?raw";
import checkBold from "~/assets/icons-ph/check-bold.svg?raw";
import xBold from "~/assets/icons-ph/x-bold.svg?raw";

const glyph = (svg: string, cls: string) => svg.replace("<svg ", `<svg class="${cls}" aria-hidden="true" `).replace(' fill="currentColor"', "");
// Every take's mark is in the page; the take's CSS shows its own (take 1 Bun's chip, take 2 Linear's filled tick, take 3
// Resend's ringed tick). One `role="img"` carries the word a screen reader says.
const YES = glyph(checkBold, "m1") + glyph(checkFill, "m2") + glyph(checkRing, "m3");
const NO = glyph(xBold, "m1") + glyph(xBold, "m2 m3");

// The column heads are the tools' logos (Fatih, 2026-12-20). nakkash: the L17 key tile beside the wordmark W22. The others:
// their own published files, unchanged, in public/media/compare/ (sources, commits and terms in site/proof/compare-tools.md):
// HyperFrames' dark-mode lockup and symbol (heygen-com/hyperframes docs/logo/), Remotion's all-white lockup
// (remotion-dev/brand withtitle-dark/logo-dark.png, framed to its ink by the viewBox, the file untouched) and its white
// symbol (remotion-dev/remotion packages/brand/public/logo/remotion/logo-white.svg). Each head is one image named for the
// tool; the lockup (`.lg-full`) or the symbol alone (`.lg-mark`) shows by the take's CSS, the other is `display: none`.
const W_VB = w22.match(/viewBox="([^"]+)"/)![1];
const W_D = [...w22.matchAll(/ d="([^"]+)"/g)].map((m) => m[1]);
const Tile = () => (
  <svg class="hf-tile acc" viewBox="0 0 64 64" aria-hidden="true">
    <rect class="tb" width="64" height="64" rx="16" />
    <path class="tg" d={TILE_D} />
  </svg>
);
/** One tool's logo; `quiet` drops the names, for a copy that sits beside a control which already names the tool. */
const Logo = ({ id, quiet }: { id: string; quiet?: boolean }) => {
  const named = (name: string) => (quiet ? { alt: "" } : { alt: name });
  if (id === "nakkash")
    return (
      <span class="lg lg-nk" role={quiet ? undefined : "img"} aria-label={quiet ? undefined : "nakkash"}>
        <Tile />
        <svg class="lg-word" viewBox={W_VB} aria-hidden="true">
          {W_D.map((d) => (
            <path key={d.slice(0, 24)} d={d} />
          ))}
        </svg>
      </span>
    );
  if (id === "hyperframes")
    return (
      <>
        <img class="lg lg-full lg-hf" src={asset("/media/compare/hyperframes-dark.svg")} width={324} height={49} {...named("HyperFrames")} />
        {!quiet && <img class="lg lg-mark lg-hfm" src={asset("/media/compare/hyperframes-symbol-dark.svg")} width={100} height={100} alt="HyperFrames" />}
      </>
    );
  return (
    <>
      <svg class="lg lg-full lg-rm" viewBox="61 141 920 217" role={quiet ? undefined : "img"} aria-label={quiet ? undefined : "Remotion"} aria-hidden={quiet ? "true" : undefined}>
        <image href={asset("/media/compare/remotion-withtitle-white.png")} width="1080" height="500" />
      </svg>
      {!quiet && <img class="lg lg-mark lg-rmm" src={asset("/media/compare/remotion-logo-white.svg")} width={410} height={425} alt="Remotion" />}
    </>
  );
};

const LabelText = ({ label }: { label: Label }) => {
  const parts = label.parts.map((p, k) =>
    p.n ? (
      <span key={k} data-n={p.n}>
        {p.text}
      </span>
    ) : (
      p.text
    ),
  );
  return label.href ? (
    <a href={label.href} class="cmp-ln" rel="noopener" target="_blank">
      <span>{parts}</span>
      <Icon n="arrow-up-right" />
    </a>
  ) : (
    <>{parts}</>
  );
};

const CellBody = ({ c }: { c: Cell }) => (
  <>
    {c.mark && <span class={`cmp-mk ${c.mark}`} role="img" aria-label={c.mark === "yes" ? "Yes" : "No"} dangerouslySetInnerHTML={c.mark === "yes" ? YES : NO} />}
    {c.text && (c.n ? <span class="cmp-tx" data-n={c.n}>{c.text}</span> : <span class="cmp-tx">{c.text}</span>)}
  </>
);

/**
 * nakkash next to HyperFrames and Remotion (content/compare.ts; every cell sourced in site/proof/compare-tools.md).
 *
 * Trial, 2026-12-20 (removed once Fatih picks): one real `<table>`, set three ways by `html[data-cmp]` (root.tsx reads
 * `?cmp=1|2|3`; without it the section is hidden), each a port of a comparison table on a product site
 * (styles/compare.css; references and shots in reports/nakkash-landing/compare-tools/):
 * 1. bun.com's "Feature / Bun / Node.js / Deno" table: one framed table, the product's column tinted under a lit top edge,
 *    marks in round chips; on phones the same table, narrower.
 * 2. linear.app/pricing's feature table: no frame, large column names, grey labels, a hairline left of each column, filled
 *    ticks; on phones one column at a time, picked from a menu (the `<select>` below), as Linear's plan picker.
 * 3. resend.com/pricing's tables: the header a filled, rounded bar; rows ruled by hairlines; ringed ticks; on phones the
 *    table scrolls sideways in its own box, its labels held at the left edge.
 * The words are in the page once, whatever the take, so the word count holds for every take.
 */
export const Compare = component$(() => {
  const col = useSignal(0);
  return (
    <div class="cmp" data-col={String(col.value)} data-tt-in="follow">
      <label class="cmp-pick">
        {TOOLS.map((t, k) => (
          <span key={t.id} class={k === col.value ? "cmp-pk on" : "cmp-pk"} aria-hidden="true">
            <Logo id={t.id} quiet />
          </span>
        ))}
        <select aria-label="Column" onChange$={(_, el) => (col.value = Number(el.value))}>
          {TOOLS.map((t, k) => (
            <option key={t.id} value={k}>
              {t.name}
            </option>
          ))}
        </select>
        <Icon n="caret-down" />
      </label>
      <div class="cmp-sc" tabIndex={-1}>
        <table class="cmp-t" aria-label="nakkash, HyperFrames and Remotion compared">
          <thead>
            <tr>
              <td class="cmp-c0">
                <span />
              </td>
              {TOOLS.map((t) => (
                <th key={t.id} scope="col" class={t.us ? "us" : undefined}>
                  <span class="cmp-lg">
                    <Logo id={t.id} />
                  </span>
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {ROWS.map((r) => (
              <tr key={r.id}>
                <th scope="row">
                  <LabelText label={r.label} />
                </th>
                {r.cells.map((c, k) => (
                  <td key={k} class={TOOLS[k].us ? "us" : undefined}>
                    <span class="cmp-cv">
                      <CellBody c={c} />
                    </span>
                  </td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </div>
  );
});
