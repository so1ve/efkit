import { browser } from "$app/env";
import type {
  CombatSolveRequest,
  CombatSolveResponse,
  TierKey,
  TierSolutionReport,
} from "#lib/domains/combat/api.gen";
import { isCombatCatalogLoaded } from "#lib/domains/combat/catalog";
import { solveCombatAsync } from "#lib/domains/combat/combat-worker-client";
import {
  buildSwappedSlot0State,
  evaluateSlot0Recommendation,
  findSlot0Provider,
  type Slot0CandidateEvaluation,
  type Slot0Recommendation,
} from "#lib/domains/combat/slot0-advice";
import {
  buildCombatSolveRequest,
  solveContextSignature,
} from "#lib/domains/combat/state";
import type {
  CombatPlannedGoalMap,
  CombatPlannerState,
  CombatRosterEntry,
  CombatWeaponMap,
  ResolvedSlotLoadout,
} from "#lib/domains/combat/types";
import type { OperatorId } from "#lib/domains/operators/operators.gen";
import { snapshotClone } from "#lib/utils/snapshot.svelte";

interface Slot0ProbeState {
  wasmGeneration: number;
  currentSignature: string;
  providerOperatorId: OperatorId;
  cdReduceSec: number;
  evaluations: Slot0CandidateEvaluation[];
}

export interface Slot0ProbeContext {
  wasmGeneration: number;
  isCustom: boolean;
  state: CombatPlannerState;
  roster: Readonly<Partial<Record<OperatorId, CombatRosterEntry>>>;
  weapons?: CombatWeaponMap;
  plannedGoals?: CombatPlannedGoalMap;
  resolvedSquad: readonly ResolvedSlotLoadout[];
  activeAutoSolution: TierSolutionReport | null;
  solveResponse: CombatSolveResponse | null;
}

export interface Slot0ProbeProgress {
  providerOperatorId: OperatorId;
  cdReduceSec: number;
  completed: number;
  total: number;
  currentOperatorId: OperatorId | null;
}

export class Slot0ProbeController {
  isProbing = $state(false);
  probeProgress = $state<Slot0ProbeProgress | null>(null);
  private probeState = $state<Slot0ProbeState | null>(null);
  private readonly responseCache = new Map<string, CombatSolveResponse>();
  private probeSeq = 0;

  cancel(): void {
    this.probeSeq += 1;
    this.isProbing = false;
    this.probeProgress = null;
  }

  resetForWasmReload(): void {
    this.cancel();
    this.probeState = null;
    this.responseCache.clear();
  }

  getRecommendation(params: {
    isCustom: boolean;
    wasmGeneration: number;
    currentSolveSignature: string;
    activeTier: TierKey;
    currentSlot0OperatorId: OperatorId;
  }): Slot0Recommendation | null {
    if (params.isCustom || !isCombatCatalogLoaded()) return null;
    const probe = this.probeState;
    if (
      !probe ||
      probe.wasmGeneration !== params.wasmGeneration ||
      probe.currentSignature !== params.currentSolveSignature
    ) {
      return null;
    }
    return evaluateSlot0Recommendation({
      provider: {
        operatorId: probe.providerOperatorId,
        cdReduceSec: probe.cdReduceSec,
      },
      activeTier: params.activeTier,
      currentSlot0OperatorId: params.currentSlot0OperatorId,
      evaluations: probe.evaluations,
    });
  }

  findEvaluation(
    wasmGeneration: number,
    slotIndex: number,
    operatorId: OperatorId,
  ): Slot0CandidateEvaluation | null {
    const probe = this.probeState;
    if (!probe || probe.wasmGeneration !== wasmGeneration) return null;
    return (
      probe.evaluations.find(
        (e) => e.slotIndex === slotIndex && e.operatorId === operatorId,
      ) ?? null
    );
  }

  private cacheResponse(
    gen: number,
    signature: string,
    response: CombatSolveResponse,
  ): void {
    const key = `${gen}:${signature}`;
    this.responseCache.delete(key);
    this.responseCache.set(key, response);
    if (this.responseCache.size > 32) {
      const oldest = this.responseCache.keys().next().value;
      if (oldest !== undefined) this.responseCache.delete(oldest);
    }
  }

  private getCachedResponse(
    gen: number,
    signature: string,
  ): CombatSolveResponse | null {
    return this.responseCache.get(`${gen}:${signature}`) ?? null;
  }

