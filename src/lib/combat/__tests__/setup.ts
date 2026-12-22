import { readFileSync } from "node:fs";
import path from "node:path";
import { beforeAll } from "vitest";
import { initCombatWasmSync } from "../index";

let wasmInitialized = false;

beforeAll(() => {
  if (wasmInitialized) return;
  const wasmBytes = readFileSync(
    path.resolve(process.cwd(), "src/wasm/endfield_solver_bg.wasm")
  );
  initCombatWasmSync(wasmBytes);
  wasmInitialized = true;
});
