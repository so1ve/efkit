import { browser } from "$app/env";
import { StateHistory, watch } from "runed";
import { toast } from "svelte-sonner";
import type {
  CombatReplayResponse,
  CombatSolveResponse,
  CombatTablesResponse,
  ComputePanelsResponse,
  CueInstructionReport,
  DerivedMovePolicyMode,
  GearScope,
  OperatorPaletteReport,
  OperatorPanelReport,
  ProgramInstruction,
  RoleIntent,
  ScenarioMode,
  SlotChargeReport,
  SlotGearChoice,
  SlotRoleReport,
  TierKey,
  TierSolutionReport,
} from "#lib/domains/combat/api.gen";
import {
  ensureCombatCatalog,
  getCombatCatalog,
  getPrebattlePotionById,
  getTacticalItemById,
  isCombatCatalogLoaded,
  type CombatPrebattlePotion,
  type CombatTacticalItem,
} from "#lib/domains/combat/catalog";
import {
  computeCombatPanelsAsync,
  invalidateCombatWorkerForWasm,
  replayCombatAsync,
  solveCombatAsync,
  warmCombatWorker,
} from "#lib/domains/combat/combat-worker-client";
import {
  clearAllSlotOverrides,
  countAutoConsumableSlots,
  createSlotUserInput,
  lockResolvedIntoUserInput,
  pickRecommendedEquipSetForSuit,
  resolveSquadLoadout,
  resolveValidRosterEquipIds,
  resolveValidRosterWeaponId,
  toPlainSlotLoadoutInput,
} from "#lib/domains/combat/loadout";
import {
  buildCombatLockItems,
  type CombatLockItem,
} from "#lib/domains/combat/locks";
import {
  ensureCombatPresets,
  getCombatPresetById,
  getCombatPresets,
  type CombatSquadPreset,
} from "#lib/domains/combat/presets";
import type { Slot0Recommendation } from "#lib/domains/combat/slot0-advice";
import {
  applyAutoConsumablesScope,
  applyPrebattlePotionToAllSlots,
  applyProgressionSourceToSquad,
  areTierSolutionsIdentical,
  buildCombatReplayRequest,
  buildCombatSolveRequest,
  clearAllConsumablesInState,
  clearManualConsumablesInState,
  countActiveSceneConditions,
  createDefaultCombatState,
  getTierAvailability,
  haveConsumablesChanged,
  hydrateCombatStateWithCatalog,
  resetCombatOverridesToAuto,
  resolveTargetForEnemy,
  sanitizeCombatState,
  solveContextSignature,
  summarizeCombatOverrides,
  transitionGearScope,
  type AutoConsumablesScopeMode,
} from "#lib/domains/combat/state";
import { analyzeSquadSynergy } from "#lib/domains/combat/synergy/analyze";
import type { SquadSynergyReport } from "#lib/domains/combat/synergy/types";
import {
  applyCustomProgramEdit,
  type CustomProgramEdit,
} from "#lib/domains/combat/timeline-editor";
import type {
  CombatPlannerState,
  EnemyTargetConfig,
  GearOverrideSource,
  ProgressionSource,
  ResolvedSlotLoadout,
  SceneConditions,
  SlotUserInput,
} from "#lib/domains/combat/types";
import {
  OPERATOR_META,
  resolveOperatorId,
  type OperatorId,
} from "#lib/domains/operators/operators.gen";
import {
  clampEquipForge,
  clampPotential,
  clampWeaponRanks,
  isWeaponEssenceFlawless,
} from "#lib/domains/operators/progression";
import { weaponSkillCountFor } from "#lib/domains/roster/weapons";
import { CONSTRAINT_LABELS } from "#lib/i18n/combat-consumables";
import { formatCombatError } from "#lib/i18n/combat-core";
import { mapTuple4 } from "#lib/utils/math";
import { snapshotClone } from "#lib/utils/snapshot.svelte";
import { createPersistedSlice } from "#lib/utils/storage";
import { registerWasmHotReload } from "#lib/wasm-hmr";
import { Slot0ProbeController } from "./combat-slot0-probe.svelte";
import { CombatTablesController } from "./combat-tables.svelte";
import { essenceStore } from "./essence.svelte";
import { rosterStore } from "./roster.svelte";

export type { CustomProgramEdit };

export interface CombatSlotConsumablesView {
  readonly tacticalItem: CombatTacticalItem | undefined;
  readonly prebattlePotion: CombatPrebattlePotion | undefined;
  readonly tacticalItemAuto: boolean;
  readonly prebattlePotionAuto: boolean;
  readonly tacticalItemSource: GearOverrideSource;
  readonly prebattlePotionSource: GearOverrideSource;
}

export interface CombatSlotSnapshot {
  readonly slotIndex: 0 | 1 | 2 | 3;
  readonly resolved: ResolvedSlotLoadout;
  readonly panel: OperatorPanelReport | null;
  readonly roleReport: SlotRoleReport | undefined;
  readonly chargeReport: SlotChargeReport | undefined;
  readonly consumables: CombatSlotConsumablesView;
  readonly isMainControl: boolean;
  readonly isMainPinned: boolean;
}

class CombatStore {
  private readonly slice = createPersistedSlice<CombatPlannerState>({
    key: "efkit:combat",
    label: "战斗排轴配置",
    initial: createDefaultCombatState(),
    fallback: () =>
      createDefaultCombatState(rosterStore.toCombatRoster(essenceStore.graduatedWeaponIds)),
    sanitize: (raw) =>
      sanitizeCombatState(raw, rosterStore.toCombatRoster(essenceStore.graduatedWeaponIds)),
  });

  readonly combatRoster = $derived(
    rosterStore.toCombatRoster(essenceStore.graduatedWeaponIds),
  );

  private readonly slot0Probe = new Slot0ProbeController();
  private readonly tables = new CombatTablesController();
  private history: StateHistory<CombatPlannerState> | null = null;
  private disposeHistoryRoot: (() => void) | null = null;

