# Site design system

The rules every page of the site follows, landing and docs alike. The build enforces the ones a machine can check (`scripts/check-design.mjs`, run by `pnpm build`); the rest are for review.

## Rules

1. **One language.** White ground, one family at one weight, hierarchy by size and grey only. No borders: surfaces are fills, and the one line the site draws is the focus ring. Radii are pill, frame and small. The nav is a floating pill bar with a soft shadow and a glass top light. Colour comes from four pastels, always as soft washes (oklch gradients, no hard stops, fading to transparent). UI motion is `ease`, 0.4 s for colour and 0.45 s for everything else; a card on hover scales to 1.02 and its film comes in from blur to sharp.
2. **No dots.** No status or colour dots, no "·" or "•" separators, no bullet markers (lists use a dash). Spacing or words separate things.
3. **One system.** Every section opens the same way (a mono label and one title, nothing else), shows media in the same frame, and moves with the same motion module.
4. **Less text.** The landing stays under 350 words and 45 on the first screen; the h1 is 3 to 7 words, the subline at most 15. No hype words.
5. **The visual explains itself.** Pictures are nakkash's own renders, or real commands with real output copied from the binary.
6. **Honest numbers.** Every numeral on the landing comes from the numbers ledger (`src/content/numbers.ts`, published as `/numbers.json`), whose entries name the repository file they were copied from. Shipped things are plain; anything else carries a Beta or Coming tag.
7. **Calm and synchronised.** Loops pause off screen and under `prefers-reduced-motion`. Things that change together ride one clock. At most one canvas per screen (the dither band), never under text or numbers.
8. **A film program.** The landing is a full-bleed hero film with the title and one line of its scene, then chapters (one noun, one sentence, one large render), the films made with nakkash, install, the footer.

## Tokens (`src/styles/tokens.css`)

| Group | Tokens |
|---|---|
| Ground and ink | `--ground`, `--ink` (black .80, body text), `--ink-quiet` (black .58, small grey text, 5.3:1), `--ink-2` (.48, type from 24 px), `--ink-3` (.32, non-text marks), `--ink-solid`, `--on-ink` |
| Surfaces | `--fill` (rgba(30,30,30,.04)), `--fill-strong`, `--glass`, `--scrim` |
| Pastels and washes | `--pastel-periwinkle` #D3DDFF, `--pastel-sky` #B8DAFF, `--pastel-lilac` #D6C1FF, `--pastel-iris` #C4C3FF, `--wash`, `--wash-soft`, `--highlight` |
| Type | `--font` (Geist), `--font-mono` (Geist Mono), `--weight` (400), `--text-display`, `--text-title`, `--text-lead`, `--text-body`, `--text-small`, `--text-mono`, `--leading-*`, `--tracking-*` |
| Radii | `--radius-pill` (999), `--radius-frame` (20), `--radius-small` (10) |
| Space | `--frame-inset` (8), `--caption-inset` (24, 16 on phones), `--gutter` (their sum: text in a frame and text on the page share one edge), `--pill-pad`, `--nav-h` (40), `--nav-top`, `--measure`, `--space-1` to `--space-6` |
| Shadows | `--shadow-pill` (soft, with the glass top light), `--shadow-float`, `--blur-glass` |
| Motion | `--ease`, `--dur-colour` (0.4 s), `--dur-move` (0.45 s), `--hover-scale` (1.02), `--hover-blur`, `--reveal-rise` |
| Focus | `--focus`, `--focus-offset` |

The family: PP Neue Montreal, the reference's face, is not licensed for web use here, so the site uses **Geist** and **Geist Mono** (SIL Open Font License, `public/fonts/Geist-LICENSE.txt`), both at 400.

## Components (`src/components/ui/`)

| Component | What it is |
|---|---|
| `Nav` | The floating pill nav: wordmark, a glass pill of links, the page's one primary pill; search in the docs |
| `Opening` | A section's start: mono label (and a Beta or Coming tag), one title |
| `Frame`, `FilmLoop`, `MediaFrame`, `Caption` | The one media frame (`data-frame`, never nested), the film that loops while seen, the scene file under it |
| `Chapter` | Opening plus one large render |
| `CodeLine` | One real line in mono; a line with a digit must name its ledger entry |
| `Pill` | `primary` (one per page), `fill`, `glass` |
| `DitherBand` | The one canvas: a pastel gradient under an ordered dither |
| `Footer` | Wordmark, links, licence line |

## Motion (`src/motion.ts`)

One `requestAnimationFrame` clock for everything animated, asleep when nothing subscribed is on screen or the tab is hidden. Films play from 35 % in view and pause out of it; reveals rise once on entry (opacity and transform only, so no layout shift); sequences step on the shared clock; the hero's scene line brightens with its film's playhead; the dither band draws with WebGPU, else Canvas 2D, else the CSS wash. Under `prefers-reduced-motion` nothing plays and posters stay.

## What the build checks

`scripts/check-design.mjs` fails the build on: a CSS border other than `0`/`none` outside focus, a ring drawn with a spread-only shadow, an outline outside focus; "·" or "•" in a page body outside the repository's Markdown; landing words over 350, first-screen words over 45, an h1 outside 3–7 words, a subline over 15; a digit on the landing outside a `data-n` element, a `data-n` text that differs from its ledger entry, a ledger source that is missing or does not contain the value; a frame inside a frame or a card inside a card; more than one primary action on a page; a video without a poster or with `autoplay`.
