import { Slot, component$ } from "@builder.io/qwik";

/**
 * A page or section title: the seam where a title video rendered by nakkash
 * can replace the Geist text later. Today it renders the heading as d2b set
 * it. A video take will pass `video` (the slug under the media folder);
 * the heading then stays in the page for readers and search, visually
 * hidden, and the video box takes its place (d2b's title-ab `rt-slot`).
 */
export const Title = component$((props: { level: 1 | 2; slug: string; video?: string }) => {
  const H = props.level === 1 ? "h1" : "h2";
  return (
    <H data-title={props.slug}>
      <Slot />
    </H>
  );
});
