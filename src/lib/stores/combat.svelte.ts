import { browser } from "$app/env";
import { snapshotClone } from "#lib/utils/snapshot.svelte";
import { PersistedState, StateHistory } from "runed";
import { toast } from "svelte-sonner";
import {
  OPERATOR_META,
  resolveOperatorId,
  type OperatorId,
} from "#lib/domains/operators/operators.gen";
import type {
  CombatReplayResponse,
  CombatSolveResponse,
  CombatTablesResponse,
  ComputePanelsResponse,
  CueConditionKind,
  DerivedMovePolicyMode,
  GearScope,
  HoldKind,
  InstructionActionKind,
  OperatorPaletteReport,
  OperatorPanelReport,
  ProgramInstruction,
  RoleIntent,
  ScenarioMode,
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
} from "#lib/domains/combat/catalog";
import {
  clearAllSlotOverrides,
  createSlotUserInput,
  lockResolvedIntoUserInput,
  pickRecommendedEquipSetForSuit,
  resolveSquadLoadout,
  toPlainSlotLoadoutInput,
} from "#lib/domains/combat/loadout";
import {
  ensureCombatPresets,
  getCombatPresetById,
  getCombatPresets,
  type CombatSquadPreset,
} from "#lib/domains/combat/presets";
import {
  applyProgressionSourceToSquad,
  areTierSolutionsIdentical,
  buildCombatReplayRequest,
  buildCombatSolveRequest,
  buildCombatTablesRequest,
  createDefaultCombatState,
  getTierAvailability,
  hydrateCombatStateWithCatalog,
  resetCombatOverridesToAuto,
  resolveTargetForEnemy,
  sanitizeCombatState,
  solveContextSignature,
  summarizeCombatOverrides,
} from "#lib/domains/combat/state";
import { analyzeSquadSynergy } from "#lib/domains/combat/synergy/analyze";
import type { SquadSynergyReport } from "#lib/domains/combat/synergy/types";
import {
  applyCueTrackDrop,
  deleteProgramInstruction,
  duplicateProgramInstruction,
  insertProgramInstruction,
  moveProgramInstruction,
  patchProgramInstruction,
  type CueDropTarget,
} from "#lib/domains/combat/timeline-editor";
import type {
  CombatPlannerState,
  EnemyTargetConfig,
  ProgressionSource,
  ResolvedSlotLoadout,
  SceneConditions,
  SlotUserInput,
} from "#lib/domains/combat/types";
import {
  computeCombatPanelsAsync,
  computeCombatTablesAsync,
  invalidateCombatWorkerForWasm,
  replayCombatAsync,
  solveCombatAsync,
  warmCombatWorker,
  type CombatSolveStats,
} from "#lib/domains/combat/combat-worker-client";
import { registerWasmHotReload } from "#lib/wasm-hmr";
import type { CombatStepDragPayload } from "#lib/utils/dnd.svelte";
import { createMemoizedJsonSerializer } from "#lib/utils/storage";
import { formatCombatError } from "#lib/i18n/combat-core";
import { CONSTRAINT_LABELS } from "#lib/i18n/combat-consumables";
import { rosterStore } from "./roster.svelte";

class CombatStore {
  private readonly persisted = new PersistedState<CombatPlannerState>(
    "efkit:combat",
    createDefaultCombatState(),
    {
      serializer: createMemoizedJsonSerializer<CombatPlannerState>({
        label: "连携排轴配置",
        fallback: () => createDefaultCombatState(rosterStore.roster),
        sanitize: (raw) => sanitizeCombatState(raw, rosterStore.roster),
      }),
    },
  );

  private history: StateHistory<CombatPlannerState> | null = null;
  private disposeHistoryRoot: (() => void) | null = null;

