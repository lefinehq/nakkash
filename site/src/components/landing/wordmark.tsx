import { component$ } from "@builder.io/qwik";

/**
 * The logo, in one place. Until the mark is chosen this is the text
 * wordmark set in the display face; swap the body of this component for the
 * final SVG lockup and every use follows.
 */
export const Wordmark = component$((props: { class?: string }) => {
  return (
    <span class={["lp-wordmark", props.class]} aria-label="nakkash">
      nakkash
    </span>
  );
});
