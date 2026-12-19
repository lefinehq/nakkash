import { component$, Slot, useSignal, useVisibleTask$ } from "@builder.io/qwik";
import { routeLoader$, useLocation } from "@builder.io/qwik-city";
import { sidebarNav } from "~/content/page";

export const useNav = routeLoader$(() => sidebarNav());

/** The docs: sections on the left, the page, "On this page" on the right. */
export default component$(() => {
  const nav = useNav();
  const loc = useLocation();
  const open = useSignal(false);
  const here = loc.url.pathname;
  // Films, code copy and tabs, and "On this page" following the scroll (`behaviour/docs.ts`).
  // eslint-disable-next-line qwik/no-use-visible-task -- it wires the rendered Markdown's DOM.
  useVisibleTask$(
    async () => {
      const { start } = await import("~/behaviour/docs");
      start();
    },
    { strategy: "document-ready" },
  );
  return (
    <div class="wrap">
      <div class={["docs", open.value && "nav-open"]}>
        <button
          class="nav-toggle"
          type="button"
          aria-expanded={open.value}
          aria-controls="sidebar"
          onClick$={() => (open.value = !open.value)}
        >
          <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
            <path d="M2.5 4.5h11M2.5 8h11M2.5 11.5h11" />
          </svg>
          {open.value ? "Close" : "Menu"}
        </button>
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
                      </a>
                    </li>
                  );
                })}
              </ul>
            </section>
          ))}
        </nav>
        <Slot />
      </div>
    </div>
  );
});
