import init, { initSync } from "#lib/wasm/combat/endfield_combat_solver.js";
import wasmUrl from "#lib/wasm/combat/endfield_combat_solver_bg.wasm?url";
import { createWasmLoader } from "#lib/wasm-loader";

export const combatWasm = createWasmLoader({ init, initSync, wasmUrl });
