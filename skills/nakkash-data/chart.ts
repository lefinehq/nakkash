/**
 * Makes a chart film of a small table.
 *
 *   node chart.ts race sales.csv --write race.json   the scene, checked
 *   node chart.ts race sales.csv --verify            check, and a sheet of the frames to read
 *   node chart.ts race sales.csv --out race.mp4      check, and render
 *
 * Charts: bars, count, line, pair, race, share, stairs. The table is a CSV with a header row, or
 * JSON: a list of objects, or {"title": .., "rows": [..]}. Lines such as `# title: Ice cream sold`
 * above a CSV's header set the options of the same name. Every number comes from the table; a table
 * that does not suit the chart ends in one line that says why. `--help` lists the options.
 *
 * In a film.ts: `const sales = chart("bars", "sales.csv", { title: "May was the best month" });`
 * then `timeline.beat("sales", { dur: `${sales.frames}f`, bg: sales.ground }, sales.draw);`
 */
import { readFileSync, realpathSync, writeFileSync } from "node:fs";
import { dirname } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import type { Options } from "./src/table.ts";

export type { Chart, Kind } from "./src/chart.ts";
export type { Options, Table } from "./src/table.ts";

// Loaded by hand, so that a missing package is one line and not a stack.
const sdk = await import("@nakkash/sdk").catch(() => {
  process.stderr.write(
    "error: @nakkash/sdk is not installed. In the project: npm install @nakkash/sdk. " +
      `For a skill outside the project: npm install --prefix "${dirname(fileURLToPath(import.meta.url))}" @nakkash/sdk\n`,
  );
  return process.exit(2);
});
const { chart, KINDS } = await import("./src/chart.ts");
const { BadData, OPTIONS, reason } = await import("./src/table.ts");
const { layOut } = await import("./src/layout.ts");

export { BadData, chart };

const USAGE = `usage: node chart.ts CHART TABLE [options]

Charts: ${KINDS.join(", ")}
TABLE is a .csv with a header row, or a .json

${Object.entries(OPTIONS)
  .map(([name, help]) => `  ${`--${name}`.padEnd(14)}${help}`)
  .join("\n")}

The rest is the command line of @nakkash/sdk:

`;

/** Splits the words, the options of the chart, and what goes on to the SDK. */
function parse(argv: string[]): { words: string[]; options: Options; rest: string[] } {
  const words: string[] = [];
  const options: Record<string, string> = {};
  const rest: string[] = [];
  for (let i = 0; i < argv.length; i++) {
    const [, name, joined] = /^--([a-z]+)(?:=(.*))?$/s.exec(argv[i]) ?? [];
    if (name in OPTIONS) {
      const value = joined ?? argv[++i];
      if (value === undefined) throw new Error(`missing value for --${name}`);
      options[name] = value;
    } else if (words.length < 2 && !argv[i].startsWith("-") && !rest.length) words.push(argv[i]);
    else rest.push(argv[i]);
  }
  return { words, options, rest };
}

function main(argv: string[]): number {
  if (argv.includes("--help") || argv.includes("-h")) {
    process.stdout.write(USAGE);
    return sdk.runCli({} as never, ["--help"]);
  }
  const { words, options, rest } = parse(argv);
  const [kind, table] = words;
  if (!kind || !table) {
    process.stderr.write(`usage: node chart.ts ${KINDS.join("|")} TABLE [options]; --help lists them\n`);
    return 2;
  }
  const made = chart(kind as (typeof KINDS)[number], table, options);
  for (const words of made.notes) process.stderr.write(`note: ${words}\n`);

  const has = (flag: string) => rest.includes(flag);
  const frames = made.moments.map(([f]) => f).join(",");
  // A sheet shows the frames to read, unless others are named.
  if (has("--verify") && !has("--sheet") && !has("--beat")) rest.push("--sheet", frames);
  const written = has("--write") ? rest[rest.indexOf("--write") + 1] : undefined;
  const code = sdk.runCli(({ scale }) => {
    const { ground: bg } = made;
    const scene = sdk.createScene({ width: 1920, height: 1080, scale, fps: 60, dur: `${made.frames}f`, bg });
    made.draw(scene);
    return scene;
  }, rest);
  if (written && !has("--pretty")) writeFileSync(written, layOut(JSON.parse(readFileSync(written, "utf8"))));

  const say = has("--json") || has("--json-only") ? process.stderr : process.stdout;
  say.write(`${table}: ${kind}, ${(made.frames / 60).toFixed(1)} s. The frame must read:\n`);
  for (const [f, words] of made.moments) say.write(`  frame ${f}: ${words}\n`);
  if (!has("--verify")) say.write("  look: the same command with --verify\n");
  return code;
}

// A skill is often installed as a link, so the paths are compared as the files they lead to.
if (process.argv[1] && import.meta.url === pathToFileURL(realpathSync(process.argv[1])).href) {
  try {
    process.exit(main(process.argv.slice(2)));
  } catch (error) {
    const { code, path, message } = error as NodeJS.ErrnoException;
    const lost = /^failed to run .*ENOENT/.test(message);
    if (error instanceof BadData) for (const words of error.notes) process.stderr.write(`note: ${words}\n`);
    const line = code && path ? `cannot write ${path}: ${reason(error)}` : message;
    process.stderr.write(`error: ${line}${lost ? "; install nakkash, or set NAKKASH_BIN to its path" : ""}\n`);
    process.exit(2);
  }
}
