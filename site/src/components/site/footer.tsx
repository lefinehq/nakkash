import { FOOT_LOCKUP } from "~/brand";
import { GITHUB } from "~/content/site";

/** The footer, as d2b has it: the lockup, then Docs and GitHub. */
export const SiteFooter = () => (
  <footer class="foot" id="foot">
    <div class="foot-in">
      <a href="/" aria-label="nakkash home">
        <span class="lockup lk-foot" dangerouslySetInnerHTML={`${FOOT_LOCKUP}<span class="sr">nakkash</span>`} />
      </a>
      <nav class="foot-nav">
        <a href="/docs/">Docs</a>
        <a href={GITHUB}>GitHub</a>
      </nav>
    </div>
  </footer>
);
