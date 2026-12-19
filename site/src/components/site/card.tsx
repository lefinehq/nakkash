import type { Scene } from "~/content/scenes";
import { aspect } from "~/content/scenes";
import { Icon } from "./icon";

/**
 * A scene card: a plain placeholder at the film's aspect ratio (the films
 * come later) and the title. A click opens the detail through a shared
 * element transition (`behaviour/core.js`).
 */
export const SceneCard = ({ f }: { f: Scene }) => (
  <a class="card" id={f.id} href={`#${f.id}`} data-film={f.id} data-tags={f.tags}>
    <div class="m" style={`--ar:${aspect(f)}`}>
      <div class="m-lens">
        <Icon n="film-strip" />
      </div>
      <span class="m-act">
        <Icon n="arrows-out" />
        Open
      </span>
    </div>
    <span class="cap">
      <b data-title data-n={/\d/.test(f.title) ? `scene.${f.id}` : undefined}>
        {f.title}
      </b>
    </span>
  </a>
);

/** The emissive horizon: a dark planet with a white-hot rim blooming into the hue. */
export const Horizon = ({ small }: { small?: boolean }) => (
  <div class={small ? "hz small" : "hz "} aria-hidden="true">
    <div class="hz-body" />
    <div class="hz-rim" />
    <div class="hz-bloom" />
  </div>
);
