import {
  defaultWeaponForOperator,
  OPERATOR_ID,
  resolveOperatorId,
  type OperatorId,
} from "#lib/domains/operators/operators.gen";
import {
  clampEquipForge,
  clampPotential,
  clampSkillsForElite,
  clampStageAndLevel,
  clampWeaponRanks,
  decomposeWeaponRanks,
  weaponRanksForEssencePreset,
  weaponRanksFromRefine,
} from "#lib/domains/operators/progression";
import { weaponSkillCountFor } from "#lib/domains/roster/weapons";
import { isPlainObject } from "#lib/utils/json";
import { clamp, clampInt, mapTuple4 } from "#lib/utils/math";
import {
  getCombatCatalog,
  getCombatOperator,
  getEquipById,
  getPrebattlePotionById,
  getTacticalItemById,
  isCombatCatalogLoaded,
  type CombatCatalog,
} from "./catalog";
import {
  clearAllSlotOverrides,
  createSlotUserInput,
  hasAutoConsumables,
  resolveValidRosterEquipIds,
  resolveValidRosterWeaponId,
  toPlainSlotLoadoutInput,
  toSolverSlotInput,
} from "./loadout";
import { inspectSlotLocks } from "./locks";
import { getCombatPresets, isCombatPresetsLoaded } from "./presets";
import type {
  CombatPlannedGoalMap,
  CombatPlannedGoalOverlay,
  CombatPlannerState,
  CombatReplayRequest,
  CombatRosterEntry,
  CombatSolveRequest,
  CombatTablesRequest,
  CombatWeaponMap,
  CueConditionKind,
  DerivedMovePolicyMode,
  EnemyTargetConfig,
  GearScope,
  HoldKind,
  InstructionActionKind,
  ProgramInstruction,
  ProgressionSource,
  ResolvedSlotLoadout,
  RoleIntent,
  RosterStage,
  ScenarioMode,
  SceneConditions,
  SectionKind,
  SlotLoadoutInput,
  SlotRoleReport,
  SlotUserInput,
  TargetCount,
  TierKey,
  TierSolutionReport,
  WeaponCandidateInput,
  WeaponPoolMode,
} from "./types";

export const EXTRA_STAT_BOUNDS = {
  extraAtkPct: { min: -50, max: 500 },
  extraElemDmg: { min: -50, max: 500 },
  extraCritRate: { min: -50, max: 100 },
  extraCritDmg: { min: -50, max: 500 },
  extraUltCharge: { min: -50, max: 300 },
  extraArtsIntensity: { min: 0, max: 1000 },
} as const;

export type AutoConsumablesScopeMode = "all" | "tactical" | "potion" | "off";

const DEFAULT_PRESET_ID = "cryst_si_last_rite";
const ROLES = new Set<RoleIntent>(["auto", "primary_core", "sub_core", "pure_support"]);
const SCENARIOS = new Set<ScenarioMode>(["sustained", "hot_burst", "timed"]);
const TIERS = new Set<TierKey>(["easy", "standard", "limit"]);
const SOURCES = new Set<ProgressionSource>(["roster", "benchmark_01", "benchmark_56", "custom"]);
const ROSTER_STAGES = new Set<RosterStage>(["actual", "planned", "maxed"]);
const SCOPES = new Set<GearScope>(["keep_weapons", "weapons_and_equips", "locked_only"]);
const WEAPON_POOL_MODES = new Set<WeaponPoolMode>(["all", "owned"]);
const POLICIES = new Set<DerivedMovePolicyMode>(["auto", "prefer", "once_per_round", "forbid"]);
const ACTIONS = new Set<InstructionActionKind>([
  "battle",
  "combo",
  "ultimate",
  "plunge",
  "pickup",
  "switch_controller",
  "hold",
]);
const CUES = new Set<CueConditionKind>([
  "on_ready",
  "after_final_strike",
  "at_inflict_stacks",
  "at_break_stacks",
  "inside_field",
  "immediate",
]);
const HOLDS = new Set<HoldKind>(["max_stacks", "pool_settle", "custom_duration"]);
const SECTIONS = new Set<SectionKind>(["opener", "charge_loop", "charge_tail", "burst_payoff"]);

const inSet = <T extends string>(set: ReadonlySet<T>, v: unknown, fb: T): T =>
  typeof v === "string" && set.has(v as T) ? (v as T) : fb;
const finiteOr = (v: unknown, fb: number) => (typeof v === "number" && Number.isFinite(v) ? v : fb);
const optStr = (v: unknown): string | null => (typeof v === "string" && v.trim() ? v.trim() : null);

export const DEFAULT_PICKUP_FOOTWORK_MS = 1100;

export function sanitizeTargetCount(raw: unknown): TargetCount {
  const n = Math.round(Number(raw));
  return n === 2 || n === 3 || n === 4 ? n : 1;
}

export function sanitizeConditions(raw?: unknown): SceneConditions {
  const flags = isPlainObject(raw) ? raw : {};
  return {
    enemyAttacks: flags.enemyAttacks === true,
    enableFinisher: flags.enableFinisher === true,
    targetBelowHalfHp: flags.targetBelowHalfHp === true,
    allowTargetKill: flags.allowTargetKill === true,
    assumeOverheal: flags.assumeOverheal === true,
    pickupFootworkMs: clampInt(flags.pickupFootworkMs, 0, 5000, DEFAULT_PICKUP_FOOTWORK_MS),
  };
}

export function countActiveSceneConditions(conditions: SceneConditions): number {
  return (
    Number(conditions.enemyAttacks) +
    Number(conditions.enableFinisher) +
    Number(conditions.targetBelowHalfHp) +
    Number(conditions.allowTargetKill) +
    Number(conditions.assumeOverheal) +
    Number(conditions.pickupFootworkMs !== DEFAULT_PICKUP_FOOTWORK_MS)
  );
}

