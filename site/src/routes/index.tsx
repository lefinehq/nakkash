import { component$, useStyles$ } from "@builder.io/qwik";
import type { DocumentHead } from "@builder.io/qwik-city";
import styles from "~/components/landing/landing.css?inline";
import motion from "~/components/landing/motion.js?raw";
import { Agents, Chapters, Footer, Gallery, Hero, Nav, Specs, Start } from "~/components/landing/sections";

/**
 * Marks the page as moving before anything paints, so content that rises on
 * entry does not show first and then jump; reduced motion skips it.
 */
const MOTION_INIT = `if(!matchMedia("(prefers-reduced-motion: reduce)").matches&&"IntersectionObserver"in window)document.documentElement.classList.add("lp-moving")`;

/**
 * The landing page: a film made by the engine, the loop an agent runs, the
 * four commands as chapters, renders of the repository's examples, the
 * specifications and the ways to start. Words, commands and films live in
 * `src/components/landing/content.ts`.
 */
export default component$(() => {
  useStyles$(styles);
  return (
    <>
      <script dangerouslySetInnerHTML={MOTION_INIT} />
      <div class="lp">
        <Nav />
        <main id="content">
          <Hero />
          <Agents />
          <Chapters />
          <Gallery />
          <Specs />
          <Start />
        </main>
        <Footer />
      </div>
      <script dangerouslySetInnerHTML={motion} />
    </>
  );
});

export const head: DocumentHead = {
  title: "",
  meta: [
    {
      name: "description",
      content:
        "An open-source motion graphics engine in Rust, built for agents: one-line edits, checks in numbers, native renders, no browser.",
    },
  ],
  links: [
    { rel: "preload", href: "/fonts/funnel-display.woff2", as: "font", type: "font/woff2", crossorigin: "" },
    { rel: "preload", href: "/fonts/funnel-sans.woff2", as: "font", type: "font/woff2", crossorigin: "" },
  ],
};
