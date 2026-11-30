import { $, component$, useSignal } from "@builder.io/qwik";

/**
 * A heading whose lines rise out of their own baseline when it comes into
 * view, two frames (67 ms) apart: the brand's type move (`motion.js` adds
 * `is-in`). Without script, or under reduced motion, the lines simply stand.
 */
export const Rise = component$(
  (props: { lines: string[]; tag?: "h1" | "h2" | "h3"; class?: string; id?: string }) => {
    const Tag = props.tag ?? "h2";
    return (
      <Tag class={["lp-rise", props.class]} id={props.id} data-reveal>
        {props.lines.map((line, i) => (
          <span class="lp-line" key={i}>
            <span style={{ "--i": i }}>{line}</span>
          </span>
        ))}
      </Tag>
    );
  },
);

/** A small button that copies a command and says so for a moment. */
export const CopyButton = component$((props: { text: string; label?: string }) => {
  const done = useSignal(false);
  const copy = $(async () => {
    try {
      await navigator.clipboard.writeText(props.text);
      done.value = true;
      setTimeout(() => (done.value = false), 1400);
    } catch {
      // A page without clipboard access keeps the text selectable.
    }
  });
  return (
    <button
      type="button"
      class={["lp-copy", done.value && "is-done"]}
      onClick$={copy}
      aria-label={props.label ?? `Copy: ${props.text}`}
    >
      <span aria-hidden="true">{done.value ? "Copied" : "Copy"}</span>
    </button>
  );
});

/** An arrow that slides on hover of the link around it. */
export const Arrow = () => (
  <svg class="lp-arrow" viewBox="0 0 16 16" aria-hidden="true">
    <path d="M3 8h9M8.5 4.5 12 8l-3.5 3.5" />
  </svg>
);
