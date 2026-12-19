### D237. An animator's tracking widens a text's rectangle

**Status:** accepted, 2026-12-19.

**Context.** An imported expression that reads `sourceRectAtTime` gets the rectangle our layout gives the text ([evidence](../aep-evidence.md#what-sourcerectattime-reads)). Until now that rectangle left out everything a text animator does (belief R3), tracking included. Text animators add tracking after layout, as a shift of each glyph along its line (`nakkash-scene` `animate::place`), so a text whose tracking comes from an animator was measured narrower than it is drawn. m624, m806, m808 and m813 are callouts whose underline box is sized to the title's rectangle, and the title tracks 4 px around each character from an animator driven by a `Title Tracking` slider. In m624 the 22-character title draws about 795 px wide, while the rectangle came out at 710 px, 84 px short (21 gaps of 4 px). The box therefore stopped about 90 px (at 4K) before the end of the title, where the reference's box runs the whole title.

**Decision.**
- Each glyph's state carries `tracked`: how far the animators' tracking moves it across its line, the line's realignment included (`GlyphState::tracked`). That is the share of its transform that sets the line wider or narrower.
- A text's rectangle covers each glyph's outline moved across by `tracked`. Everything else an animator does still changes nothing: an offset, a turn, a scale, a slant, an opacity or a changed character. R3 holds for those (m586).
- What is drawn does not change. Only what an expression reads of a text's rectangle changes, and with it whatever is sized or placed from that.

**Why.** After Effects counts animator tracking as part of how a line is set: a centred line re-centres as its tracking grows, and the box of a callout follows it. The text's own tracking already counted (R1). The 15 corpus samples whose projects call `sourceRectAtTime`, plus the 10 canaries, were measured on this Mac against a ledger copy: no `content_error` in `worse:` (only m808's settled drawn error, 0.0403 → 0.0408). m624 all 0.1026 → 0.0864 (settled 0.1073 → 0.0913), m808 0.0852 → 0.0588 (0.0888 → 0.0625), m813 0.0638 → 0.0516 (0.0701 → 0.0583). Every other sample is unchanged.

**Consequences.** m806 calls the same expression and does not move. m624's title is still drawn a little heavier than the reference's faux bold. That is a separate question and remains open.
