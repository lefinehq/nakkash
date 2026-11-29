import { component$, Slot } from "@builder.io/qwik";
import { SiteHeader } from "~/components/site-header";

export default component$(() => {
  return (
    <>
      <a class="skip" href="#content">
        Skip to content
      </a>
      <SiteHeader />
      <Slot />
    </>
  );
});