  async maybeProbe(
    ctx: Slot0ProbeContext,
    isInvalidated: () => boolean,
  ): Promise<void> {
    if (!browser || typeof Worker === "undefined" || !isCombatCatalogLoaded() || ctx.isCustom) {
      return;
    }
    const sol = ctx.activeAutoSolution;
    const curRes = ctx.solveResponse;
    if (!sol || !curRes?.ok) return;
    const provider = findSlot0Provider(sol.panels, ctx.resolvedSquad);
    if (!provider) {
      this.cancel();
      this.probeState = null;
      return;
    }

    const gen = ctx.wasmGeneration;
    const cur = snapshotClone(ctx.state);
    const curReq = buildCombatSolveRequest(cur, ctx.roster, {
      weapons: ctx.weapons,
      plannedGoals: ctx.plannedGoals,
    });
    const curSig = solveContextSignature(cur, curReq);
    this.cacheResponse(gen, curSig, curRes);

    const targets: Array<{
      slotIndex: number;
      operatorId: OperatorId;
      signature: string;
      req: CombatSolveRequest;
    }> = [];
    for (let idx = 1; idx < cur.squad.length; idx += 1) {
      const opId = cur.squad[idx]?.operatorId;
      if (!opId) continue;
      const swapped = buildSwappedSlot0State(cur, idx);
      const swappedReq = buildCombatSolveRequest(swapped, ctx.roster, {
        weapons: ctx.weapons,
        plannedGoals: ctx.plannedGoals,
      });
      const swappedSig = solveContextSignature(swapped, swappedReq);
      targets.push({ slotIndex: idx, operatorId: opId, signature: swappedSig, req: swappedReq });
    }

    const buildCompleteEvaluations = (): Slot0CandidateEvaluation[] | null => {
      const evaluations: Slot0CandidateEvaluation[] = [
        {
          slotIndex: 0,
          operatorId: cur.squad[0].operatorId,
          signature: curSig,
          response: curRes,
        },
      ];
      for (const target of targets) {
        const hit = this.getCachedResponse(gen, target.signature);
        if (!hit) return null;
        evaluations.push({
          slotIndex: target.slotIndex,
          operatorId: target.operatorId,
          signature: target.signature,
          response: hit,
        });
      }
      return evaluations;
    };

    const cachedEvaluations = buildCompleteEvaluations();
    if (cachedEvaluations) {
      this.probeState = {
        wasmGeneration: gen,
        currentSignature: curSig,
        providerOperatorId: provider.operatorId,
        cdReduceSec: provider.cdReduceSec,
        evaluations: cachedEvaluations,
      };
      return;
    }

    const probeSeq = ++this.probeSeq;
    const checkStale = () => probeSeq !== this.probeSeq || isInvalidated();
    let completedCount = targets.reduce(
      (sum, target) => sum + (this.getCachedResponse(gen, target.signature) ? 1 : 0),
      0,
    );
    this.isProbing = true;
    this.probeProgress = {
      providerOperatorId: provider.operatorId,
      cdReduceSec: provider.cdReduceSec,
      completed: completedCount,
      total: targets.length,
      currentOperatorId: null,
    };
    try {
      for (const target of targets) {
        if (this.getCachedResponse(gen, target.signature)) continue;
        if (checkStale()) return;
        this.probeProgress = {
          providerOperatorId: provider.operatorId,
          cdReduceSec: provider.cdReduceSec,
          completed: completedCount,
          total: targets.length,
          currentOperatorId: target.operatorId,
        };
        const response = await solveCombatAsync(target.req, {
          priority: "probe",
          isStale: checkStale,
        });
        if (!response || checkStale()) return;
        this.cacheResponse(gen, target.signature, response);
        completedCount += 1;
        this.probeProgress = {
          providerOperatorId: provider.operatorId,
          cdReduceSec: provider.cdReduceSec,
          completed: completedCount,
          total: targets.length,
          currentOperatorId: null,
        };
      }

      if (checkStale()) return;
      const completed = buildCompleteEvaluations();
      if (completed) {
        this.probeState = {
          wasmGeneration: gen,
          currentSignature: curSig,
          providerOperatorId: provider.operatorId,
          cdReduceSec: provider.cdReduceSec,
          evaluations: completed,
        };
      }
    } finally {
      if (probeSeq === this.probeSeq) {
        this.isProbing = false;
        this.probeProgress = null;
      }
    }
  }
}
