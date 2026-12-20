import { FOOT_LOCKUP, WORD_D, WORD_VB } from "~/brand";
import { CHANGELOG, GITHUB, START, SHOWCASE } from "~/content/site";

/**
 * The footer. Trial, 2026-12-20 (removed once Fatih picks): three takes on one markup, ported from reference sites
 * (reports/nakkash-landing/cta-footer/refs), switched by `?cf=1|2|3` (root.tsx sets `data-cf`, default 1):
 *   1 Tailwind (tailwindcss.com): the seam lattice closes the page; link columns between hatched gutters, a base row.
 *   2 Zed (zed.dev): a ruled grid in the column frame, the brand cell first, a giant outlined wordmark on hatching last.
 *   3 Resend (resend.com): a giant wordmark cut by the footer's top hairline, a light under the cut, columns to the right.
 * One set of links for all three (the landing's word budget, scripts/check-design.mjs); the takes only place them.
 * Every link leads somewhere real: the home page's sections, guide and reference pages, the repository.
 */
const COLS: { name: string; links: [string, string][] }[] = [
  { name: "nakkash", links: [["Live editor", "/#player"], ["Showcase", SHOWCASE], ["Agent loop", "/#loop"], ["Engine", "/#engine"]] },
  { name: "Guide", links: [["Install", "/docs/guide/install/"], ["First render", START], ["For agents", "/docs/guide/for-agents/"], ["Gallery", "/docs/guide/gallery/"]] },
  { name: "Reference", links: [["Command line", "/docs/reference/cli/"], ["Scene format", "/docs/design/scene-format/"], ["Changelog", CHANGELOG], ["GitHub", GITHUB]] },
];

export const SiteFooter = () => (
  <footer class="foot" id="foot">
    <div class="ft">
      <a class="ft-logo" href="/" aria-label="nakkash home">
        <span class="lockup lk-foot" dangerouslySetInnerHTML={FOOT_LOCKUP} />
      </a>
      <p class="ft-say">Open-source motion graphics in Rust.</p>
      {COLS.map((c) => (
        <nav class="ft-col" key={c.name} aria-label={c.name}>
          <h2 class="ft-h">{c.name}</h2>
          <ul>
            {c.links.map(([label, href]) => (
              <li key={label}>
                <a href={href}>{label}</a>
              </li>
            ))}
          </ul>
        </nav>
      ))}
      {/* the giant wordmark (takes 2 and 3): the brand's W22, outlined or filled by CSS; decoration, the logo link names the site */}
      <div class="ft-mark" aria-hidden="true">
        <svg viewBox={WORD_VB} preserveAspectRatio="xMidYMin meet">
          {WORD_D.map((d) => (
            <path key={d} d={d} />
          ))}
        </svg>
      </div>
    </div>
  </footer>
);
