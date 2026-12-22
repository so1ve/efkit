import { createBirpc } from "birpc";
import { ensureWasmReady } from "#lib/wasm-loader";
import { evaluate_manual_json, solve_json } from "#lib/wasm/endfield_solver.js";
import {
  normalizeDijiangSolveOutput,
  type DijiangSolveOutput,
  type EvaluateInput,
  type SolveInput,
  type SolveOutput,
} from "./types";

export type DijiangWorkerApi = {
  solve(
    payload: SolveInput,
    wasmModule?: WebAssembly.Module,
  ): Promise<DijiangSolveOutput>;
  evaluate(
    payload: EvaluateInput,
    wasmModule?: WebAssembly.Module,
  ): Promise<DijiangSolveOutput>;
};

const api: DijiangWorkerApi = {
  async solve(payload, wasmModule) {
    await ensureWasmReady(wasmModule);
    const t0 = performance.now();
    const raw = solve_json(JSON.stringify(payload));
    const elapsed_ms = Math.round((performance.now() - t0) * 100) / 100;
    const parsed = JSON.parse(raw) as SolveOutput;
    return normalizeDijiangSolveOutput(parsed, elapsed_ms);
  },
  async evaluate(payload, wasmModule) {
    await ensureWasmReady(wasmModule);
    const t0 = performance.now();
    const raw = evaluate_manual_json(JSON.stringify(payload));
    const elapsed_ms = Math.round((performance.now() - t0) * 100) / 100;
    const parsed = JSON.parse(raw) as SolveOutput;
    return normalizeDijiangSolveOutput(parsed, elapsed_ms);
  },
};

interface WorkerMessagePort {
  postMessage(data: unknown): void;
  addEventListener(type: "message", listener: (event: MessageEvent) => void): void;
  removeEventListener(type: "message", listener: (event: MessageEvent) => void): void;
}

const workerScope = self as unknown as WorkerMessagePort;
const listenerMap = new WeakMap<(data: unknown) => void, (event: MessageEvent) => void>();

createBirpc<Record<string, never>, DijiangWorkerApi>(api, {
  post: (data) => workerScope.postMessage(data),
  on: (fn) => {
    const handler = (event: MessageEvent) => fn(event.data);
    listenerMap.set(fn, handler);
    workerScope.addEventListener("message", handler);
  },
  off: (fn) => {
    const handler = listenerMap.get(fn);
    if (handler) {
      workerScope.removeEventListener("message", handler);
      listenerMap.delete(fn);
    }
  },
});