  // Async WASM worker outputs (strictly one-way: NEVER written back to persisted state!)
  catalogReady = $state(false);
  isSolving = $state(false);
  isOptimizingCustomGear = $state(false);
  isReplaying = $state(false);
  solveError = $state<string | null>(null);
  private wasmGeneration = $state(0);
  private lastSolve = $state<{
    wasmGeneration: number;
    signature: string;
    response: CombatSolveResponse;
  } | null>(null);

  private readonly currentSolveSignature = $derived.by(() => {
    void this.catalogReady;
    if (!isCombatCatalogLoaded()) return "";
    const state = this.slice.current;
    return solveContextSignature(state, buildCombatSolveRequest(state, this.combatRoster));
  });

  readonly solveResponse = $derived.by(() => {
    if (!this.lastSolve || this.lastSolve.wasmGeneration !== this.wasmGeneration) return null;
    return this.lastSolve.signature === this.currentSolveSignature ? this.lastSolve.response : null;
  });

  panelsResponse = $state<ComputePanelsResponse | null>(null);
  customReplay = $state<CombatReplayResponse | null>(null);
  private customReplayProgramKey = $state<string | null>(null);

  /**
   * Stores one-way optimized gear (along with solved main control and roles) for custom programs
   * WITHOUT mutating user input state. Invalidated when `customGearRevision` advances.
   */
  private customOptimizedGear = $state<{
    revision: number;
    loadout: SlotGearChoice[];
    mainControlOperatorId: OperatorId | null;
    resolvedRoles: SlotRoleReport[];
  } | null>(null);

  private inputRevision = $state(0);
  private customGearRevision = $state(0);
  private solveDispatchSeq = 0;
  private customOptimizeDispatchSeq = 0;
  private panelsDispatchSeq = 0;
  private replayDispatchSeq = 0;
  private lastObservedStateSignature = "";

  constructor() {
    if (!browser) return;
    this.disposeHistoryRoot = $effect.root(() => {
      this.history = new StateHistory<CombatPlannerState>(
        () => snapshotClone(this.slice.current),
        (restored) => this.replaceState(restored),
        { capacity: 40 },
      );
      this.lastObservedStateSignature = this.stateSignature;
      watch(
        () => this.stateSignature,
        (sig) => {
          if (sig !== this.lastObservedStateSignature) {
            this.lastObservedStateSignature = sig;
            this.invalidateForExternalSync();
          }
        },
        { lazy: true },
      );
    });
  }

  private computeStateSignature(state: CombatPlannerState): string {
    const rosterSlice =
      state.progressionSource === "roster"
        ? state.squad.map((slot) => {
            const entry = this.combatRoster[slot.operatorId];
            return entry?.owned
              ? [
                  entry.elite,
                  entry.level,
                  entry.potential,
                  entry.skills,
                  entry.weaponId,
                  entry.weaponLevel,
                  entry.weaponRanks,
                  entry.equipIds ?? null,
                  entry.equipForge,
                  resolveValidRosterWeaponId(slot.operatorId, entry),
                  resolveValidRosterEquipIds(entry),
                ]
              : null;
          })
        : null;
    return JSON.stringify([state, rosterSlice]);
  }

  readonly stateSignature = $derived.by(() => this.computeStateSignature(this.slice.current));

  get state(): CombatPlannerState {
    return this.slice.current;
  }

  get isMemoryFallback(): boolean {
    return this.slice.isMemoryFallback;
  }

  get lastPersistError(): unknown {
    return this.slice.lastPersistError;
  }

  clearLastPersistError(): void {
    this.slice.clearLastPersistError();
  }

  get isProbingSlot0(): boolean {
    return this.slot0Probe.isProbing;
  }

  get isComputingTables(): boolean {
    return this.tables.isComputing;
  }

  get tablesResponse(): CombatTablesResponse | null {
    return this.tables.response;
  }

  get tablesFocusSlot(): number {
    return this.tables.focusSlot;
  }

  set tablesFocusSlot(slot: number) {
    this.tables.focusSlot = slot;
  }

  get canUndo(): boolean {
    return this.history?.canUndo ?? false;
  }

  get canRedo(): boolean {
    return this.history?.canRedo ?? false;
  }

  readonly isCustom = $derived(this.slice.current.customProgram !== null);
  readonly isEmptyDraft = $derived(this.slice.current.customProgram?.length === 0);

  private readonly currentCustomProgramKey = $derived(
    this.slice.current.customProgram
      ? JSON.stringify(this.slice.current.customProgram)
      : null,
  );

  readonly isCustomReplayStale = $derived.by(() => {
    if (!this.isCustom || this.isEmptyDraft) return false;
    if (this.isReplaying) return true;
    const rep = this.customReplay?.report;
    if (!rep) return true;
    if (this.customReplayProgramKey !== null) {
      return this.customReplayProgramKey !== this.currentCustomProgramKey;
    }
    return JSON.stringify(rep.program) !== this.currentCustomProgramKey;
  });

  readonly workingSquad = $derived.by(
    (): [SlotUserInput, SlotUserInput, SlotUserInput, SlotUserInput] => {
      const s = this.slice.current;
      return applyProgressionSourceToSquad(
        s.squad,
        s.progressionSource,
        this.combatRoster,
      );
    },
  );

  readonly activeAutoSolution = $derived.by((): TierSolutionReport | null => {
    const tiers = this.solveResponse?.tiers ?? [];
    if (tiers.length === 0) return null;
    return (
      tiers.find((t) => t.tier === this.slice.current.activeTier) ??
      tiers.find((t) => t.tier === "standard") ??
      tiers[0] ??
      null
    );
  });

  readonly activeSolution = $derived.by((): TierSolutionReport | null => {
    if (this.isCustom) {
      return this.isEmptyDraft ? null : (this.customReplay?.report ?? null);
    }
    return this.activeAutoSolution;
  });

  readonly activeCueByProgramIdx = $derived.by(
    (): ReadonlyMap<number, CueInstructionReport> => {
      const map = new Map<number, CueInstructionReport>();
      const sol = this.activeSolution;
      if (sol) {
        for (const cue of sol.cues) {
          map.set(cue.programIndex, cue);
        }
      }
      return map;
    },
  );

  private readonly activeCustomOptimizedGear = $derived(
    this.isCustom &&
      this.customOptimizedGear &&
      this.customOptimizedGear.revision === this.customGearRevision
      ? this.customOptimizedGear
      : null,
  );

