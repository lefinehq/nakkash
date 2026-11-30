import { component$, Slot } from "@builder.io/qwik";
import { useLocation } from "@builder.io/qwik-city";
import { SiteHeader } from "~/components/site-header";

/**
 * Every page shares the skip link. The documentation and the 404 page take
 * the site header; the landing page (`/`) draws its own navigation.
 */
export default component$(() => {
  const loc = useLocation();
  const landing = loc.url.pathname === "/";
  return (
    <>
      <a class="skip" href="#content">
        Skip to content
      </a>
      {!landing && <SiteHeader />}
      <Slot />
    </>
  );
});
