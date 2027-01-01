import { browser } from "$app/env";
import { toast } from "svelte-sonner";
import type {
  CombatReplayResponse,
  CombatTablesResponse,
  ComputePanelsResponse,
  CueInstructionReport,
  DerivedMovePolicyMode,
  GearScope,
  OperatorPaletteReport,
  OperatorPanelReport,
  ProgramInstruction,
  ScenarioMode,
  SearchProgress,
  SlotCapabilityReport,
  SlotChargeReport,
  SlotGearChoice,
  SolveResponse,
  SquadRecommendation,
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
  getEnemyHpCurveAsync,
  invalidateCombatWorkerForWasm,
  replayCombatAsync,
  solveQueryAsync,
  startSolveSession,
  warmCombatWorker,
  type SolveSessionHandle,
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
import type { ProgressionProfile } from "#lib/domains/combat/progression";
import {
  buildFixedSquadQuery,
} from "#lib/domains/combat/query";
import {
  buildSlot0RecommendationFromSolve,
  buildSquadUserInputsFromRecommendation,
  extractPrimaryRecommendation,
  type Slot0Recommendation,
} from "#lib/domains/combat/results";
import {
  applyAutoConsumablesScope,
  applyPrebattlePotionToAllSlots,
  applyProgressionSourceToSquad,
  applySavedSquadSnapshot,
  areTierSolutionsIdentical,
  buildCombatReplayRequest,
  buildCombatSolveQuery,
  clearAllConsumablesInState,
  clearManualConsumablesInState,
  countActiveSceneConditions,
  countSquadRosterDiffs,
  createDefaultCombatState,
  createSavedSquadSnapshot,
  getTierAvailability,
  haveConsumablesChanged,
  hydrateCombatStateWithCatalog,
  MAX_SAVED_SQUADS,
  needsFullSolveForTargetChange,
  resetCombatOverridesToAuto,
  resolveEffectiveRosterWeaponId,
  resolveTargetForEnemy,
  sanitizeCombatState,
  sanitizePinnedComboPriority,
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
  CombatPlannedGoalMap,
  CombatPlannerState,
  EnemyTargetConfig,
  GearOverrideSource,
  ProgressionSource,
  ResolvedSlotLoadout,
  RosterStage,
  SceneConditions,
  SlotUserInput,
  WeaponPoolMode,
} from "#lib/domains/combat/types";
import {
  getEssenceCatalog,
  hasEssenceWeapon,
  isEssenceCatalogLoaded,
} from "#lib/domains/essence/catalog";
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
import {
  DERIVED_POLICY_MODE_LABELS,
  ELEM_LABELS,
  formatCombatError,
  GEAR_SCOPE_LABELS,
  PROGRESSION_SOURCE_LABELS,
  ROSTER_STAGE_LABELS,
  SCENARIO_LABELS,
  TIER_LABELS,
  WEAPON_POOL_LABELS,
} from "#lib/i18n/combat-core";
import {
  createReversibleSlice,
  type TransactionMeta,
  type TxId,
  type WriteReason,
} from "#lib/utils/history.svelte";
import { clampInt, mapTuple4 } from "#lib/utils/math";
import { snapshotClone } from "#lib/utils/snapshot.svelte";
import { registerWasmHotReload } from "#lib/wasm-hmr";
import { CombatTablesController } from "./combat-tables.svelte";
import { essenceStore } from "./essence.svelte";
import { appHistory, toastWithUndo } from "./history.svelte";
import { plannerStore } from "./planner.svelte";
import { rosterStore } from "./roster.svelte";

export type { CustomProgramEdit };

const AUTO_CONSUMABLES_SCOPE_LABELS: Record<AutoConsumablesScopeMode, string> = {
  all: "开启全队自动配药",
  tactical: "开启全队战术物品自动推荐",
  potion: "开启全队战前料理自动推荐",
  off: "关闭全队自动配药",
};

const EXTRA_STAT_KEYS = new Set<keyof SlotUserInput>([
  "extraAtkPct",
  "extraElemDmg",
  "extraCritRate",
  "extraCritDmg",
  "extraUltCharge",
  "extraArtsIntensity",
]);

function describeTargetPatchMeta(
  prevTarget: EnemyTargetConfig,
  patch: Partial<Omit<EnemyTargetConfig, "conditions">> & {
    conditions?: Partial<SceneConditions>;
  },
): TransactionMeta {
  const keys = Object.keys(patch).filter(
    (k) => patch[k as keyof typeof patch] !== undefined,
  );
  if (keys.length === 1) {
    const key = keys[0];
    if (key === "level") {
      return { label: "调整目标等级", mergeKey: "combat:target:level" };
    }
    if (key === "def") {
      return { label: "调整目标防御", mergeKey: "combat:target:def" };
    }
    if (key === "poise") {
      return { label: "调整目标失衡值", mergeKey: "combat:target:poise" };
    }
    if (key === "targetCount") {
      return { label: `调整目标数量（${patch.targetCount}）` };
    }
    if (key === "res" && patch.res) {
      const changedElems = (
        Object.keys(patch.res) as Array<keyof EnemyTargetConfig["res"]>
      ).filter((el) => patch.res![el] !== prevTarget.res[el]);
      if (changedElems.length === 1) {
        const el = changedElems[0]!;
        return {
          label: `调整${ELEM_LABELS[el]}抗性`,
          mergeKey: `combat:target:res:${el}`,
        };
      }
      return { label: "调整目标抗性" };
    }
    if (key === "conditions" && patch.conditions) {
      const condKeys = Object.keys(patch.conditions).filter(
        (k) => patch.conditions![k as keyof SceneConditions] !== undefined,
      );
      if (condKeys.length === 1 && condKeys[0] === "pickupFootworkMs") {
        return {
          label: "调整走位拾取耗时",
          mergeKey: "combat:target:pickupFootworkMs",
        };
      }
      return { label: "调整场景条件" };
    }
  }
  if (keys.includes("res") && keys.includes("def") && keys.includes("poise")) {
    return { label: "恢复目标原生抗性" };
  }
  return { label: "调整靶场目标参数" };
}

function describeSlotPatchMeta(
  slotIndex: number,
  opName: string,
  patch: Partial<SlotUserInput>,
): TransactionMeta {
  const keys = (Object.keys(patch) as Array<keyof SlotUserInput>).filter(
    (k) => patch[k] !== undefined,
  );
  if (keys.length === 1) {
    const key = keys[0]!;
    if (EXTRA_STAT_KEYS.has(key)) {
      return {
        label: `调整${opName}额外面板`,
        mergeKey: `combat:slot:${slotIndex}:${key}`,
      };
    }
    if (key === "weaponLevel") {
      return {
        label: `调整${opName}武器等级`,
        mergeKey: `combat:slot:${slotIndex}:weaponLevel`,
      };
    }
    if (key === "weaponRanks") {
      return {
        label: `调整${opName}武器词条`,
        mergeKey: `combat:slot:${slotIndex}:weaponRanks`,
      };
    }
    if (key === "skillLevels") {
      return {
        label: `调整${opName}技能等级`,
        mergeKey: `combat:slot:${slotIndex}:skillLevels`,
      };
    }
    if (key === "level") {
      return {
        label: `调整${opName}等级`,
        mergeKey: `combat:slot:${slotIndex}:level`,
      };
    }
    if (key === "potential") {
      return { label: `调整${opName}潜能` };
    }
    if (key === "equipForge") {
      return { label: `调整${opName}装备精锻` };
    }
    if (key === "weaponOverride") {
      return {
        label: patch.weaponOverride ? `指定${opName}武器` : `解锁${opName}武器`,
      };
    }
  }
  if (keys.length > 0 && keys.every((k) => EXTRA_STAT_KEYS.has(k))) {
    return { label: `调整${opName}额外面板` };
  }
  if (
    keys.includes("level") &&
    keys.every((k) => k === "level" || k === "elite" || k === "skillLevels")
  ) {
    return {
      label: `调整${opName}等级`,
      mergeKey: `combat:slot:${slotIndex}:level`,
    };
  }
  if (
    keys.length > 0 &&
    keys.every((k) => k === "suitOverride" || k === "equipOverrides")
  ) {
    return { label: `调整${opName}金装` };
  }
  return { label: `调整${opName}配置` };
}

function describeCustomProgramEditMeta(edit: CustomProgramEdit): TransactionMeta {
  switch (edit.type) {
    case "insert":
      return { label: "插入排轴步骤" };
    case "drop":
      return {
        label: edit.payload.mode === "new" ? "拖入排轴步骤" : "调整排轴步骤顺序",
      };
    case "move":
      return { label: "调整排轴步骤顺序" };
    case "duplicate":
      return { label: "复制排轴步骤" };
    case "delete":
      return { label: "删除排轴步骤" };
    case "patch": {
      const keys = Object.keys(edit.patch).filter(
        (k) => edit.patch[k as keyof ProgramInstruction] !== undefined,
      );
      if (keys.length === 1 && keys[0] === "holdMs") {
        return {
          label: "调整步骤等待时长",
          mergeKey: `combat:step:${edit.programIndex}:holdMs`,
        };
      }
      if (keys.length === 1 && keys[0] === "cueValue") {
        return {
          label: "调整步骤施放条件",
          mergeKey: `combat:step:${edit.programIndex}:cueValue`,
        };
      }
      return { label: "调整排轴步骤参数" };
    }
  }
}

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
  readonly capabilityReport: SlotCapabilityReport | undefined;
  readonly chargeReport: SlotChargeReport | undefined;
  readonly consumables: CombatSlotConsumablesView;
  readonly isMainControl: boolean;
  readonly isMainPinned: boolean;
}

