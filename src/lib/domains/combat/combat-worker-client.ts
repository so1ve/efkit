import { createWorkerRpcClient } from "#lib/utils/worker-rpc";
import { registerWasmHotReload } from "#lib/wasm-hmr";
import CombatWorker from "./combat.worker?worker";
import type { CombatWorkerApi } from "./combat.worker";
import type {
  CombatReplayRequest,
  CombatReplayResponse,
  CombatSolveRequest,
  CombatSolveResponse,
  CombatTablesRequest,
  CombatTablesResponse,
  ComputePanelsResponse,
  SlotLoadoutInput,
} from "./types";

const client = createWorkerRpcClient<CombatWorkerApi>({
  createWorker: () => new CombatWorker(),
  errorPrefix: "战斗求解",
  disposeReason: "战斗求解线程已释放",
});

let wasmVersion = 0;
let solveSeq = 0;
let solveTail: Promise<void> = Promise.resolve();
const enemyHpCurveCache = new Map<string, Promise<number[]>>();

export function disposeCombatWorker(reason = "战斗求解线程已释放"): void {
  enemyHpCurveCache.clear();
  client.dispose(reason);
}

export function invalidateCombatWorkerForWasm(version: number): void {
  if (version <= wasmVersion) return;
  wasmVersion = version;
  solveSeq += 1;
  disposeCombatWorker("WASM 模块已热更新");
}

if (import.meta.hot) {
  import.meta.hot.dispose(() => {
    disposeCombatWorker();
  });
  registerWasmHotReload(import.meta.hot, ({ version }) => {
    invalidateCombatWorkerForWasm(version);
  });
}

export function warmCombatWorker(): void {
  if (typeof Worker === "undefined") return;
  void client.getRpc().warm().catch(() => {
    // Warmup errors are surfaced on the next explicit computation call.
  });
}

export interface SolveCombatOptions {
  isStale?: () => boolean;
  /**
   * - `"primary"`: preempts stale primary solves and surfaces errors.
   * - `"probe"`: queues behind active primary solves without preempting them and swallows errors as `null`.
   */
  priority?: "primary" | "probe";
}

export function solveCombatAsync(
  req: CombatSolveRequest,
  options?: SolveCombatOptions,
): Promise<CombatSolveResponse | null> {
  const priority = options?.priority ?? "primary";
  const expectedSeq = priority === "primary" ? ++solveSeq : solveSeq;
  const checkStale = () => expectedSeq !== solveSeq || Boolean(options?.isStale?.());

  const run = solveTail.then(async () => {
    if (checkStale()) return null;
    try {
      const response = await client.getRpc().solve(req);
      return checkStale() ? null : response;
    } catch (err) {
      if (priority === "probe" || checkStale()) return null;
      throw err;
    }
  });
  solveTail = run.then(
    () => undefined,
    () => undefined,
  );
  return run;
}

export function replayCombatAsync(
  req: CombatReplayRequest,
): Promise<CombatReplayResponse> {
  return client.getRpc().replay(req);
}

export function computeCombatTablesAsync(
  req: CombatTablesRequest,
): Promise<CombatTablesResponse> {
  return client.getRpc().tables(req);
}

export function computeCombatPanelsAsync(
  squad: readonly SlotLoadoutInput[],
): Promise<ComputePanelsResponse> {
  return client.getRpc().panels({ squad: [...squad] });
}

export function getEnemyHpCurveAsync(enemyId: string): Promise<number[]> {
  const cached = enemyHpCurveCache.get(enemyId);
  if (cached) return cached;
  const pending = client
    .getRpc()
    .enemyHpCurve(enemyId)
    .catch((err) => {
      enemyHpCurveCache.delete(enemyId);
      throw err;
    });
  enemyHpCurveCache.set(enemyId, pending);
  return pending;
}
