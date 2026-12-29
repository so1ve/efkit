import path from "node:path";
import { defineConfig, type Plugin } from "vite";
import adapter from "@sveltejs/adapter-cloudflare";
import { enhancedImages } from "@sveltejs/enhanced-img";
import { sveltekit } from "@sveltejs/kit/vite";
import { vitePreprocess } from "@sveltejs/vite-plugin-svelte";

const WASM_HMR_EVENT = "efkit:wasm-updated";
const wasmDir = path.resolve("src/lib/wasm");

function isWithinDir(filePath: string, dirPath: string): boolean {
  const rel = path.relative(dirPath, filePath);
  return rel !== "" && !rel.startsWith("..") && !path.isAbsolute(rel);
}

function isWithinWasmStaging(resolved: string): boolean {
  if (!isWithinDir(resolved, wasmDir)) return false;
  return path.relative(wasmDir, resolved).split(path.sep).includes(".staging");
}

function isWasmBinary(resolved: string): boolean {
  return isWithinDir(resolved, wasmDir) && resolved.endsWith("_bg.wasm");
}

const coopCoepHeaders = {
  "Cross-Origin-Opener-Policy": "same-origin",
  "Cross-Origin-Embedder-Policy": "require-corp",
} as const;

function applyCoopCoepMiddleware(middlewares: {
  use: (
    fn: (
      _req: unknown,
      res: { setHeader(name: string, value: string): void },
      next: () => void,
    ) => void,
  ) => void;
}): void {
  middlewares.use((_req, res, next) => {
    for (const [key, value] of Object.entries(coopCoepHeaders)) {
      res.setHeader(key, value);
    }
    next();
  });
}

function createCoopCoepPlugin(): Plugin {
  return {
    name: "coop-coep-headers",
    configureServer(server) {
      applyCoopCoepMiddleware(server.middlewares);
    },
    configurePreviewServer(server) {
      applyCoopCoepMiddleware(server.middlewares);
    },
  };
}

function createWasmHmrPlugin(): Plugin {
  let wasmNotifyTimer: ReturnType<typeof setTimeout> | null = null;
  let lastWasmVersion = 0;

  return {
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
      if (isWithinWasmStaging(resolved)) {
        return [];
      }

      const { moduleGraph } = this.environment;
      const seen = new Set<(typeof modules)[number]>();
      for (const mod of modules) {
        moduleGraph.invalidateModule(mod, seen, timestamp, true);
      }

      if (isWasmBinary(resolved) && type !== "delete") {
        const bundleDir = path.dirname(resolved);
        for (const mod of moduleGraph.idToModuleMap.values()) {
          if (!mod.file) continue;
          const modFile = path.resolve(mod.file);
          if (modFile === bundleDir || isWithinDir(modFile, bundleDir)) {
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
}

/**
 * SvelteKit still compiles `ssr = false; prerender = true` routes into its SSR
 * bundle, and `@sveltejs/adapter-cloudflare` uploads every `.wasm` emitted under
 * `server/`. Stubbing browser-only `.wasm?url` and `.worker?worker` imports in
 * SSR builds keeps the client WASM solvers out of the Worker without touching
 * runtime loader code.
 */
function createSsrBrowserOnlyStubPlugin(): Plugin {
  const STUB_WASM_URL = "\0efkit-ssr-stub:wasm-url";
  const STUB_WORKER = "\0efkit-ssr-stub:worker";

  return {
    name: "efkit-ssr-browser-only-stub",
    apply: "build",
    enforce: "pre",
    resolveId(source) {
      if (this.environment?.name !== "ssr") return null;
      if (source.endsWith(".wasm?url")) return STUB_WASM_URL;
      if (source.endsWith(".worker?worker") || source.includes(".worker?worker")) {
        return STUB_WORKER;
      }
      return null;
    },
    load(id) {
      if (this.environment?.name !== "ssr") return null;
      if (id === STUB_WASM_URL) {
        return 'export default "";';
      }
      if (id === STUB_WORKER) {
        return 'export default class SsrNoopWorker { constructor() { throw new Error("Web Workers are browser-only"); } }';
      }
      return null;
    },
  };
}

export default defineConfig({
  plugins: [
    createSsrBrowserOnlyStubPlugin(),
    createCoopCoepPlugin(),
    createWasmHmrPlugin(),
    enhancedImages(),
    sveltekit({
      preprocess: vitePreprocess(),
      adapter: adapter(),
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
      ignored: ["**/src/lib/wasm/**/.staging/**"],
    },
    headers: coopCoepHeaders,
  },
  preview: {
    headers: coopCoepHeaders,
  },
});
