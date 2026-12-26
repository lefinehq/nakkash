/** Reading and judging a table: every message a person can get about their data starts here. */

import { readFileSync } from "node:fs";
import { decimalComma, ten } from "./format.ts";

/** A table that does not suit the chart. The message is one line and says what to do. */
export class BadData extends Error {
  notes: string[] = [];
}

/** What a chart can be told, on the command line, in the table, or from a film. */
export interface Options {
  /** The headline: what the numbers show. */
  title?: string;
  /** What is measured, such as "mm of rain a month". */
  unit?: string;
  /** Who measured it and when; "Sample data" when it is invented. */
  source?: string;
  /** `bars`: the row to point at (the largest unless given). */
  highlight?: string;
  /** `count`: tree, drop, house, book, cup or box. */
  icon?: string;
  /** `count`: how many one picture stands for. */
  each?: string | number;
  /** Background, #RRGGBB. */
  ground?: string;
  /** Main colour, #RRGGBB. */
  accent?: string;
  /** Second colour, #RRGGBB. */
  mark?: string;
  /** `race` and `share`: colours in column or row order, with commas. */
  colors?: string;
}

export const OPTIONS: Record<keyof Options, string> = {
  title: "the headline: what the numbers show",
  unit: 'what is measured, such as "mm of rain a month"',
  source: 'who measured it and when; "Sample data" when it is invented',
  highlight: "bars: the row to point at (the largest unless given)",
  icon: "count: box, book, cup, drop, house, tree",
  each: "count: how many one picture stands for",
  ground: "background, #RRGGBB",
  accent: "main colour, #RRGGBB",
  mark: "second colour, #RRGGBB",
  colors: "race and share: colours in column or row order, with commas",
};

export type Cell = string | number | boolean | null | undefined;
export type Row = Record<string, Cell>;
/** The path of a .csv or .json, a list of rows, or rows with their options beside them. */
export type Table = string | Row[] | (Options & { rows: Row[] });

export interface Sheet {
  given: Record<string, string>;
  columns: string[];
  rows: Cell[][];
}

// --- notes ------------------------------------------------------------------

let heard: string[] = [];

/** Something a person should know about a chart that was drawn all the same. */
export function note(message: string): void {
  heard.push(message);
}

/** Runs `work` and returns the notes it made with its result. */
export function withNotes<T>(work: () => T): { result: T; notes: string[] } {
  heard = [];
  try {
    return { result: work(), notes: heard };
  } catch (error) {
    if (error instanceof BadData) error.notes = heard;
    throw error;
  }
}

// --- files ------------------------------------------------------------------

const REASONS: Record<string, string> = {
  ENOENT: "No such file or directory",
  EACCES: "Permission denied",
  EISDIR: "Is a directory",
  ENOTDIR: "Not a directory",
};

export function reason(error: unknown): string {
  const { code = "", message = String(error) } = error as { code?: string; message?: string };
  return REASONS[code] ?? message;
}

export function readTable(table: Table): Sheet {
  if (typeof table !== "string") return fromObjects(table, "the table");
  let bytes: Uint8Array;
  try {
    bytes = readFileSync(table);
  } catch (error) {
    throw new BadData(`cannot read ${table}: ${reason(error)}`);
  }
  let raw: string;
  try {
    raw = new TextDecoder("utf-8", { fatal: true }).decode(bytes);
  } catch {
    throw new BadData(`${table} is not UTF-8 text`);
  }
  return table.toLowerCase().endsWith(".json") ? fromJson(raw, table) : fromCsv(raw, table);
}

function fromJson(raw: string, path: string): Sheet {
  let doc: unknown;
  try {
    doc = JSON.parse(raw);
  } catch (error) {
    throw new BadData(`${path} is not valid JSON: ${(error as Error).message}`);
  }
  return fromObjects(doc, path, raw);
}

const isObject = (v: unknown): v is Record<string, unknown> =>
  typeof v === "object" && v !== null && !Array.isArray(v);

function fromObjects(doc: unknown, name: string, raw?: string): Sheet {
  const given: Record<string, string> = {};
  let rows = doc;
  if (isObject(doc)) {
    for (const [k, v] of Object.entries(doc)) {
      if (k !== "rows" && v !== undefined && v !== null) given[k] = String(v);
    }
    rows = doc.rows;
  }
  if (!Array.isArray(rows) || !rows.length || !rows.every(isObject)) {
    throw new BadData(`${name}: JSON must be a list of objects, or {"rows": [objects]}`);
  }
  const columns = inOrder(Object.keys(rows[0]), raw);
  rows.forEach((r, i) => {
    const extra = Object.keys(r).find((k) => !columns.includes(k));
    if (extra !== undefined) {
      throw new BadData(`row ${i + 1} has a key the first row lacks: "${extra}"`);
    }
  });
  return { given, columns, rows: rows.map((r) => columns.map((c) => (c in r ? r[c] : "") as Cell)) };
}

/** JavaScript lists keys that are whole numbers first; the text of the file says where they were. */
function inOrder(columns: string[], raw: string | undefined): string[] {
  if (columns.length < 2 || !columns.some((c) => /^\d+$/.test(c))) return columns;
  if (raw === undefined) {
    throw new BadData(`the column "${columns[0]}" is a whole number and loses its place in an object; use a CSV`);
  }
  const place = (c: string) =>
    raw.search(new RegExp(`${JSON.stringify(c).replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}\\s*:`));
  return [...columns].sort((a, b) => place(a) - place(b));
}

