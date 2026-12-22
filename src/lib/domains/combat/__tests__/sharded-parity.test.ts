import { describe, expect, it } from "vitest";
import {
  buildCombatSolveRequest,
  solveCombatSync,
  type CombatSolveRequest,
  type CombatSolveResponse,
} from "#lib/domains/combat";
import {
  combat_exec_solve_shard_json,
  combat_seed_worker_env_json,
  combat_solve_session_resume_json,
  combat_solve_session_start_json,
} from "#lib/wasm/endfield_solver.js";
import { stateForPreset } from "./test-helpers";

let nextTestSessionId = 900_000;

function runShardedSolveReversedForTest(req: CombatSolveRequest): CombatSolveResponse {
  const sessionId = ++nextTestSessionId;
  const reqJson = JSON.stringify(req);
  const seedRes = JSON.parse(combat_seed_worker_env_json(sessionId, reqJson)) as {
    ok?: boolean;
    error?: string;
  };
  if (!seedRes.ok) {
    throw new Error(seedRes.error ?? "Failed to seed sharded solve env");
  }

  let step = JSON.parse(combat_solve_session_start_json(sessionId, reqJson)) as {
    ok: boolean;
    error?: string;
    done: boolean;
    tasks?: unknown[];
    response?: CombatSolveResponse;
  };

  while (step.ok && !step.done) {
    const tasks = step.tasks ?? [];
    const resultsJsonArr = new Array<string>(tasks.length);
    // Execute shards in reverse order to verify completion-order independence
    for (let i = tasks.length - 1; i >= 0; i -= 1) {
      const shardJson = combat_exec_solve_shard_json(sessionId, JSON.stringify(tasks[i]));
      const parsed = JSON.parse(shardJson) as { error?: string };
      if (parsed.error) {
        throw new Error(parsed.error);
      }
      resultsJsonArr[i] = shardJson;
    }
    step = JSON.parse(
      combat_solve_session_resume_json(sessionId, `[${resultsJsonArr.join(",")}]`),
    ) as typeof step;
  }

  if (!step.ok || !step.response) {
    throw new Error(step.error ?? "Sharded WASM session ended unexpectedly");
  }
  return step.response;
}

describe("sharded WASM parity", () => {
  it("matches sharded multi-worker WASM session output bit-for-bit with single-shot solve", () => {
    for (const presetId of ["cryst_si_last_rite", "hybrid_rossi_dual_combo"]) {
      const req = buildCombatSolveRequest(stateForPreset(presetId));
      const single = solveCombatSync(req);
      const sharded = runShardedSolveReversedForTest(req);
      expect(single.ok).toBe(true);
      expect(sharded).toEqual(single);
    }
  });
});
