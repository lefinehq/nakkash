# Site design system

The rules every page of the site follows, landing and docs alike. The direction is close to VoidZero and Vite: structure drawn with hairlines, not boxes. The build enforces the rules a machine can check (`scripts/check-design.mjs`, run by `pnpm build`, and proved by `scripts/guard-selftest.mjs`, which plants one fault of each kind and fails unless every one is caught); the rest are for review.

## Rules

1. **One ink, one ground.** White ground; near-black ink `#16171D` for text, which is also the ground of the dark band and the footer. Greys come from the same family. One accent, violet `#6C3BFF`, used for a static highlight, the current item and the focus ring; it never moves on its own.
2. **Type.** Geist and Geist Mono (SIL Open Font License, `public/fonts/Geist-LICENSE.txt`); no Inter, not even as a fallback. Display is weight 500, pulled tight (-0.05em at 60 px). Everything else is small (12 to 18 px). Small mono labels (`// install`) are the second voice.
3. **Structure is drawn.** 1 px hairlines cut pages into cells: rails run from the nav down through the hero, then the spec strip, the band and the cells. Cells have no fill and no shadow. A line comes only from a hairline token (`--hair`, `--hair-d`, `--hair-strong`, `--hair-accent`, `--hair-dash`, `--hair-warn`). The one shadow is `--lift`, under a terminal card on a colour field.
4. **Small radii.** 4 to 8 px. No pills, no blobs, no soft cards, no frame inside a frame, no card inside a card.
5. **Colour is rationed.** The UI is monochrome. Colour arrives only in the band's textured fields behind product proof.
6. **One primary.** A page has one filled primary button (the nav's "Get started"); every other action is a line button or a link.
7. **No dots.** No "·" or "•" separators and no bullet markers (lists use a dash).
8. **Less text, honest numbers.** The landing stays under 350 words and 45 on the first screen; the h1 is 3 to 7 words, the subline at most 15. Terminal and tool output (`data-tool`) is real output and is counted apart. Every numeral on the landing comes from the numbers ledger (`src/content/numbers.ts`, published as `/numbers.json`), whose entries cite the repository file that holds them. No hype words.
9. **Proof is real.** The hero replays an agent's recorded session (`proof/hero-session.json`) over nakkash's own renders of that scene; the band's films are the repository's example renders, read from the examples' READMEs (`src/content/media.ts`). No people in media.
10. **Calm motion.** One clock (`src/motion.ts`): films play only in view, the hero only on screen, reveals rise once. Under `prefers-reduced-motion` nothing plays, and the hero is one still. Posters paint first, so layout never shifts.

## Tokens (`src/styles/tokens.css`)

| Group | Tokens |
|---|---|
| Ink | `--ink`, `--ink-body`, `--grey`, `--grey-d` (on ink), `--on-d`, `--white`, `--cream`, `--tint` |
| Accent | `--accent`, `--accent-soft`, `--accent-on-d` |
| Lines | `--line`, `--line-d`, `--line-strong`, and the hairlines built from them |
| Terminal | `--term-bg`, `--term-ink`, `--term-note`, `--term-ok`, `--term-err`, `--term-out`, `--term-dim` |
| Type | `--f`, `--m`, `--display`, `--display-track`, `--h2`, `--h3`, `--lead`, `--body`, `--small`, `--label`, `--tiny` |
| Radii | `--r-1` (4), `--r-2` (6), `--r-3` (8) |
| Layout | `--max` (1280), `--pad`, `--nav-h`, `--measure` |
| Shadow | `--lift`, `--mark-bar` |
| Motion | `--e`, `--e-out`, `--t-ui` (0.15 s), `--t-reveal` (0.7 s) |

## The brand (`src/brand/`)

Mark M04, favicon F02 (`public/favicon.svg`), app icon M04 on an ink tile (`public/icon.svg`, `public/apple-touch-icon.png`), wordmark W22 and lockup L12. The wordmark is still a choice in progress: `src/brand/index.ts` is the one place to swap it. Flat, one colour, no gradients.

## Docs

Sections on the left, the page in a 72-character measure, "On this page" on the right following the scroll, search on ⌘K or `/`. Code blocks have a header (file name, or the language: Terminal, JSON, Output) and a copy button; a fence may add `title="…"`, line ranges to highlight `{2,4-5}`, and adjacent fences with `tab="…"` become one block with tabs (the reader's choice is remembered). GitHub's alerts (`> [!NOTE]`) become callouts. A GIF with a film beside it is shown as the film.
