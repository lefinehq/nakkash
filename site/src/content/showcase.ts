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
};

export const FILMS: Film[] = [
  { id: "velo", title: "Velo", kind: "Launch film", blurb: "A studio site comes together in an editor, then a title cuts through glass and light.", source: "showcase_01_velo_v6.mp4" },
  { id: "solis", title: "Solis", kind: "Brand and site", blurb: "A mark, a storefront and the code behind it, in one cut.", source: "showcase_02_solis_v6.mp4" },
  { id: "lumen", title: "Lumen", kind: "Product tool", blurb: "Objects orbit a line of type, then a node canvas builds the shot.", source: "showcase_03_lumen_v10.mp4" },
  { id: "koma", title: "Koma", kind: "Hardware film", blurb: "A field recorder in bronze, told one line of type at a time.", source: "showcase_04_koma_v6.mp4" },
  { id: "forma", title: "Forma", kind: "Design suite", blurb: "One site across three screens, an archive and a poster.", source: "showcase_05_forma_v2.mp4" },
];

export const media = (id: string) => ({
  loop: `/media/showcase/${id}-960.mp4`,
  full: `/media/showcase/${id}-1080.mp4`,
  poster: `/media/showcase/${id}.webp`,
});
