### D163. A random range order is nakkash's own seeded shuffle

**Status:** accepted, 2026-12-14.

**Context.** The `.aep` text Range Selector has Randomize Order (`ADBE Text Randomize Order`) and Random Seed (`ADBE Text Random Seed`): when it is on, the range runs over the parts in a shuffled order fixed by the seed and the number of parts. [D146](D146-a-text-animator-may-change-the-characters-it-chooses.md) gave a `range` its `order` (`first` or `random`) and `seed`, and the import maps both rows, so 32 corpus samples no longer report `random order` as unsupported (issue #402). D146 did not say whose shuffle it is. This record does: the order is nakkash's own, and it is not the reference renderer's.

**Why not the reference renderer's order.** Its generator could not be recovered from the reference frames (issue #402):

- Three orders were read off the references, each letter's slot from the time it appears under a swept Ramp Up range: m826 (seed 3, 14 letters and a line break), m638 (seed 20, 9 letters) and m713 (seed 8, 8 letters, one tie). That is 154 ordered pairs, about 69 bits, against about 2^18.4 candidate interpretations, so a generator in the families tried would have been pinned down.
- None matched: 28,178 generator variants (MSVC, BSD and glibc `rand`, Numerical Recipes, Borland, Java, minstd, MT19937, xorshift, ANSI, Delphi, VB6, drand48, MMIX, QuickDraw `Random()`, PCG32, SplitMix64, Wichmann–Hill), shuffled by Fisher–Yates both ways, inside-out, Sattolo, pair swaps, draws without replacement and sorted keys, from a dozen seed derivations and per-letter hashes, each under 12 readings (slots counting the line break and the paragraph's end or not, slot → letter or letter → slot, forward or reversed). The best, QuickDraw `abs(Random()) % (i+1)` downwards, gets 23 of 154 pairs wrong and no order exact; 25 shuffled copies of the orders, searched the same way, reach 0.156–0.214 (median 0.188) against its 0.149, so it is chance.
- No public implementation has it: Skia's Skottie shuffles with a fixed `std::mt19937(42)` and ignores the seed; lottie-android has no random order.

**Decision.**

- The shuffle is Fisher–Yates, from the last place down, driven by SplitMix64 seeded with the bits of the seed as a 64-bit float (`nakkash_scene::animate::waits`). Part `i` of `n` runs at place `shuffle[i]`: a range over its first `k` places chooses the parts an animator's `random` stagger order of the same seed sends first. The same seed and count give the same order on every platform and in every render; another count gives another order.
- A seed of `-0` is the seed `0`. Every other seed is taken as it is: a fractional or keyed seed picks the shuffle of its exact value.
- The shuffle runs over the parts of the selector's `by` count, as the rest of the range does: under `char` every character but a line break (spaces included), under `char-no-space` the characters other than spaces (a space is never chosen), under `word` and `line` the words and lines whole. A line break never takes a place.
- The order is part of the format. Changing the shuffle would move every scene with a random order, so it changes only by a new decision; `tests/unit/animate.rs` pins three orders.

**What it matches and what it does not.**

- It matches the reference in kind: a true order, each part at a place of its own, evenly spaced along the range, as m826's 14 letters showed (about 7.5 % of the range apart), fixed by the seed and the count.
- It does not match the reference's order. On the three measured orders, it gets 65 of 154 pairs wrong (m826 36/91, m638 16/36, m713 13/27), 0.42 against 0.5 for chance: no closer than a guess. A sample whose look depends on which letter comes first will differ letter by letter.
- Measured on the Mac against `development` 27245c9e's code, release build, the 32 samples issue #402 lists, all frames, this shuffle against the same build running every random range in reading order: none of the 32 reports a random order; 19 move. Over the 20 samples the manifest scores, failing content goes from 36.56 % to 36.67 % and the mean content error from 0.0942 to 0.0944; 3 improve and 11 worsen, most by less than 0.1 points. The largest moves: m626 81.64 → 84.55 % (+2.91, seed 6 at three lengths), m617 34.66 → 33.74 % (−0.92), m569 +0.10, m567 −0.07. A shuffle that is not the reference's scores no better than reading order, as the pair count predicts; it is kept because it gives the letters the same kind of motion (scattered, evenly spaced arrivals) and because the scene says `random`.
- Seed 0 in `.aep` projects is based on the animator group, and a non-zero seed keeps one order across duplicated groups. Here seed 0 is one seed among others, and two ranges of one seed and count always share their order.
- Whether the reference renderer gives the line break or the paragraph's end a place is not known; here neither has one.

**Consequences.** The import maps Randomize Order to `"order":"random"` and Random Seed to `seed` with nothing reported, and a text animator keeps its depth under a random order (D146). If a clean measurement ever recovers the reference renderer's generator (the renders issue #402 lists: known strings of distinct glyphs at several lengths and seeds, n and n + 1 at one seed, two duplicated groups at seed 0), it comes as a new order or a new decision, not as a silent change to this one.
