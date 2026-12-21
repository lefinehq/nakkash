import { asset } from "./asset";
/**
 * The showcase films on the home page (2026-12-20): the latest cut of each
 * of the five films in nakkash-launch-state/media/showcases, rendered by
 * nakkash. The brands in them are made up for the films. Each film ships as
 * a 960 px card loop (`-960.mp4`, muted, no audio track), a 1080p cut for
 * the open view (`-1080.mp4`) and a WebP poster, all in
 * `public/media/showcase/`. The copy has no figures, so nothing here needs
 * the numbers ledger.
 */
export type Film = {
  id: string;
  title: string;
  /** what kind of film, under the title on the card */
  kind: string;
  /** one line for the open view */
  blurb: string;
  /** the source cut it was encoded from */
  source: string;
  /** a 9:16 reel (1080x1920): a 540 px card loop and a tall open view */
  tall?: boolean;
  /** the open view plays its sound (the reels have voice-over and music) */
  sound?: boolean;
  /** the poster's frame, in seconds into the film (the hero starts its first film there, so the poster flows into motion) */
  still?: number;
  /** the 1080p cut's length in seconds, as its file says; the build fails when the file disagrees (scripts/check-seo.mjs) */
  seconds: number;
  /**
   * When this cut was first published as a film on the web: the first time the site served its files, in UTC. The
   * home page's structured data gives it as the film's upload date. A new cut is a new file and gets the date it
   * goes live, never a guess.
   */
  published: string;
};

/**
 * The site went live at its address with the showcase on 2026-12-20 at 17:51:41 UTC, from the commit merged as
 * ec84e0ef. Every file under `public/media/showcase/` is byte-identical to that commit's, so all nine cuts share it.
 */
const LIVE = "2026-12-20T17:51:41Z";

export const FILMS: Film[] = [
  { id: "velo", title: "Velo", kind: "Launch film", blurb: "A studio site comes together in an editor, then a title cuts through glass and light.", source: "showcase_01_velo_v6.mp4", still: 7.333, seconds: 12.583, published: LIVE },
  { id: "solis", title: "Solis", kind: "Brand and site", blurb: "A mark, a storefront and the code behind it, in one cut.", source: "showcase_02_solis_v6.mp4", still: 7, seconds: 18.583, published: LIVE },
  { id: "lumen", title: "Lumen", kind: "Product tool", blurb: "Objects orbit a line of type, then a node canvas builds the shot.", source: "showcase_03_lumen_v10.mp4", still: 12, seconds: 17.5, published: LIVE },
  { id: "koma", title: "Koma", kind: "Hardware film", blurb: "A field recorder in bronze, told one line of type at a time.", source: "showcase_04_koma_v6.mp4", still: 2, seconds: 18.75, published: LIVE },
  { id: "forma", title: "Forma", kind: "Design suite", blurb: "One site across three screens, an archive and a poster.", source: "showcase_05_forma_v2.mp4", still: 12.5, seconds: 19.5, published: LIVE },
];

/**
 * The Wojak reels (2026-12-20, Fatih: "wojaklı reels vari videoları da
 * showcase'e ekleyelim"): the 15 s cuts in
 * nakkash-launch-state/media/nakkash-wojak-reels, 9:16 with voice-over and
 * music. The cards loop muted; the open view plays the sound.
 */
export const REELS: Film[] = [
  { id: "wj-json", title: "Scenes are JSON", kind: "Reel", blurb: "Why an agent edits a scene file instead of a timeline.", source: "01-nakkash-wojak-15s-scenes-are-json.mp4", tall: true, sound: true, seconds: 15, published: LIVE },
  { id: "wj-native", title: "Native engine", kind: "Reel", blurb: "One Rust build that renders without a browser.", source: "02-nakkash-wojak-15s-native-engine.mp4", tall: true, sound: true, seconds: 15, published: LIVE },
  { id: "wj-check", title: "Auto check", kind: "Reel", blurb: "Every frame checked in numbers before it renders.", source: "03-nakkash-wojak-15s-auto-check.mp4", tall: true, sound: true, seconds: 15, published: LIVE },
  { id: "wj-agents", title: "Made for agents", kind: "Reel", blurb: "One scene, many checked variants, made for AI agents.", source: "04-nakkash-wojak-15s-ai-agents.mp4", tall: true, sound: true, seconds: 15, published: LIVE },
];

/**
 * The hero's showreel (components/site/player.tsx) plays the five films in a row. Above 760 px it plays `<id>-1600.mp4`
 * (1600x900, H.264 CRF 27, keyframe every 2 s for scrubbing, no audio, faststart, encoded from the same source cut as
 * the card loop), below it the card loop; `<id>-1600.webp` is the poster at the same frame as `<id>.webp` (`still`).
 */
export const hero = (f: Film) => ({
  wide: asset(`/media/showcase/${f.id}-1600.mp4`),
  narrow: asset(`/media/showcase/${f.id}-960.mp4`),
  poster: asset(`/media/showcase/${f.id}.webp`),
  posterWide: asset(`/media/showcase/${f.id}-1600.webp`),
});

export const media = (f: Film) => ({
  loop: asset(`/media/showcase/${f.id}-${f.tall ? 540 : 960}.mp4`),
  full: asset(`/media/showcase/${f.id}-1080.mp4`),
  poster: asset(`/media/showcase/${f.id}.webp`),
});