  readonly activeSolverLoadout = $derived.by(
    (): readonly SlotGearChoice[] | null => {
      if (this.isCustom) {
        return (
          this.activeCustomOptimizedGear?.loadout ??
          this.activeAutoSolution?.squadLoadout ??
          null
        );
      }
      return this.activeAutoSolution?.squadLoadout ?? null;
    },
  );

  readonly resolvedSquad = $derived.by(
    (): [ResolvedSlotLoadout, ResolvedSlotLoadout, ResolvedSlotLoadout, ResolvedSlotLoadout] => {
      void this.catalogReady;
      const activeRoster =
        this.slice.current.progressionSource === "roster"
          ? this.combatRoster
          : undefined;
      return resolveSquadLoadout(this.workingSquad, this.activeSolverLoadout, activeRoster);
    },
  );

  readonly autoConsumableSlotCount = $derived(countAutoConsumableSlots(this.state.squad));
  readonly hasAutoConsumables = $derived(this.autoConsumableSlotCount > 0);

  readonly activeConsumablesBySlot = $derived.by(
    (): [
      CombatSlotConsumablesView,
      CombatSlotConsumablesView,
      CombatSlotConsumablesView,
      CombatSlotConsumablesView,
    ] =>
      mapTuple4(this.resolvedSquad, (slot) => ({
        tacticalItem: getTacticalItemById(slot.tacticalItemId),
        prebattlePotion: getPrebattlePotionById(slot.prebattlePotionId),
        tacticalItemAuto: slot.userInput.tacticalItemAuto,
        prebattlePotionAuto: slot.userInput.prebattlePotionAuto,
        tacticalItemSource: slot.tacticalItemSource,
        prebattlePotionSource: slot.prebattlePotionSource,
      })),
  );

  readonly activeConsumableCount = $derived(
    this.activeConsumablesBySlot.reduce(
      (count, { tacticalItem, prebattlePotion }) =>
        count + Number(Boolean(tacticalItem)) + Number(Boolean(prebattlePotion)),
      0,
    ),
  );

  readonly activePanels = $derived.by((): Array<OperatorPanelReport | null> => {
    const sol = this.activeSolution;
    if (sol && sol.panels.length === 4) {
      return sol.panels;
    }
    return this.panelsResponse?.panels ?? [null, null, null, null];
  });

  readonly slot0CdReduceSec = $derived(
    Math.max(0, ...this.activePanels.map((p) => p?.slot0CdReduceSec ?? 0)),
  );

  readonly resolvedRoles = $derived.by((): readonly SlotRoleReport[] => {
    return (
      this.activeSolution?.resolvedRoles ??
      this.activeCustomOptimizedGear?.resolvedRoles ??
      this.panelsResponse?.resolvedRoles ??
      []
    );
  });

  readonly derivedPolicyMetas = $derived.by(() => {
    return (
      this.solveResponse?.derivedPolicies ??
      this.panelsResponse?.derivedPolicies ??
      []
    );
  });

  readonly paletteBySlot = $derived.by((): readonly OperatorPaletteReport[] => {
    return this.panelsResponse?.paletteBySlot ?? [];
  });

  readonly mainControlOperatorId = $derived.by((): OperatorId => {
    const pinned = this.slice.current.pinnedMainControl;
    if (pinned && this.workingSquad.some((s) => s.operatorId === pinned)) {
      return pinned;
    }
    const customMain = this.activeCustomOptimizedGear?.mainControlOperatorId;
    if (customMain && this.workingSquad.some((s) => s.operatorId === customMain)) {
      return customMain;
    }
    const solOp = resolveOperatorId(
      this.activeAutoSolution?.mainControlOperatorId ??
        this.activeSolution?.mainControlOperatorId,
    );
    if (solOp && this.workingSquad.some((s) => s.operatorId === solOp)) {
      return solOp;
    }
    return this.workingSquad[0].operatorId;
  });

  readonly slotSnapshots = $derived.by(
    (): readonly [
      CombatSlotSnapshot,
      CombatSlotSnapshot,
      CombatSlotSnapshot,
      CombatSlotSnapshot,
    ] =>
      mapTuple4(this.resolvedSquad, (resolved, slotIndex) => {
        const panel =
          this.activePanels.find((p) => p?.operatorId === resolved.operatorId) ??
          this.panelsResponse?.panels.find((p) => p?.operatorId === resolved.operatorId) ??
          null;
        const roleReport =
          this.resolvedRoles.find(
            (r) => r.slot === slotIndex && r.operatorId === resolved.operatorId,
          ) ?? this.resolvedRoles.find((r) => r.slot === slotIndex);
        const chargeReport = this.activeSolution?.chargeBySlot.find(
          (c) => c.slot === slotIndex && c.operatorId === resolved.operatorId,
        );
        return {
          slotIndex,
          resolved,
          panel,
          roleReport,
          chargeReport,
          consumables: this.activeConsumablesBySlot[slotIndex],
          isMainControl: this.mainControlOperatorId === resolved.operatorId,
          isMainPinned: this.slice.current.pinnedMainControl === resolved.operatorId,
        };
      }),
  );

  private getTablesSnapshotContext() {
    return {
      wasmGeneration: this.wasmGeneration,
      state: this.slice.current,
      resolvedSquad: this.resolvedSquad,
      mainControlOperatorId: this.mainControlOperatorId,
      activeSolution: this.activeSolution,
      isCustomReplayStale: this.isCustomReplayStale,
    };
  }

  readonly currentTablesKey = $derived.by(() => {
    void this.catalogReady;
    return this.tables.computeKey(this.getTablesSnapshotContext(), this.tables.focusSlot);
  });

  readonly activeTablesResponse = $derived.by((): CombatTablesResponse | null => {
    return this.tables.getActiveResponse(this.currentTablesKey);
  });

  readonly mainControlName = $derived(OPERATOR_META[this.mainControlOperatorId].name);

  readonly overrideSummary = $derived(summarizeCombatOverrides(this.slice.current));

