import { component$, useSignal, useVisibleTask$ } from "@builder.io/qwik";
import { FILMS, REELS, hero, media, type Film } from "~/content/showcase";
import { Icon } from "~/components/site/icon";

const COPY_ICON = (
  <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" aria-hidden="true">
    <rect x="5" y="5" width="8.5" height="8.5" rx="1.5" />
    <path d="M10.5 3.5v-.5A1.5 1.5 0 0 0 9 1.5H3A1.5 1.5 0 0 0 1.5 3v6A1.5 1.5 0 0 0 3 10.5h.5" />
  </svg>
);

/**
 * The docs gallery (`/docs/guide/gallery/`): shows the five flagship showcase
 * films and four vertical reels with the same 1080p lightbox as the home page,
 * followed by local render commands.
 */
export const DocsGallery = component$(() => {
  const root = useSignal<HTMLElement>();
  // eslint-disable-next-line qwik/no-use-visible-task -- plays the showcase loops in view and wires the 1080p lightbox.
  useVisibleTask$(async () => {
    const { startShowcase } = await import("~/behaviour/showcase.js");
    if (root.value) {
      startShowcase(
        root.value,
        [...FILMS, ...REELS].map((f) => ({ ...f, ...media(f) })),
      );
    }
  });

  const showcaseCard = (f: Film, featured = false) => {
    const m = media(f);
    const poster = featured ? hero(f).posterWide : m.poster;
    const cls = f.tall ? "sc-card tall" : featured ? "sc-card dg-featured" : "sc-card";
    return (
      <a
        key={f.id}
        class={cls}
        href={m.full}
        data-sc={f.id}
        aria-label={`${f.title}, ${f.kind}. Play the film`}
      >
        <span class="sc-m">
          <video
            data-src={m.loop}
            poster={poster}
            muted
            loop
            playsInline
            preload="none"
            disablePictureInPicture
            aria-hidden="true"
            width={f.tall ? 540 : featured ? 1600 : 960}
            height={f.tall ? 960 : featured ? 900 : 540}
          />
          <span class="sc-play" aria-hidden="true">
            <Icon n="play" />
          </span>
        </span>
        <span class="sc-cap">
          <b>{f.title}</b>
          <span>{f.kind}</span>
        </span>
        {!f.tall && <span class="dg-blurb">{f.blurb}</span>}
      </a>
    );
  };

  return (
    <div class="doc-gallery">
      <p class="dg-copy">
        Every film on this page is rendered natively by nakkash from a scene file in the repository. Click any film or reel to watch the 1080p cut.
      </p>

      <div ref={root} class="dg-showcase">
        <h2 id="showcase-films" class="dg-h2">
          Showcase films
          <a class="anchor" href="#showcase-films" aria-label="Link to this section" />
        </h2>
        <p class="dg-copy">
          Five flagship motion films rendered natively by nakkash. See{" "}
          <a href="/docs/examples/showcase/">Showcase sequences</a> for scene files and local rendering.
        </p>

        <div class="dg-films">
          {FILMS.map((f, i) => showcaseCard(f, i === 0))}
        </div>

        <h2 id="short-reels" class="dg-h2">
          Short reels
          <a class="anchor" href="#short-reels" aria-label="Link to this section" />
        </h2>
        <p class="dg-copy">
          Four 9:16 vertical cuts with voice-over and music. Click any reel to watch with sound.
        </p>

        <div class="dg-reels">
          {REELS.map((r) => showcaseCard(r))}
        </div>
      </div>

      <h2 id="render-one-yourself" class="dg-h2">
        Render one yourself
        <a class="anchor" href="#render-one-yourself" aria-label="Link to this section" />
      </h2>
      <p class="dg-copy">
        Fetch and verify the showcase asset pack once, then render any flagship film locally:
      </p>
      <figure class="code code-terminal dg-term" data-lang="sh" data-session>
        <span class="code-bg" aria-hidden="true" />
        <div class="code-term term">
          <figcaption>
            <span class="code-label">Terminal</span>
            <button type="button" class="code-copy" data-copy aria-label="Copy the code">
              {COPY_ICON}
            </button>
          </figcaption>
          <pre class="shiki">
            <code>
              <span class="line ln-cmd">
                <span class="c-cmd">./examples/showcase/fetch-assets.sh</span>
              </span>
              {"\n"}
              <span class="line ln-cmd">
                <span class="c-cmd">nakkash</span> <span class="c-arg">render</span>{" "}
                <span class="c-path">examples/showcase/velo.json</span>{" "}
                <span class="c-op">\</span>
              </span>
              {"\n"}
              <span class="line ln-cont">
                <span class="c-flag">--out</span> <span class="c-path">velo.mp4</span>
              </span>
            </code>
          </pre>
        </div>
      </figure>

      <p class="dg-copy">
        For minimal self-contained scenes that need no external assets, see{" "}
        <a href="/docs/examples/">Basic examples</a>. The previews on this page are cut down for the web; each render writes the full film at the scene's native resolution and frame rate.
      </p>
    </div>
  );
});
