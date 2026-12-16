import { component$ } from "@builder.io/qwik";
import { routeLoader$, type DocumentHead } from "@builder.io/qwik-city";
import { site } from "../../site.config";
import { band, hero, install, madeWith } from "~/content/copy";
import type { Step } from "~/content/hero";
import { landing, type Shown } from "~/content/landing";
import { LOOP } from "~/content/numbers";

export const useLanding = routeLoader$(() => landing());

const PROOF = `${site.repo}/blob/${site.branch}/site/proof/`;

const COPY_ICON = (
  <>
    <svg class="cp" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" aria-hidden="true">
      <rect x="5" y="5" width="8.5" height="8.5" rx="1.5" />
      <path d="M10.5 3.5v-.5A1.5 1.5 0 0 0 9 1.5H3A1.5 1.5 0 0 0 1.5 3v6A1.5 1.5 0 0 0 3 10.5h.5" />
    </svg>
    <svg class="ok" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" aria-hidden="true">
      <path d="M3 8.5l3 3 7-7" />
    </svg>
  </>
);

/** One step of the session as the terminal shows it, finished. */
const TermStep = component$((props: { step: Step; hist?: boolean; last?: boolean }) => {
  const s = props.step;
  return (
    <div class={["step", props.hist && "hist", props.last && "last"]}>
      {s.kind === "note" ? (
        <div class="m">
          {"# "}
          <span data-n={s.n}>{s.text}</span>
        </div>
      ) : (
        <div>
          <span class="p">agent › </span>
          <span class="c" data-n={s.n}>
            {s.text}
          </span>
        </div>
      )}
      {s.out.map((l, i) => (
        <div key={i} class={l.cls} data-n={l.n}>
          {l.text}
        </div>
      ))}
    </div>
  );
});

/** A film in a dark card on its colour field, or as a cell's picture. */
const Film = component$((props: { film: Shown; mode?: "view" | "hover"; lazy?: boolean; cell?: boolean }) => {
  const f = props.film;
  return (
    <div class="film-box" style={props.cell ? undefined : { aspectRatio: `${f.w} / ${f.h}` }}>
      <img src={f.poster} alt="" width={f.w} height={f.h} loading={props.lazy === false ? "eager" : "lazy"} decoding="async" />
      {f.mp4 && (
        <video data-film={props.mode ?? "view"} muted loop playsInline preload="none" poster={f.poster} width={f.w} height={f.h} aria-label={`${f.title}, rendered by nakkash from ${f.scene}`}>
          {f.webm && <source src={f.webm} type="video/webm" />}
          <source src={f.mp4} type="video/mp4" />
        </video>
      )}
    </div>
  );
});