export function resolveTargetForEnemy(
  enemyId?: string,
  prev?: Partial<EnemyTargetConfig>,
): EnemyTargetConfig {
  const enemies = isCombatCatalogLoaded() ? getCombatCatalog().enemies : undefined;
  const e = enemies ? (enemies.find((x) => x.id === enemyId) ?? enemies[0]) : undefined;
  return {
    enemyId: e?.id ?? (enemyId || "dummy_standard"),
    level: clampInt(prev?.level, 1, 90, 90),
    def: e?.def ?? 100,
    poise: e?.poise ?? 280,
    res: e ? { ...e.res } : { Physical: 0, Fire: 0, Pulse: 0, Cryst: 0, Natural: 0 },
    targetCount: sanitizeTargetCount(prev?.targetCount),
    conditions: sanitizeConditions(prev?.conditions),
  };
}

export const defaultTargetConfig = (): EnemyTargetConfig => resolveTargetForEnemy();

export function resolveEffectiveRosterWeaponId(
  slot: Pick<SlotUserInput, "operatorId" | "weaponOverride">,
  rosterEntry?: CombatRosterEntry | null,
  plannedGoal?: CombatPlannedGoalOverlay | null,
): string {
  if (slot.weaponOverride) return slot.weaponOverride;
  if (plannedGoal?.includeWeapon && plannedGoal.weaponId) {
    if (!isCombatCatalogLoaded()) return plannedGoal.weaponId;
    const op = getCombatOperator(slot.operatorId);
    const wpn = getCombatCatalog().weapons[plannedGoal.weaponId];
    if (op && wpn && wpn.weaponType === op.weaponType) {
      return wpn.id;
    }
  }
  return (
    resolveValidRosterWeaponId(slot.operatorId, rosterEntry) ??
    defaultWeaponForOperator(slot.operatorId)
  );
}

function defaultBaselineWeaponRanks(weaponId: string): [number, number, number] {
  if (weaponId && isCombatCatalogLoaded()) {
    const wpn = getCombatCatalog().weapons[weaponId];
    if (wpn && wpn.rarity <= 3) {
      return [9, 9, 1];
    }
  }
  return [9, 9, 4];
}

function resolveWeaponStatsForPoolEntry(
  weaponId: string,
  armoryEntry: { level: number; ranks: readonly [number, number, number] },
  source: ProgressionSource,
  rosterStage: RosterStage,
  plannedWeaponLevel?: number,
): { weaponLevel: number; weaponRanks: [number, number, number] } {
  const skillCount = weaponSkillCountFor(weaponId);
  const defaultRanks = defaultBaselineWeaponRanks(weaponId);
  if (source === "benchmark_01") {
    return {
      weaponLevel: 90,
      weaponRanks: weaponRanksForEssencePreset("flawless", 0, skillCount),
    };
  }
  if (source === "benchmark_56") {
    return {
      weaponLevel: 90,
      weaponRanks: weaponRanksForEssencePreset("flawless", 5, skillCount),
    };
  }
  if (source === "roster" && rosterStage === "maxed") {
    const personalPot = decomposeWeaponRanks(armoryEntry.ranks, skillCount).potential;
    return {
      weaponLevel: 90,
      weaponRanks: weaponRanksForEssencePreset("flawless", personalPot, skillCount),
    };
  }
  const actualLevel = clampInt(armoryEntry.level, 1, 90, 90);
  const weaponLevel =
    source === "roster" && rosterStage === "planned" && plannedWeaponLevel !== undefined
      ? Math.max(actualLevel, clampInt(plannedWeaponLevel, 1, 90, actualLevel))
      : actualLevel;
  return {
    weaponLevel,
    weaponRanks: clampWeaponRanks(armoryEntry.ranks, defaultRanks),
  };
}

function resolveRosterWeaponStats(
  slot: Pick<SlotUserInput, "operatorId" | "weaponOverride">,
  rosterEntry: CombatRosterEntry | undefined,
  weapons?: CombatWeaponMap,
  rosterStage: RosterStage = "actual",
  plannedGoal?: CombatPlannedGoalOverlay | null,
): { weaponLevel: number; weaponRanks: [number, number, number] } {
  const effectiveWeaponId = resolveEffectiveRosterWeaponId(slot, rosterEntry, plannedGoal);
  const defaultRanks = defaultBaselineWeaponRanks(effectiveWeaponId);
  const skillCount = weaponSkillCountFor(effectiveWeaponId);
  const armoryEntry = effectiveWeaponId ? weapons?.[effectiveWeaponId] : undefined;
  const plannedLv =
    rosterStage === "planned" &&
    plannedGoal?.includeWeapon &&
    (!plannedGoal.weaponId || plannedGoal.weaponId === effectiveWeaponId)
      ? plannedGoal.weaponLevel
      : undefined;

  if (armoryEntry?.owned) {
    return resolveWeaponStatsForPoolEntry(
      effectiveWeaponId,
      armoryEntry,
      "roster",
      rosterStage,
      plannedLv,
    );
  }
  if (
    slot.weaponOverride === null &&
    rosterEntry?.owned &&
    resolveValidRosterWeaponId(slot.operatorId, rosterEntry) !== null &&
    resolveValidRosterWeaponId(slot.operatorId, rosterEntry) === effectiveWeaponId
  ) {
    return resolveWeaponStatsForPoolEntry(
      effectiveWeaponId,
      {
        level: rosterEntry.weaponLevel,
        ranks: rosterEntry.weaponRanks ?? defaultRanks,
      },
      "roster",
      rosterStage,
      plannedLv,
    );
  }
  if (rosterStage === "maxed") {
    return {
      weaponLevel: 90,
      weaponRanks: weaponRanksForEssencePreset("flawless", 0, skillCount),
    };
  }
  return {
    weaponLevel: plannedLv !== undefined ? clampInt(plannedLv, 1, 90, 90) : 90,
    weaponRanks: defaultRanks,
  };
}