  readonly lockItems = $derived.by((): CombatLockItem[] => {
    void this.catalogReady;
    return buildCombatLockItems({
      state: this.slice.current,
      resolvedSquad: this.resolvedSquad,
      activeSolution: this.activeSolution,
      derivedPolicyMetas: this.derivedPolicyMetas,
    });
  });

  readonly tierAvailability = $derived(
    getTierAvailability(this.solveResponse?.tiers ?? []),
  );

  readonly tiersIdentical = $derived.by(() => {
    const tiers = this.solveResponse?.tiers ?? [];
    if (tiers.length < 2) return false;
    return tiers.every((t) => areTierSolutionsIdentical(tiers[0], t));
  });

  readonly slot0Recommendation = $derived.by((): Slot0Recommendation | null => {
    void this.catalogReady;
    return this.slot0Probe.getRecommendation({
      isCustom: this.isCustom,
      wasmGeneration: this.wasmGeneration,
      currentSolveSignature: this.currentSolveSignature,
      activeTier: this.slice.current.activeTier,
      currentSlot0OperatorId: this.slice.current.squad[0].operatorId,
    });
  });

  readonly synergyReport = $derived.by((): SquadSynergyReport | null => {
    void this.catalogReady;
    const sol = this.activeSolution;
    if (!sol || !isCombatCatalogLoaded()) return null;
    return analyzeSquadSynergy(this.resolvedSquad, sol, undefined, this.slot0Recommendation);
  });

  readonly activeConditionCount = $derived(
    countActiveSceneConditions(this.state.target.conditions),
  );

  readonly revision = $derived(this.inputRevision);

  private invalidateForExternalSync(): void {
    this.solveDispatchSeq += 1;
    this.customOptimizeDispatchSeq += 1;
    this.panelsDispatchSeq += 1;
    this.replayDispatchSeq += 1;
    this.isSolving = false;
    this.isOptimizingCustomGear = false;
    this.isReplaying = false;
    this.panelsResponse = null;
    this.customReplay = null;
    this.customReplayProgramKey = null;
    this.customGearRevision += 1;
    this.customOptimizedGear = null;
    this.slot0Probe.cancel();
    this.tables.invalidate();
    this.inputRevision += 1;
  }

  private bumpInputRevision(invalidateCustomGear: boolean): void {
    this.inputRevision += 1;
    this.replayDispatchSeq += 1;
    this.isReplaying = false;
    this.slot0Probe.cancel();
    this.tables.invalidate();
    if (this.isCustom) {
      this.solveDispatchSeq += 1;
      this.isSolving = false;
    }
    if (!this.state.customProgram?.length) {
      this.customReplay = null;
      this.customReplayProgramKey = null;
    }
    if (invalidateCustomGear || !this.isCustom) {
      this.customOptimizeDispatchSeq += 1;
      this.isOptimizingCustomGear = false;
    }
    if (invalidateCustomGear) {
      this.customGearRevision += 1;
      this.customOptimizedGear = null;
    }
  }

  private mutate(
    updater: (prev: CombatPlannerState) => CombatPlannerState,
    invalidateCustomGear = true,
  ): void {
    const prev = snapshotClone(this.slice.current);
    this.setInputState(updater(prev), invalidateCustomGear);
  }

  private setInputState(state: CombatPlannerState, invalidateCustomGear: boolean): void {
    const next = sanitizeCombatState(state, this.combatRoster);
    if (haveConsumablesChanged(this.state.squad, next.squad)) {
      this.panelsDispatchSeq += 1;
      this.panelsResponse = null;
      this.customReplay = null;
      this.customReplayProgramKey = null;
    }
    this.slice.current = next;
    this.lastObservedStateSignature = this.computeStateSignature(next);
    this.bumpInputRevision(invalidateCustomGear);
  }

  async ensureLoaded(): Promise<void> {
    await Promise.all([ensureCombatCatalog(), ensureCombatPresets()]);
    if (browser) {
      const cur = snapshotClone(this.slice.current);
      const hydrated = hydrateCombatStateWithCatalog(cur, this.combatRoster);
      if (hydrated !== cur) {
        this.slice.current = hydrated;
        this.lastObservedStateSignature = this.computeStateSignature(hydrated);
      }
    }
    this.catalogReady = true;
    if (browser) {
      warmCombatWorker();
    }
  }

  undo(): void {
    if (!this.canUndo) return;
    this.history?.undo();
  }

  redo(): void {
    if (!this.canRedo) return;
    this.history?.redo();
  }

  replaceState(next: CombatPlannerState): void {
    this.setInputState(next, true);
  }

  // --- Computation triggers (100% off main thread via birpc workers) ---

  async refreshPanels(): Promise<void> {
    if (!browser || !isCombatCatalogLoaded()) return;
    const seq = ++this.panelsDispatchSeq;
    const squadInput = this.resolvedSquad.map((s) => toPlainSlotLoadoutInput(s));
    try {
      const res = await computeCombatPanelsAsync(squadInput);
      if (seq !== this.panelsDispatchSeq) return;
      this.panelsResponse = res;
    } catch (err) {
      if (seq !== this.panelsDispatchSeq) return;
      console.error("Failed to compute combat panels:", err);
    }
  }

  private triggerSlot0Probe(): void {
    const gen = this.wasmGeneration;
    void this.slot0Probe.maybeProbe(
      {
        wasmGeneration: gen,
        isCustom: this.isCustom,
        state: this.slice.current,
        roster: this.combatRoster,
        resolvedSquad: this.resolvedSquad,
        activeAutoSolution: this.activeAutoSolution,
        solveResponse: this.solveResponse,
      },
      () => this.isCustom || gen !== this.wasmGeneration,
    );
  }

  async syncCompute(): Promise<void> {
    if (!browser || !isCombatCatalogLoaded()) return;
    void this.refreshPanels();
    if (this.isCustom) {
      this.solveDispatchSeq += 1;
      this.isSolving = false;
      await this.runCustomReplay();
      return;
    }
    if (this.solveResponse?.ok) {
      this.solveDispatchSeq += 1;
      this.isSolving = false;
      this.solveError = null;
      this.triggerSlot0Probe();
      return;
    }
    await this.runAutoSolve();
  }