export interface CombatSquadRosterGaps {
  readonly unownedOperators: readonly { slotIndex: number; operatorId: OperatorId }[];
  readonly unownedWeapons: readonly { slotIndex: number; operatorId: OperatorId; weaponId: string }[];
  readonly sharedWeaponPeers: Readonly<Record<number, readonly OperatorId[]>>;
  readonly emptyPoolFallbackSlots: readonly number[];
  readonly essenceQueueableWeapons: readonly string[];
  readonly unplannedMembers: readonly { operatorId: OperatorId; weaponId: string }[];
}

function squadOrderKey(squad: readonly Pick<SlotUserInput, "operatorId">[]): string {
  return squad.map((s) => s.operatorId).join(",");
}

function isTargetLevelOnlyChange(
  prev: CombatPlannerState,
  next: CombatPlannerState,
): boolean {
  if (prev.target.level === next.target.level) return false;
  const normalizedPrev = { ...prev, target: { ...prev.target, level: 0 } };
  const normalizedNext = { ...next, target: { ...next.target, level: 0 } };
  return JSON.stringify(normalizedPrev) === JSON.stringify(normalizedNext);
}

class CombatStore {
  private readonly tables = new CombatTablesController();
  private slot0SessionHandle: SolveSessionHandle | null = null;
  private slot0OptSeq = 0;

  // Async WASM worker outputs (strictly one-way: NEVER written back to persisted state!)
  catalogReady = $state(false);
  isSolving = $state(false);
  isProbingSlot0State = $state(false);
  solveProgress = $state<SearchProgress | null>(null);
  isOptimizingCustomGear = $state(false);
  isReplaying = $state(false);
  solveError = $state<string | null>(null);
  private wasmGeneration = $state(0);
  private enemyHpCurves = $state<Record<string, number[]>>({});
  private lastSolve = $state<{
    wasmGeneration: number;
    signature: string;
    squadKey: string;
    nonTargetSignature: string;
    target: EnemyTargetConfig;
    response: SolveResponse;
  } | null>(null);
  private slot0Cached = $state<{
    wasmGeneration: number;
    sourceSignature: string;
    recommendation: Slot0Recommendation;
  } | null>(null);

  panelsResponse = $state<ComputePanelsResponse | null>(null);
  customReplay = $state<CombatReplayResponse | null>(null);
  private customReplayProgramKey = $state<string | null>(null);

  /**
   * Stores one-way optimized gear (along with solved main control & slot capabilities) for custom
   * programs WITHOUT mutating user input state.
   */
  private customOptimizedGear = $state<{
    revision: number;
    solveSignature: string;
    loadout: SlotGearChoice[];
    mainControlOperatorId: OperatorId | null;
    slotCapabilities: SlotCapabilityReport[];
  } | null>(null);

  private inputRevision = $state(0);
  private customGearRevision = $state(0);
  private solveDispatchSeq = 0;
  private customOptimizeDispatchSeq = 0;
  private panelsDispatchSeq = 0;
  private replayDispatchSeq = 0;

  private readonly slice = createReversibleSlice<CombatPlannerState>(appHistory, {
    key: "efkit:combat",
    label: "战斗排轴配置",
    defaultLabel: "修改战斗排轴",
    initial: createDefaultCombatState(),
    fallback: () =>
      createDefaultCombatState(rosterStore.toCombatRoster(essenceStore.graduatedWeaponIds), {
        defaultToRoster: rosterStore.hasPersonalData,
      }),
    sanitize: (raw) =>
      sanitizeCombatState(raw, rosterStore.toCombatRoster(essenceStore.graduatedWeaponIds)),
    onAfterWrite: (next, prev, reason) => this.handleSliceWrite(next, prev, reason),
  });

  readonly combatRoster = $derived(
    rosterStore.toCombatRoster(essenceStore.graduatedWeaponIds),
  );

  readonly combatWeapons = $derived(rosterStore.toCombatWeapons());

  readonly plannedGoalsOverlay = $derived.by((): CombatPlannedGoalMap => {
    const out: Partial<Record<OperatorId, CombatPlannedGoalMap[OperatorId]>> = {};
    for (const [opId, goal] of plannerStore.plannedGoalsByOperator) {
      out[opId] = {
        elite: goal.targetElite,
        level: goal.targetLevel,
        skills: goal.targetSkills,
        includeWeapon: goal.includeWeapon,
        weaponId: goal.weaponId || undefined,
        weaponLevel: goal.targetWeaponLevel,
      };
    }
    return out;
  });

  readonly hasPlannedSquadMember = $derived(
    this.slice.current.squad.some((slot) =>
      plannerStore.plannedGoalsByOperator.has(slot.operatorId),
    ),
  );

  private readonly currentSquadKey = $derived(squadOrderKey(this.slice.current.squad));

  private readonly currentSolveSignature = $derived.by(() => {
    void this.catalogReady;
    if (!isCombatCatalogLoaded()) return "";
    const state = this.slice.current;
    return solveContextSignature(
      state,
      buildCombatSolveQuery(state, this.combatRoster, {
        weapons: this.combatWeapons,
        plannedGoals: this.plannedGoalsOverlay,
      }),
    );
  });

  private computeNonTargetSignature(state: CombatPlannerState): string {
    const query = buildCombatSolveQuery(state, this.combatRoster, {
      weapons: this.combatWeapons,
      plannedGoals: this.plannedGoalsOverlay,
    });
    const team0 = query.teams[0];
    return JSON.stringify([
      state.progressionSource,
      state.rosterStage,
      state.weaponPoolMode,
      state.weaponCopyStrict,
      state.timedSeconds,
      state.hotBurstSeconds,
      {
        ...query,
        teams: team0
          ? [
              {
                ...team0,
                target: {
                  targetCount: team0.target.targetCount,
                  conditions: team0.target.conditions,
                },
              },
            ]
          : [],
      },
    ]);
  }

  /**
   * Strict solve response matching the exact current signature & wasmGeneration.
   * Used by Slot0 probing, theorycraft tables, and loadout locking.
   */
  readonly freshSolveResponse = $derived.by(() => {
    if (!this.lastSolve || this.lastSolve.wasmGeneration !== this.wasmGeneration) return null;
    return this.lastSolve.signature === this.currentSolveSignature ? this.lastSolve.response : null;
  });

  /**
   * Stale-While-Revalidate display response: preserves the previous solve whenever the
   * 4 squad operators in order still match so enemy/condition/progression switches never
   * wipe cards or flash skeletons.
   */
  readonly displaySolveResponse = $derived.by(() => {
    if (!this.lastSolve || this.lastSolve.wasmGeneration !== this.wasmGeneration) return null;
    if (this.lastSolve.signature === this.currentSolveSignature) {
      return this.lastSolve.response;
    }
    return this.lastSolve.squadKey === this.currentSquadKey ? this.lastSolve.response : null;
  });

  readonly solveResponse = $derived(this.freshSolveResponse);

  readonly isSolveStale = $derived(
    this.slice.current.customProgram === null &&
      Boolean(this.displaySolveResponse) &&
      !this.freshSolveResponse,
  );

  private projectSolutionForTargetLevel(
    sol: TierSolutionReport | null,
  ): TierSolutionReport | null {
    if (!sol) return null;
    const target = this.slice.current.target;
    const curve = this.enemyHpCurves[target.enemyId];
    if (!curve || curve.length === 0) return sol;
    const idx = clampInt(target.level, 1, curve.length, curve.length) - 1;
    const enemyHp = curve[idx];
    if (!enemyHp || Math.abs(enemyHp - sol.enemyHp) < 0.5) return sol;
    return {
      ...sol,
      enemyHp,
      hpCutPct: enemyHp > 0 ? (sol.totalDamage / enemyHp) * 100 : 0,
    };
  }

