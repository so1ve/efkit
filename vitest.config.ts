import path from "node:path";
import { svelte } from "@sveltejs/vite-plugin-svelte";
import { defineConfig } from "vitest/config";

export default defineConfig({
  plugins: [svelte({ configFile: false })],
  resolve: {
    alias: {
      "#lib": path.resolve(import.meta.dirname, "src/lib"),
    },
  },
  test: {
    environment: "node",
    pool: "forks",
    include: ["src/**/*.test.ts"],
    setupFiles: ["src/lib/domains/combat/__tests__/setup.ts"],
  },
});
