import { component$, useSignal } from "@builder.io/qwik";
import { TOOLS, ROWS, type Cell, type Label } from "~/content/compare";
import { TILE_D } from "~/brand";
import { Icon } from "./icon";
import { asset } from "~/content/asset";
import w22 from "~/brand/W22.svg?raw";

// The marks: Phosphor 2.1.1 (MIT, ~/assets/icons-ph/LICENSE-phosphor.txt), inlined as the Engine cards inline theirs. Each
// mark is in the page in two weights, thin (`.mt`) and bold (`.mb`); the take's CSS shows one (styles/compare.css). One
// `role="img"` per mark carries the word a screen reader says: "Yes", "No", and "Leads" for the trophy beside a cell where
// nakkash leads (an accessible name, as the logos' and ticks' are, so no word is added to the page or hidden from its count).
import checkThin from "~/assets/icons-ph/check-regular.svg?raw";
import checkBold from "~/assets/icons-ph/check-bold.svg?raw";
import xThin from "~/assets/icons-ph/x-regular.svg?raw";
import xBold from "~/assets/icons-ph/x-bold.svg?raw";
import trophy from "~/assets/icons-ph/trophy-fill.svg?raw";

const glyph = (svg: string, cls: string) => svg.replace("<svg ", `<svg class="${cls}" aria-hidden="true" `).replace(' fill="currentColor"', "");
const YES = glyph(checkThin, "mt") + glyph(checkBold, "mb");
const NO = glyph(xThin, "mt") + glyph(xBold, "mb");
const LEAD = glyph(trophy, "ld");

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
    {c.lead && <span class="cmp-ld" role="img" aria-label="Leads" dangerouslySetInnerHTML={LEAD} />}
  </>
);

/**
 * nakkash next to HyperFrames and Remotion (content/compare.ts; every cell sourced in site/proof/compare-tools.md).
 *
 * Trial, 2026-12-21 (removed once Fatih picks): one real `<table>`, set three ways by `html[data-ct]` (root.tsx reads
 * `?ct=1|2|3`; take 1 without it), each a port of a top-tier pricing table (styles/compare.css; shots and measures in
 * reports/nakkash-landing/compare-tools/pro/): 1 vercel.com/pricing, 2 clerk.com/pricing, 3 supabase.com/pricing. On
 * phones all three show one tool's column at a time, picked by its logo (the references' plan pickers); the picker is
 * three buttons named by their logos, so it adds no words. A cell where nakkash leads is green with a trophy named "Leads".
 */
export const Compare = component$(() => {
  const col = useSignal(0);
  return (
    <div class="cmp" data-col={String(col.value)} data-tt-in="follow">
      <div class="cmp-pick" role="group" aria-label="Column">
        {TOOLS.map((t, k) => (
          <button key={t.id} type="button" class="cmp-pk" aria-pressed={k === col.value ? "true" : "false"} aria-controls="cmp-t" onClick$={() => (col.value = k)}>
            <Logo id={t.id} />
          </button>
        ))}
      </div>
      <div class="cmp-sc" tabIndex={-1}>
        <table id="cmp-t" class="cmp-t" aria-label="nakkash, HyperFrames and Remotion compared">
          <thead>
            <tr>
              <td class="cmp-c0">
                <span />
              </td>
              {TOOLS.map((t, k) => (
                <th key={t.id} scope="col" class={k === 0 ? "us" : undefined}>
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
                  <td key={k} class={[k === 0 ? "us" : "", c.lead ? "lead" : ""].join(" ").trim() || undefined}>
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