  applySlot0Recommendation(): void {
    const rec = this.slot0Recommendation;
    if (!rec) return;
    const targetEval = this.slot0Probe.findEvaluation(
      this.wasmGeneration,
      rec.recommendedSlotIndex,
      rec.recommendedOperatorId,
    );
    if (!targetEval) return;
    this.swapSlots(0, rec.recommendedSlotIndex);
    if (targetEval.response.ok) {
      const cur = this.slice.current;
      const expectedSig = solveContextSignature(
        cur,
        buildCombatSolveRequest(cur, this.combatRoster),
      );
      if (targetEval.signature === expectedSig) {
        this.lastSolve = {
          wasmGeneration: this.wasmGeneration,
          signature: targetEval.signature,
          response: targetEval.response,
        };
      }
    }
  }

  async runAutoSolve(): Promise<void> {
    if (!browser || !isCombatCatalogLoaded()) return;
    const seq = ++this.solveDispatchSeq;
    const gen = this.wasmGeneration;
    const cur = snapshotClone(this.slice.current);
    const req = buildCombatSolveRequest(cur, this.combatRoster);
    const signature = solveContextSignature(cur, req);
    const isStale = () =>
      seq !== this.solveDispatchSeq || this.isCustom || gen !== this.wasmGeneration;
    this.isSolving = true;
    this.solveError = null;
    try {
      const response = await solveCombatAsync(req, { isStale });
      if (!response || isStale()) return;
      this.lastSolve = { wasmGeneration: gen, signature, response };
      if (!response.ok) {
        this.solveError = formatCombatError(response.error, "战斗排轴求解失败");
      }
      const tiers = response.tiers;
      if (
        this.solveResponse &&
        tiers.length > 0 &&
        !tiers.some((t) => t.tier === this.slice.current.activeTier)
      ) {
        const fallback = tiers.find((t) => t.tier === "standard")?.tier ?? tiers[0].tier;
        const nextState = { ...this.slice.current, activeTier: fallback };
        this.slice.current = nextState;
        this.lastObservedStateSignature = this.computeStateSignature(nextState);
      }
      if (response.ok) {
        this.triggerSlot0Probe();
      }
    } catch (err) {
      if (isStale()) return;
      this.solveError = err instanceof Error ? err.message : "战斗排轴求解异常";
      toast.error(this.solveError);
    } finally {
      if (seq === this.solveDispatchSeq) {
        this.isSolving = false;
      }
    }
  }

  async runCustomReplay(): Promise<void> {
    if (!browser || !isCombatCatalogLoaded()) return;
    const program = this.slice.current.customProgram;
    const seq = ++this.replayDispatchSeq;
    if (!program?.length) {
      this.isReplaying = false;
      this.customReplay = null;
      this.customReplayProgramKey = null;
      return;
    }
    const programKey = JSON.stringify(program);
    const req = buildCombatReplayRequest(this.state, {
      squad: this.resolvedSquad,
      mainControlOperatorId: this.mainControlOperatorId,
      program,
      autoSolution: this.activeAutoSolution,
      resolvedRoles: this.activeCustomOptimizedGear?.resolvedRoles,
    });
    this.isReplaying = true;
    try {
      const res = await replayCombatAsync(snapshotClone(req));
      if (seq !== this.replayDispatchSeq) return;
      this.customReplay = res;
      this.customReplayProgramKey = programKey;
      if (!res.ok && res.error) {
        this.solveError = formatCombatError(res.error, "自定义排轴仿真失败");
      } else {
        this.solveError = null;
      }
    } catch (err) {
      if (seq !== this.replayDispatchSeq) return;
      this.customReplay = null;
      this.customReplayProgramKey = null;
      const msg = err instanceof Error ? err.message : "自定义排轴仿真失败";
      this.solveError = msg;
      toast.error(msg);
    } finally {
      if (seq === this.replayDispatchSeq) {
        this.isReplaying = false;
      }
    }
  }

  async optimizeGearForCustomProgram(): Promise<void> {
    if (!browser || !isCombatCatalogLoaded()) return;
    const program = this.slice.current.customProgram;
    if (!program || program.length === 0) return;

    const optSeq = ++this.customOptimizeDispatchSeq;
    const revAtStart = this.customGearRevision;
    const gen = this.wasmGeneration;
    const cur = snapshotClone(this.slice.current);
    const req = buildCombatSolveRequest(cur, this.combatRoster, {
      pinCurrentProgram: true,
    });
    const isStale = () =>
      optSeq !== this.customOptimizeDispatchSeq ||
      revAtStart !== this.customGearRevision ||
      !this.isCustom ||
      gen !== this.wasmGeneration;

    this.isOptimizingCustomGear = true;
    try {
      const response = await solveCombatAsync(req, { isStale });
      if (!response || isStale()) return;
      const pinned = response.pinnedSolution;
      if (!response.ok || !pinned) {
        toast.error(formatCombatError(response.error, "当前轴自动配装失败"));
        return;
      }
      this.customOptimizedGear = {
        revision: revAtStart,
        loadout: pinned.squadLoadout,
        mainControlOperatorId: resolveOperatorId(pinned.mainControlOperatorId) ?? null,
        resolvedRoles: pinned.resolvedRoles,
      };
      this.tables.invalidate();
      toast.success("已按当前自定义轴完成自动配装（未覆盖锁定槽位）");
      void this.refreshPanels();
      await this.runCustomReplay();
    } catch (err) {
      if (optSeq !== this.customOptimizeDispatchSeq || revAtStart !== this.customGearRevision) {
        return;
      }
      toast.error(err instanceof Error ? err.message : "自定义轴自动配装异常");
    } finally {
      if (optSeq === this.customOptimizeDispatchSeq) {
        this.isOptimizingCustomGear = false;
      }
    }
  }

  loadTablesForSlot(
    focusSlot: number,
    force = false,
  ): Promise<CombatTablesResponse | null> {
    return this.tables.loadForSlot(this.getTablesSnapshotContext(), focusSlot, force);
  }

  // --- High-level User Mutations ---

