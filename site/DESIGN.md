# Site design system

The rules every page of the site follows, home and docs alike. Since 2026-12-19 the site wears **d2b**, the design picked from the delight previews, on a black ground (it was a blue-tinted near-black until the same day): one hue, Geist for every word (JetBrains Mono only on code surfaces), and surfaces lit from inside (the Lué portfolio system). It replaced direction A (hairline cells on white). The build enforces the rules a machine can check (`scripts/check-design.mjs`, run by `pnpm build`, and proved by `scripts/guard-selftest.mjs`, which plants one fault of each kind and fails unless every one is caught); the rest are for review.

## Rules

1. **One ground, one hue.** Ground `#000` (candidate K2; K1 and K3 are a few token values away, listed in `tokens.css`), surfaces `#0A0A0B`, neutral white hairlines and lip, ink `rgb(238 243 255)` with two softer steps. One hue, blue (OKLCH 250): washes, glows, lit edges, the horizon, the loop's light. Every colour of the ground and the surfaces is a token; the guard fails a navy colour (dark and blue-tinted, the old ground) anywhere else. The key is ice blue `oklch(0.9 0.08 235)`: the logo tile, the nav's icon tiles and the primary button, with black text on it. The guard fails a shadow colour off the hue.
2. **Type.** Geist (SIL Open Font License, `public/fonts/Geist-LICENSE.txt`): 560 heads, 500 UI, 400 body; seven sizes; figures are tabular. No Inter. Mono only on code surfaces: JetBrains Mono (SIL OFL, `public/fonts/JetBrainsMono-LICENSE.txt`, Regular and SemiBold) sets the loop's terminal, a `pre`, a `code` or a `[data-tool]`; the guard fails it anywhere else. The docs' code and terminals are set in it too (since 2026-12-20); the docs' labels stay Geist.
3. **Light, not boxes.** Controls and cards are lit from inside: a 1 px hairline ring (`--line`, `--line-2`), the `--lip` along the top, inner light in the hue. A line thicker than a hairline is a fault unless it is a faint halo (a focus or edit glow). Borders come only from the hairline tokens.
4. **Radii.** 10 buttons and inputs, 16 tiles and inner frames, 24 cards and windows, pills for labels and chips. No frame inside a frame, no card inside a card.
5. **One primary action.** Every primary button on a page leads to the same place ("Get started" and "Your first render" both open the first-render guide). The hero player's own buttons belong to the tool (`data-tool`).
6. **No dots.** No "·" or "•" separators.
7. **Less text, honest numbers.** The home page stays under 350 words and 45 on the first screen; the h1 is one or two lines of 2 to 7 words, the subline at most 24. Every numeral on it comes from the numbers ledger (`src/content/numbers.ts`, published as `/numbers.json`), whose entries cite the repository file that holds them; a count of files lists the files. Ordinals are list counters, key labels sit in `<kbd>`.
8. **The films are the proof.** The hero plays the five showcase films, rendered by nakkash, one after another (see "The hero's showreel"). No people in media.
9. **Motion.** One curve, `cubic-bezier(.6,.6,0,1)`: 0.3 s light, 0.45 s moves, 1 s reveals; a press scales to 0.97. Under `prefers-reduced-motion` every move becomes a fade and the hero shows its poster with a play button.

## Where things are

| What | Where |
|---|---|
| Tokens (d2b's, then direction A's names on d2b values for the docs) | `src/styles/tokens.css` |
| The d2b look, the brand and the nav | `src/styles/site.css`, `src/styles/brand.css` |
| Docs | `src/styles/base.css`, `src/styles/docs.css` |
| The loop's terminal | `src/styles/loop.css`, `src/components/site/loop.tsx`, `src/behaviour/loop.js` and `loop-light.js` |
| Nav, footer, the hero player, titles, the loop, the engine cards | `src/components/site/` |
| Behaviour (nav glide, ⌘K, the hero player, the loop) | `src/behaviour/`, loaded by `useVisibleTask$` |
| Words, links | `src/content/site.ts` |

Titles go through `Title` (`src/components/site/title.tsx`): the heading stays in the page, visually hidden, and a render by nakkash shows it. Since 2026-12-20 (Fatih picked title-fit t3 with the live sparks) a title enters from its final-frame PNG, not its video: the head arrives as one piece from slight depth, one ice sweep runs inside the glyphs, then the sparks crawl along the outlines (`behaviour/titles.js`). Playing the videos held the page at 30 Hz. The sections have no subline under their titles.

## The hero's showreel (2026-12-20)

