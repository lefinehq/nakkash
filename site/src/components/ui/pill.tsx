import { component$, Slot } from "@builder.io/qwik";

/**
 * A pill link. `primary` is the page's one ink action (the nav's "Get
 * started"); `fill` sits on the ground; `glass` floats over content.
 */
export const Pill = component$(
  (props: { href: string; kind?: "primary" | "fill" | "glass"; class?: string }) => (
    <a
      class={["pill", `pill-${props.kind ?? "fill"}`, props.class]}
      href={props.href}
      data-primary={props.kind === "primary" ? "" : undefined}
    >
      <Slot />
    </a>
  ),
);