  selectPreset(presetOrId: CombatSquadPreset | string): void {
    const preset =
      typeof presetOrId === "string" ? getCombatPresetById(presetOrId) : presetOrId;
    if (!preset) return;
    this.mutate((prev) => ({
      ...prev,
      presetId: preset.id,
      pinnedMainControl: null,
      squad: preset.buildSquad(
        prev.progressionSource === "roster" ? this.combatRoster : undefined,
      ),
      derivedPolicies: {},
      customProgram: null,
    }));
  }

  selectPresetForOperator(operatorId: OperatorId): void {
    if (this.slice.current.squad.some((s) => s.operatorId === operatorId)) {
      return;
    }
    const candidates = getCombatPresets()
      .filter((p) => p.members.some((m) => m.operatorId === operatorId))
      .sort((a, b) => {
        const aMain = a.members[0].operatorId === operatorId ? 1 : 0;
        const bMain = b.members[0].operatorId === operatorId ? 1 : 0;
        if (aMain !== bMain) return bMain - aMain;
        if (a.featured !== b.featured) return a.featured ? -1 : 1;
        return 0;
      });
    if (candidates[0]) {
      this.selectPreset(candidates[0]);
    }
  }

  setActiveTier(tier: TierKey): void {
    this.mutate((prev) => ({ ...prev, activeTier: tier, customProgram: null }), false);
  }

  setScenario(scenario: ScenarioMode): void {
    this.mutate((prev) => ({ ...prev, scenario }));
  }

  setHotBurstSeconds(hotBurstSeconds: number): void {
    this.mutate((prev) => ({ ...prev, hotBurstSeconds }));
  }

  setTimedSeconds(timedSeconds: number): void {
    this.mutate((prev) => ({ ...prev, timedSeconds }));
  }

  setProgressionSource(source: ProgressionSource): void {
    this.mutate((prev) => {
      if (source === "custom") {
        const materialized = applyProgressionSourceToSquad(
          prev.squad,
          prev.progressionSource,
          this.combatRoster,
          { materializeRosterWeapon: true },
        );
        return { ...prev, progressionSource: "custom", squad: materialized };
      }
      return { ...prev, progressionSource: source };
    });
  }

  setGearScope(gearScope: GearScope): void {
    if (gearScope === this.slice.current.gearScope) return;
    const hasSolverLoadout = this.activeSolverLoadout !== null;
    const resolved = snapshotClone(this.resolvedSquad);
    this.mutate((prev) =>
      transitionGearScope(prev, gearScope, resolved, hasSolverLoadout),
    );
  }

  setSquadAutoConsumablesScope(
    mode: AutoConsumablesScopeMode,
    tacticalEligible?: readonly boolean[],
  ): void {
    this.mutate((prev) => applyAutoConsumablesScope(prev, mode, tacticalEligible));
  }

  toggleSquadAutoConsumables(tacticalEligible?: readonly boolean[]): void {
    this.setSquadAutoConsumablesScope(
      this.hasAutoConsumables ? "off" : "all",
      tacticalEligible,
    );
  }

  setSlotConsumablesAuto(slotIndex: number, auto: boolean, includeTactical = true): void {
    if (slotIndex < 0 || slotIndex >= 4) return;
    if (auto) {
      this.updateSlot(slotIndex, {
        ...(includeTactical ? { tacticalItemId: null, tacticalItemAuto: true } : {}),
        prebattlePotionId: null,
        prebattlePotionAuto: true,
      });
    } else {
      this.updateSlot(slotIndex, {
        tacticalItemAuto: false,
        prebattlePotionAuto: false,
      });
    }
  }

  setPinnedMainControl(operatorId: OperatorId | null): void {
    this.mutate((prev) => ({ ...prev, pinnedMainControl: operatorId }));
  }

  setEnemy(enemyId: string): void {
    this.mutate((prev) => ({
      ...prev,
      target: resolveTargetForEnemy(enemyId, prev.target),
    }));
  }

  patchTarget(
    patch: Partial<Omit<EnemyTargetConfig, "conditions">> & {
      conditions?: Partial<SceneConditions>;
    },
  ): void {
    this.mutate((prev) => ({
      ...prev,
      target: {
        ...prev.target,
        ...patch,
        conditions: { ...prev.target.conditions, ...patch.conditions },
      },
    }));
  }

  setDerivedPolicy(key: string, mode: DerivedMovePolicyMode): void {
    this.mutate((prev) => {
      const next = { ...prev.derivedPolicies };
      if (mode === "auto") delete next[key];
      else next[key] = mode;
      return { ...prev, derivedPolicies: next };
    });
  }

  updateSlot(
    slotIndex: number,
    patch: Partial<SlotUserInput>,
    switchToCustomProgression = false,
  ): void {
    if (slotIndex < 0 || slotIndex >= 4) return;
    this.mutate((prev) => {
      const baseSquad = switchToCustomProgression
        ? applyProgressionSourceToSquad(
            prev.squad,
            prev.progressionSource,
            this.combatRoster,
            { materializeRosterWeapon: true },
          )
        : prev.squad;
      return {
        ...prev,
        ...(switchToCustomProgression ? { progressionSource: "custom" as const } : {}),
        squad: mapTuple4(baseSquad, (s, idx) => (idx === slotIndex ? { ...s, ...patch } : s)),
      };
    });
  }

  applyPrebattlePotionToSquad(prebattlePotionId: string | null): void {
    if (
      this.state.squad.every(
        (slot) => slot.prebattlePotionId === prebattlePotionId && !slot.prebattlePotionAuto,
      )
    ) {
      return;
    }
    this.mutate((prev) => applyPrebattlePotionToAllSlots(prev, prebattlePotionId));
  }

  setSlotTacticalItem(slotIndex: number, tacticalItemId: string | null, auto = false): void {
    this.updateSlot(slotIndex, {
      tacticalItemId: auto ? null : tacticalItemId,
      tacticalItemAuto: auto,
    });
  }

  setSlotPrebattlePotion(
    slotIndex: number,
    prebattlePotionId: string | null,
    auto = false,
  ): void {
    this.updateSlot(slotIndex, {
      prebattlePotionId: auto ? null : prebattlePotionId,
      prebattlePotionAuto: auto,
    });
  }

