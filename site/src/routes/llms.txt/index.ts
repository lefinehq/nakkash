/**
 * `/llms.txt`, written into the built site as a text file
 * (`src/content/llms.ts`).
 */
import type { RequestHandler } from "@builder.io/qwik-city";
import { llmsTxt } from "~/content/llms";

export const onGet: RequestHandler = async ({ text }) => {
  text(200, await llmsTxt());
};
