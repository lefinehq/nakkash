import { component$, Slot } from "@builder.io/qwik";
import type { Shown } from "~/content/landing";
import { CodeLine } from "./code-line";

/**
 * The one frame: rounded, inset from the window by `--frame-inset`, a soft
 * fill while it loads. It never holds another frame (the build checks
 * `data-frame` nesting).
 */
export const Frame = component$((props: { ratio?: string; class?: string; label?: string }) => (
  <div
    class={["frame", props.class]}
    data-frame
    style={props.ratio ? { aspectRatio: props.ratio } : undefined}
    role={props.label ? "img" : undefined}
    aria-label={props.label}
  >
    <Slot />
  </div>
));

/**
 * A film that loops while it is on screen (`motion.ts` plays and pauses
 * it). `hover` films play on hover where there is a mouse, in view
 * elsewhere. The poster is the first paint, so the frame never jumps.
 */
export const FilmLoop = component$(
  (props: { film: Shown; id?: string; eager?: boolean; mode?: "view" | "hover"; label?: string }) => {
    const f = props.film;
    return (
      <video
        id={props.id}
        class="film"
        data-film={props.mode ?? "view"}
        muted
        loop
        playsInline
        preload={props.eager ? "metadata" : "none"}
        poster={f.poster}
        width={f.w}
        height={f.h}
        aria-label={props.label ?? f.title ?? `A film rendered by nakkash from ${f.scene}`}
        {...(props.eager ? { fetchPriority: "high" } : {})}
      >
        {f.webm && <source src={f.webm} type="video/webm" />}
        {f.mp4 && <source src={f.mp4} type="video/mp4" />}
      </video>
    );
  },
);

/** A film in its frame, with its scene file under it. */
export const MediaFrame = component$(
  (props: { film: Shown; ratio?: string; id?: string; eager?: boolean; caption?: boolean }) => {
    const f = props.film;
    return (
      <figure class="media" data-reveal>
        <Frame ratio={props.ratio ?? `${f.w} / ${f.h}`}>
          <img class="poster" src={f.poster} alt="" width={f.w} height={f.h} loading={props.eager ? "eager" : "lazy"} decoding="async" />
          <FilmLoop film={f} id={props.id} eager={props.eager} />
        </Frame>
        {props.caption !== false && <Caption film={f} />}
      </figure>
    );
  },
);

/** The scene a film was rendered from: its path, then one real line of it. */
export const Caption = component$((props: { film: Shown; line?: boolean }) => {
  const f = props.film;
  return (
    <figcaption class="caption">
      {f.sceneUrl ? (
        <a class="caption-path" href={f.sceneUrl} data-n={f.sceneId}>
          {f.scene}
        </a>
      ) : (
        <span class="caption-path" data-n={f.sceneId}>
          {f.scene}
        </span>
      )}
      {f.line && props.line !== false && <CodeLine class="caption-line" text={f.line} ledger={f.lineId} />}
    </figcaption>
  );
});