export function applyProgressionSourceToSquad(
  squad: CombatPlannerState["squad"],
  source: ProgressionSource,
  roster?: Readonly<Partial<Record<OperatorId, CombatRosterEntry>>>,
  opts?: {
    materializeRosterWeapon?: boolean;
    weapons?: CombatWeaponMap;
    rosterStage?: RosterStage;
    plannedGoals?: CombatPlannedGoalMap;
  },
): CombatPlannerState["squad"] {
  if (source === "custom") {
    return mapTuple4(squad, (s) => ({ ...s }));
  }
  if (source === "roster") {
    const stage: RosterStage = opts?.rosterStage ?? "actual";
    return mapTuple4(squad, (slot) => {
      const r = roster?.[slot.operatorId];
      const plannedGoal = stage === "planned" ? opts?.plannedGoals?.[slot.operatorId] : undefined;
      const { weaponLevel, weaponRanks } = resolveRosterWeaponStats(
        slot,
        r,
        opts?.weapons,
        stage,
        plannedGoal,
      );
      if (stage === "maxed") {
        const rosterWeapon =
          opts?.materializeRosterWeapon && slot.weaponOverride === null
            ? resolveValidRosterWeaponId(slot.operatorId, r)
            : null;
        return {
          ...slot,
          elite: 4,
          level: 90,
          potential: r?.owned ? clampPotential(r.potential, 0) : 0,
          skillLevels: [12, 12, 12, 12],
          weaponLevel,
          weaponRanks,
          equipForge: 3,
          ...(rosterWeapon ? { weaponOverride: rosterWeapon } : {}),
        };
      }
      if (!r?.owned) {
        if (plannedGoal) {
          const { level, stage: elite } = clampStageAndLevel(
            plannedGoal.level,
            plannedGoal.elite,
            90,
            4,
          );
          return {
            ...slot,
            elite,
            level,
            potential: 0,
            skillLevels: clampSkillsForElite(plannedGoal.skills, elite, 12),
            weaponLevel,
            weaponRanks,
            equipForge: 3,
          };
        }
        return {
          ...slot,
          elite: 4,
          level: 90,
          potential: 0,
          skillLevels: [12, 12, 12, 12],
          weaponLevel,
          weaponRanks,
          equipForge: 3,
        };
      }
      const actualStage = clampStageAndLevel(r.level, r.elite, slot.level, slot.elite);
      let elite = actualStage.stage;
      let level = actualStage.level;
      let skillLevels = clampSkillsForElite(r.skills, elite, 12);
      if (plannedGoal) {
        const goalStage = clampStageAndLevel(plannedGoal.level, plannedGoal.elite, level, elite);
        elite = Math.max(elite, goalStage.stage);
        level = Math.max(level, goalStage.level);
        const goalSkills = clampSkillsForElite(plannedGoal.skills, elite, 12);
        skillLevels = mapTuple4(skillLevels, (lv, i) => Math.max(lv, goalSkills[i]));
      }
      const validPlannedWeapon =
        plannedGoal?.includeWeapon && plannedGoal.weaponId
          ? resolveValidRosterWeaponId(slot.operatorId, {
              ...r,
              weaponId: plannedGoal.weaponId,
            })
          : null;
      const rosterWeapon =
        opts?.materializeRosterWeapon && slot.weaponOverride === null
          ? (validPlannedWeapon ?? resolveValidRosterWeaponId(slot.operatorId, r))
          : null;
      const rosterEquips =
        opts?.materializeRosterWeapon &&
        slot.suitOverride === null &&
        slot.equipOverrides.every((ov) => ov === null)
          ? resolveValidRosterEquipIds(r)
          : null;
      return {
        ...slot,
        elite,
        level,
        potential: clampPotential(r.potential, 0),
        skillLevels,
        weaponLevel,
        weaponRanks,
        equipForge: clampEquipForge(r.equipForge, 3),
        ...(rosterWeapon ? { weaponOverride: rosterWeapon } : {}),
        ...(rosterEquips ? { equipOverrides: rosterEquips } : {}),
      };
    });
  }
  const is56 = source === "benchmark_56";
  return mapTuple4(squad, (slot) => ({
    ...slot,
    elite: 4,
    level: 90,
    potential: (is56 ? 5 : 0) as 0 | 1 | 2 | 3 | 4 | 5,
    skillLevels: [12, 12, 12, 12],
    weaponLevel: 90,
    weaponRanks: weaponRanksFromRefine(is56 ? 6 : 1),
    equipForge: 3,
  }));
}

export function countSquadRosterDiffs(
  state: CombatPlannerState,
  workingSquad: CombatPlannerState["squad"],
  roster?: Readonly<Partial<Record<OperatorId, CombatRosterEntry>>>,
  weapons?: CombatWeaponMap,
): number {
  if (state.progressionSource === "roster" || !roster) return 0;
  const rosterSquad = applyProgressionSourceToSquad(state.squad, "roster", roster, { weapons });
  let diffCount = 0;
  for (let i = 0; i < 4; i += 1) {
    const slot = state.squad[i];
    const cur = workingSquad[i];
    const ros = rosterSquad[i];
    const curWpnId = slot.weaponOverride ?? defaultWeaponForOperator(slot.operatorId);
    const rosWpnId = resolveEffectiveRosterWeaponId(slot, roster[slot.operatorId]);
    const hasDiff =
      cur.potential !== ros.potential ||
      cur.level !== ros.level ||
      cur.elite !== ros.elite ||
      cur.equipForge !== ros.equipForge ||
      cur.weaponLevel !== ros.weaponLevel ||
      cur.skillLevels.some((lv, k) => lv !== ros.skillLevels[k]) ||
      cur.weaponRanks.some((rk, k) => rk !== ros.weaponRanks[k]) ||
      (slot.weaponOverride === null && curWpnId !== rosWpnId);
    if (hasDiff) diffCount += 1;
  }
  return diffCount;
}

/**
 * Pure state transition when switching gear automation scope:
 * - Narrowing (`weapons_and_equips -> keep_weapons`, `* -> locked_only`) freezes resolved picks as overrides.
 * - Widening (`locked_only -> keep_weapons`, `* -> weapons_and_equips`) clears stale overrides on newly automated axes.
 */
