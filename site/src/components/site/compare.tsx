import { component$ } from "@builder.io/qwik";
import { TOOLS, ROWS, type Cell, type Label } from "~/content/compare";
import { TILE_D } from "~/brand";
import { Icon } from "./icon";
import { asset } from "~/content/asset";
import w22 from "~/brand/W22.svg?raw";

// The marks: Phosphor 2.1.1 (MIT, ~/assets/icons-ph/LICENSE-phosphor.txt), inlined as the Engine cards inline theirs: a
// ringed tick and a cross. One `role="img"` per mark carries the word a screen reader says.
import checkRing from "~/assets/icons-ph/check-circle-regular.svg?raw";
import xBold from "~/assets/icons-ph/x-bold.svg?raw";

const glyph = (svg: string) => svg.replace("<svg ", '<svg aria-hidden="true" ').replace(' fill="currentColor"', "");
const YES = glyph(checkRing);
const NO = glyph(xBold);

// The column heads are the tools' logos (Fatih, 2026-12-20). nakkash: the L17 key tile beside the wordmark W22. The others:
// their own published files, unchanged, in public/media/compare/ (sources, commits and terms in site/proof/compare-tools.md):
// HyperFrames' dark-mode lockup (heygen-com/hyperframes docs/logo/dark.svg) and Remotion's all-white lockup
// (remotion-dev/brand withtitle-dark/logo-dark.png, framed to its ink by the viewBox, the file untouched). Each head is one
// image named for the tool.
const W_VB = w22.match(/viewBox="([^"]+)"/)![1];
const W_D = [...w22.matchAll(/ d="([^"]+)"/g)].map((m) => m[1]);
const Logo = ({ id }: { id: string }) => {
  if (id === "nakkash")
    return (
      <span class="lg lg-nk" role="img" aria-label="nakkash">
        <svg class="hf-tile acc" viewBox="0 0 64 64" aria-hidden="true">
          <rect class="tb" width="64" height="64" rx="16" />
          <path class="tg" d={TILE_D} />
        </svg>
        <svg class="lg-word" viewBox={W_VB} aria-hidden="true">
          {W_D.map((d) => (
            <path key={d.slice(0, 24)} d={d} />
          ))}
        </svg>
      </span>
    );
  if (id === "hyperframes") return <img class="lg lg-hf" src={asset("/media/compare/hyperframes-dark.svg")} width={324} height={49} alt="HyperFrames" />;
  return (
    <svg class="lg lg-rm" viewBox="61 141 920 217" role="img" aria-label="Remotion">
      <image href={asset("/media/compare/remotion-withtitle-white.png")} width="1080" height="500" />
    </svg>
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
 * One real `<table>`, a port of resend.com/pricing's comparison tables (styles/compare.css; the reference and its shots in
 * reports/nakkash-landing/compare-tools/): the header a filled, rounded bar holding the logos; rows ruled by hairlines;
 * ringed ticks. On phones the table scrolls sideways in its own box, its labels held at the left edge.
 */
export const Compare = component$(() => (
  <div class="cmp" data-tt-in="follow">
    <div class="cmp-sc" tabIndex={-1}>
      <table class="cmp-t" aria-label="nakkash, HyperFrames and Remotion compared">
        <thead>
          <tr>
            <td class="cmp-c0">
              <span />
            </td>
            {TOOLS.map((t) => (
              <th key={t.id} scope="col">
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
                <td key={k}>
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
));
