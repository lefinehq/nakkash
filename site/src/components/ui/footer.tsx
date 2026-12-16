import { component$ } from "@builder.io/qwik";
import { site } from "../../../site.config";
import { LOCKUP } from "~/brand";

const COLS: [string, [string, string][]][] = [
  ["// docs", [["Install", "/docs/guide/install/"], ["First render", "/docs/guide/first-render/"], ["For agents", "/docs/guide/for-agents/"], ["Gallery", "/docs/guide/gallery/"]]],
  ["// reference", [["Command line", "/docs/reference/cli/"], ["Scene format", "/docs/design/scene-format/"], ["Scene catalogue", "/docs/reference/scene-catalogue/"], ["Compatibility", "/docs/compatibility/"]]],
  ["// project", [["GitHub", site.repo], ["llms.txt", "/llms.txt"], ["Contributing", `${site.repo}/blob/${site.branch}/CONTRIBUTING.md`], ["Decisions", "/docs/design/decisions/"]]],
];

/** The footer: the lockup, three short columns of links, the licence. */
export const Footer = component$(() => (
  <footer class="site-footer">
    <div class="wrap">
      <div class="rail-d">
        <a class="nav-mark" href="/" dangerouslySetInnerHTML={LOCKUP} aria-label={`${site.name} home`} />
        {COLS.map(([label, links]) => (
          <nav class="footer-col" key={label} aria-label={label.slice(3)}>
            <p class="label">{label}</p>
            <ul>
              {links.map(([t, h]) => (
                <li key={h}>
                  <a href={h}>{t}</a>
                </li>
              ))}
            </ul>
          </nav>
        ))}
        <p class="footer-base">Open source under the Apache or MIT licence.</p>
      </div>
    </div>
  </footer>
));