export default component$(() => {
  const data = useLanding().value;
  const H = data.hero;
  const si = H.steps.findIndex((s) => s.key === H.start);
  const hist = [4, 3, 2, 1].map((k) => H.steps[(si - k + H.steps.length) % H.steps.length]);
  const still = H.frames.render[H.frames.render.length - 1];
  return (
    <main id="content" class="landing">
      <section class="hero" aria-labelledby="hero-title">
        <div class="wrap">
          <div class="rail">
            <div data-first-screen>
              <h1 id="hero-title">
                {hero.title[0]}
                <em>{hero.title[1]}</em>
                {hero.title[2]}
              </h1>
              <p class="lead">{hero.sub}</p>
              <p class="hero-acts">
                <a class="btn btn-line" href="/docs/guide/install/">
                  Install guide
                </a>
                <a class="btn btn-line" href="/docs/guide/for-agents/">
                  For agents
                </a>
              </p>
            </div>
            <div class="hx" data-hero>
              <div class="term" data-tool>
                <div class="term-bar">
                  <span class="who">agent</span>
                  <span class="file">session on rich.json</span>
                  <span class="sp" />
                  <a href={`${PROOF}hero-session.json`}>recorded</a>
                  <button class="term-copy" type="button" aria-label="Copy the command">
                    {COPY_ICON}
                  </button>
                </div>
                <div class="term-body" aria-live="off">
                  {hist.map((s, i) => (
                    <TermStep key={s.key} step={s} hist last={i === 3} />
                  ))}
                  <TermStep step={H.steps[si]} />
                </div>
              </div>
              <div class="hart">
                <div class="hart-frame">
                  <img src={still} alt="" width={1280} height={720} fetchPriority="high" decoding="async" />
                </div>
                <div class="hart-board" />
                <canvas
                  role="img"
                  aria-label="Frames nakkash rendered from the scene in the agent's session: the card the check found below the frame, the place the check suggested, the place the agent kept, the render's frames and four checked variants, one picked."
                />
              </div>
              <script type="application/json" dangerouslySetInnerHTML={JSON.stringify(H).replace(/</g, "\\u003c")} />
            </div>
          </div>
        </div>
      </section>

      <section class="spec" aria-label="Formats">
        <div class="wrap">
          <div class="rail">
            {data.spec.map((row) => (
              <div class="spec-row" key={row.label}>
                <span class="spec-l">
                  {row.label}
                  {row.tag && <span class="tag tag-l">{row.tag}</span>}
                </span>
                {row.items.map((it) => (
                  <span key={it.text} data-n={it.n}>
                    {it.text}
                  </span>
                ))}
              </div>
            ))}
          </div>
        </div>
      </section>

      <section class="band" aria-labelledby="band-title">
        <div class="band-head">
          <div class="wrap">
            <div class="rail-d" data-reveal>
              <p class="label">{band.label}</p>
              <h2 id="band-title">{band.title}</h2>
            </div>
          </div>
        </div>
        <div class="wrap band-wrap">
          <div class="band-grid rail-d">
            <aside class="side" aria-label="Chapters">
              <ul>
                {data.chapters.map((c, i) => (
                  <li key={c.id}>
                    <a href={`#${c.id}`} data-side={c.id} class={i === 0 ? "on" : undefined}>
                      {c.id}
                    </a>
                  </li>
                ))}
              </ul>
            </aside>
            <div>
              {data.chapters.map((c) => (
                <article class="ch" id={c.id} key={c.id}>
                  <div class="txt" data-reveal>
                    <span class="label">// {c.id}</span>
                    <h3>{c.noun}</h3>
                    <p>{c.sentence}</p>
                    {c.film ? (
                      <a class="path" href={c.film.sceneUrl} data-n={c.film.sceneId}>
                        {c.film.scene}
                      </a>
                    ) : (
                      <a class="path" href={`${PROOF}agent-loop.txt`}>
                        site/proof/agent-loop.txt
                      </a>
                    )}
                  </div>
                  <div class="field" data-hue={c.hue}>
                    <div class="card" data-card>
                      {c.film ? (
                        <>
                          <Film film={c.film} />
                          {c.film.line && (
                            <div class="bar" data-tool>
                              <span data-n={c.film.lineId}>{c.film.line}</span>
                            </div>
                          )}
                        </>
                      ) : (
                        <div class="lines" data-tool role="img" aria-label="A recorded terminal session: check, edit, the fix, query and render">
                          {LOOP.map((l) => (
                            <div key={l.id} class={l.kind === "in" ? "c" : l.kind === "fix" ? "e" : "o"} data-n={l.id}>
                              {l.value}
                            </div>
                          ))}
                        </div>
                      )}
                    </div>
                  </div>
                </article>
              ))}
            </div>
          </div>
        </div>
      </section>

      {data.made.length > 0 && (
        <section class="made" aria-labelledby="made-title">
          <div class="wrap">
            <div class="rail">
              <div class="made-head" data-reveal>
                <div>
                  <p class="label">{madeWith.label}</p>
                  <h2 id="made-title">{madeWith.title}</h2>
                </div>
                <a class="btn btn-line" href="/docs/guide/gallery/">
                  {madeWith.more}
                </a>
              </div>
              <ul class="cells">
                {data.made.map((f) => (
                  <li key={f.id}>
                    <a href={f.page}>
                      <Film film={f} mode="hover" cell />
                      <span class="t">{f.title}</span>
                      <span class="p" data-n={f.sceneId}>
                        {f.scene}
                      </span>
                    </a>
                  </li>
                ))}
              </ul>
            </div>
          </div>
        </section>
      )}

      <section class="end on-d" id="install" aria-labelledby="install-title">
        <div class="wrap">
          <div class="rail-d install">
            <div class="txt" data-reveal>
              <span class="label">{install.label}</span>
              <h2 id="install-title">{install.title}</h2>
              <div class="acts">
                <a class="btn btn-line" href="/docs/guide/install/">
                  Install guide
                </a>
                <a class="btn btn-line" href="/docs/guide/for-agents/">
                  For agents
                </a>
              </div>
            </div>
            <div class="field" data-hue="violet">
              <div class="card" data-card>
                <div class="lines" data-tool>
                  {install.commands.map((c) => (
                    <div key={c}>
                      <span class="p">$ </span>
                      {c}
                    </div>
                  ))}
                </div>
              </div>
            </div>
          </div>
        </div>
      </section>
    </main>
  );
});

export const head: DocumentHead = ({ resolveValue }) => {
  const data = resolveValue(useLanding);
  const still = data.hero.frames.render[data.hero.frames.render.length - 1];
  return {
    title: "",
    meta: [{ name: "description", content: hero.sub }],
    links: [{ rel: "preload", as: "image", href: still, fetchpriority: "high" }],
  };
};