  private computeStateSignature(state: CombatPlannerState): string {
    const levelAgnosticState = {
      ...state,
      target: { ...state.target, level: 0 },
    };
    const rosterSlice =
      state.progressionSource === "roster"
        ? state.squad.map((slot) => {
            const entry = this.combatRoster[slot.operatorId];
            const plannedGoal =
              state.rosterStage === "planned"
                ? this.plannedGoalsOverlay[slot.operatorId]
                : undefined;
            const effectiveWeaponId = resolveEffectiveRosterWeaponId(slot, entry, plannedGoal);
            const weaponEntry = effectiveWeaponId ? this.combatWeapons[effectiveWeaponId] : undefined;
            return [
              entry?.owned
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
                : null,
              weaponEntry?.owned
                ? [effectiveWeaponId, weaponEntry.level, weaponEntry.ranks, weaponEntry.count ?? 1]
                : null,
              plannedGoal ?? null,
            ];
          })
        : null;
    const ownedPoolSlice =
      state.gearScope === "weapons_and_equips" && state.weaponPoolMode === "owned"
        ? Object.entries(this.combatWeapons)
            .filter(([, w]) => w?.owned)
            .sort(([a], [b]) => a.localeCompare(b))
            .map(([id, w]) => [id, w!.level, w!.ranks, w!.count ?? 1])
        : null;
    return JSON.stringify([levelAgnosticState, rosterSlice, ownedPoolSlice]);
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
    return this.isProbingSlot0State;
  }

