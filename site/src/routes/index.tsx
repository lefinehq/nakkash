import { component$ } from "@builder.io/qwik";
import type { DocumentHead } from "@builder.io/qwik-city";
import { Eyebrow, Icon } from "~/components/site/icon";
import { Title } from "~/components/site/title";
import { HeroPlayer } from "~/components/site/player";
import { Loop } from "~/components/site/loop";
import { Engine } from "~/components/site/engine";
import { Showcase } from "~/components/site/showcase";
import { Compare } from "~/components/site/compare";
import { GITHUB, START } from "~/content/site";
import { entry } from "~/content/numbers";
import { EndLight } from "~/components/site/end-light";
import { EdgeLight } from "~/components/site/edge-light";
import { LIGHT, EDGE } from "~/content/light";
import { homeJsonLd, jsonLdScript } from "~/content/seo";

const STARS = entry("github.stars").value;

/**
 * The home page, ported from the picked d2b preview (delight/d2b/index.html).
 * Its titles are renders (components/site/title.tsx); what is marked
 * `data-tt-in` enters with its section's title (behaviour/titles.js): "lead"
 * just before the letters, "follow" and the children of "each" as they settle.
 * The hero's lead paragraph was removed on 2026-12-19; the meta description
 * keeps its words. The subtitle renders under the hero and loop titles
 * ("Watch it render as you type.", "the same ones an agent runs") left on
 * 2026-12-20: a title is one render, the sections keep their plain sublines. The old showcase (placeholder cards and the gallery)
 * was removed on 2026-12-20; the same day five finished films took its
 * place between the hero and the loop (components/site/showcase.tsx). The
 * hero's live editor (the engine compiled to WebAssembly) gave way to the
 * same films, playing one after another (components/site/player.tsx), on
 * 2026-12-20 (Fatih: "Gerçek videolar oynasın").
 */
export default component$(() => (
  <main id="content" class="home">
    <section class="hero" data-glow>
      <div class="hero-copy" data-first-screen>
        <Eyebrow icon="play-circle" text="Films rendered by nakkash" tt="lead" />
        <Title level={1} slug="hero">
          Write a scene.
        </Title>
        <div class="hero-cta" data-tt-in="each">
          <a class="btn primary press" href={START} data-primary>
            Your first render <Icon n="arrow-right" />
          </a>
          <button class="btn ghost press" data-copy="nakkash render examples/launch.json --out launch.mp4">
            <Icon n="copy" class="ic-cp" />
            <Icon n="check" class="ic-ok" />
            <span>nakkash render</span>
          </button>
        </div>
      </div>
      <div class="stage-wrap" data-tt-in="follow">
        {/* T2c: no object above the window; its top edge eclipses the light (components/site/edge-light.tsx) */}
        <EdgeLight spot="hero" first />
        <HeroPlayer />
      </div>
    </section>
    <section class="sec" id="make">
      <div class="sec-head">
        <Eyebrow icon="film-strip" text="Made with nakkash" tt="lead" />
        <Title level={2} slug="what-you-can-make">What you can make</Title>
      </div>
      <Showcase />
    </section>
    <section class="sec" id="loop">
      <div class="sec-head">
        <Eyebrow icon="repeat" text="The loop" tt="lead" />
        <Title level={2} slug="four-commands">Four commands</Title>
        <p data-tt-in="follow">Write, check, edit, render. Each step answers in numbers.</p>
      </div>
      <Loop />
    </section>
    <section class="sec" id="engine">
      <div class="sec-head">
        <Eyebrow icon="cpu" text="Engine" tt="lead" />
        <Title level={2} slug="one-rust-build">One Rust build</Title>
        <p data-tt-in="follow">No runtime to install. One binary checks, edits and renders.</p>
      </div>
      <Engine />
    </section>
    {/* nakkash next to HyperFrames and Remotion: components/site/compare.tsx, content/compare.ts, styles/compare.css;
        every cell sourced in site/proof/compare-tools.md. Trial, 2026-12-21 (removed once Fatih picks): three takes of
        the table behind ?ct=1|2|3 (Vercel's, Clerk's and Supabase's pricing tables; take 1 without it). */}
    <section class="sec cmp-sec" id="compare">
      <div class="sec-head">
        <Eyebrow icon="scales" text="Compared" tt="lead" />
        <Title level={2} slug="side-by-side">Side by side</Title>
      </div>
      <Compare />
    </section>
    {/* The closing call (Fatih's pick 2026-12-20, the closing trial's take 1 with the T2d end light): the head left on
        full-bleed ruled rows, after tailwindcss.com's end of page, and the light on its right (on phones under the button),
        components/site/end-light.tsx. Styles: styles/site.css, "the end of the home page"; the render's measured horizon and
        its height over its width (content/light.ts) reach the CSS as --hz and --lr. */}
    <section class="sec end" id="start" style={{ "--hz": String(LIGHT.horizon), "--lr": String(LIGHT.h / LIGHT.w) }}>
      <div class="sec-head">
        <Title level={2} slug="render-your-first-scene">Render your first scene</Title>
        <p data-tt-in="follow">One command, one file, a film.</p>
      </div>
      <div class="hero-cta center" data-tt-in="each">
        <a class="btn primary press" href={START} data-primary>
          Your first render <Icon n="arrow-right" />
        </a>
        {/* the second action: the repository, with its star count from the numbers ledger (as the nav's) */}
        <a class="btn ghost press end-star" href={GITHUB} aria-label={`Star nakkash on GitHub, ${STARS} stars`}>
          <Icon n="github-logo" /> Star on GitHub
          <span class="tnum" data-n="github.stars">
            {STARS}
          </span>
        </a>
      </div>
      <EndLight />
    </section>
  </main>
));

/** `fetchpriority` on a preload: DocumentLink does not type it, router-head.tsx renders every key it is given */
const HIGH: object = { fetchpriority: "high" };

const HOME_DESC =
  "Open-source motion graphics and video engine in Rust. Write small JSON scenes, check frames in numbers, and render native video from one CLI.";

export const head: DocumentHead = {
  title: "nakkash — Open-Source Motion Graphics Engine in Rust",
  meta: [{ name: "description", content: HOME_DESC }],
  links: [
    // the hero's edge light is the page's largest paint: its poster is fetched first, the narrow one on phones
    { rel: "preload", as: "image", type: "image/webp", href: EDGE.hero.wide.poster, media: `not all and ${EDGE.hero.narrow.media}`, ...HIGH },
    { rel: "preload", as: "image", type: "image/webp", href: EDGE.hero.narrow.poster, media: EDGE.hero.narrow.media, ...HIGH },
  ],
  scripts: [jsonLdScript(homeJsonLd(HOME_DESC))],
};