  // Async WASM worker outputs (strictly one-way: NEVER written back to persisted state!)
  catalogReady = $state(false);
  isSolving = $state(false);
  isOptimizingCustomGear = $state(false);
  isReplaying = $state(false);
  isComputingTables = $state(false);
  solveError = $state<string | null>(null);
  solveStats = $state<CombatSolveStats | null>(null);
  private lastSolve = $state<{ signature: string; response: CombatSolveResponse } | null>(null);
  readonly solveResponse = $derived.by(() => {
    if (!this.lastSolve) return null;
    const state = this.persisted.current;
    const signature = solveContextSignature(state, buildCombatSolveRequest(state, rosterStore.roster));
    return this.lastSolve.signature === signature ? this.lastSolve.response : null;
  });
  panelsResponse = $state<ComputePanelsResponse | null>(null);
  customReplay = $state<CombatReplayResponse | null>(null);
  tablesResponse = $state<CombatTablesResponse | null>(null);
  tablesFocusSlot = $state(0);

  /**
   * Stores one-way optimized gear for custom programs WITHOUT mutating user input state.
   * Invalidated only when `customGearRevision` advances (squad/target/program/gearScope change).
   */
  private customOptimizedGear = $state<{
    revision: number;
    loadout: SlotGearChoice[];
  } | null>(null);

  private inputRevision = $state(0);
  private customGearRevision = $state(0);
  private solveDispatchSeq = 0;
  private panelsDispatchSeq = 0;
  private replayDispatchSeq = 0;
  private tablesDispatchSeq = 0;
  private lastTablesKey = "";

  constructor() {
    if (!browser) return;
    this.disposeHistoryRoot = $effect.root(() => {
      this.history = new StateHistory<CombatPlannerState>(
        () => snapshotClone(this.persisted.current),
        (restored) => this.replaceState(restored),
        { capacity: 40 },
      );
    });
  }

  get state(): CombatPlannerState {
    return this.persisted.current;
  }

  get canUndo(): boolean {
    return this.history?.canUndo ?? false;
  }

  get canRedo(): boolean {
    return this.history?.canRedo ?? false;
  }

  readonly isCustom = $derived(this.persisted.current.customProgram !== null);
  readonly isEmptyDraft = $derived(this.persisted.current.customProgram?.length === 0);

  readonly workingSquad = $derived.by(
    (): [SlotUserInput, SlotUserInput, SlotUserInput, SlotUserInput] => {
      const s = this.persisted.current;
      return applyProgressionSourceToSquad(
        s.squad,
        s.progressionSource,
        rosterStore.roster,
      );
    },
  );

  readonly activeAutoSolution = $derived.by((): TierSolutionReport | null => {
    const tiers = this.solveResponse?.tiers ?? [];
    if (tiers.length === 0) return null;
    return (
      tiers.find((t) => t.tier === this.persisted.current.activeTier) ??
      tiers.find((t) => t.tier === "standard") ??
      tiers[0] ??
      null
    );
  });

  readonly activeSolution = $derived.by((): TierSolutionReport | null => {
    if (this.isCustom) {
      return this.isEmptyDraft ? null : this.customReplay?.report ?? null;
    }
    return this.activeAutoSolution;
  });

  readonly activeSolverLoadout = $derived.by(
    (): readonly SlotGearChoice[] | null => {
      if (this.isCustom) {
        if (
          this.customOptimizedGear &&
          this.customOptimizedGear.revision === this.customGearRevision
        ) {
          return this.customOptimizedGear.loadout;
        }
        return this.activeAutoSolution?.squadLoadout ?? null;
      }
      return this.activeAutoSolution?.squadLoadout ?? null;
    },
  );

  readonly resolvedSquad = $derived.by(
    (): [ResolvedSlotLoadout, ResolvedSlotLoadout, ResolvedSlotLoadout, ResolvedSlotLoadout] => {
      void this.catalogReady;
      return resolveSquadLoadout(this.workingSquad, this.activeSolverLoadout, this.state.autoConsumables);
    },
  );

