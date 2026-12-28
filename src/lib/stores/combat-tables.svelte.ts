import { browser } from "$app/env";
import type {
  CombatTablesRequest,
  CombatTablesResponse,
  TierSolutionReport,
} from "#lib/domains/combat/api.gen";
import { isCombatCatalogLoaded } from "#lib/domains/combat/catalog";
import { computeCombatTablesAsync } from "#lib/domains/combat/combat-worker-client";
import { buildCombatTablesRequest } from "#lib/domains/combat/state";
import type {
  CombatPlannerState,
  ResolvedSlotLoadout,
} from "#lib/domains/combat/types";
import type { OperatorId } from "#lib/domains/operators/operators.gen";
import { clampInt } from "#lib/utils/math";
import { snapshotClone } from "#lib/utils/snapshot.svelte";

export interface TablesSnapshotContext {
  wasmGeneration: number;
  state: CombatPlannerState;
  resolvedSquad: readonly ResolvedSlotLoadout[];
  mainControlOperatorId: OperatorId;
  activeSolution: TierSolutionReport | null;
  isCustomReplayStale: boolean;
}

export class CombatTablesController {
  response = $state<CombatTablesResponse | null>(null);
  focusSlot = $state(0);
  isComputing = $state(false);
  private responseKey = $state("");
  private dispatchSeq = 0;
  private lastTablesKey = "";
  private inFlight: { key: string; promise: Promise<CombatTablesResponse | null> } | null = null;

  invalidate(): void {
    this.dispatchSeq += 1;
    this.response = null;
    this.responseKey = "";
    this.lastTablesKey = "";
    this.isComputing = false;
    this.inFlight = null;
  }

  computeKey(ctx: TablesSnapshotContext, focusSlot = this.focusSlot): string {
    const built = this.buildContext(ctx, focusSlot);
    return built?.key ?? "";
  }

  getActiveResponse(currentKey: string): CombatTablesResponse | null {
    if (!this.response || !currentKey) return null;
    return this.responseKey === currentKey ? this.response : null;
  }

  private buildContext(
    ctx: TablesSnapshotContext,
    focusSlot: number,
  ): {
    slot: number;
    key: string;
    request: CombatTablesRequest;
  } | null {
    if (!isCombatCatalogLoaded()) return null;
    const sol = ctx.activeSolution;
    if (!sol || sol.program.length === 0 || ctx.isCustomReplayStale) return null;
    const slot = clampInt(focusSlot, 0, 3, 0);
    const request = buildCombatTablesRequest(snapshotClone(ctx.state), {
      squad: snapshotClone([...ctx.resolvedSquad]),
      mainControlOperatorId: ctx.mainControlOperatorId,
      focusSlot: slot,
      program: snapshotClone(sol.program),
    });
    const key = JSON.stringify([ctx.wasmGeneration, request]);
    return { slot, key, request };
  }

  async loadForSlot(
    ctx: TablesSnapshotContext,
    focusSlot: number,
    force = false,
  ): Promise<CombatTablesResponse | null> {
    if (!browser || !isCombatCatalogLoaded()) return null;
    const built = this.buildContext(ctx, focusSlot);
    if (!built) {
      this.response = null;
      this.responseKey = "";
      return null;
    }
    this.focusSlot = built.slot;
    if (!force && built.key === this.lastTablesKey && this.responseKey === built.key) {
      return this.response;
    }
    if (!force && this.inFlight && this.inFlight.key === built.key) {
      return await this.inFlight.promise;
    }
    const seq = ++this.dispatchSeq;
    this.isComputing = true;
    const promise = (async (): Promise<CombatTablesResponse | null> => {
      try {
        const res = await computeCombatTablesAsync(built.request);
        if (seq !== this.dispatchSeq) return null;
        this.response = res;
        this.responseKey = built.key;
        this.lastTablesKey = built.key;
        return res;
      } catch (err) {
        if (seq !== this.dispatchSeq) return null;
        console.error("Failed to compute combat tables:", err);
        const failRes: CombatTablesResponse = {
          ok: false,
          error: {
            code: "invalid_input",
            detail: err instanceof Error ? err.message : "计算拉表异常",
          },
          focusOperatorId: built.request.squad[built.slot]?.operatorId ?? "",
          requiredChargeEff: 0,
          chargeRows: [],
          weaponRows: [],
          suitRows: [],
          potentialRows: [],
        };
        this.response = failRes;
        this.responseKey = built.key;
        this.lastTablesKey = built.key;
        return failRes;
      } finally {
        if (seq === this.dispatchSeq) {
          this.isComputing = false;
        }
        if (this.inFlight?.key === built.key) {
          this.inFlight = null;
        }
      }
    })();
    this.inFlight = { key: built.key, promise };
    return await promise;
  }
}
