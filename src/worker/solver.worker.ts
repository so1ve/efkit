import init, { evaluate_manual_json, solve_json } from "../wasm/endfield_solver.js";
import type { EvaluateInput, SolveInput, SolveOutput } from "../lib/types";

let initialized: Promise<unknown> | null = null;

async function ensureReady() {
  if (!initialized) {
    initialized = init();
  }
  await initialized;
}

type WorkerRequest =
  | { id: number; type: "solve"; payload: SolveInput }
  | { id: number; type: "evaluate"; payload: EvaluateInput };

self.onmessage = async (event: MessageEvent<WorkerRequest>) => {
  const { id, type, payload } = event.data;
  try {
    await ensureReady();
    const t0 = performance.now();
    const raw =
      type === "solve"
        ? solve_json(JSON.stringify(payload))
        : evaluate_manual_json(JSON.stringify(payload));
    const elapsed_ms = Math.round((performance.now() - t0) * 100) / 100;
    const result = JSON.parse(raw) as SolveOutput;
    result.elapsed_ms = elapsed_ms;
    self.postMessage({ id, ok: true, result });
  } catch (err) {
    self.postMessage({
      id,
      ok: false,
      error: err instanceof Error ? err.message : String(err),
    });
  }
};