  get slot0ProbeProgress(): { done: number; total: number } | null {
    return this.isProbingSlot0State ? { done: 0, total: 1 } : null;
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
        {
          weapons: this.combatWeapons,
          rosterStage: s.rosterStage,
          plannedGoals: this.plannedGoalsOverlay,
        },
      );
    },
  );

  readonly personalRosterPrompt = $derived.by(
    (): { diffCount: number; currentSource: Exclude<ProgressionSource, "roster"> } | null => {
      const s = this.slice.current;
      if (s.progressionSource === "roster" || !rosterStore.hasPersonalData) return null;
      const diffCount = countSquadRosterDiffs(
        s,
        this.workingSquad,
        this.combatRoster,
        this.combatWeapons,
      );
      return diffCount > 0 ? { diffCount, currentSource: s.progressionSource } : null;
    },
  );

  readonly activeAutoTiers = $derived.by((): readonly TierSolutionReport[] => {
    return extractPrimaryRecommendation(this.displaySolveResponse)?.tiers ?? [];
  });

  readonly activeAutoSolution = $derived.by((): TierSolutionReport | null => {
    const tiers = this.activeAutoTiers;
    if (tiers.length === 0) return null;
    const raw =
      tiers.find((t) => t.tier === this.slice.current.activeTier) ??
      tiers.find((t) => t.tier === "standard") ??
      tiers[0] ??
      null;
    return this.projectSolutionForTargetLevel(raw);
  });

  readonly activeSolution = $derived.by((): TierSolutionReport | null => {
    if (this.isCustom) {
      return this.isEmptyDraft
        ? null
        : this.projectSolutionForTargetLevel(this.customReplay?.report ?? null);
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
      this.customOptimizedGear.revision === this.customGearRevision &&
      this.customOptimizedGear.solveSignature === this.currentSolveSignature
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

  readonly progressionProfile = $derived.by((): ProgressionProfile => {
    const s = this.slice.current;
    return {
      source: s.progressionSource,
      rosterStage: s.rosterStage,
      roster: this.combatRoster,
      weapons: this.combatWeapons,
      plannedGoals: this.plannedGoalsOverlay,
    };
  });

  readonly resolvedSquad = $derived.by(
    (): [ResolvedSlotLoadout, ResolvedSlotLoadout, ResolvedSlotLoadout, ResolvedSlotLoadout] => {
      void this.catalogReady;
      const s = this.slice.current;
      return resolveSquadLoadout(
        this.workingSquad,
        this.activeSolverLoadout,
        this.progressionProfile,
        s.gearScope,
      );
    },
  );

  readonly squadRosterGaps = $derived.by((): CombatSquadRosterGaps => {
    void this.catalogReady;
    const s = this.slice.current;
    const isRoster = s.progressionSource === "roster";
    const unownedOperators: { slotIndex: number; operatorId: OperatorId }[] = [];
    const unownedWeapons: { slotIndex: number; operatorId: OperatorId; weaponId: string }[] = [];
    const sharedWeaponPeers: Record<number, OperatorId[]> = {};
    const emptyPoolFallbackSlots: number[] = [];
    const essenceQueueableWeapons: string[] = [];
    const unplannedMembers: { operatorId: OperatorId; weaponId: string }[] = [];

    const catalog = isCombatCatalogLoaded() ? getCombatCatalog() : null;
    const essenceCat = isEssenceCatalogLoaded() ? getEssenceCatalog() : null;
    const gradSet = new Set(essenceStore.graduatedWeaponIds);
    const selSet = new Set(essenceStore.selectedWeaponIds);

    const slotsByWeapon = new Map<string, number[]>();
    for (let idx = 0; idx < this.resolvedSquad.length; idx += 1) {
      const slot = this.resolvedSquad[idx];
      const opId = slot.operatorId;
      const rosterEntry = rosterStore.roster[opId];
      if (isRoster && !rosterEntry?.owned) {
        unownedOperators.push({ slotIndex: idx, operatorId: opId });
      }
      if (slot.weaponId) {
        const wEntry = this.combatWeapons[slot.weaponId];
        if (isRoster && !wEntry?.owned) {
          unownedWeapons.push({ slotIndex: idx, operatorId: opId, weaponId: slot.weaponId });
        }
        const list = slotsByWeapon.get(slot.weaponId);
        if (list) list.push(idx);
        else slotsByWeapon.set(slot.weaponId, [idx]);

        if (
          essenceCat &&
          hasEssenceWeapon(essenceCat, slot.weaponId) &&
          !gradSet.has(slot.weaponId) &&
          !selSet.has(slot.weaponId) &&
          !essenceQueueableWeapons.includes(slot.weaponId)
        ) {
          essenceQueueableWeapons.push(slot.weaponId);
        }
      }
      if (
        catalog &&
        s.gearScope === "weapons_and_equips" &&
        s.weaponPoolMode === "owned" &&
        !slot.userInput.weaponOverride
      ) {
        const op = catalog.operators[opId];
        if (op) {
          const hasAnyOwnedType = Object.entries(this.combatWeapons).some(([wid, w]) => {
            if (!w?.owned || (w.count ?? 1) <= 0) return false;
            return catalog.weapons[wid]?.weaponType === op.weaponType;
          });
          if (!hasAnyOwnedType) {
            emptyPoolFallbackSlots.push(idx);
          }
        }
      }
      const inPlanner = plannerStore.plannedOperatorIds.has(opId);
      const isMaxedOp =
        Boolean(rosterEntry?.owned) &&
        rosterEntry.elite >= 4 &&
        rosterEntry.level >= 90 &&
        rosterEntry.skills.every((lv) => lv >= 12);
      const wEntry = slot.weaponId ? this.combatWeapons[slot.weaponId] : undefined;
      const isMaxedWpn = !slot.weaponId || (Boolean(wEntry?.owned) && (wEntry?.level ?? 0) >= 90);
      if (!inPlanner && (!isMaxedOp || !isMaxedWpn)) {
        unplannedMembers.push({ operatorId: opId, weaponId: slot.weaponId });
      }
    }

    if ((isRoster || s.weaponPoolMode === "owned") && !s.weaponCopyStrict) {
      for (const [wid, indices] of slotsByWeapon) {
        if (indices.length < 2) continue;
        const ownedCount = this.combatWeapons[wid]?.owned
          ? Math.max(1, this.combatWeapons[wid]?.count ?? 1)
          : 0;
        if (ownedCount < indices.length) {
          for (const idx of indices) {
            sharedWeaponPeers[idx] = indices
              .filter((other) => other !== idx)
              .map((other) => this.resolvedSquad[other].operatorId);
          }
        }
      }
    }

    return {
      unownedOperators,
      unownedWeapons,
      sharedWeaponPeers,
      emptyPoolFallbackSlots,
      essenceQueueableWeapons,
      unplannedMembers,
    };
  });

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

  readonly slotCapabilities = $derived.by((): readonly SlotCapabilityReport[] => {
    return (
      this.activeSolution?.slotCapabilities ??
      this.activeCustomOptimizedGear?.slotCapabilities ??
      this.panelsResponse?.slotCapabilities ??
      []
    );
  });

  readonly derivedPolicyMetas = $derived.by(() => {
    return (
      this.displaySolveResponse?.derivedPolicies ??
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
        const capabilityReport =
          this.slotCapabilities.find(
            (r) => r.slot === slotIndex && r.operatorId === resolved.operatorId,
          ) ?? this.slotCapabilities.find((r) => r.slot === slotIndex);
        const chargeReport = this.activeSolution?.chargeBySlot.find(
          (c) => c.slot === slotIndex && c.operatorId === resolved.operatorId,
        );
        return {
          slotIndex,
          resolved,
          panel,
          capabilityReport,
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
    getTierAvailability(this.activeAutoTiers),
  );

  readonly tiersIdentical = $derived.by(() => {
    const tiers = this.activeAutoTiers;
    if (tiers.length < 2) return false;
    return tiers.every((t) => areTierSolutionsIdentical(tiers[0], t));
  });

  readonly slot0Recommendation = $derived.by((): Slot0Recommendation | null => {
    if (this.isCustom) return null;
    const cached = this.slot0Cached;
    if (!cached) return null;
    if (
      cached.wasmGeneration !== this.wasmGeneration ||
      cached.sourceSignature !== this.currentSolveSignature
    ) {
      return null;
    }
    if (cached.recommendation.currentSlot0OperatorId !== this.slice.current.squad[0].operatorId) {
      return null;
    }
    return cached.recommendation;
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
    this.cancelSlot0Optimization();
    this.tables.invalidate();
    this.inputRevision += 1;
  }

  private bumpInputRevision(): void {
    this.inputRevision += 1;
    this.replayDispatchSeq += 1;
    this.isReplaying = false;
    this.cancelSlot0Optimization();
    this.tables.invalidate();
    if (this.isCustom) {
      this.solveDispatchSeq += 1;
      this.isSolving = false;
    }
    if (!this.state.customProgram?.length) {
      this.customReplay = null;
      this.customReplayProgramKey = null;
    }
    this.customOptimizeDispatchSeq += 1;
    this.isOptimizingCustomGear = false;
    this.customGearRevision += 1;
    this.customOptimizedGear = null;
  }

  private handleSliceWrite(
    next: CombatPlannerState,
    prev: CombatPlannerState,
    reason: WriteReason,
  ): void {
    if (reason === "external") {
      this.invalidateForExternalSync();
      return;
    }
    if (haveConsumablesChanged(prev.squad, next.squad)) {
      this.panelsDispatchSeq += 1;
      this.panelsResponse = null;
      this.customReplay = null;
      this.customReplayProgramKey = null;
    }
    if (reason === "silent") {
      return;
    }
    if (isTargetLevelOnlyChange(prev, next)) {
      // `target.level` only changes `enemyHp` / `hpCutPct`, projected in 0ms client-side.
      void this.ensureEnemyHpCurve(next.target.enemyId);
      return;
    }
    this.bumpInputRevision();
  }

  private mutate(
    updater: (prev: CombatPlannerState) => CombatPlannerState,
    meta: TransactionMeta,
  ): TxId | null {
    return this.slice.update(updater, meta);
  }

  private async ensureEnemyHpCurve(enemyId: string): Promise<void> {
    if (!browser || !enemyId || this.enemyHpCurves[enemyId]) return;
    try {
      const curve = await getEnemyHpCurveAsync(enemyId);
      if (curve.length > 0 && !this.enemyHpCurves[enemyId]) {
        this.enemyHpCurves = { ...this.enemyHpCurves, [enemyId]: curve };
      }
    } catch {
      // Fallback safely uses report.enemyHp when curve lookup is unavailable (e.g. unit tests).
    }
  }

  async ensureLoaded(): Promise<void> {
    await Promise.all([ensureCombatCatalog(), ensureCombatPresets()]);
    this.slice.setSilent((cur) => hydrateCombatStateWithCatalog(cur));
    this.catalogReady = true;
    if (browser) {
      warmCombatWorker();
      void this.ensureEnemyHpCurve(this.slice.current.target.enemyId);
    }
  }

  replaceState(next: CombatPlannerState, label = "替换战斗排轴配置"): TxId | null {
    return this.slice.update(next, { label });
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

  private cancelSlot0Optimization(): void {
    this.slot0OptSeq += 1;
    if (this.slot0SessionHandle) {
      this.slot0SessionHandle.cancel();
      this.slot0SessionHandle = null;
    }
    this.isProbingSlot0State = false;
  }

  /**
   * Uses the unified `SolveQuery` (`formation: "optimize_slot0"`) when the active squad contains
   * a slot-0-sensitive operator (e.g. slot-0 CD reduction), replacing legacy JS slot-0 probing.
   */
  private triggerSlot0Optimization(): void {
    this.cancelSlot0Optimization();
    if (!browser || this.isCustom || this.slot0CdReduceSec <= 0) return;
    const sol = this.activeAutoSolution;
    if (!sol) return;
    const providerPanel = this.activePanels.find((p) => (p?.slot0CdReduceSec ?? 0) > 0);
    const providerOpId = resolveOperatorId(providerPanel?.operatorId);
    if (!providerOpId) return;

    const gen = this.wasmGeneration;
    const sourceSig = this.currentSolveSignature;
    const optSeq = ++this.slot0OptSeq;
    const cur = snapshotClone(this.slice.current);
    const query = buildFixedSquadQuery(cur, this.combatRoster, {
      weapons: this.combatWeapons,
      plannedGoals: this.plannedGoalsOverlay,
      formation: "optimize_slot0",
      fidelity: "balanced",
      tierSet: { kind: "single", tier: cur.activeTier },
      includeReportDetails: false,
    });
    const isStale = () =>
      optSeq !== this.slot0OptSeq ||
      this.isCustom ||
      gen !== this.wasmGeneration ||
      sourceSig !== this.currentSolveSignature;

    this.isProbingSlot0State = true;
    const handle = startSolveSession(query, { priority: "probe", isStale });
    this.slot0SessionHandle = handle;
    void handle.promise
      .then((resp) => {
        if (isStale()) return;
        const rec = extractPrimaryRecommendation(resp);
        if (!rec) return;
        const advice = buildSlot0RecommendationFromSolve({
          currentSquad: cur.squad.map((s) => s.operatorId),
          currentSolution: sol,
          optimizedRec: rec,
          scenario: cur.scenario,
          providerOperatorId: providerOpId,
        });
        if (advice) {
          this.slot0Cached = {
            wasmGeneration: gen,
            sourceSignature: sourceSig,
            recommendation: advice,
          };
        }
      })
      .finally(() => {
        if (optSeq === this.slot0OptSeq) {
          this.isProbingSlot0State = false;
          this.slot0SessionHandle = null;
        }
      });
  }

  private async tryFastEnemySwitchReplay(): Promise<"handled" | "previewed" | "skipped"> {
    const prev = this.lastSolve;
    if (!prev || prev.wasmGeneration !== this.wasmGeneration || !prev.response.ok) {
      return "skipped";
    }
    const cur = snapshotClone(this.slice.current);
    if (prev.squadKey !== squadOrderKey(cur.squad)) return "skipped";
    const curNonTargetSig = this.computeNonTargetSignature(cur);
    if (prev.nonTargetSignature !== curNonTargetSig) return "skipped";
    const prevPrimary = extractPrimaryRecommendation(prev.response);
    const tiers = prevPrimary?.tiers ?? [];
    if (!prevPrimary || tiers.length === 0) return "skipped";

    const gen = this.wasmGeneration;
    const seq = ++this.solveDispatchSeq;
    const prevTarget = prev.target;
    const nextSig = this.currentSolveSignature;
    const profile: ProgressionProfile = {
      source: cur.progressionSource,
      rosterStage: cur.rosterStage,
      roster: this.combatRoster,
      weapons: this.combatWeapons,
      plannedGoals: this.plannedGoalsOverlay,
    };
    const working = applyProgressionSourceToSquad(
      cur.squad,
      cur.progressionSource,
      this.combatRoster,
      {
        weapons: this.combatWeapons,
        rosterStage: cur.rosterStage,
        plannedGoals: this.plannedGoalsOverlay,
      },
    );

    const isStale = () =>
      seq !== this.solveDispatchSeq || this.isCustom || gen !== this.wasmGeneration;

    try {
      const replayedTiers = await Promise.all(
        tiers.map(async (tierSol) => {
          const tierSquad = resolveSquadLoadout(
            working,
            tierSol.squadLoadout,
            profile,
            cur.gearScope,
          );
          const mainCtrl =
            resolveOperatorId(tierSol.mainControlOperatorId) ??
            cur.pinnedMainControl ??
            tierSquad[0].operatorId;
          const req = buildCombatReplayRequest(cur, {
            squad: tierSquad,
            mainControlOperatorId: mainCtrl,
            program: tierSol.program,
          });
          req.tier = tierSol.tier;
          const res = await replayCombatAsync(snapshotClone(req));
          return res.ok && res.report ? res.report : null;
        }),
      );
      if (isStale() || replayedTiers.some((t) => t === null)) {
        return "skipped";
      }
      const nextPrimary: SquadRecommendation = {
        ...prevPrimary,
        tiers: replayedTiers as TierSolutionReport[],
      };
      const nextResponse: SolveResponse = {
        ...prev.response,
        rawTop: [nextPrimary],
        diversifiedTop: [nextPrimary],
      };
      const needsSolve = needsFullSolveForTargetChange(prevTarget, cur.target, cur.gearScope);
      this.lastSolve = {
        wasmGeneration: gen,
        signature: needsSolve ? `__enemy_preview__:${nextSig}` : nextSig,
        squadKey: prev.squadKey,
        nonTargetSignature: curNonTargetSig,
        target: snapshotClone(cur.target),
        response: nextResponse,
      };
      this.solveError = null;
      return needsSolve ? "previewed" : "handled";
    } catch {
      return "skipped";
    }
  }

  async syncCompute(): Promise<void> {
    if (!browser || !isCombatCatalogLoaded()) return;
    void this.ensureEnemyHpCurve(this.slice.current.target.enemyId);
    void this.refreshPanels();
    if (this.isCustom) {
      this.solveDispatchSeq += 1;
      this.cancelSlot0Optimization();
      this.isSolving = false;
      await this.runCustomReplay();
      return;
    }
    if (this.freshSolveResponse?.ok) {
      this.solveDispatchSeq += 1;
      this.isSolving = false;
      this.solveError = null;
      this.triggerSlot0Optimization();
      return;
    }
    const fastStatus = await this.tryFastEnemySwitchReplay();
    if (fastStatus === "handled") {
      this.isSolving = false;
      this.triggerSlot0Optimization();
      return;
    }
    await this.runAutoSolve();
  }

  applySlot0Recommendation(): TxId | null {
    const rec = this.slot0Recommendation;
    if (!rec) return null;
    const recName = OPERATOR_META[rec.recommendedOperatorId].name;
    this.slot0Cached = null;
    return this.swapSlots(0, rec.recommendedIndex, `将${recName}换至01号位`);
  }

  applyDiscoveredSquad(
    rec: SquadRecommendation,
    label = "应用自由组队推荐方案",
  ): TxId | null {
    const nextSquad = buildSquadUserInputsFromRecommendation(rec, this.combatRoster);
    if (!nextSquad) return null;
    return this.mutate(
      (prev) => ({
        ...prev,
        presetId: "custom",
        pinnedMainControl: null,
        pinnedComboPriority: null,
        customProgram: null,
        squad: nextSquad,
      }),
      { label },
    );
  }

  async runAutoSolve(): Promise<void> {
    if (!browser || !isCombatCatalogLoaded()) return;
    const seq = ++this.solveDispatchSeq;
    const gen = this.wasmGeneration;
    const cur = snapshotClone(this.slice.current);
    const query = buildCombatSolveQuery(cur, this.combatRoster, {
      weapons: this.combatWeapons,
      plannedGoals: this.plannedGoalsOverlay,
    });
    const signature = solveContextSignature(cur, query);
    const nonTargetSignature = this.computeNonTargetSignature(cur);
    const sqKey = squadOrderKey(cur.squad);
    const isStale = () =>
      seq !== this.solveDispatchSeq || this.isCustom || gen !== this.wasmGeneration;
    this.cancelSlot0Optimization();
    this.isSolving = true;
    this.solveProgress = null;
    this.solveError = null;
    try {
      const response = await solveQueryAsync(query, {
        isStale,
        onProgress: (p) => {
          if (!isStale()) this.solveProgress = p;
        },
      });
      if (!response || isStale()) return;
      this.lastSolve = {
        wasmGeneration: gen,
        signature,
        squadKey: sqKey,
        nonTargetSignature,
        target: snapshotClone(cur.target),
        response,
      };
      if (!response.ok) {
        this.solveError = formatCombatError(response.error, "战斗排轴求解失败");
      }
      const tiers = extractPrimaryRecommendation(response)?.tiers ?? [];
      if (
        this.freshSolveResponse &&
        tiers.length > 0 &&
        !tiers.some((t) => t.tier === this.slice.current.activeTier)
      ) {
        const fallback = tiers.find((t) => t.tier === "standard")?.tier ?? tiers[0].tier;
        this.slice.setSilent((state) => ({ ...state, activeTier: fallback }));
      }
      if (response.ok) {
        this.triggerSlot0Optimization();
      }
    } catch (err) {
      if (isStale()) return;
      this.solveError = err instanceof Error ? err.message : "战斗排轴求解异常";
      toast.error(this.solveError);
    } finally {
      if (seq === this.solveDispatchSeq) {
        this.isSolving = false;
        this.solveProgress = null;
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
    const solveSigAtStart = this.currentSolveSignature;
    const gen = this.wasmGeneration;
    const cur = snapshotClone(this.slice.current);
    const query = buildCombatSolveQuery(cur, this.combatRoster, {
      pinCurrentProgram: true,
      weapons: this.combatWeapons,
      plannedGoals: this.plannedGoalsOverlay,
    });
    const isStale = () =>
      optSeq !== this.customOptimizeDispatchSeq ||
      revAtStart !== this.customGearRevision ||
      solveSigAtStart !== this.currentSolveSignature ||
      !this.isCustom ||
      gen !== this.wasmGeneration;

    this.isOptimizingCustomGear = true;
    try {
      const response = await solveQueryAsync(query, { isStale });
      if (!response || isStale()) return;
      const pinned = extractPrimaryRecommendation(response)?.pinnedSolution ?? null;
      if (!response.ok || !pinned) {
        toast.error(formatCombatError(response.error, "当前轴自动配装失败"));
        return;
      }
      this.customOptimizedGear = {
        revision: revAtStart,
        solveSignature: solveSigAtStart,
        loadout: pinned.squadLoadout,
        mainControlOperatorId: resolveOperatorId(pinned.mainControlOperatorId) ?? null,
        slotCapabilities: pinned.slotCapabilities,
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

  selectPreset(presetOrId: CombatSquadPreset | string): TxId | null {
    const preset =
      typeof presetOrId === "string" ? getCombatPresetById(presetOrId) : presetOrId;
    if (!preset) return null;
    return this.mutate(
      (prev) => ({
        ...prev,
        presetId: preset.id,
        pinnedMainControl: null,
        pinnedComboPriority: null,
        squad: preset.buildSquad(
          prev.progressionSource === "roster" ? this.combatRoster : undefined,
        ),
        derivedPolicies: {},
        customProgram: null,
      }),
      { label: `切换预设「${preset.name}」` },
    );
  }

  loadSquadOperators(
    operatorIds: readonly [OperatorId, OperatorId, OperatorId, OperatorId],
    label = "载入智能配队",
  ): TxId | null {
    return this.mutate(
      (prev) => ({
        ...prev,
        presetId: "custom",
        pinnedMainControl: null,
        pinnedComboPriority: null,
        squad: mapTuple4(operatorIds, (opId) =>
          createSlotUserInput(opId, {
            rosterEntry:
              prev.progressionSource === "roster" || prev.progressionSource === "custom"
                ? this.combatRoster[opId]
                : undefined,
          }),
        ),
        derivedPolicies: {},
        customProgram: null,
      }),
      { label },
    );
  }

  saveCurrentSquad(name?: string): TxId | null {
    if (this.slice.current.savedSquads.length >= MAX_SAVED_SQUADS) {
      toast.error(`最多保存 ${MAX_SAVED_SQUADS} 套编队`);
      return null;
    }
    const snapshot = createSavedSquadSnapshot(this.slice.current, { name });
    const txId = this.mutate(
      (prev) => ({
        ...prev,
        presetId: `saved:${snapshot.id}`,
        savedSquads: [snapshot, ...prev.savedSquads].slice(0, MAX_SAVED_SQUADS),
      }),
      { label: `保存编队「${snapshot.name}」` },
    );
    if (txId !== null) toast.success(`已保存编队「${snapshot.name}」`);
    return txId;
  }

  loadSavedSquad(id: string): TxId | null {
    const target = this.slice.current.savedSquads.find((s) => s.id === id);
    if (!target) return null;
    return this.mutate((prev) => applySavedSquadSnapshot(prev, target), {
      label: `载入编队「${target.name}」`,
    });
  }

  overwriteSavedSquad(id: string): TxId | null {
    const existing = this.slice.current.savedSquads.find((s) => s.id === id);
    if (!existing) return null;
    const updated = createSavedSquadSnapshot(this.slice.current, {
      id: existing.id,
      name: existing.name,
    });
    const txId = this.mutate(
      (prev) => ({
        ...prev,
        presetId: `saved:${updated.id}`,
        savedSquads: prev.savedSquads.map((s) => (s.id === id ? updated : s)),
      }),
      { label: `覆盖编队「${existing.name}」` },
    );
    if (txId !== null) toast.success(`已更新编队「${existing.name}」`);
    return txId;
  }

  renameSavedSquad(id: string, name: string): TxId | null {
    const trimmed = name.trim().slice(0, 32);
    if (!trimmed) return null;
    const existing = this.slice.current.savedSquads.find((s) => s.id === id);
    if (!existing || existing.name === trimmed) return null;
    return this.mutate(
      (prev) => ({
        ...prev,
        savedSquads: prev.savedSquads.map((s) =>
          s.id === id ? { ...s, name: trimmed, updatedAt: Date.now() } : s,
        ),
      }),
      { label: `重命名编队「${trimmed}」` },
    );
  }

  deleteSavedSquad(id: string): TxId | null {
    const existing = this.slice.current.savedSquads.find((s) => s.id === id);
    if (!existing) return null;
    return this.mutate(
      (prev) => ({
        ...prev,
        savedSquads: prev.savedSquads.filter((s) => s.id !== id),
      }),
      { label: `删除编队「${existing.name}」` },
    );
  }

  selectPresetForOperator(operatorId: OperatorId): TxId | null {
    if (this.slice.current.squad.some((s) => s.operatorId === operatorId)) {
      return null;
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
      return this.selectPreset(candidates[0]);
    }
    return null;
  }

  setActiveTier(tier: TierKey): TxId | null {
    return this.mutate(
      (prev) => ({ ...prev, activeTier: tier, customProgram: null }),
      { label: `切换排轴档位（${TIER_LABELS[tier]}）` },
    );
  }

  setScenario(scenario: ScenarioMode): TxId | null {
    return this.mutate((prev) => ({ ...prev, scenario }), {
      label: `切换场景（${SCENARIO_LABELS[scenario]}）`,
    });
  }

  setHotBurstSeconds(hotBurstSeconds: number): TxId | null {
    return this.mutate((prev) => ({ ...prev, hotBurstSeconds }), {
      label: "调整满能爆发时长",
      mergeKey: "combat:hotBurstSeconds",
    });
  }

  setTimedSeconds(timedSeconds: number): TxId | null {
    return this.mutate((prev) => ({ ...prev, timedSeconds }), {
      label: "调整限时挑战时长",
      mergeKey: "combat:timedSeconds",
    });
  }

  setProgressionSource(source: ProgressionSource): TxId | null {
    return this.mutate(
      (prev) => {
        if (source === "custom") {
          const materialized = applyProgressionSourceToSquad(
            prev.squad,
            prev.progressionSource,
            this.combatRoster,
            {
              materializeRosterWeapon: true,
              weapons: this.combatWeapons,
              rosterStage: prev.rosterStage,
              plannedGoals: this.plannedGoalsOverlay,
            },
          );
          return { ...prev, progressionSource: "custom", squad: materialized };
        }
        return { ...prev, progressionSource: source };
      },
      { label: `切换练度来源（${PROGRESSION_SOURCE_LABELS[source]}）` },
    );
  }

  setRosterStage(stage: RosterStage): TxId | null {
    if (stage === this.slice.current.rosterStage && this.slice.current.progressionSource === "roster") {
      return null;
    }
    return this.mutate(
      (prev) => ({
        ...prev,
        progressionSource: "roster",
        rosterStage: stage,
      }),
      { label: `切换名册练度阶段（${ROSTER_STAGE_LABELS[stage]}）` },
    );
  }

  setWeaponPoolMode(mode: WeaponPoolMode): TxId | null {
    if (mode === this.slice.current.weaponPoolMode) return null;
    return this.mutate(
      (prev) => ({
        ...prev,
        weaponPoolMode: mode,
      }),
      { label: `切换武器候选池（${WEAPON_POOL_LABELS[mode]}）` },
    );
  }

  setWeaponCopyStrict(strict: boolean): TxId | null {
    if (strict === this.slice.current.weaponCopyStrict) return null;
    return this.mutate(
      (prev) => ({
        ...prev,
        weaponCopyStrict: strict,
      }),
      { label: strict ? "开启武器持有数量严格互斥" : "关闭武器持有数量严格互斥" },
    );
  }

  switchToOwnedWeaponPool(): TxId | null {
    const txId = this.mutate(
      (prev) => ({
        ...prev,
        gearScope: "weapons_and_equips",
        weaponPoolMode: "owned",
        squad: mapTuple4(prev.squad, (slot) => ({
          ...slot,
          weaponOverride:
            slot.weaponOverride && this.combatWeapons[slot.weaponOverride]?.owned
              ? slot.weaponOverride
              : null,
        })),
      }),
      { label: "改用已有武器自动配装" },
    );
    toastWithUndo("已切至「仅我的武器库」自动选最优武器", txId, "success");
    return txId;
  }

  setPinnedComboPriority(order: readonly OperatorId[] | null): TxId | null {
    const sanitized = order
      ? sanitizePinnedComboPriority(order, this.slice.current.squad)
      : null;
    const prev = this.slice.current.pinnedComboPriority;
    if (
      prev === null &&
      sanitized === null
    ) {
      return null;
    }
    if (
      prev &&
      sanitized &&
      prev.length === sanitized.length &&
      prev.every((id, i) => id === sanitized[i])
    ) {
      return null;
    }
    return this.mutate(
      (state) => ({ ...state, pinnedComboPriority: sanitized }),
      {
        label: sanitized
          ? `固定连携顺序（${sanitized.map((id) => OPERATOR_META[id].name).join(" > ")}）`
          : "恢复自动连携顺序",
      },
    );
  }

  clearPinnedComboPriority(): TxId | null {
    return this.setPinnedComboPriority(null);
  }

  sendSquadToPlanner(): TxId | null {
    const members = this.resolvedSquad.map((s) => ({
      operatorId: s.operatorId,
      weaponId: s.weaponId || undefined,
    }));
    const existing = plannerStore.plannedGoalsByOperator;
    const newMembers = members.filter((m) => !existing.has(m.operatorId));
    const weaponUpdates = members.filter((m) => {
      const g = existing.get(m.operatorId);
      return Boolean(g && m.weaponId && g.weaponId !== m.weaponId);
    });

    if (newMembers.length === 0 && weaponUpdates.length === 0) {
      toast.info("当前队伍成员与配装武器均已在养成规划队列中");
      return null;
    }

    if (newMembers.length > 0 && weaponUpdates.length === 0) {
      return plannerStore.importSquadMembers(newMembers, "战斗排轴");
    }

    const txId = appHistory.transaction({ label: "同步排轴阵容与武器到养成规划" }, () => {
      if (newMembers.length > 0) {
        for (const m of newMembers) {
          plannerStore.addOperator(m.operatorId, "core_m3", m.weaponId);
        }
      }
      for (const m of weaponUpdates) {
        plannerStore.updateGoal(m.operatorId, {
          includeWeapon: true,
          weaponId: m.weaponId,
        });
      }
    });
    const parts: string[] = [];
    if (newMembers.length > 0) parts.push(`新增 ${newMembers.length} 名干员`);
    if (weaponUpdates.length > 0) parts.push(`同步 ${weaponUpdates.length} 把推荐武器`);
    toastWithUndo(`已同步至养成规划：${parts.join("，")}`, txId, "success");
    return txId;
  }

  sendSquadWeaponsToEssence(): TxId | null {
    const missing = this.squadRosterGaps.essenceQueueableWeapons;
    if (missing.length === 0) {
      toast.info("当前队伍所用武器均已标为基质毕业或已在刷取清单中");
      return null;
    }
    return essenceStore.mergeWeapons(missing);
  }

  setGearScope(gearScope: GearScope): TxId | null {
    if (gearScope === this.slice.current.gearScope) return null;
    const hasSolverLoadout = this.activeSolverLoadout !== null;
    const resolved = snapshotClone(this.resolvedSquad);
    return this.mutate(
      (prev) => transitionGearScope(prev, gearScope, resolved, hasSolverLoadout),
      { label: `切换配装范围（${GEAR_SCOPE_LABELS[gearScope]}）` },
    );
  }

  setSquadAutoConsumablesScope(
    mode: AutoConsumablesScopeMode,
    tacticalEligible?: readonly boolean[],
  ): TxId | null {
    return this.mutate(
      (prev) => applyAutoConsumablesScope(prev, mode, tacticalEligible),
      { label: AUTO_CONSUMABLES_SCOPE_LABELS[mode] },
    );
  }

  toggleSquadAutoConsumables(tacticalEligible?: readonly boolean[]): TxId | null {
    return this.setSquadAutoConsumablesScope(
      this.hasAutoConsumables ? "off" : "all",
      tacticalEligible,
    );
  }

  setSlotConsumablesAuto(
    slotIndex: number,
    auto: boolean,
    includeTactical = true,
  ): TxId | null {
    if (slotIndex < 0 || slotIndex >= 4) return null;
    const opName = OPERATOR_META[this.slice.current.squad[slotIndex].operatorId].name;
    const meta: TransactionMeta = {
      label: auto ? `开启${opName}自动配药` : `关闭${opName}自动配药`,
    };
    if (auto) {
      return this.updateSlot(
        slotIndex,
        {
          ...(includeTactical ? { tacticalItemId: null, tacticalItemAuto: true } : {}),
          prebattlePotionId: null,
          prebattlePotionAuto: true,
        },
        false,
        meta,
      );
    }
    return this.updateSlot(
      slotIndex,
      {
        tacticalItemAuto: false,
        prebattlePotionAuto: false,
      },
      false,
      meta,
    );
  }

  setPinnedMainControl(operatorId: OperatorId | null): TxId | null {
    return this.mutate((prev) => ({ ...prev, pinnedMainControl: operatorId }), {
      label: operatorId ? `锁定主控（${OPERATOR_META[operatorId].name}）` : "解除主控锁定",
    });
  }

  setEnemy(enemyId: string): TxId | null {
    const enemyName = isCombatCatalogLoaded()
      ? getCombatCatalog().enemies.find((e) => e.id === enemyId)?.name
      : undefined;
    return this.mutate(
      (prev) => ({
        ...prev,
        target: resolveTargetForEnemy(enemyId, prev.target),
      }),
      { label: enemyName ? `切换靶场目标（${enemyName}）` : "切换靶场目标" },
    );
  }

  patchTarget(
    patch: Partial<Omit<EnemyTargetConfig, "conditions">> & {
      conditions?: Partial<SceneConditions>;
    },
  ): TxId | null {
    const meta = describeTargetPatchMeta(this.slice.current.target, patch);
    return this.mutate(
      (prev) => ({
        ...prev,
        target: {
          ...prev.target,
          ...patch,
          conditions: { ...prev.target.conditions, ...patch.conditions },
        },
      }),
      meta,
    );
  }

  setDerivedPolicy(key: string, mode: DerivedMovePolicyMode): TxId | null {
    return this.mutate(
      (prev) => {
        const next = { ...prev.derivedPolicies };
        if (mode === "auto") delete next[key];
        else next[key] = mode;
        return { ...prev, derivedPolicies: next };
      },
      { label: `调整派生策略（${DERIVED_POLICY_MODE_LABELS[mode]}）` },
    );
  }

  updateSlot(
    slotIndex: number,
    patch: Partial<SlotUserInput>,
    switchToCustomProgression = false,
    meta?: TransactionMeta,
  ): TxId | null {
    if (slotIndex < 0 || slotIndex >= 4) return null;
    const opName = OPERATOR_META[this.slice.current.squad[slotIndex].operatorId].name;
    const resolvedMeta = meta ?? describeSlotPatchMeta(slotIndex, opName, patch);
    return this.mutate(
      (prev) => {
        const baseSquad = switchToCustomProgression
          ? applyProgressionSourceToSquad(
              prev.squad,
              prev.progressionSource,
              this.combatRoster,
              {
                materializeRosterWeapon: true,
                weapons: this.combatWeapons,
                rosterStage: prev.rosterStage,
                plannedGoals: this.plannedGoalsOverlay,
              },
            )
          : prev.squad;
        return {
          ...prev,
          ...(switchToCustomProgression ? { progressionSource: "custom" as const } : {}),
          squad: mapTuple4(baseSquad, (s, idx) => (idx === slotIndex ? { ...s, ...patch } : s)),
        };
      },
      resolvedMeta,
    );
  }

  applyPrebattlePotionToSquad(prebattlePotionId: string | null): TxId | null {
    if (
      this.state.squad.every(
        (slot) => slot.prebattlePotionId === prebattlePotionId && !slot.prebattlePotionAuto,
      )
    ) {
      return null;
    }
    return this.mutate(
      (prev) => applyPrebattlePotionToAllSlots(prev, prebattlePotionId),
      { label: prebattlePotionId ? "全队同步战前料理" : "清除全队战前料理" },
    );
  }

  setSlotTacticalItem(
    slotIndex: number,
    tacticalItemId: string | null,
    auto = false,
  ): TxId | null {
    if (slotIndex < 0 || slotIndex >= 4) return null;
    const opName = OPERATOR_META[this.slice.current.squad[slotIndex].operatorId].name;
    return this.updateSlot(
      slotIndex,
      {
        tacticalItemId: auto ? null : tacticalItemId,
        tacticalItemAuto: auto,
      },
      false,
      {
        label: auto
          ? `开启${opName}战术物品自动推荐`
          : tacticalItemId
            ? `指定${opName}战术物品`
            : `卸下${opName}战术物品`,
      },
    );
  }

  setSlotPrebattlePotion(
    slotIndex: number,
    prebattlePotionId: string | null,
    auto = false,
  ): TxId | null {
    if (slotIndex < 0 || slotIndex >= 4) return null;
    const opName = OPERATOR_META[this.slice.current.squad[slotIndex].operatorId].name;
    return this.updateSlot(
      slotIndex,
      {
        prebattlePotionId: auto ? null : prebattlePotionId,
        prebattlePotionAuto: auto,
      },
      false,
      {
        label: auto
          ? `开启${opName}战前料理自动推荐`
          : prebattlePotionId
            ? `指定${opName}战前料理`
            : `清除${opName}战前料理`,
      },
    );
  }

  clearAutoConsumables(): TxId | null {
    if (!this.hasAutoConsumables) return null;
    return this.setSquadAutoConsumablesScope("off");
  }

  clearManualConsumables(): TxId | null {
    if (this.state.squad.every((slot) => !slot.tacticalItemId && !slot.prebattlePotionId)) {
      return null;
    }
    return this.mutate(clearManualConsumablesInState, { label: "清除手动指定药品" });
  }

  clearAllConsumables(): TxId | null {
    if (
      this.state.squad.every(
        (slot) =>
          !slot.tacticalItemId &&
          !slot.prebattlePotionId &&
          !slot.tacticalItemAuto &&
          !slot.prebattlePotionAuto,
      )
    ) {
      return null;
    }
    return this.mutate(clearAllConsumablesInState, { label: "清除全队消耗品" });
  }

  replaceSlotOperator(slotIndex: number, operatorId: OperatorId): TxId | null {
    if (slotIndex < 0 || slotIndex >= 4) return null;
    const existingIdx = this.slice.current.squad.findIndex(
      (s) => s.operatorId === operatorId,
    );
    if (existingIdx === slotIndex) return null;
    if (existingIdx !== -1) {
      return this.swapSlots(slotIndex, existingIdx);
    }
    const nextOpName = OPERATOR_META[operatorId].name;
    return this.mutate(
      (prev) => {
        const replacement = createSlotUserInput(operatorId, {
          rosterEntry:
            prev.progressionSource === "roster" || prev.progressionSource === "custom"
              ? this.combatRoster[operatorId]
              : undefined,
        });
        return {
          ...prev,
          presetId: "custom",
          pinnedComboPriority: null,
          squad: mapTuple4(prev.squad, (s, idx) => (idx === slotIndex ? replacement : s)),
          customProgram: null,
        };
      },
      { label: `更换0${slotIndex + 1}号位为${nextOpName}` },
    );
  }

  swapSlots(fromIndex: number, toIndex: number, label?: string): TxId | null {
    if (
      fromIndex === toIndex ||
      fromIndex < 0 ||
      fromIndex >= 4 ||
      toIndex < 0 ||
      toIndex >= 4
    ) {
      return null;
    }
    const fromName = OPERATOR_META[this.slice.current.squad[fromIndex].operatorId].name;
    const toName = OPERATOR_META[this.slice.current.squad[toIndex].operatorId].name;
    return this.mutate(
      (prev) => ({
        ...prev,
        squad: mapTuple4(prev.squad, (s, idx) =>
          idx === fromIndex ? prev.squad[toIndex] : idx === toIndex ? prev.squad[fromIndex] : s,
        ),
      }),
      { label: label ?? `交换${fromName}与${toName}站位` },
    );
  }

  setSlotWeaponOverride(slotIndex: number, weaponId: string | null): TxId | null {
    if (slotIndex < 0 || slotIndex >= 4) return null;
    const opName = OPERATOR_META[this.slice.current.squad[slotIndex].operatorId].name;
    return this.updateSlot(slotIndex, { weaponOverride: weaponId }, false, {
      label: weaponId ? `指定${opName}武器` : `解锁${opName}武器`,
    });
  }

  setSlotSuitOverride(
    slotIndex: number,
    suitId: string | null,
    applyRecommendedPieces = false,
  ): TxId | null {
    if (slotIndex < 0 || slotIndex >= 4) return null;
    const opName = OPERATOR_META[this.slice.current.squad[slotIndex].operatorId].name;
    if (suitId === null) {
      return this.updateSlot(
        slotIndex,
        {
          suitOverride: null,
          equipOverrides: [null, null, null, null],
        },
        false,
        { label: `解锁${opName}金装` },
      );
    }
    if (applyRecommendedPieces) {
      const slot = this.workingSquad[slotIndex];
      const pieces = pickRecommendedEquipSetForSuit(slot, suitId);
      return this.updateSlot(
        slotIndex,
        {
          suitOverride: null,
          equipOverrides: [pieces[0], pieces[1], pieces[2], pieces[3]],
        },
        false,
        { label: `指定${opName}套装部件` },
      );
    }
    return this.updateSlot(
      slotIndex,
      {
        suitOverride: suitId,
        equipOverrides: [null, null, null, null],
      },
      false,
      { label: `指定${opName}套装` },
    );
  }

  setSlotEquipOverride(
    slotIndex: number,
    equipSlot: 0 | 1 | 2 | 3,
    equipId: string | null,
  ): TxId | null {
    if (slotIndex < 0 || slotIndex >= 4) return null;
    const prev = this.slice.current.squad[slotIndex];
    const opName = OPERATOR_META[prev.operatorId].name;
    const nextOverrides: [string | null, string | null, string | null, string | null] = [
      ...prev.equipOverrides,
    ];
    nextOverrides[equipSlot] = equipId;
    return this.updateSlot(
      slotIndex,
      {
        equipOverrides: nextOverrides,
        suitOverride: equipId ? null : prev.suitOverride,
      },
      false,
      { label: equipId ? `指定${opName}金装部件` : `解锁${opName}金装部件` },
    );
  }

  syncSlotFromRoster(slotIndex: number): TxId | null {
    if (slotIndex < 0 || slotIndex >= 4) return null;
    const slot = this.slice.current.squad[slotIndex];
    const entry = this.combatRoster[slot.operatorId];
    const opName = OPERATOR_META[slot.operatorId].name;
    if (!entry?.owned) {
      toast.info(`「${opName}」在干员名册中尚未标记为已持有`);
      return null;
    }
    if (this.slice.current.progressionSource === "roster") {
      const txId = this.updateSlot(
        slotIndex,
        {
          weaponOverride: null,
          suitOverride: null,
          equipOverrides: [null, null, null, null],
        },
        false,
        { label: `重置${opName}为名册配装` },
      );
      toastWithUndo(`已将「${opName}」重置为名册当前练度与配装`, txId, "success");
      return txId;
    }
    const validWpn = resolveValidRosterWeaponId(slot.operatorId, entry);
    const validEquips = resolveValidRosterEquipIds(entry);
    const txId = this.updateSlot(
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
      { label: `从名册同步${opName}` },
    );
    toastWithUndo(`已同步「${opName}」的名册练度与配装`, txId, "success");
    return txId;
  }

  saveSlotToRoster(slotIndex: number): TxId | null {
    if (slotIndex < 0 || slotIndex >= 4) return null;
    const resolved = this.resolvedSquad[slotIndex];
    const opName = OPERATOR_META[resolved.operatorId].name;
    const hasAllEquips = resolved.equipIds.every((id) => Boolean(id));
    const txId = appHistory.transaction(
      { label: `保存${opName}配装到名册` },
      () => {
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
          essenceStore.syncGraduationFromRanks(resolved.weaponId, flawless);
        }
      },
    );
    toastWithUndo(`已将「${opName}」当前练度与配装保存到干员名册`, txId, "success");
    return txId;
  }

  clearSlotOverrides(slotIndex: number): TxId | null {
    if (slotIndex < 0 || slotIndex >= 4) return null;
    const opName = OPERATOR_META[this.slice.current.squad[slotIndex].operatorId].name;
    return this.mutate(
      (prev) => ({
        ...prev,
        squad: mapTuple4(prev.squad, (s, idx) =>
          idx === slotIndex ? clearAllSlotOverrides(s, prev.gearScope) : s,
        ),
      }),
      { label: `解锁${opName}约束` },
    );
  }

  clearPinnedMainControl(): TxId | null {
    return this.setPinnedMainControl(null);
  }

  clearWeaponOverrides(): TxId | null {
    return this.mutate(
      (prev) => ({
        ...prev,
        squad: mapTuple4(prev.squad, (slot) => ({ ...slot, weaponOverride: null })),
      }),
      { label: "解除武器锁定" },
    );
  }

  clearEquipOverrides(): TxId | null {
    return this.mutate(
      (prev) => ({
        ...prev,
        squad: mapTuple4(prev.squad, (slot) => ({
          ...slot,
          suitOverride: null,
          equipOverrides: [null, null, null, null],
        })),
      }),
      { label: "解除金装锁定" },
    );
  }

  clearDerivedPolicies(): TxId | null {
    return this.mutate((prev) => ({ ...prev, derivedPolicies: {} }), {
      label: "清除高级约束",
    });
  }

  clearAllConstraints(): TxId | null {
    return this.mutate(resetCombatOverridesToAuto, { label: "解除全部排轴约束" });
  }

  lockCurrentLoadoutIntoOverrides(): TxId | null {
    const resolved = snapshotClone(this.resolvedSquad);
    const txId = this.mutate(
      (prev) => ({
        ...prev,
        squad: mapTuple4(prev.squad, (slot, idx) =>
          lockResolvedIntoUserInput(slot, resolved[idx], prev.gearScope),
        ),
      }),
      { label: "锁定当前推荐配装" },
    );
    toastWithUndo(CONSTRAINT_LABELS.loadoutLocked, txId, "success");
    return txId;
  }

  // --- Custom Program Editing ---

  private ensureEditableProgram(): ProgramInstruction[] {
    const cur = this.slice.current.customProgram;
    if (cur) return snapshotClone(cur);
    const auto = this.activeAutoSolution?.program ?? [];
    return snapshotClone(auto);
  }

  setCustomProgram(
    program: ProgramInstruction[] | null,
    meta?: TransactionMeta,
  ): TxId | null {
    return this.mutate(
      (prev) => ({
        ...prev,
        customProgram: program ? [...program] : null,
      }),
      meta ?? { label: program === null ? "恢复自动排轴" : "修改自定义排轴" },
    );
  }

  exitCustomProgram(): TxId | null {
    const txId = this.setCustomProgram(null, { label: "恢复自动排轴" });
    toastWithUndo("已恢复自动求解排轴", txId, "info");
    return txId;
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
    this.setCustomProgram(res.program, describeCustomProgramEditMeta(edit));
    return res.nextSelectedIndex;
  }

  applyTableWeapon(
    slotIndex: number,
    weaponId: string,
    weaponRanks?: [number, number, number],
  ): TxId | null {
    if (slotIndex < 0 || slotIndex >= 4) return null;
    const w = getCombatCatalog().weapons[weaponId];
    if (!w) return null;
    const opName = OPERATOR_META[this.workingSquad[slotIndex].operatorId].name;
    const verb =
      this.slice.current.gearScope === "weapons_and_equips" ? "锁定" : "更换";
    const txId = this.updateSlot(
      slotIndex,
      {
        weaponOverride: weaponId,
        ...(weaponRanks ? { weaponRanks } : {}),
      },
      Boolean(weaponRanks),
      { label: `为${opName}${verb}武器「${w.name}」` },
    );
    toastWithUndo(`已为 ${opName} ${verb}武器「${w.name}」`, txId, "success");
    return txId;
  }

  applyTableEquips(
    slotIndex: number,
    equipIds: [string, string, string, string],
    label: string,
  ): TxId | null {
    if (slotIndex < 0 || slotIndex >= 4) return null;
    const opName = OPERATOR_META[this.workingSquad[slotIndex].operatorId].name;
    const verb = this.slice.current.gearScope === "locked_only" ? "更换" : "锁定";
    const txId = this.updateSlot(
      slotIndex,
      {
        suitOverride: null,
        equipOverrides: [...equipIds],
      },
      false,
      { label: `为${opName}${verb}金装「${label}」` },
    );
    toastWithUndo(`已为 ${opName} ${verb}金装「${label}」`, txId, "success");
    return txId;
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
    this.enemyHpCurves = {};
    this.panelsResponse = null;
    this.customReplay = null;
    this.customReplayProgramKey = null;
    this.customGearRevision += 1;
    this.customOptimizedGear = null;
    this.slot0Cached = null;
    this.cancelSlot0Optimization();
    this.tables.invalidate();
    if (this.catalogReady) {
      toast.info("WASM 已热更新，正在重算", { id: "wasm-hmr", duration: 1800 });
      void this.syncCompute();
    }
  }

  dispose(): void {
    this.cancelSlot0Optimization();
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
