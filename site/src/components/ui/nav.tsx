import { component$ } from "@builder.io/qwik";
import { site } from "../../../site.config";
import { LOCKUP } from "~/brand";
import { Search } from "../search";

const GITHUB =
  "M12 .5C5.65.5.5 5.65.5 12a11.5 11.5 0 0 0 7.86 10.92c.58.1.79-.25.79-.56v-2c-3.2.7-3.87-1.37-3.87-1.37-.52-1.33-1.28-1.69-1.28-1.69-1.04-.71.08-.7.08-.7 1.15.08 1.76 1.19 1.76 1.19 1.03 1.76 2.69 1.25 3.35.96.1-.74.4-1.25.73-1.54-2.55-.29-5.24-1.28-5.24-5.69 0-1.26.45-2.28 1.19-3.09-.12-.29-.52-1.46.11-3.05 0 0 .97-.31 3.17 1.18a11 11 0 0 1 5.77 0c2.2-1.49 3.17-1.18 3.17-1.18.63 1.59.23 2.76.11 3.05.74.81 1.19 1.83 1.19 3.09 0 4.42-2.69 5.39-5.25 5.68.41.36.78 1.06.78 2.14v3.17c0 .31.21.67.8.56A11.5 11.5 0 0 0 23.5 12C23.5 5.65 18.35.5 12 .5Z";

/**
 * The flat nav, the same on every page: the lockup, a few text links, and
 * on the right search (in the docs), GitHub and the page's one primary
 * button. It sits between the rails on the landing.
 */
export const Nav = component$((props: { search?: boolean; here?: string }) => {
  const here = props.here ?? "/";
  const cur = (p: string) => (here.startsWith(p) ? "page" : undefined);
  return (
    <header class="topbar" data-first-screen>
      <div class="wrap">
        <div class={["nav", !props.search && "rail"]} style={!props.search ? { paddingInline: "20px" } : undefined}>
          <a class="nav-mark" href="/" dangerouslySetInnerHTML={LOCKUP} aria-label={`${site.name} home`} />
          <nav class="nav-links" aria-label="Site">
            <a href="/docs/" aria-current={here === "/docs/" ? "page" : undefined}>
              Docs
            </a>
            <a href="/docs/reference/cli/" class="opt" aria-current={cur("/docs/reference/")}>
              Reference
            </a>
            <a href="/docs/guide/gallery/" class="opt" aria-current={cur("/docs/guide/gallery/")}>
              Gallery
            </a>
          </nav>
          <span class="sp" />
          {props.search && <Search />}
          <a class="nav-gh" href={site.repo} aria-label="nakkash on GitHub">
            <svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
              <path d={GITHUB} />
            </svg>
          </a>
          <a class="btn btn-primary" href="/docs/guide/install/" data-primary>
            Get started
          </a>
        </div>
      </div>
    </header>
  );
});
