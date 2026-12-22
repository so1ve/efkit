import { defineConfig } from "vite";
import adapter from "@sveltejs/adapter-static";
import { sveltekit } from "@sveltejs/kit/vite";
import { vitePreprocess } from "@sveltejs/vite-plugin-svelte";

export default defineConfig({
  plugins: [
    sveltekit({
      preprocess: vitePreprocess(),
      adapter: adapter({
        pages: "dist",
        assets: "dist",
        fallback: "404.html",
        strict: false,
      }),
      files: {
        assets: "public",
      },
    }),
  ],
  worker: {
    format: "es",
  },
  server: {
    fs: {
      allow: ["."],
    },
  },
});
