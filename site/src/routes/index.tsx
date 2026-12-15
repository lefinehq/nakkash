import { component$ } from "@builder.io/qwik";
import { routeLoader$, type DocumentHead } from "@builder.io/qwik-city";
import { site } from "../../site.config";
import { hero, install, madeWith } from "~/content/copy";
import { landing, type Shown } from "~/content/landing";
import { LOOP } from "~/content/numbers";
import { Chapter } from "~/components/ui/chapter";
import { CodeLine } from "~/components/ui/code-line";
import { DitherBand } from "~/components/ui/dither-band";
import { Caption, FilmLoop, Frame } from "~/components/ui/media-frame";
import { Opening } from "~/components/ui/opening";
import { Pill } from "~/components/ui/pill";

export const useLanding = routeLoader$(() => landing());

const PROOF_URL = `${site.repo}/blob/${site.branch}/site/proof/agent-loop.txt`;

/**
 * The landing, as a film program: the hero film with the title and one
 * line of its scene, then chapters (one noun, one sentence, one render),
 * the films made with nakkash, and how to install it.
 */
/**
 * The agent loop: its film when there is one, with the real transcript
 * under it as the caption; without a film, the transcript is the picture.
 * Either way the lines step in on the shared clock.
 */
const AgentLoop = component$((props: { film?: Shown }) => {
  const f = props.film;
  const lines = (
    <div class={["transcript-lines", f && "caption-lines"]} data-sequence data-step="0.8" data-hold="5">
      {LOOP.map((l) => (
        <CodeLine key={l.id} ledger={l.id} kind={l.kind} />
      ))}
    </div>
  );
  return (
    <figure class="media" data-reveal>
      {f ? (
        <Frame ratio="16 / 9">
          <img class="poster" src={f.poster} alt="" width={f.w} height={f.h} loading="lazy" decoding="async" />
          <FilmLoop film={f} />
        </Frame>
      ) : (
        <Frame class="transcript" label="A terminal session: check, edit, fix, query and render">
          {lines}
        </Frame>
      )}
      <figcaption class="caption">
        {f && (
          <span class="caption-path" data-n={f.sceneId}>
            {f.scene}
          </span>
        )}
        {f && lines}
        <a class="caption-path" href={PROOF_URL}>
          site/proof/agent-loop.txt
        </a>
      </figcaption>
    </figure>
  );
});

export default component$(() => {
  const data = useLanding().value;
  const film = data.heroFilm;
  return (
    <main id="content" class="landing" data-landing>
      <section class="hero" aria-labelledby="hero-title">
        <div class="hero-copy" data-first-screen>
          <h1 id="hero-title" class="display">
            {hero.title}
          </h1>
          <p class="lead">{hero.sub}</p>
          {film?.line && (
            <CodeLine class="hero-line" text={film.line} ledger={film.lineId} live="hero-film" />
          )}
        </div>
        {film && (
          <figure class="media hero-media">
            <Frame ratio={`${film.w} / ${film.h}`}>
              <img
                class="poster"
                src={film.poster}
                alt=""
                width={film.w}
                height={film.h}
                fetchPriority="high"
                decoding="async"
              />
              <FilmLoop film={film} id="hero-film" eager />
            </Frame>
            {/* The hero shows its scene line above the film already. */}
            <Caption film={film} line={false} />
          </figure>
        )}
      </section>

      {data.chapters.map((c) => (
        <Chapter key={c.id} chapter={c} custom={c.id === "loop"}>
          {c.id === "loop" && <AgentLoop film={c.film} />}
        </Chapter>
      ))}

      {data.made.length > 0 && (
        <section class="chapter made" id="made" aria-labelledby="made-title">
          <Opening label={madeWith.label} title={madeWith.title} id="made-title" />
          <ul class="strip" data-reveal>
            {data.made.map((f) => (
              <li key={f.id} class="card" data-card>
                <a href={f.sceneUrl ?? site.repo}>
                  <Frame ratio={`${f.w} / ${f.h}`} class="card-frame">
                    <img class="poster" src={f.poster} alt="" width={f.w} height={f.h} loading="lazy" decoding="async" />
                    <FilmLoop film={f} mode="hover" />
                  </Frame>
                  <span class="card-title">{f.title}</span>
                  <span class="card-path" data-n={f.sceneId}>
                    {f.scene}
                  </span>
                </a>
              </li>
            ))}
          </ul>
        </section>
      )}

      <DitherBand />

      <section class="chapter install" id="install" aria-labelledby="install-title">
        <Opening label={install.label} title={install.title} id="install-title" />
        <div class="commands" data-reveal>
          {install.commands.map((c) => (
            <CodeLine key={c} text={`$ ${c}`} kind="in" />
          ))}
        </div>
        <p class="actions" data-reveal>
          <Pill href="/docs/guide/install/">Install guide</Pill>
          <Pill href="/docs/guide/for-agents/">For agents</Pill>
        </p>
      </section>
    </main>
  );
});

export const head: DocumentHead = ({ resolveValue }) => {
  const data = resolveValue(useLanding);
  const poster = data.heroFilm?.poster;
  return {
    title: "",
    meta: [{ name: "description", content: hero.sub }],
    links: poster ? [{ rel: "preload", as: "image", href: poster, fetchpriority: "high" }] : [],
  };
};
