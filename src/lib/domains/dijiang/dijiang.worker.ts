import { exposeWorkerRpc } from "#lib/utils/worker-rpc";
import {
  evaluate_manual_json,
  solve_json,
} from "#lib/wasm/dijiang/endfield_dijiang_solver.js";
import type {
  DijiangSolveOutput,
  EvaluateInput,
  SolveInput,
  SolveOutput,
} from "./types";
import { dijiangWasm } from "./wasm";

export type DijiangWorkerApi = {
  solve(payload: SolveInput): Promise<DijiangSolveOutput>;
  evaluate(payload: EvaluateInput): Promise<DijiangSolveOutput>;
};

const api: DijiangWorkerApi = {
  async solve(payload) {
    await dijiangWasm.ensureReady();
    const t0 = performance.now();
    const raw = solve_json(JSON.stringify(payload));
    const elapsed_ms = Math.round((performance.now() - t0) * 100) / 100;
    const parsed = JSON.parse(raw) as SolveOutput;
    return { ...parsed, elapsed_ms };
  },
  async evaluate(payload) {
    await dijiangWasm.ensureReady();
    const t0 = performance.now();
    const raw = evaluate_manual_json(JSON.stringify(payload));
    const elapsed_ms = Math.round((performance.now() - t0) * 100) / 100;
    const parsed = JSON.parse(raw) as SolveOutput;
    return { ...parsed, elapsed_ms };
  },
};

exposeWorkerRpc<DijiangWorkerApi>(api);
