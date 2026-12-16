import { component$, Slot, useVisibleTask$ } from "@builder.io/qwik";
import { useLocation } from "@builder.io/qwik-city";
import { Nav } from "~/components/ui/nav";
import { Footer } from "~/components/ui/footer";

export default component$(() => {
  const loc = useLocation();
  const path = loc.url.pathname;
  // The one motion module (`src/motion.ts`), started once the page is ready.
  // eslint-disable-next-line qwik/no-use-visible-task -- it drives the DOM directly by design.
  useVisibleTask$(
    async () => {
      const { start } = await import("~/motion");
      start();
    },
    { strategy: "document-ready" },
  );
  return (
    <>
      <a class="skip" href="#content">
        Skip to content
      </a>
      <Nav search={path.startsWith("/docs/")} here={path} />
      <Slot />
      <Footer />
    </>
  );
});