export function transitionGearScope(
  prev: CombatPlannerState,
  gearScope: GearScope,
  resolved: readonly [
    ResolvedSlotLoadout,
    ResolvedSlotLoadout,
    ResolvedSlotLoadout,
    ResolvedSlotLoadout,
  ],
  hasSolverLoadout: boolean,
): CombatPlannerState {
  if (gearScope === prev.gearScope) return prev;
  if (gearScope === "locked_only" && hasSolverLoadout) {
    return {
      ...prev,
      gearScope,
      squad: mapTuple4(prev.squad, (slot, idx) => ({
        ...slot,
        weaponOverride: slot.weaponOverride ?? (resolved[idx].weaponId || null),
        suitOverride: null,
        equipOverrides: mapTuple4(
          slot.equipOverrides,
          (ov, i) => ov ?? (resolved[idx].equipIds[i] || null),
        ),
      })),
    };
  }
  if (
    gearScope === "keep_weapons" &&
    prev.gearScope === "weapons_and_equips" &&
    hasSolverLoadout
  ) {
    return {
      ...prev,
      gearScope,
      squad: mapTuple4(prev.squad, (slot, idx) => ({
        ...slot,
        weaponOverride: slot.weaponOverride ?? (resolved[idx].weaponId || null),
      })),
    };
  }
  if (gearScope === "keep_weapons" && prev.gearScope === "locked_only") {
    return {
      ...prev,
      gearScope,
      squad: mapTuple4(prev.squad, (slot) => ({
        ...slot,
        suitOverride: null,
        equipOverrides: [null, null, null, null],
      })),
    };
  }
  if (gearScope === "weapons_and_equips") {
    const unlockEquips = prev.gearScope === "locked_only";
    return {
      ...prev,
      gearScope,
      squad: mapTuple4(prev.squad, (slot) => ({
        ...slot,
        weaponOverride: null,
        ...(unlockEquips
          ? {
              suitOverride: null,
              equipOverrides: [null, null, null, null] as [
                string | null,
                string | null,
                string | null,
                string | null,
              ],
            }
          : {}),
      })),
    };
  }
  return { ...prev, gearScope };
}

export function applyAutoConsumablesScope(
  prev: CombatPlannerState,
  mode: AutoConsumablesScopeMode,
  tacticalEligible?: readonly boolean[],
): CombatPlannerState {
  return {
    ...prev,
    squad: mapTuple4(prev.squad, (slot, idx) => {
      const allowTactical = tacticalEligible ? tacticalEligible[idx] !== false : true;
      if (mode === "off") {
        return { ...slot, tacticalItemAuto: false, prebattlePotionAuto: false };
      }
      if (mode === "all") {
        return {
          ...slot,
          tacticalItemAuto:
            allowTactical && slot.tacticalItemId === null ? true : slot.tacticalItemAuto,
          prebattlePotionAuto:
            slot.prebattlePotionId === null ? true : slot.prebattlePotionAuto,
        };
      }
      if (mode === "tactical") {
        return {
          ...slot,
          tacticalItemAuto:
            allowTactical && slot.tacticalItemId === null ? true : slot.tacticalItemAuto,
          prebattlePotionAuto: false,
        };
      }
      return {
        ...slot,
        tacticalItemAuto: false,
        prebattlePotionAuto: slot.prebattlePotionId === null ? true : slot.prebattlePotionAuto,
      };
    }),
  };
}

export function applyPrebattlePotionToAllSlots(
  prev: CombatPlannerState,
  prebattlePotionId: string | null,
): CombatPlannerState {
  return {
    ...prev,
    squad: mapTuple4(prev.squad, (slot) => ({
      ...slot,
      prebattlePotionId,
      prebattlePotionAuto: false,
    })),
  };
}

export function clearManualConsumablesInState(prev: CombatPlannerState): CombatPlannerState {
  return {
    ...prev,
    squad: mapTuple4(prev.squad, (slot) => ({
      ...slot,
      tacticalItemId: null,
      prebattlePotionId: null,
    })),
  };
}

export function clearAllConsumablesInState(prev: CombatPlannerState): CombatPlannerState {
  return {
    ...prev,
    squad: mapTuple4(prev.squad, (slot) => ({
      ...slot,
      tacticalItemId: null,
      tacticalItemAuto: false,
      prebattlePotionId: null,
      prebattlePotionAuto: false,
    })),
  };
}

export function haveConsumablesChanged(
  prevSquad: CombatPlannerState["squad"],
  nextSquad: CombatPlannerState["squad"],
): boolean {
  return prevSquad.some(
    (slot, idx) =>
      slot.tacticalItemId !== nextSquad[idx].tacticalItemId ||
      slot.prebattlePotionId !== nextSquad[idx].prebattlePotionId ||
      slot.tacticalItemAuto !== nextSquad[idx].tacticalItemAuto ||
      slot.prebattlePotionAuto !== nextSquad[idx].prebattlePotionAuto,
  );
}

function buildTargetInput(target: EnemyTargetConfig): EnemyTargetConfig {
  return {
    ...target,
    res: { ...target.res },
    conditions: { ...target.conditions },
    targetCount: sanitizeTargetCount(target.targetCount),
  };
}

function effectiveWindowSeconds(state: CombatPlannerState): number {
  return state.scenario === "hot_burst" ? state.hotBurstSeconds : state.timedSeconds;
}

function buildExecBase(
  state: CombatPlannerState,
  opts: {
    squad: readonly (ResolvedSlotLoadout | SlotLoadoutInput)[];
    mainControlOperatorId?: OperatorId;
    program: ProgramInstruction[];
  },
) {
  const plainSquad = opts.squad.map(toPlainSlotLoadoutInput);
  const firstId = resolveOperatorId(plainSquad[0]?.operatorId) ?? OPERATOR_ID.endministrator;
  const id: OperatorId = opts.mainControlOperatorId ?? state.pinnedMainControl ?? firstId;
  return {
    squad: plainSquad,
    target: buildTargetInput(state.target),
    scenario: state.scenario,
    timedSeconds: effectiveWindowSeconds(state),
    mainControlOperatorId: id,
    program: opts.program,
  };
}

