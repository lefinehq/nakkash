import { component$ } from "@builder.io/qwik";
import { site } from "../../../site.config";
import { Search } from "../search";
import { Pill } from "./pill";

/**
 * The floating pill nav, the same on every page: the wordmark on the left,
 * on the right a glass pill of links and the page's one ink action. The
 * docs add search. The wordmark's text sits on the page gutter.
 */
export const Nav = component$((props: { search?: boolean }) => (
  <header class="nav" data-first-screen>
    <a class="pill pill-glass nav-mark" href="/" aria-label={`${site.name} home`}>
      {site.name}
    </a>
    <div class="nav-right">
      {props.search && <Search />}
      <nav class="pill pill-glass nav-links" aria-label="Site">
        <a href="/docs/">Docs</a>
        <a href={site.repo}>GitHub</a>
      </nav>
      <Pill href="/docs/guide/getting-started/" kind="primary">
        Get started
      </Pill>
    </div>
  </header>
));
