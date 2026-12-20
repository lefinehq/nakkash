import {
  Fragment,
  component$,
  useVisibleTask$,
  useSignal,
} from "@builder.io/qwik";
import { TILE_D } from "~/brand";
import { entry } from "~/content/numbers";
import { MENUS, GITHUB, START, SHOWCASE, type NavItem } from "~/content/site";

const STARS = entry("github.stars").value;
/** The bar's desktop menus (Product, Resources, Showcase). Off since 2026-12-20 (Fatih: "üst navigation'ı kaldıralım,
 * gereksiz duruyor şimdilik"): the bar is the key tile, search, the stars and Get started. Phones keep the Menu sheet. */
const MENUS_ON = false;
import { Icon } from "./icon";
import { Search } from "../search";

// The nav's icons: Phosphor 2.1.1 fill (MIT, ~/assets/icons-ph/LICENSE-phosphor.txt), inlined.
const PH = import.meta.glob<string>("../../assets/icons-ph/*-fill.svg", {
  query: "?raw",
  import: "default",
  eager: true,
});
const ph = (n: string) =>
  PH[`../../assets/icons-ph/${n}-fill.svg`]
    .replace("<svg ", '<svg class="ix" aria-hidden="true" ')
    .replace(' fill="currentColor"', "");

const Item = ({ it, k }: { it: NavItem; k: number }) => (
  <a class="nv-i" href={it.href} role="menuitem" style={`--k:${k}`}>
    <span class="nv-t" dangerouslySetInnerHTML={ph(it.icon)} />
    <span class="nv-x">
      <b>{it.title}</b>
      <small>
        {it.n ? (
          <>
            {it.n.before}
            <span data-n={it.n.id}>{entry(it.n.id).value}</span>
            {it.n.after}
          </>
        ) : (
          it.say
        )}
      </small>
    </span>
  </a>
);

/**
 * The site nav, as picked on 2026-12-19 (delight/work/nav.mjs): the
 * ice-blue key tile, Product and Resources sharing one gliding glass panel
 * with key-tile icons, Showcase (the home page's films), ⌘K search, the GitHub star count and
 * Get started. Under 760 px a Menu sheet replaces the menus. The markup is
 * rendered here; the glide, keys and the sheet live in `behaviour/nav.js`,
 * loaded once the bar is on screen.
 */
export const SiteNav = component$((props: { docs?: boolean }) => {
  const bar = useSignal<HTMLElement>();
  // eslint-disable-next-line qwik/no-use-visible-task -- the panel's glide measures the DOM.
  useVisibleTask$(async () => {
    const { wireNav } = await import("~/behaviour/nav.js");
    if (bar.value) wireNav(bar.value);
  });
  return (
    <header class="appbar">
      <div class="nv" data-nav ref={bar}>
        <a class="logo" href="/" aria-label="nakkash home">
          <span class="lockup lv-hf hf-c">
            <svg class="hf-tile acc" viewBox="0 0 64 64" aria-hidden="true">
              <rect class="tb" width="64" height="64" rx="16" />
              <path class="tg" d={TILE_D} />
            </svg>
            <span class="sr">nakkash</span>
          </span>
        </a>
        {MENUS_ON && (
          <nav class="nv-links" aria-label="Main">
            {MENUS.map((m) => (
              <button
                key={m.id}
                class="nv-l nv-dd"
                data-menu={m.id}
                aria-expanded="false"
                aria-haspopup="menu"
              >
                {m.name}
                <Icon n="caret-down" />
              </button>
            ))}
            <a class="nv-l" href={SHOWCASE}>
              Showcase
            </a>
          </nav>
        )}
        <div class="nv-r">
          {props.docs ? (
            <Search />
          ) : (
            <button class="nv-ib press" data-palette aria-label="Search (⌘K)">
              <Icon n="magnifying-glass" />
            </button>
          )}
          <a
            class="nv-gh press"
            href={GITHUB}
            aria-label={`GitHub, ${STARS} stars`}
          >
            <Icon n="github-logo" />
            <span class="tnum" data-n="github.stars">
              {STARS}
            </span>
          </a>
          <a class="btn primary sm press" href={START} data-primary>
            Get started
          </a>
          <button
            class="nv-menu press"
            aria-expanded="false"
            aria-controls="nv-sheet"
          >
            Menu
          </button>
        </div>
        {MENUS_ON && (
          <div class="nv-stage">
            <div class="nv-pan">
              {MENUS.map((m) => (
                <div
                  key={m.id}
                  class="nv-pg"
                  data-pg={m.id}
                  role="menu"
                  aria-label={m.name}
                >
                  <div class="nv-grid">
                    {m.items.map((it, k) => (
                      <Item key={it.title} it={it} k={k} />
                    ))}
                  </div>
                </div>
              ))}
            </div>
          </div>
        )}
        <div class="nv-sheet" id="nv-sheet" hidden>
          {MENUS.map((m) => (
            <Fragment key={m.id}>
              <p class="nv-sh-h">{m.name}</p>
              <div class="nv-sh-g">
                {m.items.map((it, k) => (
                  <Item key={it.title} it={it} k={k} />
                ))}
              </div>
            </Fragment>
          ))}
        </div>
      </div>
    </header>
  );
});
