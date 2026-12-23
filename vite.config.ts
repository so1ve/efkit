import path from "node:path";
import { defineConfig, type Plugin } from "vite";
import adapter from "@sveltejs/adapter-static";
import { enhancedImages } from "@sveltejs/enhanced-img";
import { sveltekit } from "@sveltejs/kit/vite";
import { vitePreprocess } from "@sveltejs/vite-plugin-svelte";

const WASM_HMR_EVENT = "efkit:wasm-updated";
const wasmDir = path.resolve("src/lib/wasm");
const wasmStagingDir = path.join(wasmDir, ".staging");
const wasmBgFile = path.join(wasmDir, "endfield_solver_bg.wasm");

function isWithinDir(filePath: string, dirPath: string): boolean {
  const rel = path.relative(dirPath, filePath);
  return rel !== "" && !rel.startsWith("..") && !path.isAbsolute(rel);
}

const coopCoepHeaders = {
  "Cross-Origin-Opener-Policy": "same-origin",
  "Cross-Origin-Embedder-Policy": "require-corp",
};

const coopCoepPlugin: Plugin = {
  name: "coop-coep-headers",
  configureServer(server) {
    server.middlewares.use((_req, res, next) => {
      res.setHeader("Cross-Origin-Opener-Policy", "same-origin");
      res.setHeader("Cross-Origin-Embedder-Policy", "require-corp");
      next();
    });
  },
  configurePreviewServer(server) {
    server.middlewares.use((_req, res, next) => {
      res.setHeader("Cross-Origin-Opener-Policy", "same-origin");
      res.setHeader("Cross-Origin-Embedder-Policy", "require-corp");
      next();
    });
  },
};

let wasmNotifyTimer: ReturnType<typeof setTimeout> | null = null;
let lastWasmVersion = 0;

const wasmHmrPlugin: Plugin = {
  name: "efkit-wasm-hmr",
  apply: "serve",
  configureServer(server) {
    server.middlewares.use((req, res, next) => {
      const pathname = req.url?.split("?", 1)[0];
      if (pathname?.startsWith("/src/lib/wasm/")) {
        res.setHeader("Cache-Control", "no-store");
      }
      next();
    });

    server.httpServer?.once("close", () => {
      if (wasmNotifyTimer) {
        clearTimeout(wasmNotifyTimer);
        wasmNotifyTimer = null;
      }
    });
  },
  hotUpdate({ file, type, timestamp, modules, server }) {
    const resolved = path.resolve(file);
    if (resolved !== wasmDir && !isWithinDir(resolved, wasmDir)) {
      return;
    }
    if (resolved === wasmStagingDir || isWithinDir(resolved, wasmStagingDir)) {
      return [];
    }

    const { moduleGraph } = this.environment;
    const seen = new Set<typeof modules[number]>();
    for (const mod of modules) {
      moduleGraph.invalidateModule(mod, seen, timestamp, true);
    }

    if (resolved === wasmBgFile && type !== "delete") {
      for (const mod of moduleGraph.idToModuleMap.values()) {
        if (!mod.file) continue;
        const modFile = path.resolve(mod.file);
        if (modFile === wasmDir || isWithinDir(modFile, wasmDir)) {
          moduleGraph.invalidateModule(mod, seen, timestamp, true);
        }
      }

      if (this.environment.name === "client") {
        if (wasmNotifyTimer) clearTimeout(wasmNotifyTimer);
        const clientHot = this.environment.hot;
        wasmNotifyTimer = setTimeout(() => {
          wasmNotifyTimer = null;
          lastWasmVersion = Math.max(Date.now(), lastWasmVersion + 1);
          clientHot.send({
            type: "custom",
            event: WASM_HMR_EVENT,
            data: { version: lastWasmVersion },
          });
          server.config.logger.info(
            "WASM updated; hot-reloading workers without page refresh",
            { timestamp: true },
          );
        }, 80);
      }
    }

    return [];
  },
};

export default defineConfig({
  plugins: [
    coopCoepPlugin,
    wasmHmrPlugin,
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
    watch: {
      ignored: ["**/src/lib/wasm/.staging/**"],
    },
    headers: coopCoepHeaders,
  },
  preview: {
    headers: coopCoepHeaders,
  },
});
