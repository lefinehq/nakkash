import sprite from "~/assets/icons.svg?raw";

// Phosphor 2.1.1 fill glyphs (MIT, ~/assets/icons-ph/LICENSE-phosphor.txt), as the nav and the Engine cards inline them.
const PH = import.meta.glob<string>("../../assets/icons-ph/*-fill.svg", { query: "?raw", import: "default", eager: true });
export const fill = (n: string) => PH[`../../assets/icons-ph/${n}-fill.svg`]?.replace("<svg ", '<svg class="ix" aria-hidden="true" ').replace(' fill="currentColor"', "");

/** A Phosphor icon from the inline sprite (`~/assets/icons.svg`), sized by font-size. */
export const Icon = (props: { n: string; class?: string }) => (
  <svg class={props.class ? `ic ${props.class}` : "ic"} aria-hidden="true">
    <use href={`#i-${props.n}`} />
  </svg>
);

/** The sprite every `Icon` points into, once per page at the top of the body. */
export const Sprite = () => <div class="sprite" dangerouslySetInnerHTML={sprite} />;

/**
 * The small pill above a heading: an icon and a few words. The icon is the
 * Phosphor fill glyph in a small mark (`.eb-t`, 2026-12-20: the thin regular
 * glyphs in the saturated hue looked poor); a name with no fill glyph falls
 * back to the sprite.
 */
export const Eyebrow = (props: { icon: string; text: string; n?: string; tt?: "lead" }) => {
  const g = fill(props.icon);
  return (
    <span class="eyebrow" data-tt-in={props.tt}>
      {g ? <span class="eb-t" dangerouslySetInnerHTML={g} /> : <Icon n={props.icon} />}
      <span>{props.text}</span>
    </span>
  );
};