Fatih: "Gerçek videolar oynasın". The hero's window, which ran the engine compiled to WebAssembly on hand-made light cuts of the films, now plays the five showcase films themselves (`components/site/player.tsx`, `behaviour/player.js`, the showreel block in `site.css`). The window's box, its 24 px corners and its top edge are where the editor's were, so the hero edge light still sits on it.

- **Film after film, in a loop** (Velo, Solis, Lumen, Koma, Forma, then Velo again), not one film on repeat: the hero is the first thing a reader sees, and a run shows the range nakkash renders, where one film on repeat shows one brand. The films are 12.6 to 19.5 s, so the run is long enough that nothing feels like a loop. Near the end of a film the next loads in a second `<video>`; the two swap on the new film's first painted frame, so a cut has no gap or black frame.
- **Controls:** the editor's quiet bar, kept: play and pause, the scrub line with the time (the stage scrubs too, drag sideways), and the film menu (the scene menu became the film picker). A pick plays that film from its start and the run goes on from it. Space, the arrows (1 s), Esc. The text field, Vary and its filmstrip, undo and the engine are gone.
- **Loading:** the page carries only Velo's poster, an `<img>` with `fetchpriority="high"` (`<id>.webp` 960 px, `<id>-1600.webp` 1600 px, by `srcset`). After the page has loaded and an idle moment, the script makes the videos (no `autoplay` attribute; muted, inline) and starts Velo at its poster's frame (`still` in `showcase.ts`), so the poster flows into motion. Above 760 px it plays `<id>-1600.mp4` (1600x900, H.264 CRF 27, a keyframe every 2 s for scrubbing, no audio, faststart, about 1.9 MB a film), below it the card loop `<id>-960.mp4`. It plays only while the window is on screen and the tab is shown.
- **Reduced motion or Save-Data:** nothing loads; the poster stays with one play button in its middle. A press plays the film shown and stops at its end.
- **Frame rate (measured 2026-12-20, headed Chrome, 120 Hz Mac):** with the film and the hero light's loop both playing, Chrome holds the page at 30 Hz (rAF 33 ms at rest, scroll p95 33 ms against 8.5 ms with the editor); with either one alone it stays at 120 Hz (scroll p95 10 ms). `behaviour/player.js` sends a `hero-film` event (`detail.playing`) when the film starts or stops, so the light can hold its poster while the film plays.
- **Copy:** the eyebrow is "Films rendered by nakkash" (it was "Running in this tab, compiled to WebAssembly"). The nav, the footer and ⌘K call the window "Showreel" (they said "Live editor"); the meta description says the films below were rendered with nakkash, and the Engine section says the engine runs "natively and in the browser" (it said "in this tab").
- The home page no longer fetches anything under `/engine/`; `public/engine/` (the wasm build of spike/wasm, its worker and the five light scenes) was removed, as nothing else used it. The last commit with it is `54618954`.

## The showcase (2026-12-20)

Five finished films made with nakkash sit between the hero and the loop ("What you can make", `#make`): Velo, Solis, Lumen, Koma and Forma, the latest cut of each in `nakkash-launch-state/media/showcases` (`velo_v6`, `solis_v6`, `lumen_v10`, `koma_v6`, `forma_v2`). Their brands are made up for the films. The list is `src/content/showcase.ts`, the cards `components/site/showcase.tsx`, the behaviour `behaviour/showcase.js`, the styles the showcase block at the end of `site.css`.

- Layout (mixed, 2026-12-20): two rows of two reels and a stack of films (Koma, Velo, Solis; then Lumen, Forma), each reel exactly as tall as the stack (the width that makes it so is solved in CSS, see the showcase block in site.css). Names stay on one line. Under 760 px the films go across and the reels pair up.
- Media per film in `public/media/showcase/`: `<id>-960.mp4` (the card loop, H.264 CRF 27, no audio, faststart), `<id>-1080.mp4` (the open view, CRF 21) and `<id>.webp` (the poster, a chosen frame). Re-encode from the source with the same settings when a film gets a new cut.
- A card's loop loads only when half of it is in view and pauses when it leaves; nothing loads under reduced motion or Save-Data. A click opens the 1080p cut in a modal `<dialog>` that grows out of the card and shrinks back into it.
- The four Wojak reels (2026-12-20): the 15 s cuts in `nakkash-launch-state/media/nakkash-wojak-reels`, 9:16. Their card loop is `<id>-540.mp4` (no audio); `<id>-1080.mp4` keeps the voice-over and music (AAC 128k) and the open view plays it with sound, tall, the info beside it. `REELS` in `showcase.ts`.
- The captions carry no figures, so nothing needs the ledger; a film name with a digit would need a ledger entry whose source is in the repository.