function buildOwnedWeaponPoolForSlot(
  operatorId: OperatorId,
  weapons: CombatWeaponMap,
  source: ProgressionSource,
  rosterStage: RosterStage,
  plannedGoal?: CombatPlannedGoalOverlay | null,
): WeaponCandidateInput[] {
  if (!isCombatCatalogLoaded()) return [];
  const catalog = getCombatCatalog();
  const op = catalog.operators[operatorId];
  if (!op) return [];
  const pool: WeaponCandidateInput[] = [];
  for (const [wid, entry] of Object.entries(weapons)) {
    if (!entry?.owned || (entry.count ?? 1) <= 0) continue;
    const wMeta = catalog.weapons[wid];
    if (!wMeta || wMeta.weaponType !== op.weaponType) continue;
    const plannedLv =
      plannedGoal?.includeWeapon && plannedGoal.weaponId === wid
        ? plannedGoal.weaponLevel
        : undefined;
    const stats = resolveWeaponStatsForPoolEntry(wid, entry, source, rosterStage, plannedLv);
    pool.push({
      weaponId: wid,
      weaponLevel: stats.weaponLevel,
      weaponRanks: stats.weaponRanks,
    });
  }
  pool.sort((a, b) => a.weaponId.localeCompare(b.weaponId));
  return pool;
}

function buildWeaponCopyLimits(weapons: CombatWeaponMap): Record<string, number> {
  const limits: Record<string, number> = {};
  for (const [wid, entry] of Object.entries(weapons)) {
    if (!entry?.owned) continue;
    const count = Math.max(1, Math.min(99, Math.round(entry.count ?? 1)));
    limits[wid] = count;
  }
  return limits;
}

export function buildCombatSolveRequest(
  state: CombatPlannerState,
  roster?: Readonly<Partial<Record<OperatorId, CombatRosterEntry>>>,
  options?: {
    pinCurrentProgram?: boolean;
    weapons?: CombatWeaponMap;
    plannedGoals?: CombatPlannedGoalMap;
  },
): CombatSolveRequest {
  const workingSquad = applyProgressionSourceToSquad(state.squad, state.progressionSource, roster, {
    weapons: options?.weapons,
    rosterStage: state.rosterStage,
    plannedGoals: options?.plannedGoals,
  });
  const useRosterWeapons = state.progressionSource === "roster" && Boolean(roster);
  const useOwnedPool =
    state.gearScope === "weapons_and_equips" &&
    state.weaponPoolMode === "owned" &&
    Boolean(options?.weapons);
  const weaponCopyLimits =
    useOwnedPool && state.weaponCopyStrict && options?.weapons
      ? buildWeaponCopyLimits(options.weapons)
      : undefined;

  return {
    squad: workingSquad.map((slot) => {
      const r = useRosterWeapons ? roster?.[slot.operatorId] : undefined;
      const plannedGoal =
        useRosterWeapons && state.rosterStage === "planned"
          ? options?.plannedGoals?.[slot.operatorId]
          : undefined;
      const base = toSolverSlotInput(
        slot,
        useRosterWeapons ? resolveEffectiveRosterWeaponId(slot, r, plannedGoal) : null,
        r ? resolveValidRosterEquipIds(r) : null,
      );
      if (useOwnedPool && !base.weaponLocked && options?.weapons) {
        base.weaponPool = buildOwnedWeaponPoolForSlot(
          slot.operatorId,
          options.weapons,
          state.progressionSource,
          state.rosterStage,
          plannedGoal,
        );
      }
      return base;
    }),
    target: buildTargetInput(state.target),
    scenario: state.scenario,
    timedSeconds: effectiveWindowSeconds(state),
    gearScope: state.gearScope,
    autoConsumables: hasAutoConsumables(workingSquad),
    pinnedMainControl: state.pinnedMainControl,
    ...(state.pinnedComboPriority && state.pinnedComboPriority.length >= 2
      ? { pinnedComboPriority: [...state.pinnedComboPriority] }
      : {}),
    ...(weaponCopyLimits ? { weaponCopyLimits } : {}),
    derivedPolicies: Object.entries(state.derivedPolicies)
      .filter(([, m]) => m && m !== "auto")
      .sort(([a], [b]) => a.localeCompare(b))
      .map(([key, mode]) => ({ key, mode })),
    ...(options?.pinCurrentProgram && state.customProgram
      ? { pinnedProgram: state.customProgram }
      : {}),
  };
}

export function solveContextSignature(
  state: CombatPlannerState,
  request: CombatSolveRequest,
): string {
  // `target.level` only scales enemy max HP (`hpCutPct`) in Rust `trace.rs` and has zero
  // effect on DPS, rotation, or gear choices. Exclude it so level edits refresh in 0ms.
  const levelAgnosticRequest: CombatSolveRequest = {
    ...request,
    target: { ...request.target, level: 0 },
  };
  return JSON.stringify([
    state.progressionSource,
    state.rosterStage,
    state.weaponPoolMode,
    state.weaponCopyStrict,
    state.timedSeconds,
    state.hotBurstSeconds,
    levelAgnosticRequest,
  ]);
}

/**
 * Determines whether changing enemy target stats (enemyId / def / poise / res) requires a
 * background full solve after the instant `<10ms` replay refresh.
 * Returns `false` under `locked_only` or when poise is unchanged and all 5 elemental resistance
 * multipliers scale by a uniform ratio (or only defense changed).
 */
export function needsFullSolveForTargetChange(
  prev: EnemyTargetConfig,
  next: EnemyTargetConfig,
  gearScope: GearScope,
): boolean {
  if (gearScope === "locked_only") return false;
  if (Math.abs(prev.poise - next.poise) > 1e-6) return true;
  const elems = ["Physical", "Fire", "Pulse", "Cryst", "Natural"] as const;
  let refRatio: number | null = null;
  for (const el of elems) {
    const prevMult = Math.max(0.05, 1 - prev.res[el] / 100);
    const nextMult = Math.max(0.05, 1 - next.res[el] / 100);
    const ratio = nextMult / prevMult;
    if (refRatio === null) {
      refRatio = ratio;
    } else if (Math.abs(ratio - refRatio) > 1e-4) {
      return true;
    }
  }
  return false;
}

