/** Where a line of words may end, in any script. */

/** The scripts written without spaces between words. */
const UNSPACED =
  /[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Thai}\p{Script=Lao}\p{Script=Khmer}\p{Script=Myanmar}]/u;
/** What never ends a line: opening brackets and quotes. */
const OPENS = /[\p{Ps}\p{Pi}]$/u;

/**
 * `line` cut wherever it may be broken: after a space, and between the words
 * of a script written without spaces, its punctuation staying with the word
 * it belongs to. Each piece keeps the space behind it.
 */
export function pieces(line: string): string[] {
  const spaced = line.split(/ +/).filter(Boolean);
  return spaced.flatMap((word, n) => {
    const cut: string[] = [];
    if (UNSPACED.test(word)) {
      const segmenter = new Intl.Segmenter(undefined, { granularity: "word" });
      for (const { segment, isWordLike } of segmenter.segment(word)) {
        const last = cut.length - 1;
        if (last >= 0 && (OPENS.test(cut[last]!) || !(isWordLike || OPENS.test(segment)))) {
          cut[last] += segment;
        } else cut.push(segment);
      }
    } else cut.push(word);
    if (n < spaced.length - 1) cut[cut.length - 1] += " ";
    return cut;
  });
}
