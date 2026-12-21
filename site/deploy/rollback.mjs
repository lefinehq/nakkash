// Puts an earlier version of the Worker `nakkash-site` back in front of all traffic, but only while the version it
// undoes is still the live one: if a newer deploy has gone out since, it stops and changes nothing.
//
// Usage, from site/deploy with its install and the deploy secrets in the environment:
//   node rollback.mjs --from <live version id> --to <earlier version id> --reason "<why>"
// The deploy's run summary prints this command with both ids filled in.
import { parseArgs } from "node:util";
import { live, wrangler } from "./publish.mjs";

const ID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/;

const { values } = parseArgs({ options: { from: { type: "string" }, to: { type: "string" }, reason: { type: "string" } } });
if (!ID.test(values.from ?? "") || !ID.test(values.to ?? "") || !values.reason) {
  console.error('usage: node rollback.mjs --from <live version id> --to <earlier version id> --reason "<why>"');
  process.exit(2);
}
const now = await live();
if (now.versionId !== values.from) {
  console.error(`The live version is ${now.versionId ?? JSON.stringify(now.versions)}, not ${values.from}: a newer deploy went out. Nothing changed.`);
  process.exit(1);
}
console.log(await wrangler(["rollback", values.to, "--message", values.reason, "--yes"]));