export function buildCombatReplayRequest(
  state: CombatPlannerState,
  opts: {
    squad: readonly (ResolvedSlotLoadout | SlotLoadoutInput)[];
    mainControlOperatorId?: OperatorId;
    program: ProgramInstruction[];
    autoSolution?: TierSolutionReport | null;
    resolvedRoles?: readonly SlotRoleReport[];
  },
): CombatReplayRequest {
  const auto = opts.autoSolution;
  const roles = opts.resolvedRoles?.length ? opts.resolvedRoles : auto?.resolvedRoles;
  return {
    ...buildExecBase(state, opts),
    ...(state.pinnedComboPriority && state.pinnedComboPriority.length >= 2
      ? { pinnedComboPriority: [...state.pinnedComboPriority] }
      : {}),
    tier: state.activeTier,
    resolvedRoles: roles?.length ? roles.map((role) => role.resolved) : undefined,
    benchmarkProgram: auto?.feasible ? auto.program : undefined,
  };
}

export function buildCombatTablesRequest(
  state: CombatPlannerState,
  opts: {
    squad: readonly (ResolvedSlotLoadout | SlotLoadoutInput)[];
    mainControlOperatorId?: OperatorId;
    focusSlot: number;
    program: ProgramInstruction[];
  },
): CombatTablesRequest {
  return { ...buildExecBase(state, opts), focusSlot: clampInt(opts.focusSlot, 0, 3, 0) };
}

export function createDefaultCombatState(
  roster?: Readonly<Partial<Record<OperatorId, CombatRosterEntry>>>,
  opts?: { defaultToRoster?: boolean },
): CombatPlannerState {
  const preset = isCombatPresetsLoaded() ? getCombatPresets()[0] : undefined;
  const squad: CombatPlannerState["squad"] = preset
    ? preset.buildSquad(roster)
    : [
        createSlotUserInput(OPERATOR_ID.si),
        createSlotUserInput(OPERATOR_ID.last_rite),
        createSlotUserInput(OPERATOR_ID.tangtang),
        createSlotUserInput(OPERATOR_ID.arcane),
      ];
  return {
    version: 10,
    presetId: preset?.id ?? DEFAULT_PRESET_ID,
    scenario: "sustained",
    hotBurstSeconds: 20,
    timedSeconds: 45,
    activeTier: "standard",
    progressionSource: opts?.defaultToRoster ? "roster" : "benchmark_01",
    rosterStage: "actual",
    gearScope: "keep_weapons",
    weaponPoolMode: "all",
    weaponCopyStrict: false,
    pinnedMainControl: null,
    pinnedComboPriority: null,
    squad,
    target: defaultTargetConfig(),
    derivedPolicies: {},
    customProgram: null,
  };
}

export function sanitizePinnedComboPriority(
  raw: unknown,
  squad: readonly Pick<SlotUserInput, "operatorId">[],
): OperatorId[] | null {
  if (!Array.isArray(raw) || raw.length !== squad.length) return null;
  const squadSet = new Set<OperatorId>(squad.map((s) => s.operatorId));
  const out: OperatorId[] = [];
  const seen = new Set<OperatorId>();
  for (const item of raw) {
    const id = resolveOperatorId(optStr(item));
    if (!id || !squadSet.has(id) || seen.has(id)) return null;
    seen.add(id);
    out.push(id);
  }
  return out.length === squad.length ? out : null;
}

function validateOverrides(
  wOv: string | null,
  sOv: string | null,
  eqOv: readonly [string | null, string | null, string | null, string | null],
  catalog: CombatCatalog | null,
) {
  return {
    weaponOverride: wOv && (!catalog || Boolean(catalog.weapons[wOv])) ? wOv : null,
    suitOverride:
      sOv && (!catalog || Boolean(catalog.suits[sOv]) || sOv === "__scatter__") ? sOv : null,
    equipOverrides: mapTuple4(eqOv, (id) =>
      id && (!catalog || Boolean(getEquipById(id))) ? id : null,
    ),
  };
}

function sanitizeConsumableId(raw: unknown, lookup: (id: string) => unknown): string | null {
  const id = optStr(raw);
  return id && (!isCombatCatalogLoaded() || lookup(id)) ? id : null;
}

function sanitizeConsumables(slot: Record<string, unknown> | SlotUserInput) {
  const tacticalItemAuto = slot.tacticalItemAuto === true;
  const prebattlePotionAuto = slot.prebattlePotionAuto === true;
  return {
    tacticalItemId: tacticalItemAuto
      ? null
      : sanitizeConsumableId(slot.tacticalItemId, getTacticalItemById),
    tacticalItemAuto,
    prebattlePotionId: prebattlePotionAuto
      ? null
      : sanitizeConsumableId(slot.prebattlePotionId, getPrebattlePotionById),
    prebattlePotionAuto,
  };
}

export function sanitizeProgram(
  raw: unknown,
  squad: readonly Pick<SlotUserInput, "operatorId">[],
): ProgramInstruction[] | null {
  if (!Array.isArray(raw)) return null;
  const out: ProgramInstruction[] = [];
  for (const item of raw) {
    if (!isPlainObject(item)) continue;
    if (typeof item.action !== "string" || !ACTIONS.has(item.action as InstructionActionKind)) continue;
    const action = item.action as InstructionActionKind;
    const opId = resolveOperatorId(optStr(item.operatorId));
    if (!opId) continue;
    const slot = squad.findIndex((s) => s.operatorId === opId);
    const formId = optStr(item.formId) ?? undefined;
    const rawHoldKind = typeof item.holdKind === "string" ? item.holdKind : undefined;
    const holdKind: HoldKind | undefined =
      action !== "hold"
        ? undefined
        : rawHoldKind && HOLDS.has(rawHoldKind as HoldKind)
          ? (rawHoldKind as HoldKind)
          : "custom_duration";
    const holdMs =
      action === "hold" && holdKind === "custom_duration"
        ? clampInt(item.holdMs, 100, 20000, 1500)
        : typeof item.holdMs === "number"
          ? clampInt(item.holdMs, 100, 20000, 1500)
          : undefined;
    out.push({
      slot: slot >= 0 ? slot : clampInt(item.slot, 0, 3, 0),
      operatorId: opId,
      action,
      ...(formId ? { formId } : {}),
      cue: inSet(CUES, item.cue, "on_ready"),
      cueValue: clampInt(item.cueValue, 0, 255, 0),
      ...(holdKind ? { holdKind } : {}),
      ...(holdMs !== undefined ? { holdMs } : {}),
      section: inSet(SECTIONS, item.section, "charge_loop"),
      loopRound: clampInt(item.loopRound, 0, 255, 0),
    });
  }
  return raw.length === 0 || out.length > 0 ? out : null;
}

