import { readFileSync } from "node:fs";
import path from "node:path";
import { beforeAll } from "vitest";
import { ensureShipCatalog } from "#lib/domains/dijiang/catalog";
import { ensureEssenceCatalog } from "#lib/domains/essence/catalog";
import { ensurePlannerCatalog } from "#lib/domains/planner/catalog";
import { ensureCombatCatalog } from "#lib/domains/combat/catalog";
import { ensureCombatPresets } from "#lib/domains/combat/presets";

// wasm-bindgen-rayon's generated workerHelpers.js attaches a module-top-level message listener on `self`.
// Provide a minimal no-op stub in Node Vitest before dynamically importing the WASM loader.
if (typeof globalThis.self === "undefined") {
  Object.defineProperty(globalThis, "self", {
    value: {
      addEventListener() {},
      removeEventListener() {},
    },
    configurable: true,
    writable: true,
  });
}

let initialized = false;

beforeAll(async () => {
  if (initialized) return;
  const [{ combatWasm }, { dijiangWasm }] = await Promise.all([
    import("#lib/domains/combat/wasm"),
    import("#lib/domains/dijiang/wasm"),
  ]);
  combatWasm.initSync(
    readFileSync(
      path.resolve(process.cwd(), "src/lib/wasm/combat/endfield_combat_solver_bg.wasm"),
    ),
  );
  dijiangWasm.initSync(
    readFileSync(
      path.resolve(
        process.cwd(),
        "src/lib/wasm/dijiang/endfield_dijiang_solver_bg.wasm",
      ),
    ),
  );
  await Promise.all([
    ensureCombatCatalog(),
    ensureCombatPresets(),
    ensurePlannerCatalog(),
    ensureShipCatalog(),
    ensureEssenceCatalog(),
  ]);
  initialized = true;
});
