/**
 * `/numbers.json`: the numbers ledger the landing was built from
 * (`src/content/numbers.ts`), for `scripts/check-design.mjs` and for
 * anyone who wants to know where a number on the page came from.
 */
import type { RequestHandler } from "@builder.io/qwik-city";
import { ledger } from "~/content/numbers";

export const onGet: RequestHandler = async ({ json }) => {
  json(200, { entries: ledger() });
};
