import { component$, Slot } from "@builder.io/qwik";
import type { Chapter as ChapterData } from "~/content/landing";
import { Opening } from "./opening";
import { MediaFrame } from "./media-frame";

/**
 * A chapter: one noun, one sentence, one large real render. A `custom`
 * chapter, or one without a film, draws its picture in the slot.
 */
export const Chapter = component$((props: { chapter: ChapterData; custom?: boolean }) => {
  const c = props.chapter;
  return (
    <section class="chapter" id={c.id} aria-labelledby={`${c.id}-title`}>
      <Opening label={c.noun} title={c.sentence} status={c.status} id={`${c.id}-title`} />
      {c.film && !props.custom ? <MediaFrame film={c.film} ratio="16 / 9" /> : <Slot />}
    </section>
  );
});
