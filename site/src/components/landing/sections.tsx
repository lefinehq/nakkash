import { component$, useSignal } from "@builder.io/qwik";
import { Film } from "./film";
import { Arrow, CopyButton, Rise } from "./parts";
import { Wordmark } from "./wordmark";
import {
  atRun,
  chapters,
  checkRun,
  contract,
  editRun,
  hero,
  links,
  loop,
  reel,
  repoFile,
  sceneExcerpt,
  specs,
  startTabs,
  works,
  type Work,
} from "./content";

/** The bar at the top: full width over the hero, a floating pill once the page scrolls. */
export const Nav = component$(() => (
  <header class="lp-nav" data-nav>
    <div class="lp-nav-in">
      <a class="lp-home" href="/" aria-label="nakkash, home">
        <Wordmark />
      </a>
      <nav aria-label="Site" class="lp-nav-links">
        <a href={links.docs}>Docs</a>
        <a href="#made-with">Examples</a>
        <a href={links.repo}>GitHub</a>
      </nav>
      <a class="lp-pill lp-pill-ink lp-pill-sm" href={links.start}>
        Get started
      </a>
    </div>
  </header>
));

export const Hero = component$(() => (
  <section class="lp-hero" aria-labelledby="lp-title">
    <div class="lp-wrap lp-hero-top">
      <Rise tag="h1" id="lp-title" lines={hero.title} class="lp-h1" />
      <div class="lp-hero-side">
        <p class="lp-lead">{hero.lead}</p>
        <div class="lp-actions">
          <a class="lp-pill lp-pill-ink" href={links.start}>
            Get started
          </a>
          <a class="lp-link" href={links.skill}>
            Read the agent skill <Arrow />
          </a>
        </div>
      </div>
    </div>
    <figure class="lp-reel" data-reel>
      <div class="lp-reel-clip">
        <video
          class="lp-film"
          data-film
          data-eager
          muted
          loop
          playsInline
          preload="metadata"
          width={1920}
          height={1080}
          poster="/film/reel.webp"
          aria-label="A 17 second film rendered by nakkash from reel.json: kinetic type, keyframes and springs, camera and depth, a chart, a shape mark"
        >
          <source src="/film/reel.mp4" type="video/mp4" />
        </video>
      </div>
      <figcaption class="lp-wrap lp-credit">
        <span class="lp-mono lp-credit-line">
          {reel.credit.map((c, i) => (
            <span key={i}>{c}</span>
          ))}
        </span>
        <a class="lp-link" href={reel.scene}>
          Open the scene <Arrow />
        </a>
      </figcaption>
    </figure>
  </section>
));

export const Agents = component$(() => (
  <section class="lp-section lp-agents" aria-labelledby="lp-agents">
    <div class="lp-wrap lp-agents-grid">
      <div class="lp-agents-copy">
        <p class="lp-label lp-mono">For agents</p>
        <Rise id="lp-agents" lines={["Built for agents"]} class="lp-h2" />
        <p class="lp-body" data-reveal>
          Your agent writes the scene. Every step answers in plain text it can read.
        </p>
        <a class="lp-link" href={links.forAgents} data-reveal>
          nakkash for agents <Arrow />
        </a>
      </div>
      <div class="lp-term lp-loop" data-reveal data-steps>
        {loop.map((s) => (
          <div class="lp-step" key={s.step}>
            <span class="lp-step-name">{s.step}</span>
            <div class="lp-step-io">
              <code class="lp-cmd">
                <span class="lp-prompt">$ </span>
                {s.cmd}
              </code>
              {s.out.map((o, i) => (
                <code class="lp-out" key={i}>
                  {o.ok && <span class="lp-ok">{o.ok}</span>}
                  {o.rest}
                </code>
              ))}
            </div>
            <CopyButton text={s.cmd} />
          </div>
        ))}
        <ul class="lp-contract" aria-label="For scripts">
          {contract.map((c) => (
            <li key={c} class="lp-mono">
              {c}
            </li>
          ))}
        </ul>
      </div>
    </div>
  </section>
));

const ChapterHead = component$((props: { i: number }) => {
  const c = chapters[props.i];
  return (
    <header class="lp-ch-head lp-wrap">
      <p class="lp-ch-n lp-mono" aria-hidden="true">
        {c.n}
      </p>
      <Rise tag="h3" lines={[c.noun]} class="lp-noun" />
      <div class="lp-ch-copy" data-reveal>
        <p class="lp-ch-title">{c.title}</p>
        <p class="lp-body">{c.text}</p>
      </div>
    </header>
  );
});

