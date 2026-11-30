import { component$ } from "@builder.io/qwik";

export type FilmProps = {
  /** File name under `/film/`, without the extension. */
  name: string;
  label: string;
  class?: string;
  width?: number;
  height?: number;
};

/**
 * A muted, looping nakkash render. It loads nothing until it is near the
 * screen and plays only while it is in view (`motion.js`); under reduced
 * motion it shows its poster with the player's controls instead.
 */
export const Film = component$((props: FilmProps) => {
  const w = props.width ?? 1280;
  const h = props.height ?? 720;
  return (
    <video
      class={["lp-film", props.class]}
      data-film
      muted
      loop
      playsInline
      preload="none"
      width={w}
      height={h}
      poster={`/film/${props.name}.webp`}
      aria-label={props.label}
    >
      <source src={`/film/${props.name}.mp4`} type="video/mp4" />
    </video>
  );
});
