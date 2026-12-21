import { site } from "../../site.config";
import { asset } from "./asset";

/**
 * The share card every page uses (`site.ogImage`): its type, size and alt, and its absolute URL with the file's
 * content version, so a new card is a new URL for every crawler that cached the old one. The head's Open Graph and
 * large card tags and the structured data's `image` all read it here.
 */
export const shareCard = () => ({
  ...site.ogImage,
  url: new URL(asset(site.ogImage.path), site.origin).href,
});
