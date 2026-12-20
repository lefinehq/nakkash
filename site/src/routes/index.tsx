import { component$ } from "@builder.io/qwik";
import type { DocumentHead } from "@builder.io/qwik-city";
import { Eyebrow, Icon } from "~/components/site/icon";
import { Title } from "~/components/site/title";
import { Horizon } from "~/components/site/card";
import { LiveEditor } from "~/components/site/editor";
import { Loop } from "~/components/site/loop";
import { Engine } from "~/components/site/engine";
import { Showcase } from "~/components/site/showcase";
import { START } from "~/content/site";
import { TILE_D } from "~/brand";
import { ClosingLight, ClosingRun } from "~/components/site/closing";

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
 * place between the hero and the loop (components/site/showcase.tsx).
 */
export default component$(() => (
  <main id="content" class="home">
    <section class="hero" data-glow>
      <div class="hero-copy" data-first-screen>
        <Eyebrow icon="play-circle" text="Running in this tab, compiled to WebAssembly" tt="lead" />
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
        <Horizon />
        <LiveEditor />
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
        <p data-tt-in="follow">No runtime to install. The same engine runs natively and in this tab.</p>
      </div>
      <Engine />
    </section>
    {/* The closing call. Trial, 2026-12-20 (removed once Fatih picks): ?cf=1-6 (root.tsx) picks the take, with the footer
        of the same take (components/site/footer.tsx, the trial blocks at the end of styles/site.css). Round 1: 1 Tailwind's
        ruled rows, 2 Zed's tile over a grid, 3 Resend's large centred title. Round 2 (components/site/closing.tsx): 4 Reflect's
        light rising under the call and cut by the footer, 5 Railway's world with the command in it, run by the engine,
        6 Unicorn Studio's call over a giant lit wordmark. Round 3 (Fatih's pick of direction, lué.studio's own end): 7 Lué's
        end 1:1, the title shown as type, the statement and the pill button; 8 the same with the T2 light between the call and
        the footer's tile (ClosingLight). Each take shows only its own parts. */}
    <section class="sec end" id="start">
      <Horizon small />
      <div class="end-grid" aria-hidden="true" />
      <svg class="end-tile" viewBox="0 0 64 64" aria-hidden="true">
        <rect class="tb" width="64" height="64" rx="16" />
        <path class="tg" d={TILE_D} />
      </svg>
      <ClosingLight />
      <div class="sec-head">
        <Eyebrow icon="terminal-window" text="Start" tt="lead" />
        <Title level={2} slug="render-your-first-scene">Render your first scene</Title>
        {/* the phrases are lines in take 7 and 8, as Lué sets its statement (styles/site.css); inline elsewhere */}
        <p data-tt-in="follow">
          <span class="ln">One command,</span> <span class="ln">one file,</span> <span class="ln">a film.</span>
        </p>
      </div>
      <div class="hero-cta center" data-tt-in="each">
        <a class="btn primary press" href={START} data-primary>
          Your first render <Icon n="arrow-right" />
        </a>
      </div>
      <ClosingRun />
    </section>
  </main>
));

export const head: DocumentHead = {
  title: "Play with the engine",
  meta: [{ name: "description", content: "nakkash is an open-source motion-graphics engine in Rust that AI agents drive with small scene files. The window below is the engine itself." }],
  links: [{ rel: "modulepreload", href: "/engine/pkg/nakkash_web.js" }],
};