export function sanitizeCombatState(
  raw: unknown,
  roster?: Readonly<Partial<Record<OperatorId, CombatRosterEntry>>>,
): CombatPlannerState {
  const fb = createDefaultCombatState(roster);
  if (!isPlainObject(raw)) return fb;
  if (raw.version !== undefined && raw.version !== 10) return fb;

  const catalog = isCombatCatalogLoaded() ? getCombatCatalog() : null;
  const rawSquad = Array.isArray(raw.squad) && raw.squad.length === 4 ? raw.squad : null;
  const squad: CombatPlannerState["squad"] = rawSquad
    ? mapTuple4(fb.squad, (fallbackSlot, idx) => {
        const entry = rawSquad[idx];
        if (!isPlainObject(entry)) return fallbackSlot;
        const opId = resolveOperatorId(optStr(entry.operatorId));
        if (!opId) return fallbackSlot;
        const { level, stage: elite } = clampStageAndLevel(entry.level, entry.elite, 90, 4);
        const eqOv = Array.isArray(entry.equipOverrides) ? entry.equipOverrides : [];
        const rawEqTuple: [string | null, string | null, string | null, string | null] = [
          optStr(eqOv[0]),
          optStr(eqOv[1]),
          optStr(eqOv[2]),
          optStr(eqOv[3]),
        ];
        return {
          operatorId: opId,
          level,
          elite,
          potential: clampPotential(entry.potential, 0),
          skillLevels: clampSkillsForElite(entry.skillLevels, elite, 12),
          weaponLevel: clampInt(entry.weaponLevel, 1, 90, 90),
          weaponRanks: clampWeaponRanks(entry.weaponRanks, [9, 9, 4]),
          equipForge: clampEquipForge(entry.equipForge, 3),
          roleIntent: inSet(ROLES, entry.roleIntent, "auto"),
          ...validateOverrides(
            optStr(entry.weaponOverride),
            optStr(entry.suitOverride),
            rawEqTuple,
            catalog,
          ),
          ...sanitizeConsumables(entry),
          extraAtkPct: clamp(
            finiteOr(entry.extraAtkPct, 0),
            EXTRA_STAT_BOUNDS.extraAtkPct.min,
            EXTRA_STAT_BOUNDS.extraAtkPct.max,
          ),
          extraElemDmg: clamp(
            finiteOr(entry.extraElemDmg, 0),
            EXTRA_STAT_BOUNDS.extraElemDmg.min,
            EXTRA_STAT_BOUNDS.extraElemDmg.max,
          ),
          extraCritRate: clamp(
            finiteOr(entry.extraCritRate, 0),
            EXTRA_STAT_BOUNDS.extraCritRate.min,
            EXTRA_STAT_BOUNDS.extraCritRate.max,
          ),
          extraCritDmg: clamp(
            finiteOr(entry.extraCritDmg, 0),
            EXTRA_STAT_BOUNDS.extraCritDmg.min,
            EXTRA_STAT_BOUNDS.extraCritDmg.max,
          ),
          extraUltCharge: clamp(
            finiteOr(entry.extraUltCharge, 0),
            EXTRA_STAT_BOUNDS.extraUltCharge.min,
            EXTRA_STAT_BOUNDS.extraUltCharge.max,
          ),
          extraArtsIntensity: clamp(
            finiteOr(entry.extraArtsIntensity, 0),
            EXTRA_STAT_BOUNDS.extraArtsIntensity.min,
            EXTRA_STAT_BOUNDS.extraArtsIntensity.max,
          ),
        };
      })
    : fb.squad;

  const pinId = resolveOperatorId(optStr(raw.pinnedMainControl));
  const rawTarget = isPlainObject(raw.target) ? raw.target : {};
  const bt = resolveTargetForEnemy(optStr(rawTarget.enemyId) ?? fb.target.enemyId);
  const rr = isPlainObject(rawTarget.res) ? rawTarget.res : {};
  const cRes = (v: unknown, d: number) => clamp(finiteOr(v, d), -80, 90);
  const derivedPolicies: Record<string, DerivedMovePolicyMode> = {};
  if (isPlainObject(raw.derivedPolicies)) {
    for (const [k, v] of Object.entries(raw.derivedPolicies)) {
      if (POLICIES.has(v as DerivedMovePolicyMode)) derivedPolicies[k] = v as DerivedMovePolicyMode;
    }
  }
  return {
    version: 10,
    presetId: optStr(raw.presetId) ?? fb.presetId,
    scenario: inSet(SCENARIOS, raw.scenario, "sustained"),
    hotBurstSeconds: clampInt(raw.hotBurstSeconds, 3, 300, 20),
    timedSeconds: clampInt(raw.timedSeconds, 3, 300, 45),
    activeTier: inSet(TIERS, raw.activeTier, "standard"),
    progressionSource: inSet(SOURCES, raw.progressionSource, "benchmark_01"),
    rosterStage: inSet(ROSTER_STAGES, raw.rosterStage, "actual"),
    gearScope: inSet(SCOPES, raw.gearScope, "keep_weapons"),
    weaponPoolMode: inSet(WEAPON_POOL_MODES, raw.weaponPoolMode, "all"),
    weaponCopyStrict: raw.weaponCopyStrict === true,
    pinnedMainControl: pinId && squad.some((s) => s.operatorId === pinId) ? pinId : null,
    pinnedComboPriority: sanitizePinnedComboPriority(raw.pinnedComboPriority, squad),
    squad,
    target: {
      enemyId: bt.enemyId,
      level: clampInt(rawTarget.level, 1, 90, 90),
      def: clamp(finiteOr(rawTarget.def, bt.def), 0, 2000),
      poise: clamp(finiteOr(rawTarget.poise, bt.poise), 0, 10000),
      res: {
        Physical: cRes(rr.Physical, bt.res.Physical),
        Fire: cRes(rr.Fire, bt.res.Fire),
        Pulse: cRes(rr.Pulse, bt.res.Pulse),
        Cryst: cRes(rr.Cryst, bt.res.Cryst),
        Natural: cRes(rr.Natural, bt.res.Natural),
      },
      targetCount: sanitizeTargetCount(rawTarget.targetCount),
      conditions: sanitizeConditions(rawTarget.conditions),
    },
    derivedPolicies,
    customProgram: sanitizeProgram(raw.customProgram, squad),
  };
}

