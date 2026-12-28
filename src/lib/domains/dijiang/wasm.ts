import init, { initSync } from "#lib/wasm/dijiang/endfield_dijiang_solver.js";
import wasmUrl from "#lib/wasm/dijiang/endfield_dijiang_solver_bg.wasm?url";
import { createWasmLoader } from "#lib/wasm-loader";

export const dijiangWasm = createWasmLoader({ init, initSync, wasmUrl });
