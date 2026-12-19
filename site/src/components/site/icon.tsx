import sprite from "~/assets/icons.svg?raw";

/** A Phosphor icon from the inline sprite (`~/assets/icons.svg`), sized by font-size. */
export const Icon = (props: { n: string; class?: string }) => (
  <svg class={props.class ? `ic ${props.class}` : "ic"} aria-hidden="true">
    <use href={`#i-${props.n}`} />
  </svg>
);

/** The sprite every `Icon` points into, once per page at the top of the body. */
export const Sprite = () => <div class="sprite" dangerouslySetInnerHTML={sprite} />;

/** The small pill above a heading: an icon and a few words. */
export const Eyebrow = (props: { icon: string; text: string; n?: string; tt?: "lead" }) => (
  <span class="eyebrow" data-tt-in={props.tt}>
    <Icon n={props.icon} />
    <span>{props.text}</span>
  </span>
);
