import { browser } from "$app/env";
import { clampInt } from "#lib/utils/math";
import { snapshotClone } from "#lib/utils/snapshot.svelte";
import { PersistedState, StateHistory } from "runed";
import { toast } from "svelte-sonner";
import { createSafeLocalStorageWindow } from "#lib/domains/archive";
import {
  OPERATOR_META,
  resolveOperatorId,
  type OperatorId,
} from "#lib/domains/operators/operators.gen";
import type {
  CombatReplayResponse,
  CombatSolveResponse,
  CombatTablesRequest,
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
  countAutoConsumableSlots,
  createSlotUserInput,
  lockResolvedIntoUserInput,
  pickRecommendedEquipSetForSuit,
  resolveSquadLoadout,
  resolveValidRosterWeaponId,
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
  countActiveSceneConditions,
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
  private readonly storage = createSafeLocalStorageWindow({
    onStorageUnavailable: () => {
      if (typeof window !== "undefined") {
        toast.warning("本地存储不可用，连携排轴配置已切换为仅内存模式（刷新后不保留）", {
          id: "efkit-storage-unavailable",
        });
      }
    },
  });

  private readonly persisted = new PersistedState<CombatPlannerState>(
    "efkit:combat",
    createDefaultCombatState(),
    {
      window: this.storage.window,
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
  private wasmGeneration = $state(0);
  private lastSolve = $state<{
    wasmGeneration: number;
    signature: string;
    response: CombatSolveResponse;
  } | null>(null);
  readonly solveResponse = $derived.by(() => {
    if (!this.lastSolve || this.lastSolve.wasmGeneration !== this.wasmGeneration) return null;
    const state = this.persisted.current;
    const signature = solveContextSignature(state, buildCombatSolveRequest(state, rosterStore.roster));
    return this.lastSolve.signature === signature ? this.lastSolve.response : null;
  });
  panelsResponse = $state<ComputePanelsResponse | null>(null);
  customReplay = $state<CombatReplayResponse | null>(null);
  private customReplayProgramKey = $state<string | null>(null);
  tablesResponse = $state<CombatTablesResponse | null>(null);
  private tablesResponseKey = $state("");
  tablesFocusSlot = $state(0);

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
  private tablesDispatchSeq = 0;
  private lastTablesKey = "";
  private tablesInFlight: { key: string; promise: Promise<CombatTablesResponse | null> } | null = null;
  private lastObservedStateSignature = "";

  constructor() {
    if (!browser) return;
    this.disposeHistoryRoot = $effect.root(() => {
      this.history = new StateHistory<CombatPlannerState>(
        () => snapshotClone(this.persisted.current),
        (restored) => this.replaceState(restored),
        { capacity: 40 },
      );
      let initializedSync = false;
      $effect(() => {
        const sig = this.stateSignature;
        if (!initializedSync) {
          initializedSync = true;
          this.lastObservedStateSignature = sig;
          return;
        }
        if (sig !== this.lastObservedStateSignature) {
          this.lastObservedStateSignature = sig;
          this.invalidateForExternalSync();
        }
      });
    });
  }

  private computeStateSignature(state: CombatPlannerState): string {
    const rosterSlice =
      state.progressionSource === "roster"
        ? state.squad.map((slot) => {
            const entry = rosterStore.roster[slot.operatorId];
            return entry?.owned
              ? [
                  entry.elite,
                  entry.level,
                  entry.skills,
                  entry.weaponId,
                  entry.weaponLevel,
                  resolveValidRosterWeaponId(slot.operatorId, entry),
                ]
              : null;
          })
        : null;
    return JSON.stringify([state, rosterSlice]);
  }

  readonly stateSignature = $derived.by(() => this.computeStateSignature(this.persisted.current));

  get state(): CombatPlannerState {
    return this.persisted.current;
  }

  get isMemoryFallback(): boolean {
    return this.storage.state.memoryFallback;
  }

  get lastPersistError(): unknown {
    return this.storage.state.lastWriteError;
  }

  clearLastPersistError(): void {
    this.storage.state.clearLastWriteError();
  }

  get canUndo(): boolean {
    return this.history?.canUndo ?? false;
  }

  get canRedo(): boolean {
    return this.history?.canRedo ?? false;
  }

  readonly isCustom = $derived(this.persisted.current.customProgram !== null);
  readonly isEmptyDraft = $derived(this.persisted.current.customProgram?.length === 0);

  private readonly currentCustomProgramKey = $derived(
    this.persisted.current.customProgram
      ? JSON.stringify(this.persisted.current.customProgram)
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
        return this.activeCustomOptimizedGear?.loadout ?? this.activeAutoSolution?.squadLoadout ?? null;
      }
      return this.activeAutoSolution?.squadLoadout ?? null;
    },
  );

  readonly resolvedSquad = $derived.by(
    (): [ResolvedSlotLoadout, ResolvedSlotLoadout, ResolvedSlotLoadout, ResolvedSlotLoadout] => {
      void this.catalogReady;
      const activeRoster =
        this.persisted.current.progressionSource === "roster"
          ? rosterStore.roster
          : undefined;
      return resolveSquadLoadout(this.workingSquad, this.activeSolverLoadout, activeRoster);
    },
  );

  readonly autoConsumableSlotCount = $derived(countAutoConsumableSlots(this.state.squad));
  readonly hasAutoConsumables = $derived(this.autoConsumableSlotCount > 0);

  readonly activeConsumablesBySlot = $derived(this.resolvedSquad.map((slot) => ({
    tacticalItem: getTacticalItemById(slot.tacticalItemId),
    prebattlePotion: getPrebattlePotionById(slot.prebattlePotionId),
    tacticalItemAuto: slot.userInput.tacticalItemAuto,
    prebattlePotionAuto: slot.userInput.prebattlePotionAuto,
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
    const pinned = this.persisted.current.pinnedMainControl;
    if (pinned && this.workingSquad.some((s) => s.operatorId === pinned)) {
      return pinned;
    }
    const customMain = this.activeCustomOptimizedGear?.mainControlOperatorId;
    if (customMain && this.workingSquad.some((s) => s.operatorId === customMain)) {
      return customMain;
    }
    const solOp = resolveOperatorId(this.activeAutoSolution?.mainControlOperatorId ?? this.activeSolution?.mainControlOperatorId);
    if (solOp && this.workingSquad.some((s) => s.operatorId === solOp)) {
      return solOp;
    }
    return this.workingSquad[0].operatorId;
  });

  readonly currentTablesKey = $derived.by(() => {
    void this.catalogReady;
    void this.wasmGeneration;
    const sol = this.activeSolution;
    if (!isCombatCatalogLoaded() || !sol || sol.program.length === 0 || this.isCustomReplayStale) {
      return "";
    }
    const slot = clampInt(this.tablesFocusSlot, 0, 3, 0);
    const req = buildCombatTablesRequest(this.persisted.current, {
      squad: this.resolvedSquad,
      mainControlOperatorId: this.mainControlOperatorId,
      focusSlot: slot,
      program: sol.program,
    });
    return JSON.stringify([this.wasmGeneration, req]);
  });

  readonly activeTablesResponse = $derived.by((): CombatTablesResponse | null => {
    if (!this.tablesResponse || !this.currentTablesKey) return null;
    return this.tablesResponseKey === this.currentTablesKey ? this.tablesResponse : null;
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

  readonly activeConditionCount = $derived(countActiveSceneConditions(this.state.target.conditions));

  readonly revision = $derived(this.inputRevision);

  private invalidateTables(): void {
    this.tablesDispatchSeq += 1;
    this.tablesResponse = null;
    this.tablesResponseKey = "";
    this.lastTablesKey = "";
    this.isComputingTables = false;
    this.tablesInFlight = null;
  }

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
    this.invalidateTables();
    this.inputRevision += 1;
  }

  private bumpInputRevision(invalidateCustomGear: boolean): void {
    this.inputRevision += 1;
    this.replayDispatchSeq += 1;
    this.isReplaying = false;
    this.invalidateTables();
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
    const prev = snapshotClone(this.persisted.current);
    this.setInputState(updater(prev), invalidateCustomGear);
  }

  private setInputState(state: CombatPlannerState, invalidateCustomGear: boolean): void {
    const next = sanitizeCombatState(state, rosterStore.roster);
    if (this.state.squad.some((slot, idx) =>
      slot.tacticalItemId !== next.squad[idx].tacticalItemId ||
      slot.prebattlePotionId !== next.squad[idx].prebattlePotionId ||
      slot.tacticalItemAuto !== next.squad[idx].tacticalItemAuto ||
      slot.prebattlePotionAuto !== next.squad[idx].prebattlePotionAuto,
    )) {
      this.panelsDispatchSeq += 1;
      this.panelsResponse = null;
      this.customReplay = null;
      this.customReplayProgramKey = null;
    }
    this.persisted.current = next;
    this.lastObservedStateSignature = this.computeStateSignature(next);
    this.bumpInputRevision(invalidateCustomGear);
  }

  async ensureLoaded(): Promise<void> {
    await Promise.all([ensureCombatCatalog(), ensureCombatPresets()]);
    if (browser) {
      const cur = snapshotClone(this.persisted.current);
      const hydrated = hydrateCombatStateWithCatalog(cur, rosterStore.roster);
      if (hydrated !== cur) {
        this.persisted.current = hydrated;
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

  /**
   * Dispatches auto-solve ONLY when not in custom program mode and no matching auto-solve exists.
   * In custom program mode, runs lightweight async replay instead of wasting full 3-tier beam search!
   */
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
      return;
    }
    await this.runAutoSolve();
  }

  async runAutoSolve(): Promise<void> {
    if (!browser || !isCombatCatalogLoaded()) return;
    const seq = ++this.solveDispatchSeq;
    const gen = this.wasmGeneration;
    const cur = snapshotClone(this.persisted.current);
    const req = buildCombatSolveRequest(cur, rosterStore.roster);
    const signature = solveContextSignature(cur, req);
    this.isSolving = true;
    this.solveError = null;
    try {
      const outcome = await solveCombatAsync(
        req,
        () => seq !== this.solveDispatchSeq || this.isCustom || gen !== this.wasmGeneration,
      );
      if (!outcome || seq !== this.solveDispatchSeq || this.isCustom || gen !== this.wasmGeneration) {
        return;
      }
      this.lastSolve = { wasmGeneration: gen, signature, response: outcome.response };
      this.solveStats = outcome.stats;
      if (!outcome.response.ok) {
        this.solveError = formatCombatError(outcome.response.error, "战斗排轴求解失败");
      }
      // Keep activeTier valid if the selected tier is absent
      const tiers = outcome.response.tiers;
      if (this.solveResponse && tiers.length > 0 && !tiers.some((t) => t.tier === this.persisted.current.activeTier)) {
        const fallback = tiers.find((t) => t.tier === "standard")?.tier ?? tiers[0].tier;
        const nextState = { ...this.persisted.current, activeTier: fallback };
        this.persisted.current = nextState;
        this.lastObservedStateSignature = this.computeStateSignature(nextState);
      }
    } catch (err) {
      if (seq !== this.solveDispatchSeq || this.isCustom || gen !== this.wasmGeneration) return;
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
    const program = this.persisted.current.customProgram;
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

  /**
   * Optimizes unlocked gear strictly for the current custom program.
   * Stores the optimized loadout, solved main control, and resolved roles ONE-WAY in
   * `customOptimizedGear` without mutating user input state, ensuring subsequent replay matches solved DPS.
   */
  async optimizeGearForCustomProgram(): Promise<void> {
    if (!browser || !isCombatCatalogLoaded()) return;
    const program = this.persisted.current.customProgram;
    if (!program || program.length === 0) return;

    const optSeq = ++this.customOptimizeDispatchSeq;
    const revAtStart = this.customGearRevision;
    const gen = this.wasmGeneration;
    const cur = snapshotClone(this.persisted.current);
    const req = buildCombatSolveRequest(cur, rosterStore.roster, {
      pinCurrentProgram: true,
    });

    this.isOptimizingCustomGear = true;
    try {
      const outcome = await solveCombatAsync(
        req,
        () =>
          optSeq !== this.customOptimizeDispatchSeq ||
          revAtStart !== this.customGearRevision ||
          !this.isCustom ||
          gen !== this.wasmGeneration,
      );
      if (
        !outcome ||
        optSeq !== this.customOptimizeDispatchSeq ||
        revAtStart !== this.customGearRevision ||
        !this.isCustom ||
        gen !== this.wasmGeneration
      ) {
        return;
      }
      const pinned = outcome.response.pinnedSolution;
      if (!outcome.response.ok || !pinned) {
        toast.error(formatCombatError(outcome.response.error, "当前轴自动配装失败"));
        return;
      }
      this.customOptimizedGear = {
        revision: revAtStart,
        loadout: pinned.squadLoadout,
        mainControlOperatorId: resolveOperatorId(pinned.mainControlOperatorId) ?? null,
        resolvedRoles: pinned.resolvedRoles,
      };
      this.invalidateTables();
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

  private buildTablesContext(focusSlot: number): {
    slot: number;
    key: string;
    request: CombatTablesRequest;
  } | null {
    if (!isCombatCatalogLoaded()) return null;
    const sol = this.activeSolution;
    if (!sol || sol.program.length === 0 || this.isCustomReplayStale) return null;
    const slot = clampInt(focusSlot, 0, 3, 0);
    const cur = snapshotClone(this.persisted.current);
    const resolved = snapshotClone(this.resolvedSquad);
    const request = buildCombatTablesRequest(cur, {
      squad: resolved,
      mainControlOperatorId: this.mainControlOperatorId,
      focusSlot: slot,
      program: snapshotClone(sol.program),
    });
    const key = JSON.stringify([this.wasmGeneration, request]);
    return { slot, key, request };
  }

  /**
   * Computes theorycraft tables asynchronously inside the combat Worker (never blocks main thread!).
   * Binds validity to the full serialized request key and avoids auto-retrying identical failed keys.
   */
  async loadTablesForSlot(
    focusSlot: number,
    force = false,
  ): Promise<CombatTablesResponse | null> {
    if (!browser || !isCombatCatalogLoaded()) return null;
    const ctx = this.buildTablesContext(focusSlot);
    if (!ctx) {
      this.tablesResponse = null;
      this.tablesResponseKey = "";
      return null;
    }
    this.tablesFocusSlot = ctx.slot;
    if (!force && ctx.key === this.lastTablesKey && this.tablesResponseKey === ctx.key) {
      return this.tablesResponse;
    }
    if (!force && this.tablesInFlight && this.tablesInFlight.key === ctx.key) {
      return await this.tablesInFlight.promise;
    }
    const seq = ++this.tablesDispatchSeq;
    this.isComputingTables = true;
    const promise = (async (): Promise<CombatTablesResponse | null> => {
      try {
        const res = await computeCombatTablesAsync(ctx.request);
        if (seq !== this.tablesDispatchSeq) return null;
        this.tablesResponse = res;
        this.tablesResponseKey = ctx.key;
        this.lastTablesKey = ctx.key;
        return res;
      } catch (err) {
        if (seq !== this.tablesDispatchSeq) return null;
        console.error("Failed to compute combat tables:", err);
        const failRes: CombatTablesResponse = {
          ok: false,
          error: {
            code: "invalid_input",
            detail: err instanceof Error ? err.message : "计算拉表异常",
          },
          focusOperatorId: ctx.request.squad[ctx.slot]?.operatorId ?? "",
          requiredChargeEff: 0,
          chargeRows: [],
          weaponRows: [],
          suitRows: [],
          potentialRows: [],
        };
        this.tablesResponse = failRes;
        this.tablesResponseKey = ctx.key;
        this.lastTablesKey = ctx.key;
        return failRes;
      } finally {
        if (seq === this.tablesDispatchSeq) {
          this.isComputingTables = false;
        }
        if (this.tablesInFlight?.key === ctx.key) {
          this.tablesInFlight = null;
        }
      }
    })();
    this.tablesInFlight = { key: ctx.key, promise };
    return await promise;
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
          { materializeRosterWeapon: true },
        );
        return { ...prev, progressionSource: "custom", squad: materialized };
      }
      return { ...prev, progressionSource: source };
    });
  }

  setGearScope(gearScope: GearScope): void {
    if (gearScope === this.persisted.current.gearScope) return;
    const hasSolverLoadout = this.activeSolverLoadout !== null;
    const resolved = snapshotClone(this.resolvedSquad);
    this.mutate((prev) => {
      if (gearScope === "locked_only" && prev.gearScope !== "locked_only" && hasSolverLoadout) {
        const nextSquad = prev.squad.map((slot, idx) => ({
          ...slot,
          weaponOverride: slot.weaponOverride ?? (resolved[idx].weaponId || null),
          equipOverrides: [0, 1, 2, 3].map(
            (i) => slot.equipOverrides[i] ?? (resolved[idx].equipIds[i] || null),
          ) as [string | null, string | null, string | null, string | null],
        })) as CombatPlannerState["squad"];
        return { ...prev, gearScope, squad: nextSquad };
      }
      if (
        gearScope === "keep_weapons" &&
        prev.gearScope === "weapons_and_equips" &&
        hasSolverLoadout
      ) {
        const nextSquad = prev.squad.map((slot, idx) => ({
          ...slot,
          weaponOverride: slot.weaponOverride ?? (resolved[idx].weaponId || null),
        })) as CombatPlannerState["squad"];
        return { ...prev, gearScope, squad: nextSquad };
      }
      return { ...prev, gearScope };
    });
  }

  setSquadAutoConsumablesScope(
    mode: "all" | "tactical" | "potion" | "off",
    tacticalEligible?: readonly boolean[],
  ): void {
    this.mutate((prev) => ({
      ...prev,
      squad: prev.squad.map((slot, idx) => {
        const allowTactical = tacticalEligible ? tacticalEligible[idx] !== false : true;
        if (mode === "off") {
          return { ...slot, tacticalItemAuto: false, prebattlePotionAuto: false };
        }
        if (mode === "all") {
          return {
            ...slot,
            tacticalItemAuto: allowTactical && slot.tacticalItemId === null ? true : slot.tacticalItemAuto,
            prebattlePotionAuto: slot.prebattlePotionId === null ? true : slot.prebattlePotionAuto,
          };
        }
        if (mode === "tactical") {
          return {
            ...slot,
            tacticalItemAuto: allowTactical && slot.tacticalItemId === null ? true : slot.tacticalItemAuto,
            prebattlePotionAuto: false,
          };
        }
        return {
          ...slot,
          tacticalItemAuto: false,
          prebattlePotionAuto: slot.prebattlePotionId === null ? true : slot.prebattlePotionAuto,
        };
      }) as CombatPlannerState["squad"],
    }));
  }

  toggleSquadAutoConsumables(tacticalEligible?: readonly boolean[]): void {
    this.setSquadAutoConsumablesScope(this.hasAutoConsumables ? "off" : "all", tacticalEligible);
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
        ? applyProgressionSourceToSquad(
            prev.squad,
            prev.progressionSource,
            rosterStore.roster,
            { materializeRosterWeapon: true },
          )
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
    if (this.state.squad.every((slot) =>
      slot.prebattlePotionId === prebattlePotionId && !slot.prebattlePotionAuto,
    )) return;
    this.mutate((prev) => ({
      ...prev,
      squad: prev.squad.map((slot) => ({
        ...slot,
        prebattlePotionId,
        prebattlePotionAuto: false,
      })) as CombatPlannerState["squad"],
    }));
  }

  setSlotTacticalItem(slotIndex: number, tacticalItemId: string | null, auto = false): void {
    this.updateSlot(slotIndex, {
      tacticalItemId: auto ? null : tacticalItemId,
      tacticalItemAuto: auto,
    });
  }

  setSlotPrebattlePotion(slotIndex: number, prebattlePotionId: string | null, auto = false): void {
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
    if (this.state.squad.every((slot) => !slot.tacticalItemId && !slot.prebattlePotionId)) return;
    this.mutate((prev) => ({
      ...prev,
      squad: prev.squad.map((slot) => ({
        ...slot,
        tacticalItemId: null,
        prebattlePotionId: null,
      })) as CombatPlannerState["squad"],
    }));
  }

  clearAllConsumables(): void {
    if (this.state.squad.every((slot) =>
      !slot.tacticalItemId && !slot.prebattlePotionId && !slot.tacticalItemAuto && !slot.prebattlePotionAuto,
    )) return;
    this.mutate((prev) => ({
      ...prev,
      squad: prev.squad.map((slot) => ({
        ...slot,
        tacticalItemId: null,
        tacticalItemAuto: false,
        prebattlePotionId: null,
        prebattlePotionAuto: false,
      })) as CombatPlannerState["squad"],
    }));
  }

  replaceSlotOperator(slotIndex: number, operatorId: OperatorId): void {
    if (slotIndex < 0 || slotIndex >= 4) return;
    const existingIdx = this.persisted.current.squad.findIndex((s) => s.operatorId === operatorId);
    if (existingIdx === slotIndex) return;
    if (existingIdx !== -1) {
      this.swapSlots(slotIndex, existingIdx);
      return;
    }
    this.mutate((prev) => {
      const nextSquad = [...prev.squad] as [
        SlotUserInput,
        SlotUserInput,
        SlotUserInput,
        SlotUserInput,
      ];
      const roleIntent = prev.squad[slotIndex].roleIntent;
      nextSquad[slotIndex] = createSlotUserInput(operatorId, {
        rosterEntry:
          prev.progressionSource === "roster"
            ? rosterStore.roster[operatorId]
            : undefined,
        roleIntent,
      });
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
        lockResolvedIntoUserInput(slot, resolved[idx]),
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
  }): number | null {
    if (this.isCustomReplayStale) return null;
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
    if (this.isCustomReplayStale) return null;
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
    if (this.isCustomReplayStale) return;
    const base = this.ensureEditableProgram();
    const next = patchProgramInstruction(base, this.resolvedSquad, programIndex, patch);
    if (next) this.setCustomProgram(next);
  }

  moveInstruction(programIndex: number, delta: -1 | 1): number | null {
    if (this.isCustomReplayStale) return null;
    const base = this.ensureEditableProgram();
    const res = moveProgramInstruction(base, programIndex, delta);
    if (!res) return null;
    this.setCustomProgram(res.program);
    return res.nextSelectedIndex;
  }

  duplicateInstruction(programIndex: number): number | null {
    if (this.isCustomReplayStale) return null;
    const base = this.ensureEditableProgram();
    const res = duplicateProgramInstruction(base, programIndex);
    if (!res) return null;
    this.setCustomProgram(res.program);
    return res.nextSelectedIndex;
  }

  deleteInstruction(programIndex: number, prevSelected: number | null): number | null {
    if (this.isCustomReplayStale) return prevSelected;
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

    // Advance wasmGeneration and dispatch counters before tearing down the old worker so cancelled
    // in-flight RPCs ignore close errors and stale benchmarks are invalidated immediately.
    this.wasmGeneration += 1;
    this.lastSolve = null;
    this.customReplay = null;
    this.customReplayProgramKey = null;
    this.solveDispatchSeq += 1;
    this.customOptimizeDispatchSeq += 1;
    this.panelsDispatchSeq += 1;
    this.replayDispatchSeq += 1;
    this.invalidateTables();
    if (this.customOptimizedGear !== null || this.isOptimizingCustomGear) {
      this.customGearRevision += 1;
      this.customOptimizedGear = null;
      this.isOptimizingCustomGear = false;
    }
    this.isSolving = false;
    this.isReplaying = false;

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