  readonly activeConsumablesBySlot = $derived(this.resolvedSquad.map((slot) => ({
    tacticalItem: getTacticalItemById(slot.tacticalItemId),
    prebattlePotion: getPrebattlePotionById(slot.prebattlePotionId),
    tacticalItemLocked: slot.tacticalItemLocked,
    prebattlePotionLocked: slot.prebattlePotionLocked,
    tacticalItemSource: slot.tacticalItemSource,
    prebattlePotionSource: slot.prebattlePotionSource,
  })));

  readonly activeConsumableCount = $derived(this.activeConsumablesBySlot.reduce(
    (count, { tacticalItem, prebattlePotion }) => count + Number(Boolean(tacticalItem)) + Number(Boolean(prebattlePotion)),
    0,
  ));

  readonly activePanels = $derived.by((): Array<OperatorPanelReport | null> => {
    const sol = this.activeSolution;
    if (sol && sol.panels.length === 4) {
      return sol.panels;
    }
    return this.panelsResponse?.panels ?? [null, null, null, null];
  });

  readonly resolvedRoles = $derived.by((): readonly SlotRoleReport[] => {
    return (
      this.activeSolution?.resolvedRoles ??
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
    const pinned = this.persisted.current.pinnedMainControl;
    if (pinned && this.workingSquad.some((s) => s.operatorId === pinned)) {
      return pinned;
    }
    const solOp = resolveOperatorId(this.activeAutoSolution?.mainControlOperatorId ?? this.activeSolution?.mainControlOperatorId);
    if (solOp && this.workingSquad.some((s) => s.operatorId === solOp)) {
      return solOp;
    }
    return this.workingSquad[0].operatorId;
  });

  readonly mainControlName = $derived(OPERATOR_META[this.mainControlOperatorId].name);

  readonly overrideSummary = $derived(
    summarizeCombatOverrides(this.persisted.current),
  );

  readonly tierAvailability = $derived(
    getTierAvailability(this.solveResponse?.tiers ?? []),
  );

  readonly tiersIdentical = $derived.by(() => {
    const tiers = this.solveResponse?.tiers ?? [];
    if (tiers.length < 2) return false;
    return tiers.every((t) => areTierSolutionsIdentical(tiers[0], t));
  });

  readonly synergyReport = $derived.by((): SquadSynergyReport | null => {
    void this.catalogReady;
    const sol = this.activeSolution;
    if (!sol || !isCombatCatalogLoaded()) return null;
    return analyzeSquadSynergy(this.resolvedSquad, sol);
  });

  readonly activeConditionCount = $derived(Object.values(this.state.target.conditions).filter(Boolean).length);

  readonly revision = $derived(this.inputRevision);

  private bumpInputRevision(invalidateCustomGear: boolean): void {
    this.inputRevision += 1;
    this.replayDispatchSeq += 1;
    this.isReplaying = false;
    if (!this.state.customProgram?.length) this.customReplay = null;
    if (invalidateCustomGear) {
      this.customGearRevision += 1;
      this.customOptimizedGear = null;
      this.isOptimizingCustomGear = false;
    }
  }

  private mutate(
    updater: (prev: CombatPlannerState) => CombatPlannerState,
    invalidateCustomGear = true,
  ): void {
    const prev = snapshotClone(this.persisted.current);
    this.setInputState(updater(prev), invalidateCustomGear);
  }

  private setInputState(state: CombatPlannerState, invalidateCustomGear: boolean): void {
    const next = sanitizeCombatState(state, rosterStore.roster);
    if (this.state.autoConsumables !== next.autoConsumables || this.state.squad.some((slot, idx) =>
      slot.tacticalItemId !== next.squad[idx].tacticalItemId ||
      slot.prebattlePotionId !== next.squad[idx].prebattlePotionId ||
      slot.tacticalItemLocked !== next.squad[idx].tacticalItemLocked ||
      slot.prebattlePotionLocked !== next.squad[idx].prebattlePotionLocked,
    )) {
      this.panelsDispatchSeq += 1;
      this.tablesDispatchSeq += 1;
      this.panelsResponse = null;
      this.tablesResponse = null;
      this.isComputingTables = false;
      this.customReplay = null;
    }
    this.persisted.current = next;
    this.bumpInputRevision(invalidateCustomGear);
  }

  async ensureLoaded(): Promise<void> {
    await Promise.all([ensureCombatCatalog(), ensureCombatPresets()]);
    if (browser) {
      const cur = snapshotClone(this.persisted.current);
      const hydrated = hydrateCombatStateWithCatalog(cur, rosterStore.roster);
      if (hydrated !== cur) {
        this.persisted.current = hydrated;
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

  /**
   * Dispatches auto-solve ONLY when not in custom program mode.
   * In custom program mode, runs lightweight async replay instead of wasting full 3-tier beam search!
   */
  async syncCompute(): Promise<void> {
    if (!browser || !isCombatCatalogLoaded()) return;
    void this.refreshPanels();
    if (this.isCustom) {
      await this.runCustomReplay();
      return;
    }
    await this.runAutoSolve();
  }

  async runAutoSolve(): Promise<void> {
    if (!browser || !isCombatCatalogLoaded()) return;
    const seq = ++this.solveDispatchSeq;
    const cur = snapshotClone(this.persisted.current);
    const req = buildCombatSolveRequest(cur, rosterStore.roster);
    const signature = solveContextSignature(cur, req);
    this.isSolving = true;
    this.solveError = null;
    try {
      const outcome = await solveCombatAsync(req, () => seq !== this.solveDispatchSeq);
      if (!outcome || seq !== this.solveDispatchSeq) return;
      this.isSolving = false;
      this.lastSolve = { signature, response: outcome.response };
      this.solveStats = outcome.stats;
      if (!outcome.response.ok) {
        this.solveError = formatCombatError(outcome.response.error, "战斗排轴求解失败");
      }
      // Keep activeTier valid if the selected tier is absent
      const tiers = outcome.response.tiers;
      if (this.solveResponse && tiers.length > 0 && !tiers.some((t) => t.tier === this.persisted.current.activeTier)) {
        const fallback = tiers.find((t) => t.tier === "standard")?.tier ?? tiers[0].tier;
        this.persisted.current = { ...this.persisted.current, activeTier: fallback };
      }
    } catch (err) {
      if (seq !== this.solveDispatchSeq) return;
      this.isSolving = false;
      this.solveError = err instanceof Error ? err.message : "战斗排轴求解异常";
      toast.error(this.solveError);
    }
  }

  async runCustomReplay(): Promise<void> {
    if (!browser || !isCombatCatalogLoaded()) return;
    const program = this.persisted.current.customProgram;
    const seq = ++this.replayDispatchSeq;
    if (!program?.length) {
      this.isReplaying = false;
      this.customReplay = null;
      return;
    }
    const req = buildCombatReplayRequest(this.state, {
      squad: this.resolvedSquad,
      mainControlOperatorId: this.mainControlOperatorId,
      program,
      autoSolution: this.activeAutoSolution,
    });
    this.isReplaying = true;
    try {
      const res = await replayCombatAsync(snapshotClone(req));
      if (seq !== this.replayDispatchSeq) return;
      this.isReplaying = false;
      this.customReplay = res;
      if (!res.ok && res.error) {
        this.solveError = formatCombatError(res.error, "自定义排轴仿真失败");
      } else {
        this.solveError = null;
      }
    } catch (err) {
      if (seq !== this.replayDispatchSeq) return;
      this.isReplaying = false;
      this.customReplay = null;
      const msg = err instanceof Error ? err.message : "自定义排轴仿真失败";
      this.solveError = msg;
      toast.error(msg);
    }
  }

  /**
   * Optimizes unlocked gear strictly for the current custom program.
   * Stores the optimized loadout ONE-WAY in `customOptimizedGear` without mutating user input state,
   * eliminating the old self-invalidation feedback loop and redundant full beam search.
   */
  async optimizeGearForCustomProgram(): Promise<void> {
    if (!browser || !isCombatCatalogLoaded()) return;
    const program = this.persisted.current.customProgram;
    if (!program || program.length === 0) return;

    const revAtStart = this.customGearRevision;
    const cur = snapshotClone(this.persisted.current);
    const req = buildCombatSolveRequest(cur, rosterStore.roster, {
      pinCurrentProgram: true,
    });

    this.isOptimizingCustomGear = true;
    try {
      const outcome = await solveCombatAsync(
        req,
        () => revAtStart !== this.customGearRevision,
      );
      if (!outcome || revAtStart !== this.customGearRevision) return;
      this.isOptimizingCustomGear = false;
      const pinned = outcome.response.pinnedSolution;
      if (!outcome.response.ok || !pinned) {
        toast.error(formatCombatError(outcome.response.error, "当前轴自动配装失败"));
        return;
      }
      this.customOptimizedGear = {
        revision: revAtStart,
        loadout: pinned.squadLoadout,
      };
      toast.success("已按当前自定义轴完成自动配装（未覆盖锁定槽位）");
      await this.runCustomReplay();
    } catch (err) {
      if (revAtStart !== this.customGearRevision) return;
      this.isOptimizingCustomGear = false;
      toast.error(err instanceof Error ? err.message : "自定义轴自动配装异常");
    }
  }

  /**
   * Computes theorycraft tables asynchronously inside the combat Worker (never blocks main thread!).
   */
  async loadTablesForSlot(focusSlot: number, force = false): Promise<void> {
    if (!browser || !isCombatCatalogLoaded()) return;
    const sol = this.activeSolution;
    if (!sol || sol.program.length === 0) {
      this.tablesResponse = null;
      return;
    }
    this.tablesFocusSlot = focusSlot;
    const key = `${this.inputRevision}:${this.customGearRevision}:${this.persisted.current.activeTier}:${this.isCustom ? 1 : 0}:${sol.elapsedMs}:${sol.totalDamage}:${focusSlot}`;
    if (!force && key === this.lastTablesKey && this.tablesResponse?.ok) {
      return;
    }
    const seq = ++this.tablesDispatchSeq;
    const cur = snapshotClone(this.persisted.current);
    const resolved = snapshotClone(this.resolvedSquad);
    const req = buildCombatTablesRequest(cur, {
      squad: resolved,
      mainControlOperatorId: this.mainControlOperatorId,
      focusSlot,
      program: snapshotClone(sol.program),
    });
    this.isComputingTables = true;
    try {
      const res = await computeCombatTablesAsync(req);
      if (seq !== this.tablesDispatchSeq) return;
      this.isComputingTables = false;
      this.tablesResponse = res;
      this.lastTablesKey = key;
    } catch (err) {
      if (seq !== this.tablesDispatchSeq) return;
      this.isComputingTables = false;
      console.error("Failed to compute combat tables:", err);
    }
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
        prev.progressionSource === "roster" ? rosterStore.roster : undefined,
      ),
      derivedPolicies: {},
      customProgram: null,
    }));
  }

