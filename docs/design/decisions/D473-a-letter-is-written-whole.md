### D473. A letter is written whole

- **Decision:** a text that is written on by its `End` or taken off by its `Start` shows each letter or does not. A letter is there as soon as any of its share is written, and gone as soon as any of its share is passed: of `n` letters, `ceil(End * n)` are there, and the first `ceil(Start * n)` are not. Spaces count as letters. The range of the animator has no smooth side and stands half a letter further on, as it chooses by the middles of letters.
- **Corrects:** [D406](D406-what-moves-of-the-letters-of-a-composition-of-nodes.md) showed the letter a range ends in as faint as the share of it that was written, and said that no original frame had confirmed it.
- **Evidence:** a word of six letters at `End` and `Start` of 0.01, 0.16, 0.17, 0.34, 0.5, 0.51 and 0.99. Every letter in the original's frames is either fully there or absent, and each changes right after a multiple of a sixth. `AB CD EF` at 0.4 and 0.5 shows its first four signs, the space among them.
- **Not confirmed:** whether the end of a line counts as a letter. It does not here.
