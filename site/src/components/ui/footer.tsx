import { component$ } from "@builder.io/qwik";
import { site } from "../../../site.config";

/** The footer: the wordmark and the few links that matter, no lines. */
export const Footer = component$(() => (
  <footer class="footer">
    <a class="footer-mark" href="/">
      {site.name}
    </a>
    <nav class="footer-links" aria-label="Footer">
      <a href="/docs/">Docs</a>
      <a href="/docs/reference/cli/">Command line</a>
      <a href="/docs/design/scene-format/">Scene format</a>
      <a href="/llms.txt">llms.txt</a>
      <a href={site.repo}>GitHub</a>
    </nav>
    <p class="footer-note">Open source under the Apache or MIT licence.</p>
  </footer>
));
