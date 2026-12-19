import { component$, Slot, useVisibleTask$ } from "@builder.io/qwik";
import { useLocation } from "@builder.io/qwik-city";
import { SiteNav } from "~/components/site/nav";
import { SiteFooter } from "~/components/site/footer";
import { cmds, filmsData, type Cmd } from "~/content/site";

/** The palette's "On this page" entries and the editor's commands, on the home page. */
const HOME: [string, string, string][] = [["Player", "#player", "play-circle"], ["What you can make", "#make", "squares-four"], ["The loop", "#loop", "repeat"], ["Engine", "#engine", "cpu"]];
const PLAYER: Cmd[] = [
  { group: "Player", label: "Vary the scene", event: "vary", icon: "shuffle", hint: "V" },
  { group: "Player", label: "Play or pause", event: "toggleplay", icon: "play", hint: "space" },
];

export default component$(() => {
  const loc = useLocation();
  const path = loc.url.pathname;
  const docs = path.startsWith("/docs/");
  const home = path === "/";
  // The shared behaviour (behaviour/core.js): copy, card glow, card → detail, chips, reveals and, outside the
  // docs (which search with Pagefind), the ⌘K palette. Loaded once the document is ready.
  // eslint-disable-next-line qwik/no-use-visible-task -- it wires DOM listeners by design.
  useVisibleTask$(
    async () => {
      const { start } = await import("~/behaviour/core.js");
      start({ films: filmsData(), cmds: home ? cmds(HOME, PLAYER) : cmds([]), palette: !docs });
      // smooth wheel scrolling (behaviour/smooth.js): wheel only, native scroll position, off for reduced motion
      const { startSmooth } = await import("~/behaviour/smooth.js");
      startSmooth();
    },
    { strategy: "document-ready" },
  );
  return (
    <>
      <a class="skip" href="#content">
        Skip to content
      </a>
      <SiteNav on={path.startsWith("/gallery/") ? "gallery" : undefined} docs={docs} />
      <Slot />
      <SiteFooter />
    </>
  );
});
