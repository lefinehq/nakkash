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

/** Trial, 2026-12-20 (?seam=3): a seam row opening each section, the page's section names as cells, the current lit. */
const TABS: [string, string][] = [["make", "Showcase"], ["loop", "The loop"], ["engine", "Engine"], ["start", "Start"]];
const SeamTabs = ({ on }: { on: string }) => (
  <nav class="seam-tabs" aria-hidden="true">
    {TABS.map(([id, t]) => (
      <a key={id} href={`#${id}`} tabIndex={-1} aria-current={id === on ? "true" : undefined}>
        {t}
      </a>
    ))}
  </nav>
);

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
  <main id="content">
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
      <SeamTabs on="make" />
      <div class="sec-head">
        <Eyebrow icon="film-strip" text="Made with nakkash" tt="lead" />
        <Title level={2} slug="what-you-can-make">What you can make</Title>
      </div>
      <Showcase />
    </section>
    <section class="sec" id="loop">
      <SeamTabs on="loop" />
      <div class="sec-head">
        <Eyebrow icon="repeat" text="The loop" tt="lead" />
        <Title level={2} slug="four-commands">Four commands</Title>
        <p data-tt-in="follow">Write, check, edit, render. Each step answers in numbers.</p>
      </div>
      <Loop />
    </section>
    <section class="sec" id="engine">
      <SeamTabs on="engine" />
      <div class="sec-head">
        <Eyebrow icon="cpu" text="Engine" tt="lead" />
        <Title level={2} slug="one-rust-build">One Rust build</Title>
        <p data-tt-in="follow">No runtime to install. The same engine runs natively and in this tab.</p>
      </div>
      <Engine />
    </section>
    <section class="sec end" id="start">
      <SeamTabs on="start" />
      <Horizon small />
      <div class="sec-head">
        <Eyebrow icon="terminal-window" text="Start" tt="lead" />
        <Title level={2} slug="render-your-first-scene">Render your first scene</Title>
        <p data-tt-in="follow">One command, one file, a film.</p>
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
