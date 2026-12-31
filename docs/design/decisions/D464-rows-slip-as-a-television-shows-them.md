### D464. Rows slip as a television shows them

- **Context:** `TV`, a tool of a composition of nodes, shows a picture whose rows slid sideways and rolled. No effect here moves whole rows by whole px and brings in at one side what leaves at the other.
- **Decision:** the effect `row-slip` slides the rows of a layer's box. `across` moves all of them, `skew` slants the picture over its height, `drop` rolls it down, and `amplitude`, `waves` and `phase` bend it in a wave. Each row goes by whole px, rounded up. The slant counts at the row a px comes from and the wave at the row it lands on, since the original waves what has already rolled.
- **Measured:** the cases of one setting each match the original's own frames.
- **Limits:** the lines a television shows (`ScanLines`) and its noise are left out, and the import says so.
