import { createWorkerRpcClient } from "#lib/utils/worker-rpc";
import type { DijiangWorkerApi } from "./dijiang.worker";
import DijiangWorker from "./dijiang.worker?worker";
import type { DijiangSolveOutput, EvaluateInput, SolveInput } from "./types";

let errorHandler: ((message: string) => void) | null = null;
let busy = false;
let activeRunId = 0;

const client = createWorkerRpcClient<DijiangWorkerApi>({
  createWorker: () => new DijiangWorker(),
  errorPrefix: "排班计算",
  disposeReason: "排班计算线程已释放",
  onError: (message) => {
    activeRunId += 1;
    busy = false;
    errorHandler?.(message);
  },
});

export function setDijiangWorkerErrorHandler(
  handler: ((message: string) => void) | null,
): void {
  errorHandler = handler;
}

export function isDijiangWorkerBusy(): boolean {
  return busy;
}

export function disposeDijiangWorker(reason = "排班计算线程已释放"): void {
  activeRunId += 1;
  busy = false;
  client.dispose(reason);
}

async function runExclusive<T>(
  task: (rpc: ReturnType<typeof client.getRpc>) => Promise<T>,
): Promise<T> {
  if (busy) {
    client.dispose("排班计算任务已取消");
  }
  const runId = ++activeRunId;
  const rpc = client.getRpc();
  busy = true;
  try {
    return await task(rpc);
  } finally {
    if (activeRunId === runId) {
      busy = false;
    }
  }
}

export function solveDijiangAsync(payload: SolveInput): Promise<DijiangSolveOutput> {
  return runExclusive((rpc) => rpc.solve(payload));
}

export function evaluateDijiangAsync(
  payload: EvaluateInput,
): Promise<DijiangSolveOutput> {
  return runExclusive((rpc) => rpc.evaluate(payload));
}
