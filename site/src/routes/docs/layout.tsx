import { component$, Slot, useSignal, useVisibleTask$ } from "@builder.io/qwik";
import { routeLoader$, useLocation } from "@builder.io/qwik-city";
import { sidebarNav } from "~/content/page";

export const useNav = routeLoader$(() => sidebarNav());

/**
 * The docs (picked 2026-12-20 from the VoidZero round, take 3, reports/nakkash-landing/docs-voidzero): the sections
 * in a rail on the left, then the page (components/doc-page.tsx): its head across the top, the body, and "On this
 * page" beside the body. On phones a bar under the nav holds Menu (the rail as a sheet) and "On this page" (the
 * page's list as a sheet).
 */
const RAIL =
  "(function(s){if(!s)return;var v=sessionStorage.getItem('nk-rail'),a=s.querySelector('[aria-current=page]');" +
  "if(v!==null)s.scrollTop=+v;if(a&&(a.offsetTop<s.scrollTop||a.offsetTop+a.offsetHeight>s.scrollTop+s.clientHeight))s.scrollTop=a.offsetTop-s.clientHeight/3;" +
  "addEventListener('pagehide',function(){sessionStorage.setItem('nk-rail',s.scrollTop)})})(document.getElementById('sidebar'))";

export default component$(() => {
  const nav = useNav();
  const loc = useLocation();
  const open = useSignal(false);
  const here = loc.url.pathname;
  // Films, code copy and tabs, the terminals, "On this page" following the scroll and the phone bar (`behaviour/docs.ts`).
  // eslint-disable-next-line qwik/no-use-visible-task -- it wires the rendered Markdown's DOM.
  useVisibleTask$(
    async () => {
      const { start } = await import("~/behaviour/docs");
      start();
    },
    { strategy: "document-ready" },
  );
  return (
    <div class="wrap docs-wrap">
      <div class={["docs", open.value && "nav-open"]}>
        <div class="docs-bar">
          <button class="nav-toggle" type="button" aria-expanded={open.value} aria-controls="sidebar" onClick$={() => (open.value = !open.value)}>
            <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
              <path d="M2.5 4.5h11M2.5 8h11M2.5 11.5h11" />
            </svg>
            {open.value ? "Close" : "Menu"}
          </button>
          <button class="nav-toc" type="button" aria-expanded="false" aria-controls="toc-local">
            On this page
            <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
              <path d="M6 3.5 10.5 8 6 12.5" />
            </svg>
          </button>
        </div>
        <nav id="sidebar" class="sidebar" aria-label="Documentation">
          {nav.value.map((group) => (
            <section key={group.title}>
              <h2 class="label">{group.title}</h2>
              <ul>
                {group.items.map((item) => {
                  const current = here === item.route;
                  const inside = !current && item.route !== "/docs/" && here.startsWith(item.route);
                  return (
                    <li key={item.route}>
                      <a href={item.route} aria-current={current ? "page" : undefined} class={{ inside }}>
                        {item.title}
                        {current && <span class="rail-ind" aria-hidden="true" />}
                      </a>
                    </li>
                  );
                })}
              </ul>
            </section>
          ))}
        </nav>
        {/* The rail keeps its scroll from page to page, set before the first paint so a page change's indicator
            slides between items that stand where they stood (the transition: site.css, docs.css); the first time,
            the current item is brought into view. */}
        <script dangerouslySetInnerHTML={RAIL} />
        <Slot />
      </div>
    </div>
  );
});
