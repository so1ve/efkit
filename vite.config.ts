import { defineConfig } from "vite";
import adapter from "@sveltejs/adapter-static";
import { enhancedImages } from "@sveltejs/enhanced-img";
import { sveltekit } from "@sveltejs/kit/vite";
import { vitePreprocess } from "@sveltejs/vite-plugin-svelte";

export default defineConfig({
  plugins: [
    enhancedImages(),
    sveltekit({
      preprocess: vitePreprocess(),
      adapter: adapter({
        pages: "dist",
        assets: "dist",
        fallback: "404.html",
        strict: false,
      }),
    }),
  ],
  worker: {
    format: "es",
  },
  ssr: {
    noExternal: ["@atlaskit/pragmatic-drag-and-drop"],
  },
  server: {
    fs: {
      allow: ["."],
    },
  },
});
