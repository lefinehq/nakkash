/** Rounding and writing numbers. */

/** 10 to a whole power, exactly. */
export const ten = (n: number): number => Number(`1e${n}`);

/** Rounds the number as it is stored; a true half goes to the even neighbour. */
export function roundTo(v: number, places = 0): number {
  const halves = v * 2 ** (places + 1);
  if (Number.isInteger(halves) && halves % 2 !== 0) {
    const low = Math.floor(v * ten(places));
    return (low % 2 === 0 ? low : low + 1) / ten(places);
  }
  return Number(v.toFixed(places));
}

/** Values as a scene holds them: 4 decimals are finer than any pixel. */
export function clean(v: number): number;
export function clean(v: [number, number]): [number, number];
export function clean<T>(v: T): T;
export function clean(v: unknown): unknown {
  if (Array.isArray(v)) return v.map((x) => clean(x));
  return typeof v === "number" ? roundTo(v, 4) + 0 : v;
}

/** A number for a path: 6 significant digits, no trailing zeros. */
export function short(v: number): string {
  if (v === 0) return "0";
  const e = Number(v.toExponential(5).split("e")[1]);
  if (e >= -4 && e < 6) return String(roundTo(v, 5 - e) + 0);
  const [digits, power] = v.toExponential(5).split("e");
  return `${Number(digits)}e${power[0]}${power.slice(1).padStart(2, "0")}`;
}

/** Path data from a pattern: each `#` takes the next number. */
export function path(pattern: string, values: number[]): string {
  let i = 0;
  return pattern.replace(/#/g, () => short(clean(values[i++])));
}

export function decimalComma(v: number, places: number): string {
  const [whole, part] = v.toFixed(places).split(".");
  return whole.replace(/\B(?=(\d{3})+$)/g, ",") + (part ? `.${part}` : "");
}

export const sum = (values: number[]): number => values.reduce((a, b) => a + b, 0);

export const range = (from: number, to: number): number[] =>
  Array.from({ length: Math.max(0, to - from) }, (_, i) => from + i);

/** Where the largest value is; the first of equals. */
export const indexOfMax = (values: number[]): number => values.indexOf(Math.max(...values));