  clearAutoConsumables(): void {
    if (!this.hasAutoConsumables) return;
    this.setSquadAutoConsumablesScope("off");
  }

  clearManualConsumables(): void {
    if (this.state.squad.every((slot) => !slot.tacticalItemId && !slot.prebattlePotionId)) {
      return;
    }
    this.mutate(clearManualConsumablesInState);
  }

  clearAllConsumables(): void {
    if (
      this.state.squad.every(
        (slot) =>
          !slot.tacticalItemId &&
          !slot.prebattlePotionId &&
          !slot.tacticalItemAuto &&
          !slot.prebattlePotionAuto,
      )
    ) {
      return;
    }
    this.mutate(clearAllConsumablesInState);
  }

  replaceSlotOperator(slotIndex: number, operatorId: OperatorId): void {
    if (slotIndex < 0 || slotIndex >= 4) return;
    const existingIdx = this.slice.current.squad.findIndex(
      (s) => s.operatorId === operatorId,
    );
    if (existingIdx === slotIndex) return;
    if (existingIdx !== -1) {
      this.swapSlots(slotIndex, existingIdx);
      return;
    }
    this.mutate((prev) => {
      const roleIntent = prev.squad[slotIndex].roleIntent;
      const replacement = createSlotUserInput(operatorId, {
        rosterEntry:
          prev.progressionSource === "roster" || prev.progressionSource === "custom"
            ? this.combatRoster[operatorId]
            : undefined,
        roleIntent,
      });
      return {
        ...prev,
        presetId: "custom",
        squad: mapTuple4(prev.squad, (s, idx) => (idx === slotIndex ? replacement : s)),
        customProgram: null,
      };
    });
  }

  swapSlots(fromIndex: number, toIndex: number): void {
    if (
      fromIndex === toIndex ||
      fromIndex < 0 ||
      fromIndex >= 4 ||
      toIndex < 0 ||
      toIndex >= 4
    ) {
      return;
    }
    this.mutate((prev) => ({
      ...prev,
      squad: mapTuple4(prev.squad, (s, idx) =>
        idx === fromIndex ? prev.squad[toIndex] : idx === toIndex ? prev.squad[fromIndex] : s,
      ),
    }));
  }

  setSlotWeaponOverride(slotIndex: number, weaponId: string | null): void {
    this.updateSlot(slotIndex, { weaponOverride: weaponId });
  }

  setSlotSuitOverride(
    slotIndex: number,
    suitId: string | null,
    applyRecommendedPieces = false,
  ): void {
    if (slotIndex < 0 || slotIndex >= 4) return;
    if (suitId === null) {
      this.updateSlot(slotIndex, {
        suitOverride: null,
        equipOverrides: [null, null, null, null],
      });
      return;
    }
    if (applyRecommendedPieces) {
      const slot = this.workingSquad[slotIndex];
      const pieces = pickRecommendedEquipSetForSuit(slot, suitId);
      this.updateSlot(slotIndex, {
        suitOverride: null,
        equipOverrides: [pieces[0], pieces[1], pieces[2], pieces[3]],
      });
      return;
    }
    this.updateSlot(slotIndex, {
      suitOverride: suitId,
      equipOverrides: [null, null, null, null],
    });
  }

  setSlotEquipOverride(
    slotIndex: number,
    equipSlot: 0 | 1 | 2 | 3,
    equipId: string | null,
  ): void {
    if (slotIndex < 0 || slotIndex >= 4) return;
    const prev = this.slice.current.squad[slotIndex];
    const nextOverrides: [string | null, string | null, string | null, string | null] = [
      ...prev.equipOverrides,
    ];
    nextOverrides[equipSlot] = equipId;
    this.updateSlot(slotIndex, {
      equipOverrides: nextOverrides,
      suitOverride: equipId ? null : prev.suitOverride,
    });
  }

  setSlotRoleIntent(slotIndex: number, roleIntent: RoleIntent): void {
    this.updateSlot(slotIndex, { roleIntent });
  }

  syncSlotFromRoster(slotIndex: number): boolean {
    if (slotIndex < 0 || slotIndex >= 4) return false;
    const slot = this.slice.current.squad[slotIndex];
    const entry = this.combatRoster[slot.operatorId];
    const opName = OPERATOR_META[slot.operatorId].name;
    if (!entry?.owned) {
      toast.info(`「${opName}」在干员名册中尚未标记为已持有`);
      return false;
    }
    if (this.slice.current.progressionSource === "roster") {
      this.updateSlot(slotIndex, {
        weaponOverride: null,
        suitOverride: null,
        equipOverrides: [null, null, null, null],
      });
      toast.success(`已将「${opName}」重置为名册当前练度与配装`);
      return true;
    }
    const validWpn = resolveValidRosterWeaponId(slot.operatorId, entry);
    const validEquips = resolveValidRosterEquipIds(entry);
    this.updateSlot(
      slotIndex,
      {
        elite: entry.elite,
        level: entry.level,
        potential: entry.potential,
        skillLevels: [...entry.skills],
        weaponLevel: entry.weaponLevel,
        weaponRanks: clampWeaponRanks(entry.weaponRanks, [9, 9, 4]),
        equipForge: clampEquipForge(entry.equipForge, 3),
        ...(validWpn ? { weaponOverride: validWpn } : {}),
        ...(validEquips ? { suitOverride: null, equipOverrides: validEquips } : {}),
      },
      this.slice.current.progressionSource !== "custom",
    );
    toast.success(`已同步「${opName}」的名册练度与配装`);
    return true;
  }

  saveSlotToRoster(slotIndex: number): boolean {
    if (slotIndex < 0 || slotIndex >= 4) return false;
    const resolved = this.resolvedSquad[slotIndex];
    const opName = OPERATOR_META[resolved.operatorId].name;
    const hasAllEquips = resolved.equipIds.every((id) => Boolean(id));
    rosterStore.saveFromCombatSlot(resolved.operatorId, {
      elite: resolved.elite,
      level: resolved.level,
      potential: clampPotential(resolved.potential, 0),
      skillLevels: resolved.skillLevels,
      weaponId: resolved.weaponId,
      weaponLevel: resolved.weaponLevel,
      weaponRanks: clampWeaponRanks(resolved.weaponRanks, [9, 9, 4]),
      ...(hasAllEquips ? { equipIds: resolved.equipIds } : {}),
      equipForge: clampEquipForge(resolved.equipForge, 3),
    });
    if (resolved.weaponId) {
      const skillCount = weaponSkillCountFor(resolved.weaponId);
      const flawless = isWeaponEssenceFlawless(resolved.weaponRanks, skillCount);
      essenceStore.setGraduated(resolved.weaponId, flawless, false);
    }
    toast.success(`已将「${opName}」当前练度与配装保存到干员名册`);
    return true;
  }

