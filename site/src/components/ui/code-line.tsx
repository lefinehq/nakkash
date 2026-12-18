import { component$ } from "@builder.io/qwik";
import { entry, hasDigit } from "~/content/numbers";

/**
 * One line of real code or output, in mono. A line with a digit must come
 * from the numbers ledger (`ledger` is its id); the element then carries
 * `data-n` so the build's check can trace it to its source file.
 */
export const CodeLine = component$(
  (props: { text?: string; ledger?: string; kind?: "in" | "out" | "fix"; class?: string; id?: string; live?: string }) => {
    // A ledger line may pass its text too (read at build time with the
    // ledger entry); the build's check compares the two.
    const text = props.text ?? (props.ledger ? entry(props.ledger).value : "");
    if (!props.ledger && hasDigit(text)) {
      throw new Error(`CodeLine: "${text}" has a digit but no ledger entry`);
    }
    return (
      <code
        id={props.id}
        class={["codeline", props.kind && `codeline-${props.kind}`, props.class]}
        data-n={props.ledger}
        data-live-for={props.live}
      >
        {text}
      </code>
    );
  },
);