  selectPresetForOperator(operatorId: OperatorId): void {
    if (this.persisted.current.squad.some((s) => s.operatorId === operatorId)) {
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
          rosterStore.roster,
        );
        return { ...prev, progressionSource: "custom", squad: materialized };
      }
      return { ...prev, progressionSource: source };
    });
  }

  setGearScope(gearScope: GearScope): void {
    this.mutate((prev) => ({ ...prev, gearScope }));
  }

  setAutoConsumables(autoConsumables: boolean): void {
    this.mutate((prev) => ({ ...prev, autoConsumables }));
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

  patchTarget(patch: Partial<Omit<EnemyTargetConfig, "conditions">> & { conditions?: Partial<SceneConditions> }): void {
    this.mutate((prev) => ({
      ...prev,
      target: {
        ...prev.target, ...patch,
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

  updateSlot(slotIndex: number, patch: Partial<SlotUserInput>, switchToCustomProgression = false): void {
    if (slotIndex < 0 || slotIndex >= 4) return;
    this.mutate((prev) => {
      const baseSquad = switchToCustomProgression
        ? applyProgressionSourceToSquad(prev.squad, prev.progressionSource, rosterStore.roster)
        : prev.squad;
      const nextSquad = baseSquad.map((s, idx) =>
        idx === slotIndex ? { ...s, ...patch } : s,
      ) as [SlotUserInput, SlotUserInput, SlotUserInput, SlotUserInput];
      return {
        ...prev,
        ...(switchToCustomProgression ? { progressionSource: "custom" as const } : {}),
        squad: nextSquad,
      };
    });
  }

  applyPrebattlePotionToSquad(prebattlePotionId: string | null): void {
    const prebattlePotionLocked = prebattlePotionId !== null || this.state.autoConsumables;
    if (this.state.squad.every((slot) =>
      slot.prebattlePotionId === prebattlePotionId && slot.prebattlePotionLocked === prebattlePotionLocked,
    )) return;
    this.mutate((prev) => ({
      ...prev,
      squad: prev.squad.map((slot) => ({
        ...slot,
        prebattlePotionId,
        prebattlePotionLocked,
      })) as CombatPlannerState["squad"],
    }));
  }

  setSlotTacticalItem(slotIndex: number, tacticalItemId: string | null, tacticalItemLocked: boolean): void {
    this.updateSlot(slotIndex, { tacticalItemId, tacticalItemLocked });
  }

  setSlotPrebattlePotion(slotIndex: number, prebattlePotionId: string | null, prebattlePotionLocked: boolean): void {
    this.updateSlot(slotIndex, { prebattlePotionId, prebattlePotionLocked });
  }

  clearAllConsumables(): void {
    if (this.state.squad.every((slot) =>
      !slot.tacticalItemId && !slot.prebattlePotionId && !slot.tacticalItemLocked && !slot.prebattlePotionLocked,
    )) return;
    this.mutate((prev) => ({
      ...prev,
      squad: prev.squad.map((slot) => ({
        ...slot,
        tacticalItemId: null,
        tacticalItemLocked: false,
        prebattlePotionId: null,
        prebattlePotionLocked: false,
      })) as CombatPlannerState["squad"],
    }));
  }

  replaceSlotOperator(slotIndex: number, operatorId: OperatorId): void {
    if (slotIndex < 0 || slotIndex >= 4) return;
    this.mutate((prev) => {
      const existingIdx = prev.squad.findIndex((s) => s.operatorId === operatorId);
      const nextSquad = [...prev.squad] as [
        SlotUserInput,
        SlotUserInput,
        SlotUserInput,
        SlotUserInput,
      ];
      if (existingIdx !== -1 && existingIdx !== slotIndex) {
        const tmp = nextSquad[slotIndex];
        nextSquad[slotIndex] = nextSquad[existingIdx];
        nextSquad[existingIdx] = tmp;
      } else {
        const roleIntent = prev.squad[slotIndex].roleIntent;
        nextSquad[slotIndex] = createSlotUserInput(operatorId, {
          rosterEntry:
            prev.progressionSource === "roster"
              ? rosterStore.roster[operatorId]
              : undefined,
          roleIntent,
        });
      }
      return { ...prev, presetId: "custom", squad: nextSquad, customProgram: null };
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
    this.mutate((prev) => {
      const nextSquad = [...prev.squad] as [
        SlotUserInput,
        SlotUserInput,
        SlotUserInput,
        SlotUserInput,
      ];
      const tmp = nextSquad[fromIndex];
      nextSquad[fromIndex] = nextSquad[toIndex];
      nextSquad[toIndex] = tmp;
      return { ...prev, squad: nextSquad };
    });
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
        suitOverride: suitId,
        equipOverrides: [pieces[0], pieces[1], pieces[2], pieces[3]],
      });
      return;
    }
    this.updateSlot(slotIndex, {
      suitOverride: suitId,
      equipOverrides: [null, null, null, null],
    });
  }

  setSlotEquipOverride(slotIndex: number, equipSlot: 0 | 1 | 2 | 3, equipId: string | null): void {
    if (slotIndex < 0 || slotIndex >= 4) return;
    const prev = this.persisted.current.squad[slotIndex];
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

  clearSlotOverrides(slotIndex: number): void {
    if (slotIndex < 0 || slotIndex >= 4) return;
    this.mutate((prev) => {
      const nextSquad = prev.squad.map((s, idx) =>
        idx === slotIndex ? clearAllSlotOverrides(s) : s,
      ) as [SlotUserInput, SlotUserInput, SlotUserInput, SlotUserInput];
      return { ...prev, squad: nextSquad };
    });
  }

  clearPinnedMainControl(): void {
    this.setPinnedMainControl(null);
  }

  clearRoleIntents(): void {
    this.mutate((prev) => ({
      ...prev,
      squad: prev.squad.map((slot) => ({ ...slot, roleIntent: "auto" })) as CombatPlannerState["squad"],
    }));
  }

  clearWeaponOverrides(): void {
    this.mutate((prev) => ({
      ...prev,
      squad: prev.squad.map((slot) => ({ ...slot, weaponOverride: null })) as CombatPlannerState["squad"],
    }));
  }

  clearEquipOverrides(): void {
    this.mutate((prev) => ({
      ...prev,
      squad: prev.squad.map((slot) => ({
        ...slot, suitOverride: null, equipOverrides: [null, null, null, null],
      })) as CombatPlannerState["squad"],
    }));
  }

  clearConsumableLocks(): void {
    if (!this.state.autoConsumables) {
      this.clearAllConsumables();
      return;
    }
    this.mutate((prev) => ({
      ...prev,
      squad: prev.squad.map((slot) => ({
        ...slot, tacticalItemLocked: false, prebattlePotionLocked: false,
      })) as CombatPlannerState["squad"],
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
    this.mutate((prev) => {
      const nextSquad = prev.squad.map((slot, idx) =>
        lockResolvedIntoUserInput(slot, resolved[idx], prev.autoConsumables),
      ) as [SlotUserInput, SlotUserInput, SlotUserInput, SlotUserInput];
      return { ...prev, squad: nextSquad };
    });
    toast.success(CONSTRAINT_LABELS.loadoutLocked);
  }

  // --- Custom Program Editing ---

  private ensureEditableProgram(): ProgramInstruction[] {
    const cur = this.persisted.current.customProgram;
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

  insertInstruction(opts: {
    operatorId: OperatorId;
    action: InstructionActionKind;
    formId?: string;
    cue?: CueConditionKind;
    cueValue?: number;
    holdKind?: HoldKind;
    holdMs?: number;
    afterProgramIndex: number | null;
  }): number {
    const base = this.ensureEditableProgram();
    const res = insertProgramInstruction(base, this.resolvedSquad, {
      ...opts,
      scenario: this.persisted.current.scenario,
    });
    this.setCustomProgram(res.program);
    return res.nextSelectedIndex;
  }

  dropInstruction(
    payload: CombatStepDragPayload,
    target: CueDropTarget,
  ): number | null {
    const base = this.ensureEditableProgram();
    const res = applyCueTrackDrop(
      base,
      this.resolvedSquad,
      this.mainControlOperatorId,
      payload,
      target,
    );
    if (!res) return null;
    this.setCustomProgram(res.program);
    return res.nextSelectedIndex;
  }

  patchInstruction(programIndex: number, patch: Partial<ProgramInstruction>): void {
    const base = this.ensureEditableProgram();
    const next = patchProgramInstruction(base, this.resolvedSquad, programIndex, patch);
    if (next) this.setCustomProgram(next);
  }

  moveInstruction(programIndex: number, delta: -1 | 1): number | null {
    const base = this.ensureEditableProgram();
    const res = moveProgramInstruction(base, programIndex, delta);
    if (!res) return null;
    this.setCustomProgram(res.program);
    return res.nextSelectedIndex;
  }

  duplicateInstruction(programIndex: number): number | null {
    const base = this.ensureEditableProgram();
    const res = duplicateProgramInstruction(base, programIndex);
    if (!res) return null;
    this.setCustomProgram(res.program);
    return res.nextSelectedIndex;
  }

  deleteInstruction(programIndex: number, prevSelected: number | null): number | null {
    const base = this.ensureEditableProgram();
    const res = deleteProgramInstruction(base, programIndex, prevSelected);
    if (!res) return prevSelected;
    this.setCustomProgram(res.program);
    return res.nextSelectedIndex;
  }

  /** Helper for applying a weapon directly from WeaponSpreadsheetSheet */
  applyTableWeapon(slotIndex: number, weaponId: string, weaponRanks?: [number, number, number]): void {
    const w = getCombatCatalog().weapons[weaponId];
    if (!w) return;
    this.updateSlot(
      slotIndex,
      {
        weaponOverride: weaponId,
        ...(weaponRanks ? { weaponRanks } : {}),
      },
      Boolean(weaponRanks),
    );
    toast.success(`已为 ${OPERATOR_META[this.workingSquad[slotIndex].operatorId].name} 锁定武器「${w.name}」`);
  }

  /** Helper for applying a 4-piece gear set directly from Charge / Suit sheets */
  applyTableEquips(slotIndex: number, equipIds: [string, string, string, string], label: string): void {
    this.updateSlot(slotIndex, {
      suitOverride: null,
      equipOverrides: [...equipIds],
    });
    toast.success(`已为 ${OPERATOR_META[this.workingSquad[slotIndex].operatorId].name} 锁定装备「${label}」`);
  }

  /** Helper for applying potential/refine directly from PotentialLadderSheet */
  applyTablePotential(
    slotIndex: number,
    potential: 0 | 1 | 2 | 3 | 4 | 5,
    weaponRanks: [number, number, number],
  ): void {
    this.updateSlot(slotIndex, { potential, weaponRanks }, true);
    toast.success(`已切换 ${OPERATOR_META[this.workingSquad[slotIndex].operatorId].name} 练度为 ${potential}潜`);
  }

  handleWasmHotReload(version: number): void {
    if (!browser) return;
    const hadComputation =
      this.lastSolve !== null ||
      this.customReplay !== null ||
      this.panelsResponse !== null ||
      this.isSolving ||
      this.isReplaying;
    const hadTables = this.tablesResponse !== null || this.isComputingTables;
    const focusSlot = this.tablesFocusSlot;

    // Advance dispatch counters before tearing down the old worker so cancelled in-flight RPCs
    // ignore the close error instead of flashing stale failure toasts.
    this.solveDispatchSeq += 1;
    this.panelsDispatchSeq += 1;
    this.replayDispatchSeq += 1;
    this.tablesDispatchSeq += 1;
    this.lastTablesKey = "";
    if (this.customOptimizedGear !== null || this.isOptimizingCustomGear) {
      this.customGearRevision += 1;
      this.customOptimizedGear = null;
      this.isOptimizingCustomGear = false;
    }
    this.isSolving = false;
    this.isReplaying = false;
    this.isComputingTables = false;

    invalidateCombatWorkerForWasm(version);

    if (!hadComputation || !isCombatCatalogLoaded()) return;

    toast.info("WASM 已热更新，正在重算", { id: "wasm-hmr", duration: 1800 });
    void (async () => {
      await this.syncCompute();
      if (hadTables && this.activeSolution?.program.length) {
        await this.loadTablesForSlot(focusSlot, true);
      }
    })();
  }

  dispose(): void {
    this.disposeHistoryRoot?.();
    this.disposeHistoryRoot = null;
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
