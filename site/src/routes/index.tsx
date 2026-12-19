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

/**
 * The home page, ported from the picked d2b preview (delight/d2b/index.html).
 * Its titles are renders (components/site/title.tsx); what is marked
 * `data-tt-in` enters with its section's title (behaviour/titles.js): "lead"
 * just before the letters, "follow" and the children of "each" as they settle.
 * The hero's lead paragraph was removed on 2026-12-19, the sections' sublines
 * on 2026-12-20 (Fatih: no description under a title); the meta description
 * keeps the hero's words. The old showcase (placeholder cards and the gallery)
 * was removed on 2026-12-20; the same day five finished films took its
 * place between the hero and the loop (components/site/showcase.tsx).
 */
export default component$(() => (
  <main id="content">
    <section class="hero" data-glow>
      <div class="hero-copy" data-first-screen>
        <Eyebrow icon="cpu" text="Running in this tab, compiled to WebAssembly" tt="lead" />
        <Title level={1} slug="hero">
          Write a scene.
          <br />
          <span class="lit">Watch it render as you type.</span>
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
        <Title level={2} slug="four-commands">Four commands, the same ones an agent runs</Title>
      </div>
      <Loop />
    </section>
    <section class="sec" id="engine">
      <div class="sec-head">
        <Eyebrow icon="cpu" text="Engine" tt="lead" />
        <Title level={2} slug="one-rust-build">One Rust build</Title>
      </div>
      <Engine />
    </section>
    <section class="sec end">
      <Horizon small />
      <div class="sec-head">
        <Eyebrow icon="terminal-window" text="Start" tt="lead" />
        <Title level={2} slug="render-your-first-scene">Render your first scene</Title>
      </div>
      <div class="hero-cta center" data-tt-in="each">
        <a class="btn primary press" href={START} data-primary>
          Your first render <Icon n="arrow-right" />
        </a>
      </div>
    </section>
  </main>
));

export const head: DocumentHead = {
  title: "Play with the engine",
  meta: [{ name: "description", content: "nakkash is an open-source motion-graphics engine in Rust that AI agents drive with small scene files. The window below is the engine itself." }],
  links: [{ rel: "modulepreload", href: "/engine/pkg/nakkash_web.js" }],
};
