import { component$ } from "@builder.io/qwik";
import { site } from "../../../site.config";
import { LOCKUP } from "~/brand";

/** The footer: the lockup, the few links that matter, the licence. */
export const Footer = component$(() => (
  <footer class="site-footer">
    <div class="wrap">
      <a class="nav-mark" href="/" dangerouslySetInnerHTML={LOCKUP} aria-label={`${site.name} home`} />
      <nav class="footer-links" aria-label="Footer">
        <a href="/docs/">Docs</a>
        <a href="/docs/reference/cli/">Command line</a>
        <a href="/docs/design/scene-format/">Scene format</a>
        <a href="/docs/guide/for-agents/">For agents</a>
        <a href="/llms.txt">llms.txt</a>
        <a href={site.repo}>GitHub</a>
      </nav>
      <span class="sp" />
      <span>Open source under the Apache or MIT licence.</span>
    </div>
  </footer>
));
