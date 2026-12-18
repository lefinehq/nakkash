import { component$ } from "@builder.io/qwik";
import type { Status } from "~/content/landing";

/**
 * How every section starts, on the landing and in the docs: a mono label
 * and one title. Nothing else goes in an opening.
 */
export const Opening = component$(
  (props: { label: string; title: string; status?: Status; as?: "h1" | "h2"; id?: string }) => {
    const Title = props.as ?? "h2";
    return (
      <div class="opening" data-reveal>
        <p class="label">
          {props.label}
          {props.status && <span class="tag">{props.status}</span>}
        </p>
        <Title class="title" id={props.id}>
          {props.title}
        </Title>
      </div>
    );
  },
);
