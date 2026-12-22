import path from "node:path";
import { defineConfig } from "vitest/config";

export default defineConfig({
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
    testTimeout: 60_000,
  },
});
