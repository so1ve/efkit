import { readFileSync } from "node:fs";
import path from "node:path";
import { beforeAll } from "vitest";
import { ensureShipCatalog } from "#lib/domains/dijiang";
import { ensureEssenceCatalog } from "#lib/domains/essence";
import { ensurePlannerCatalog } from "#lib/domains/planner";
import { ensureCombatCatalog, ensureCombatPresets } from "#lib/domains/combat";
import { initWasmSync } from "#lib/wasm-loader";

let initialized = false;

beforeAll(async () => {
  if (initialized) return;
  const wasmBytes = readFileSync(
    path.resolve(process.cwd(), "src/lib/wasm/endfield_solver_bg.wasm"),
  );
  initWasmSync(wasmBytes);
  await Promise.all([
    ensureCombatCatalog(),
    ensureCombatPresets(),
    ensurePlannerCatalog(),
    ensureShipCatalog(),
    ensureEssenceCatalog(),
  ]);
  initialized = true;
});