export function hydrateCombatStateWithCatalog(
  state: CombatPlannerState,
  _roster?: Readonly<Partial<Record<OperatorId, CombatRosterEntry>>>,
): CombatPlannerState {
  if (!isCombatCatalogLoaded()) return state;
  const catalog = getCombatCatalog();
  let changed = false;
  const squad = mapTuple4(state.squad, (slot) => {
    const next = validateOverrides(slot.weaponOverride, slot.suitOverride, slot.equipOverrides, catalog);
    const consumables = sanitizeConsumables(slot);
    if (
      next.weaponOverride !== slot.weaponOverride ||
      next.suitOverride !== slot.suitOverride ||
      next.equipOverrides.some((v, i) => v !== slot.equipOverrides[i]) ||
      consumables.tacticalItemId !== slot.tacticalItemId ||
      consumables.prebattlePotionId !== slot.prebattlePotionId ||
      consumables.tacticalItemAuto !== slot.tacticalItemAuto ||
      consumables.prebattlePotionAuto !== slot.prebattlePotionAuto
    ) {
      changed = true;
      return { ...slot, ...next, ...consumables };
    }
    return slot;
  });
  const enemyExists = catalog.enemies.some((e) => e.id === state.target.enemyId);
  const target = enemyExists
    ? state.target
    : resolveTargetForEnemy(catalog.enemies[0]?.id, state.target);
  if (!enemyExists) changed = true;
  const presetId =
    !state.presetId && isCombatPresetsLoaded()
      ? (getCombatPresets()[0]?.id ?? DEFAULT_PRESET_ID)
      : state.presetId;
  if (presetId !== state.presetId) changed = true;
  return changed ? { ...state, presetId, squad, target } : state;
}

export function summarizeCombatOverrides(state: CombatPlannerState) {
  let roleCount = 0;
  let weaponCount = 0;
  let equipLockCount = 0;
  for (const slot of state.squad) {
    const locks = inspectSlotLocks(slot, state.gearScope);
    if (locks.roleLocked) roleCount += 1;
    if (locks.weaponLocked) weaponCount += 1;
    if (locks.equipLockKind !== "none") equipLockCount += 1;
  }
  return {
    pinnedMainControl: state.pinnedMainControl,
    pinnedComboPriority: state.pinnedComboPriority !== null,
    roleCount,
    weaponCount,
    equipLockCount,
    policyCount: Object.values(state.derivedPolicies).filter((mode) => mode !== "auto").length,
    customProgram: state.customProgram !== null,
  };
}

export function resetCombatOverridesToAuto(state: CombatPlannerState): CombatPlannerState {
  return {
    ...state,
    pinnedMainControl: null,
    pinnedComboPriority: null,
    squad: mapTuple4(state.squad, (slot) => clearAllSlotOverrides(slot, state.gearScope)),
    derivedPolicies: {},
    customProgram: null,
  };
}

export interface TierAvailabilityInfo {
  disabled: boolean;
  sameAsStandard: boolean;
  tooltip?: string;
}

export function areTierSolutionsIdentical(
  a: TierSolutionReport | null | undefined,
  b: TierSolutionReport | null | undefined,
): boolean {
  if (!a || !b || a.mainControlOperatorId !== b.mainControlOperatorId) return false;
  if (a.program.length !== b.program.length || a.squadLoadout.length !== b.squadLoadout.length) {
    return false;
  }
  for (let i = 0; i < a.program.length; i++) {
    const pa = a.program[i];
    const pb = b.program[i];
    if (
      !pa ||
      !pb ||
      pa.slot !== pb.slot ||
      pa.action !== pb.action ||
      (pa.formId ?? "") !== (pb.formId ?? "") ||
      pa.cue !== pb.cue ||
      pa.cueValue !== pb.cueValue ||
      (pa.holdKind ?? "") !== (pb.holdKind ?? "") ||
      (pa.holdMs ?? 0) !== (pb.holdMs ?? 0)
    ) {
      return false;
    }
  }
  for (let i = 0; i < a.squadLoadout.length; i++) {
    const ga = a.squadLoadout[i];
    const gb = b.squadLoadout[i];
    if (
      !ga ||
      !gb ||
      ga.slot !== gb.slot ||
      ga.weaponId !== gb.weaponId ||
      (ga.tacticalItemId ?? "") !== (gb.tacticalItemId ?? "") ||
      (ga.prebattlePotionId ?? "") !== (gb.prebattlePotionId ?? "")
    ) {
      return false;
    }
    for (let k = 0; k < 4; k++) {
      if (ga.equipIds[k] !== gb.equipIds[k]) return false;
    }
  }
  return true;
}

export function getTierAvailability(
  tiers: readonly TierSolutionReport[],
): Record<TierKey, TierAvailabilityInfo> {
  const std = tiers.find((t) => t.tier === "standard");
  const easySame = areTierSolutionsIdentical(tiers.find((t) => t.tier === "easy"), std);
  const limitSame = areTierSolutionsIdentical(tiers.find((t) => t.tier === "limit"), std);
  return {
    easy: easySame
      ? { disabled: true, sameAsStandard: true, tooltip: "标准轴本身已满足高容错要求" }
      : { disabled: false, sameAsStandard: false },
    standard: { disabled: false, sameAsStandard: false },
    limit: limitSame
      ? { disabled: true, sameAsStandard: true, tooltip: "标准轴已达当前配置上限，无需额外微操" }
      : { disabled: false, sameAsStandard: false },
  };
}
