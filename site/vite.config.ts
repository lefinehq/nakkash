/**
 * The base Vite configuration; the static adapter's configuration
 * (`adapters/static/vite.config.ts`) extends it for the build.
 */
import { defineConfig, type UserConfig } from "vite";
import { qwikVite } from "@builder.io/qwik/optimizer";
import { qwikCity } from "@builder.io/qwik-city/vite";
import tsconfigPaths from "vite-tsconfig-paths";
import { repoMedia } from "./src/vite-repo-media";

export default defineConfig((): UserConfig => {
  return {
    plugins: [
      qwikCity({ trailingSlash: true }),
      qwikVite(),
      tsconfigPaths({ root: "." }),
      repoMedia(),
    ],
    server: {
      // The docs are read from the repository, one folder up.
      fs: { allow: [".."] },
      headers: { "Cache-Control": "public, max-age=0" },
    },
    preview: {
      headers: { "Cache-Control": "public, max-age=600" },
    },
  };
});