The first showcase (placeholder cards for the repository's example scenes, the `/gallery/` route with chips and filter, `scenes.ts`, `SceneCard`, the card-to-detail view in `core.js`, the ledger entries `scenes.count` and `scene.social-916`) was removed on 2026-12-20; commit `45d2c1f0` is the last one with it. The docs pages that show the examples' films (`src/content/media.ts`, `public/media/made/`) were not touched.

## The end of the home page (2026-12-20)

Fatih's pick from the closing trial (`reports/nakkash-landing/cta-footer`, rounds 1-3, and the Lué asset round's t2d page, `delight/lue-assets-ab/t2d`): round 1's take 1, after tailwindcss.com's end of page, with the T2d "end" light beside it. One end, on every width:

- The call (`#start`): the eyebrow, the title render (set flush left, its three lines on one edge) and the line left-aligned on full-bleed ruled rows (hairline tokens on pseudo-elements, 300vw wide, fading out before the light), the one primary button 24 px under them, 112 px to the footer.
- The light (`components/site/end-light.tsx`, `content/light.ts`, `public/media/light/`): the T2d render of a beam rising out of a planet horizon, screened onto the ground. The footer is the planet: the render's horizon (80 % of its height, `LIGHT.horizon`) sits on the footer's top hairline at every width and the planet under it is cut away. The beam rises on the head's right (1560 px wide at 1101 px and up, the beam 340 px left of the column's right edge; 1240 px and 200 px below that; centred under the button on phones). A dome-shaped mask keeps it inside the column: neither the glow nor the horizon reaches the rails or the page's corners. On the button's hover or focus the beam brightens and the horizon flares (0.3 s; nothing under reduced motion). The page carries the poster only (WebP 47 KB, JPEG fallback, lazy); `behaviour/end-light.js` makes the 6 s loop (WebM 138 KB, MP4 169 KB) after the page has loaded, loads it 150 px before it is seen, plays it while seen and fades it in over the poster. Under reduced motion only the poster shows.
- The footer (`components/site/footer.tsx`), on every page: three link columns between hatched gutters inside the seams' rails, then a ruled base row with the lockup and one line. It paints over the light.

The other takes (Zed's grid and tile, Resend's and Unicorn Studio's giant wordmark, Reflect's light, Railway's world with launch.json run by the engine, Lué's own end with the copy pill) were removed with their code and media; they are in the history at e85a29c4 and before. The refinement trial (`?ce=1|2|3`) is closed: take 3 is permanent (01c0617f).

## The edge lights (2026-12-20)

The Lué asset round's T2c/T2d renders (Fatih's go: "diğer effectler qwik'e düşmemiş"; the picked page is `reports/nakkash-landing/delight/lue-assets-ab/t2d`), ported for two spots. In each, an element's top edge eclipses a light:

- **Hero (T2c):** no object above the window. The hero player's top edge is the eclipsing body, and the gap above it is 140 px (90 px on phones).
- **Loop (T2d):** the pillar stands on the Loop card's top edge with a bright rim. The head-to-card gap is 150 px (96 px on phones). The card has no ring, lip or drop shadow; the sidebar's divider stays.

How it is built:

- **Placement.** Each render is 125 % of its element's width and lives inside it, pinned with `bottom: 100%` plus `translate` (the titles' reveal animates `transform`). The drawn edge sits on the element's edge to 0.00 px from 320 to 1920 px. The element paints over the render's black box.
- **Kept inside the column** (Fatih: "köşelere kadar gitmesin effectler"). The light is gone within 24 px of the element's side edges, which are the column's edges beside the seams' rails, then eases in over 20 % of the element's width. Nothing reaches the rails, the page's edges or the lit edge's corners.
- **Files.** Paths and measured edges are in `content/light.ts` (`EDGE`). The markup is `components/site/edge-light.tsx`, the CSS `styles/light.css` and the media `public/media/light/`.
- **Loading.** The hero poster is preloaded; it is the page's largest paint. `behaviour/edge-light.js` makes the 8 s loops after load, plays them only while seen, uses the narrow renders at 700 px and under, and leaves only the posters under reduced motion.
- **Engine.** Its T2d light was left out on Fatih's review ("3 karta uygun değil") and is being redesigned. The Engine section is as before.

## The brand (`src/brand/`)

