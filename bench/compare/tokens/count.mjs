// Counts tokens of the files named on the command line with the o200k_base encoding and prints
// one JSON object: {"encoding": ..., "files": {path: {"tokens": n, "bytes": n}}}.
import { readFileSync } from "node:fs";
import { getEncoding } from "js-tiktoken";

const encoding = "o200k_base";
const enc = getEncoding(encoding);
const files = {};
for (const path of process.argv.slice(2)) {
  const text = readFileSync(path, "utf8");
  files[path] = { tokens: enc.encode(text).length, bytes: Buffer.byteLength(text) };
}
process.stdout.write(JSON.stringify({ encoding, files }) + "\n");