function fromCsv(raw: string, path: string): Sheet {
  const given: Record<string, string> = {};
  const body: string[] = [];
  for (const line of raw.split(/\r\n|[\n\r\v\f\x1c-\x1e\x85\u2028\u2029]/)) {
    const option = /^\s*#\s*([a-z]+)\s*:\s*(.*\S)\s*$/.exec(line);
    if (option && !body.length) given[option[1]] = option[2];
    else if (line.trim() && !(line.trimStart().startsWith("#") && !body.length)) body.push(line);
  }
  const [columns, ...rows] = splitCsv(body.join("\n")).map((r) => r.map((c) => c.trim()));
  if (!rows.length) throw new BadData(`${path} needs a header row and at least one row of data`);
  rows.forEach((r, i) => {
    if (r.length !== columns.length) {
      throw new BadData(
        `row ${i + 1} has ${r.length} cells, the header has ${columns.length} (quote a cell that holds a comma)`,
      );
    }
  });
  return { given, columns, rows };
}

/** Cells of a CSV: a quote counts at the start of a cell, and "" inside quotes is one quote. */
function splitCsv(csv: string): string[][] {
  const rows: string[][] = [];
  let row: string[] = [];
  let cell = "";
  let quoted = false;
  for (let i = 0; i < csv.length; i++) {
    const c = csv[i];
    if (quoted) {
      if (c !== '"') cell += c;
      else if (csv[i + 1] === '"') cell += csv[++i];
      else quoted = false;
    } else if (c === '"' && cell === "" && (i === 0 || ",\n".includes(csv[i - 1]))) quoted = true;
    else if (c === "," || c === "\n") {
      row.push(cell);
      cell = "";
      if (c === "\n") {
        rows.push(row);
        row = [];
      }
    } else cell += c;
  }
  if (csv) rows.push([...row, cell]);
  return rows;
}

// --- cells ------------------------------------------------------------------

const words = (cell: Cell): string =>
  typeof cell === "object" && cell !== null ? JSON.stringify(cell) : String(cell ?? "").trim();

export function number(cell: Cell, row: number, column: string): number {
  const where = `row ${row}, column "${column}"`;
  if (words(cell) === "") throw new BadData(`${where} is empty; fill it in or drop the row`);
  if (typeof cell === "boolean") throw new BadData(`${where} holds true/false, not a number`);
  const text = words(cell).replaceAll("\u2212", "-");
  let plain = text.replace(/[ _]/g, "");
  if (plain.includes(",")) {
    if (!/^-?\d{1,3}(,\d{3})+(\.\d+)?$/.test(plain)) {
      throw new BadData(`${where}: "${text}" is ambiguous; write thousands as 1,234 and decimals as 0.5`);
    }
    plain = plain.replaceAll(",", "");
  }
  const endless = /^[+-]?(inf|infinity|nan)$/i.test(plain);
  if (!endless && !/^[+-]?(\d+\.?\d*|\.\d+)(e[+-]?\d+)?$/i.test(plain)) {
    throw new BadData(`${where} holds "${text}", which is not a number; put units in "unit", not in cells`);
  }
  const value = Number(plain);
  if (endless || !Number.isFinite(value)) throw new BadData(`${where} is not a finite number`);
  if (value < 0) {
    throw new BadData(`${where} is ${text}: these charts start at zero and cannot take a negative value`);
  }
  if (value >= 1e12) {
    throw new BadData(`${where} is too large to set digit by digit; give it in thousands or millions`);
  }
  return value;
}

export function label(cell: Cell, row: number, column: string): string {
  const text = words(cell);
  if (!text) throw new BadData(`row ${row}, column "${column}" is empty; every row needs a label`);
  return text;
}

/** Rows of one label and one number. */
export function labelValues(sheet: Sheet, chart: string, most: number, least = 2): { names: string[]; values: number[] } {
  const { columns, rows } = sheet;
  if (columns.length !== 2) {
    throw new BadData(`${chart} takes two columns, a label and a number; this table has ${columns.length}`);
  }
  checkRows(rows, chart, most, least);
  const names = rows.map((r, i) => label(r[0], i + 1, columns[0]));
  const values = rows.map((r, i) => number(r[1], i + 1, columns[1]));
  unique(names, columns[0]);
  someValue(values);
  return { names, values };
}

export function someValue(values: number[]): void {
  if (Math.max(...values) === 0) throw new BadData("every value is 0, so there is nothing to draw");
}

export function checkRows(rows: Cell[][], chart: string, most: number, least: number): void {
  if (rows.length > most) {
    const way = ["bars", "share"].includes(chart)
      ? 'keep the largest and sum the rest as "Other"'
      : "use fewer, wider steps";
    throw new BadData(`${chart} has room for ${most} rows and this table has ${rows.length}; ${way}`);
  }
  if (rows.length < least) {
    throw new BadData(`${chart} needs at least ${least} rows; this table has ${rows.length}`);
  }
}

export function unique(names: string[], column: string): void {
  const twice = names.find((n, i) => names.indexOf(n) < i);
  if (twice !== undefined) throw new BadData(`"${twice}" is in column "${column}" twice`);
}

/** The fewest decimals, at most 2, that write every value exactly. */
export function decimals(values: number[]): number {
  for (const d of [0, 1, 2]) {
    if (values.every((v) => Math.abs(v * ten(d) - Math.round(v * ten(d))) < 1e-6)) return d;
  }
  note("some values have more than 2 decimals and are shown rounded to 2");
  return 2;
}

/** A value as the frame shows it: 1,234.5. */
export function written(v: number, d: number): string {
  return decimalComma(Math.floor(v * ten(d) + 0.5 + 1e-9) / ten(d), d);
}
