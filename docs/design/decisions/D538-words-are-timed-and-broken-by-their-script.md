### D538. Words are timed and broken by their script

- **Decision:** what a text needs is read from the script it is written in, in one table (`nakkash_text::script`), not counted as if it were Latin.

  | Written in | read a second | in a line at a glance |
  |---|---|---|
  | letters with spaces, as Latin, Cyrillic or Arabic | 20 | 42 |
  | Chinese | 9 | 16 |
  | Japanese, the Chinese characters of a text with kana included | 4 | 13 |
  | Korean | 12 | 16 |
  | Thai, and Lao, Khmer and Burmese, without the marks over and under a letter | 17 | 35 |

  - `text_hold` and the `read` column of a brief use the speed, a text in two scripts taking the time of each. Captions ([D537](D537-a-caption-file-becomes-a-text-layer.md)) use the line.
  - A line may end where the script lets it. Text that wraps in a box breaks Thai, Lao, Khmer and Burmese between words, by the dictionaries of the breaker it is wrapped with. Korean with `"lang":"ko"` breaks at its spaces only, and captions in Korean say so; without it a word may be cut, as the original cuts it. Variants that break a text into lines and `wrapText` in the SDK break Chinese, Japanese and Thai too, and never before a closing mark.
  - Capitals and small letters follow the `lang` of the text everywhere: in characters an animator changes, in an exported draft and in the looks of `vary`, as they already did in a text at rest. With `"lang":"tr"`, `i` becomes `İ`.
- **Why:**
  - A Chinese line of 20 characters was held for a second and passed; it takes more than two to read. A Thai text in a box ran out of it on one line, since it has no spaces to break at. A Turkish title lost its dots while its letters were being changed and got them back after.
  - The numbers are the ones streaming services publish for subtitles for adults, as the 20 and the 42 already were. For Lao, Khmer and Burmese none was found, so they are taken to read as Thai.
- **Not chosen:**
  - Asking the author for the script. The characters say it.
  - Guessing the language for capitals. Turkish and English share their letters, so only `lang` can tell.
