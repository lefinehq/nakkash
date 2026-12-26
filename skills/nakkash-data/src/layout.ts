/** Scene JSON with one line a layer, item or animator, so that it can be read and compared. */

import type { SceneDoc } from "@nakkash/sdk";

/** JSON on one line, with room after commas and colons. */
function flat(v: unknown): string {
  if (Array.isArray(v)) return `[${v.map(flat).join(", ")}]`;
  if (v === null || typeof v !== "object") return JSON.stringify(v);
  return `{${Object.entries(v).map(([k, x]) => `${JSON.stringify(k)}: ${flat(x)}`).join(", ")}}`;
}

function layer(doc: Record<string, unknown>): string {
  const plain: string[] = [];
  const lists: string[] = [];
  for (const [k, v] of Object.entries(doc)) {
    if ((k === "shapes" || k === "animate") && Array.isArray(v) && v.length > 1) {
      lists.push(`\n      "${k}": [\n${v.map((x) => `        ${flat(x)}`).join(",\n")}\n      ]`);
    } else plain.push(`${JSON.stringify(k)}: ${flat(v)}`);
  }
  return `    {${plain.join(", ")}${lists.map((l) => `,${l}`).join("")}}`;
}

export function layOut({ layers, ...head }: SceneDoc): string {
  const lines = Object.entries(head).map(([k, v]) => `  ${JSON.stringify(k)}: ${flat(v)},`);
  return `{\n${lines.join("\n")}\n  "layers": [\n${layers.map(layer).join(",\n")}\n  ]\n}\n`;
}