  clearSlotOverrides(slotIndex: number): void {
    if (slotIndex < 0 || slotIndex >= 4) return;
    this.mutate((prev) => ({
      ...prev,
      squad: mapTuple4(prev.squad, (s, idx) =>
        idx === slotIndex ? clearAllSlotOverrides(s, prev.gearScope) : s,
      ),
    }));
  }

  clearPinnedMainControl(): void {
    this.setPinnedMainControl(null);
  }

  clearRoleIntents(): void {
    this.mutate((prev) => ({
      ...prev,
      squad: mapTuple4(prev.squad, (slot) => ({ ...slot, roleIntent: "auto" })),
    }));
  }

  clearWeaponOverrides(): void {
    this.mutate((prev) => ({
      ...prev,
      squad: mapTuple4(prev.squad, (slot) => ({ ...slot, weaponOverride: null })),
    }));
  }

  clearEquipOverrides(): void {
    this.mutate((prev) => ({
      ...prev,
      squad: mapTuple4(prev.squad, (slot) => ({
        ...slot,
        suitOverride: null,
        equipOverrides: [null, null, null, null],
      })),
    }));
  }

  clearDerivedPolicies(): void {
    this.mutate((prev) => ({ ...prev, derivedPolicies: {} }));
  }

  clearAllConstraints(): void {
    this.mutate(resetCombatOverridesToAuto);
  }

  lockCurrentLoadoutIntoOverrides(): void {
    const resolved = snapshotClone(this.resolvedSquad);
    this.mutate((prev) => ({
      ...prev,
      squad: mapTuple4(prev.squad, (slot, idx) =>
        lockResolvedIntoUserInput(slot, resolved[idx], prev.gearScope),
      ),
    }));
    toast.success(CONSTRAINT_LABELS.loadoutLocked);
  }

  // --- Custom Program Editing ---

  private ensureEditableProgram(): ProgramInstruction[] {
    const cur = this.slice.current.customProgram;
    if (cur) return snapshotClone(cur);
    const auto = this.activeAutoSolution?.program ?? [];
    return snapshotClone(auto);
  }

  setCustomProgram(program: ProgramInstruction[] | null): void {
    this.mutate((prev) => ({
      ...prev,
      customProgram: program ? [...program] : null,
    }));
  }

  exitCustomProgram(): void {
    this.setCustomProgram(null);
    toast.info("已恢复自动求解排轴");
  }

  editCustomProgram(edit: CustomProgramEdit): number | null {
    if (this.isCustomReplayStale) {
      return edit.type === "delete" ? edit.prevSelected : null;
    }
    const base = this.ensureEditableProgram();
    const res = applyCustomProgramEdit(
      base,
      this.resolvedSquad,
      {
        mainControlOperatorId: this.mainControlOperatorId,
        scenario: this.slice.current.scenario,
      },
      edit,
    );
    if (!res) {
      return edit.type === "delete" ? edit.prevSelected : null;
    }
    this.setCustomProgram(res.program);
    return res.nextSelectedIndex;
  }

  applyTableWeapon(
    slotIndex: number,
    weaponId: string,
    weaponRanks?: [number, number, number],
  ): void {
    const w = getCombatCatalog().weapons[weaponId];
    if (!w) return;
    const verb =
      this.slice.current.gearScope === "weapons_and_equips" ? "锁定" : "更换";
    this.updateSlot(
      slotIndex,
      {
        weaponOverride: weaponId,
        ...(weaponRanks ? { weaponRanks } : {}),
      },
      Boolean(weaponRanks),
    );
    toast.success(
      `已为 ${OPERATOR_META[this.workingSquad[slotIndex].operatorId].name} ${verb}武器「${w.name}」`,
    );
  }

  applyTableEquips(
    slotIndex: number,
    equipIds: [string, string, string, string],
    label: string,
  ): void {
    const verb = this.slice.current.gearScope === "locked_only" ? "更换" : "锁定";
    this.updateSlot(slotIndex, {
      suitOverride: null,
      equipOverrides: [...equipIds],
    });
    toast.success(
      `已为 ${OPERATOR_META[this.workingSquad[slotIndex].operatorId].name} ${verb}金装「${label}」`,
    );
  }

  handleWasmHotReload(version: number): void {
    if (!browser) return;
    invalidateCombatWorkerForWasm(version);
    this.wasmGeneration += 1;
    this.solveDispatchSeq += 1;
    this.customOptimizeDispatchSeq += 1;
    this.panelsDispatchSeq += 1;
    this.replayDispatchSeq += 1;
    this.isSolving = false;
    this.isOptimizingCustomGear = false;
    this.isReplaying = false;
    this.solveError = null;
    this.lastSolve = null;
    this.panelsResponse = null;
    this.customReplay = null;
    this.customReplayProgramKey = null;
    this.customGearRevision += 1;
    this.customOptimizedGear = null;
    this.slot0Probe.resetForWasmReload();
    this.tables.invalidate();
    if (this.catalogReady) {
      toast.info("WASM 已热更新，正在重算", { id: "wasm-hmr", duration: 1800 });
      void this.syncCompute();
    }
  }

  dispose(): void {
    this.disposeHistoryRoot?.();
    this.disposeHistoryRoot = null;
    this.history = null;
    this.slot0Probe.cancel();
    this.tables.invalidate();
  }
}

export const combatStore = new CombatStore();

if (import.meta.hot) {
  import.meta.hot.dispose(() => {
    combatStore.dispose();
  });
  registerWasmHotReload(import.meta.hot, ({ version }) => {
    combatStore.handleWasmHotReload(version);
  });
}
