import { component$, Slot, useSignal } from "@builder.io/qwik";
import { routeLoader$, useLocation } from "@builder.io/qwik-city";
import { sidebarNav } from "~/content/page";

export const useNav = routeLoader$(() => sidebarNav());

export default component$(() => {
  const nav = useNav();
  const loc = useLocation();
  const open = useSignal(false);
  const here = loc.url.pathname;
  return (
    <div class={["docs", open.value && "nav-open"]}>
      <button
        class="pill pill-fill nav-toggle"
        aria-expanded={open.value}
        aria-controls="sidebar"
        onClick$={() => (open.value = !open.value)}
      >
        {open.value ? "Close menu" : "Menu"}
      </button>
      <nav id="sidebar" class="sidebar" aria-label="Documentation">
        {nav.value.map((group) => (
          <section key={group.title}>
            <h2>{group.title}</h2>
            <ul>
              {group.items.map((item) => {
                const current = here === item.route;
                const inside =
                  !current &&
                  item.route !== "/docs/" &&
                  here.startsWith(item.route);
                return (
                  <li key={item.route}>
                    <a
                      href={item.route}
                      aria-current={current ? "page" : undefined}
                      class={{ inside }}
                    >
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
  );
});