export const Chapters = component$(() => (
  <section class="lp-section lp-chapters" aria-label="What it does">
    <nav class="lp-chbar" aria-label="Chapters" data-chbar>
      <div class="lp-chbar-in">
        {chapters.map((c) => (
          <a key={c.id} href={`#${c.id}`} data-ch={c.id}>
            <span class="lp-mono">{c.n}</span> {c.noun}
          </a>
        ))}
      </div>
    </nav>

    <article id="scene" class="lp-chapter" data-chapter="scene">
      <ChapterHead i={0} />
      <div class="lp-stage lp-field-mist" data-wipe>
        <div class="lp-stage-media">
          <Film name="scene" label="The reel's chart shot: seven bars grow and a line is plotted over them" />
        </div>
        <div class="lp-stage-foot lp-stage-foot-code">
          <pre class="lp-term lp-json" aria-label="The plot layer in reel.json" data-steps>
            <code>{sceneExcerpt}</code>
          </pre>
          <a class="lp-link" href={links.sceneFormat}>
            Scene format <Arrow />
          </a>
        </div>
      </div>
    </article>

    <article id="check" class="lp-chapter" data-chapter="check">
      <ChapterHead i={1} />
      <div class="lp-stage lp-field-lapis" data-wipe>
        <div class="lp-stage-media lp-scope">
          <Film name="check" width={1280} height={555} label="A title runs off the frame; check finds it, and the fix it prints moves it back" />
        </div>
        <div class="lp-stage-foot lp-states" data-steps>
          <p class="lp-state lp-state-cmd lp-mono">
            <span class="lp-prompt">$ </span>
            {checkRun.cmd}
          </p>
          <p class="lp-state lp-state-err lp-mono">
            <b>{checkRun.error.code}</b>
            {checkRun.error.rest}
          </p>
          <p class="lp-state lp-state-fix lp-mono">
            <span class="lp-dim">fix: </span>
            {checkRun.fix}
          </p>
          <p class="lp-state lp-state-ok lp-mono">{checkRun.after}</p>
        </div>
      </div>
    </article>

    <article id="edit" class="lp-chapter" data-chapter="edit">
      <ChapterHead i={2} />
      <div class="lp-stage lp-field-saffron" data-wipe>
        <div class="lp-stage-media lp-scope">
          <Film name="edit" width={1280} height={555} label="Three edits to one scene: the headline, the field colour and a shape's colour" />
        </div>
        <div class="lp-stage-foot lp-runs" data-steps>
          {editRun.map((r, i) => (
            <p class="lp-run lp-mono" key={i}>
              <code class="lp-cmd">
                <span class="lp-prompt">$ </span>
                {r.cmd}
              </code>
              <code class="lp-run-out">{r.out}</code>
            </p>
          ))}
        </div>
      </div>
    </article>

    <article id="query" class="lp-chapter" data-chapter="query">
      <ChapterHead i={3} />
      <div class="lp-stage lp-field-sky" data-wipe>
        <div class="lp-stage-media lp-at">
          <img src="/film/query.webp" width={1280} height={720} loading="lazy" decoding="async" alt="Frame 30 of title-card.json, with the title's box drawn where nakkash at reports it" />
          <span
            class="lp-at-box"
            style={{
              left: `${((atRun.box.x - atRun.box.w / 2) / atRun.box.cw) * 100}%`,
              top: `${((atRun.box.y - atRun.box.h / 2) / atRun.box.ch) * 100}%`,
              width: `${(atRun.box.w / atRun.box.cw) * 100}%`,
              height: `${(atRun.box.h / atRun.box.ch) * 100}%`,
            }}
            aria-hidden="true"
          >
            <span class="lp-at-dot" />
          </span>
        </div>
        <div class="lp-stage-foot lp-runs" data-steps>
          <p class="lp-run lp-mono">
            <code class="lp-cmd">
              <span class="lp-prompt">$ </span>
              {atRun.cmd}
            </code>
            <code class="lp-run-out">{atRun.out}</code>
          </p>
          <a class="lp-link" href={links.cli}>
            Every command <Arrow />
          </a>
        </div>
      </div>
    </article>
  </section>
));

