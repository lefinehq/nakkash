import { component$ } from "@builder.io/qwik";
import { FOOT_LOCKUP } from "~/brand";
import { CHANGELOG, GITHUB, START, SHOWCASE } from "~/content/site";

/**
 * The footer, on every page (Fatih's pick 2026-12-20, the closing trial's take 1, ported from tailwindcss.com's end of
 * page; reports/nakkash-landing/cta-footer): three link columns between hatched gutters inside the seams' rails, then a
 * ruled base row with the lockup and one line. Styles: styles/site.css, "the end of the home page".
 * Every link leads somewhere real: the home page's sections, guide and reference pages, the repository.
 */
const COLS: { name: string; links: [string, string][] }[] = [
  { name: "nakkash", links: [["Live editor", "/#player"], ["Showcase", SHOWCASE], ["Agent loop", "/#loop"], ["Engine", "/#engine"]] },
  { name: "Guide", links: [["Install", "/docs/guide/install/"], ["First render", START], ["For agents", "/docs/guide/for-agents/"], ["Gallery", "/docs/guide/gallery/"]] },
  { name: "Reference", links: [["Command line", "/docs/reference/cli/"], ["Scene format", "/docs/design/scene-format/"], ["Changelog", CHANGELOG], ["GitHub", GITHUB]] },
];

export const SiteFooter = component$(() => (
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
    </div>
  </footer>
));