The logo is the L17 mark in black on the ice-blue key tile, alone in the nav; the footer pairs the same L17 key tile with wordmark W22. Favicon F02 (`public/favicon.svg`).

## Docs

Since 2026-12-20 the docs are take 3 of the VoidZero round (Fatih: "voidzero'daki gibi bir şey lazım, terminal olarak"; his pick, then "gereksiz boşluklar", "gereksiz border'ları da kaldır"). The references, measurements and before/after sheets are in `reports/nakkash-landing/docs-voidzero/` (`final/` for the default). The trial (`?dx=1|2|3`, commit `360df4e1`) is closed; takes 1 and 2 (the Vite+ guide with its install cards, and with its hero terminal) are in the history only.

- **Frame, after voidzero.dev's posts** (`routes/docs/layout.tsx`, `components/doc-page.tsx`, `styles/docs.css`). The seams' hatched gutters and rails frame the column, as on the home page. Inside it the section rail (264 px; 240 up to 1180 px), then the page: the head across the top (the `// GUIDE` eyebrow, the title at 48/60 weight 400, the status), and under it the body (at most 680 px, 40 px from the rail) with "On this page" (224 px) beside it, following the scroll. Up to 1180 px the list folds into the body's top; up to 860 px a bar under the nav holds Menu (the rail as a sheet from the left) and "On this page" (the list as a sheet under the bar). Search (Pagefind) on ⌘K or `/`.
- **No dividers.** Whitespace separates the rail, the head, the body and the list; the current page in the rail and the heading in view in the list are each marked by a 1 px bar on their column's edge. Inline code, callouts, status tags, the pager and the agents' link cards are soft fills without an edge. Lines that remain: the seams' rails, the terminals' own chrome, table rows (they carry the data), authored rules and quotes, focus rings.
- **Rhythm** (body 18/32, 17/30 on phones): the title 24 px above the body (20 on phones); a paragraph 20 after the last; an h2 48 under the text above it (40 on phones) and 16 over its text; an h3 32 and 12. VoidZero's posts put an h2 73 down with a rule; without the rule 48 reads as the same break.
- **Terminals, after voidzero.dev's project terminals.** Every code block is a terminal in JetBrains Mono at 14/24: graphite, its label, a copy button, tabs as a row across its top, one hue (ink, values in the hue, punctuation muted). A session (a shell fence, or a plain fence whose lines the author began with `$ `; `content/markdown.ts` classes each line as a command, a continuation, a comment or output, the text untouched) shows a `$` prompt before each command and stands on a colour panel, set in 40 px from its top left and cut by its right and bottom edges. The panel's light is the Loop's ice dither (`behaviour/docs.ts`, painted once when it nears the screen; a gradient stands in before and without scripts). A session that scrolls into view types its commands (its terminal slides in as the panel lights, the caret rides the edge, output appears whole); one on screen when the page opens, and every one under reduced motion or without scripts, shows as it is. The caret moves by transform, so typing is no layout shift.
- A fence may add `title="…"`, line ranges to highlight `{2,4-5}`, and adjacent fences with `tab="…"` become one block with tabs. GitHub's alerts (`> [!NOTE]`) become callouts.

## Asset versions

Files under `public/titles/` and `public/media/` keep their names and are cached for a day (`public/_headers`), so a re-render under the same name would show the old file for up to a day (it did, 2026-12-20: the left-aligned closing title). The page asks for them through `asset()` (`src/content/asset.ts`), which appends `?v=` and a hash of the file's content from `src/content/asset-versions.json`; `scripts/asset-versions.mjs` writes that map first in `pnpm build` and `pnpm dev` (generated, not committed). Use `asset()` for every such path, in TSX, in content files, and for CSS images through a custom property set inline (the Engine cards' `--rf`). The title PNG's versioned URL reaches `behaviour/titles.js` as the box's `data-src`.

## The star count and the bar

The GitHub star count (the bar's pill, the closing call's Star button, the Menu sheet's GitHub line) is the ledger entry `github.stars`, read from `proof/github.json`. `scripts/github-stars.mjs` refreshes that file from GitHub's public API first in `pnpm build` (offline or rate-limited, the last capture stays), so every build shows its day's count; `behaviour/stars.js` asks the API again once the page is idle (at most once an hour, `sessionStorage`) and writes today's count into every `[data-n="github.stars"]`. Since 2026-12-20 the bar has no desktop menus (Product, Resources, Showcase; `MENUS_ON` in `components/site/nav.tsx`): the key tile, search, the stars and Get started. Phones keep the Menu sheet.
