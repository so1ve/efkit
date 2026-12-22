import type { CombatSolveV2Request, CombatSolveV2Response } from "#lib/combat";
import {
  createCombatSolveChannel,
  type CombatSolveStats,
} from "#lib/combat/worker-pool";

export type { CombatSolveStats };

export function createCombatSolverController() {
  const channel = createCombatSolveChannel();
  let isSolving = $state(false);
  let workerError = $state<string | null>(null);
  let solveStats = $state<CombatSolveStats | null>(null);

  return {
    get isSolving() {
      return isSolving;
    },
    get workerError() {
      return workerError;
    },
    get solveStats() {
      return solveStats;
    },
    warm() {
      channel.warm();
    },
    dispose() {
      channel.dispose();
    },
    dispatchSolve(
      request: CombatSolveV2Request,
      onResolved: (response: CombatSolveV2Response, stats: CombatSolveStats) => void,
      onError?: (err: string) => void
    ) {
      isSolving = true;
      workerError = null;
      const plainRequest = $state.snapshot(request) as CombatSolveV2Request;
      channel.enqueue(
        plainRequest,
        (response, stats) => {
          isSolving = false;
          workerError = null;
          solveStats = stats;
          onResolved(response, stats);
        },
        (msg) => {
          isSolving = false;
          workerError = msg;
          onError?.(msg);
        }
      );
    },
  };
}
