import { describe, expect, it } from "vitest";
import { buildCombatSolveV2Request, solveCombatV2ShardedSync, solveCombatV2Sync } from "../index";
import { stateForPreset } from "./test-helpers";

describe("sharded WASM parity", () => {
  it("matches sharded multi-worker WASM session output bit-for-bit with single-shot solve", () => {
    for (const presetId of ["cryst_jsspsi_lastrite", "hybrid_rossi_dual_combo"]) {
      const req = buildCombatSolveV2Request(stateForPreset(presetId));
      const single = solveCombatV2Sync(req);
      const sharded = solveCombatV2ShardedSync(req);
      expect(single.ok).toBe(true);
      expect(sharded).toEqual(single);
    }
  });
});