const WorkCard = component$((props: { w: Work }) => {
  const w = props.w;
  return (
    <a class={["lp-work", `lp-work-${w.aspect}`]} href={repoFile(w.path)} data-reveal>
      <span class="lp-work-media">
        <Film
          name={w.id}
          label={`${w.title}, rendered from ${w.path}`}
          width={w.aspect === "tall" ? 540 : 960}
          height={w.aspect === "tall" ? 960 : 540}
        />
      </span>
      <span class="lp-work-cap">
        <span class="lp-work-title">{w.title}</span>
        <span class="lp-work-meta lp-mono">
          {w.path.replace("examples/", "")} · {w.length}
        </span>
        <Arrow />
      </span>
    </a>
  );
});

export const Gallery = component$(() => (
  <section id="made-with" class="lp-section lp-gallery" aria-labelledby="lp-made">
    <div class="lp-wrap lp-gallery-head">
      <p class="lp-label lp-mono">Examples</p>
      <Rise id="lp-made" lines={["Made with nakkash"]} class="lp-h2" />
      <p class="lp-body" data-reveal>
        Examples from the repository, each one scene file.
      </p>
    </div>
    <div class="lp-works">
      <div class="lp-works-row lp-works-a">{works.slice(0, 3).map((w) => <WorkCard key={w.id} w={w} />)}</div>
      <div class="lp-works-row lp-works-b">{works.slice(3).map((w) => <WorkCard key={w.id} w={w} />)}</div>
    </div>
  </section>
));

export const Specs = component$(() => (
  <section class="lp-section lp-specs" aria-labelledby="lp-specs">
    <div class="lp-wrap lp-specs-grid">
      <div>
        <Rise id="lp-specs" lines={["Specifications"]} class="lp-h2" />
      </div>
      <dl class="lp-spec-list" data-reveal>
        {specs.map(([k, v]) => (
          <div class="lp-spec" key={k}>
            <dt>{k}</dt>
            <dd>{v}</dd>
          </div>
        ))}
      </dl>
    </div>
  </section>
));

export const Start = component$(() => {
  const tab = useSignal(startTabs[0].id);
  return (
    <section id="get-started" class="lp-start" aria-labelledby="lp-start">
      <div class="lp-wrap lp-start-grid">
        <div>
          <Rise id="lp-start" lines={["Get started"]} class="lp-h2" />
          <p class="lp-body" data-reveal>
            Early development: build from source.
          </p>
        </div>
        <div class="lp-tabs" data-reveal>
          <div class="lp-tablist" role="tablist" aria-label="Ways to start">
            {startTabs.map((t) => (
              <button
                key={t.id}
                type="button"
                role="tab"
                id={`tab-${t.id}`}
                aria-controls={`panel-${t.id}`}
                aria-selected={tab.value === t.id}
                tabIndex={tab.value === t.id ? 0 : -1}
                class="lp-tab"
                onClick$={() => (tab.value = t.id)}
              >
                {t.label}
              </button>
            ))}
          </div>
          {startTabs.map((t) => (
            <div
              key={t.id}
              role="tabpanel"
              id={`panel-${t.id}`}
              aria-labelledby={`tab-${t.id}`}
              hidden={tab.value !== t.id}
              class="lp-panel"
            >
              {t.note && <p class="lp-panel-note">{t.note}</p>}
              <div class="lp-term lp-block">
                <pre>
                  <code>
                    {t.lines.map((l, i) => (
                      <span key={i} class="lp-block-line">
                        {t.id === "agent" ? "" : <span class="lp-prompt">$ </span>}
                        {l}
                        {"\n"}
                      </span>
                    ))}
                  </code>
                </pre>
                <CopyButton text={t.lines.join("\n")} label={`Copy the ${t.label.toLowerCase()} lines`} />
              </div>
            </div>
          ))}
        </div>
      </div>
    </section>
  );
});

export const Footer = component$(() => (
  <footer class="lp-footer">
    <div class="lp-wrap lp-footer-in">
      <Wordmark />
      <nav aria-label="Footer" class="lp-footer-links">
        <a href={links.docs}>Docs</a>
        <a href={links.repo}>GitHub</a>
        <a href={links.changelog}>Changelog</a>
        <a href={links.licence}>Licence</a>
      </nav>
    </div>
  </footer>
));
