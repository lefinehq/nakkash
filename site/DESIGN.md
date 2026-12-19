# Site design system

The rules every page of the site follows, home, gallery and docs alike. Since 2026-12-19 the site wears **d2b**, the design picked from the delight previews, on a black ground (it was a blue-tinted near-black until the same day): one hue, Geist for every word (JetBrains Mono only on code surfaces), and surfaces lit from inside (the Lué portfolio system). It replaced direction A (hairline cells on white). The build enforces the rules a machine can check (`scripts/check-design.mjs`, run by `pnpm build`, and proved by `scripts/guard-selftest.mjs`, which plants one fault of each kind and fails unless every one is caught); the rest are for review.

## Rules

1. **One ground, one hue.** Ground `#000` (candidate K2; K1 and K3 are a few token values away, listed in `tokens.css`), surfaces `#0A0A0B`, neutral white hairlines and lip, ink `rgb(238 243 255)` with two softer steps. One hue, blue (OKLCH 250): washes, glows, lit edges, the horizon, the loop's light. Every colour of the ground and the surfaces is a token; the guard fails a navy colour (dark and blue-tinted, the old ground) anywhere else. The key is ice blue `oklch(0.9 0.08 235)`: the logo tile, the nav's icon tiles and the primary button, with black text on it. The guard fails a shadow colour off the hue.
2. **Type.** Geist (SIL Open Font License, `public/fonts/Geist-LICENSE.txt`): 560 heads, 500 UI, 400 body; seven sizes; figures are tabular. No Inter. Mono only on code surfaces: JetBrains Mono (SIL OFL, `public/fonts/JetBrainsMono-LICENSE.txt`, Regular and SemiBold) sets the loop's terminal, a `pre`, a `code` or a `[data-tool]`; the guard fails it anywhere else. The docs' code stays Geist.
3. **Light, not boxes.** Controls and cards are lit from inside: a 1 px hairline ring (`--line`, `--line-2`), the `--lip` along the top, inner light in the hue. A line thicker than a hairline is a fault unless it is a faint halo (a focus or edit glow). Borders come only from the hairline tokens.
4. **Radii.** 10 buttons and inputs, 16 tiles and inner frames, 24 cards and windows, pills for labels and chips. No frame inside a frame, no card inside a card.
5. **One primary action.** Every primary button on a page leads to the same place ("Get started" and "Your first render" both open the first-render guide). The live editor's own buttons belong to the tool (`data-tool`).
6. **No dots.** No "·" or "•" separators.
7. **Less text, honest numbers.** The home page stays under 350 words and 45 on the first screen; the h1 is one or two lines of 2 to 7 words, the subline at most 24. Every numeral on it comes from the numbers ledger (`src/content/numbers.ts`, published as `/numbers.json`), whose entries cite the repository file that holds them; a count of files lists the files. Ordinals are list counters, key labels sit in `<kbd>`.
8. **The engine is the proof.** The hero is nakkash itself, compiled to WebAssembly (`public/engine/`), loaded when the editor comes into view. Gallery cards are plain placeholders until the films land. No people in media.
9. **Motion.** One curve, `cubic-bezier(.6,.6,0,1)`: 0.3 s light, 0.45 s moves, 1 s reveals; a press scales to 0.97. Under `prefers-reduced-motion` every move becomes a fade and the editor holds one frame.

## Where things are

| What | Where |
|---|---|
| Tokens (d2b's, then direction A's names on d2b values for the docs) | `src/styles/tokens.css` |
| The d2b look, the brand and the nav | `src/styles/site.css`, `src/styles/brand.css` |
| Docs | `src/styles/base.css`, `src/styles/docs.css` |
| The loop's terminal | `src/styles/loop.css`, `src/components/site/loop.tsx`, `src/behaviour/loop.js` and `loop-light.js` |
| Nav, footer, editor, cards, titles, the loop | `src/components/site/` |
| Behaviour (nav glide, ⌘K, card → detail, chips, the editor, the loop) | `src/behaviour/`, loaded by `useVisibleTask$` |
| Words, links, scenes | `src/content/site.ts`, `src/content/scenes.ts` |

Titles go through `Title` (`src/components/site/title.tsx`), the seam where a title video rendered by nakkash can replace the text.

## The brand (`src/brand/`)

The logo is the L17 mark in black on the ice-blue key tile, alone in the nav; the footer shows mark M04 with wordmark W22. Favicon F02 (`public/favicon.svg`).

## Docs

Sections on the left, the page in a 72-character measure, "On this page" on the right following the scroll, search (Pagefind) on ⌘K or `/`. Code blocks have a header and a copy button; a fence may add `title="…"`, line ranges to highlight `{2,4-5}`, and adjacent fences with `tab="…"` become one block with tabs. GitHub's alerts (`> [!NOTE]`) become callouts.
