import { Fragment, component$ } from "@builder.io/qwik";
import type { DocumentHead } from "@builder.io/qwik-city";
import { Eyebrow, Icon } from "~/components/site/icon";
import { Title } from "~/components/site/title";
import { SceneCard, Horizon } from "~/components/site/card";
import { LiveEditor } from "~/components/site/editor";
import { SCENES } from "~/content/scenes";
import { entry } from "~/content/numbers";
import { GALLERY, LOOP, SPEC, START } from "~/content/site";

/** A ledger number, shown as the ledger has it (`content/numbers.ts`). */
const N = ({ id, tag }: { id: string; tag?: "b" | "span" }) =>
  tag === "b" ? <b data-n={id}>{entry(id).value}</b> : <span data-n={id}>{entry(id).value}</span>;

/**
 * The home page, ported from the picked d2b preview (delight/d2b/index.html).
 * Its titles are renders (components/site/title.tsx); what is marked
 * `data-tt-in` enters with its section's title (behaviour/titles.js): "lead"
 * just before the letters, "follow" and the children of "each" as they settle.
 * The hero's lead paragraph was removed on 2026-12-19; the meta description
 * keeps its words.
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
        <Eyebrow icon="squares-four" text="Scenes in the repository" tt="lead" />
        <Title level={2} slug="what-you-can-make">What you can make</Title>
      </div>
      <div class="grid3" id="grid" data-tt-in="each">
        {SCENES.slice(0, 6).map((f) => (
          <SceneCard key={f.id} f={f} />
        ))}
      </div>
      <div class="sec-more" data-tt-in="follow">
        <a class="btn ghost press more" href={GALLERY}>
          {/* one flex item, as d2b's single text run: the button's gap must not open around the number */}
          <span>
            All <N id="scenes.count" /> scenes
          </span>{" "}
          <Icon n="arrow-right" />
        </a>
      </div>
    </section>
    <section class="sec" id="loop">
      <div class="sec-head">
        <Eyebrow icon="repeat" text="The loop" tt="lead" />
        <Title level={2} slug="four-commands">Four commands, the same ones an agent runs</Title>
        <p data-tt-in="follow">Write, check, edit, render. Each step answers in numbers.</p>
      </div>
      <ol class="loop-row" data-tt-in="each">
        {LOOP.map((s) => (
          <li key={s.title} class="step" tabIndex={0}>
            {/* the step's number is the list's own counter (site.css), not a figure in the text */}
            <span class="n tnum" />
            <Icon n={s.icon} />
            <b>{s.title}</b>
            <p>{s.say}</p>
            <pre data-tool>
              {s.lines.map((l, i) => (
                <Fragment key={l.value}>
                  {i > 0 && "\n"}
                  <span class={`ln ln-${l.kind}`} data-n={l.id || undefined}>
                    {l.value}
                  </span>
                </Fragment>
              ))}
            </pre>
          </li>
        ))}
      </ol>
    </section>
    <section class="sec" id="engine">
      <div class="sec-head">
        <Eyebrow icon="cpu" text="Engine" tt="lead" />
        <Title level={2} slug="one-rust-build">One Rust build</Title>
        <p data-tt-in="follow">No runtime to install. The same engine runs natively and in this tab.</p>
      </div>
      <div class="spec-row" data-tt-in="each">
        <div class="spec">
          <span class="k">Renders</span>
          <div class="pills">
            {SPEC.renders.map(([id, s]) => (id ? <span key={s} class="tag" data-n={id}>{s}</span> : <span key={s} class="tag">{s}</span>))}
          </div>
        </div>
        <div class="spec">
          <span class="k">
            Imports <em>Beta</em>
          </span>
          <div class="pills">
            {SPEC.imports.map((s) => (
              <span key={s} class="tag">
                {s}
              </span>
            ))}
          </div>
        </div>
        <div class="spec">
          <span class="k">Measured</span>
          <p>
            <N id="engine.frames" /> frames of <N id="engine.size" /> in <N id="engine.ms" tag="b" /> natively on one thread.
          </p>
        </div>
      </div>
    </section>
    <section class="sec end">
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
        <a class="btn ghost press" href={GALLERY}>
          Browse scenes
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
