import { OPERATOR_ID, resolveOperatorId, type OperatorId } from "#lib/domains/operators/operators.gen";
import { isPlainObject } from "#lib/utils/json";
import { clamp, clampInt, mapTuple4 } from "#lib/utils/math";
import {
  getCombatCatalog,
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
  resolveValidRosterWeaponId,
  toPlainSlotLoadoutInput,
  toSolverSlotInput,
  weaponRanksFromRefine,
} from "./loadout";
import { inspectSlotLocks } from "./locks";
import { getCombatPresets, isCombatPresetsLoaded } from "./presets";
import type {
  CombatPlannerState,
  CombatReplayRequest,
  CombatRosterEntry,
  CombatSolveRequest,
  CombatTablesRequest,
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
  ScenarioMode,
  SceneConditions,
  SectionKind,
  SlotLoadoutInput,
  SlotRoleReport,
  SlotUserInput,
  TargetCount,
  TierKey,
  TierSolutionReport,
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
const SCOPES = new Set<GearScope>(["keep_weapons", "weapons_and_equips", "locked_only"]);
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

export function applyProgressionSourceToSquad(
  squad: CombatPlannerState["squad"],
  source: ProgressionSource,
  roster?: Readonly<Partial<Record<OperatorId, CombatRosterEntry>>>,
  opts?: { materializeRosterWeapon?: boolean },
): CombatPlannerState["squad"] {
  if (source === "custom") {
    return mapTuple4(squad, (s) => ({ ...s }));
  }
  if (source === "roster") {
    return mapTuple4(squad, (slot) => {
      const r = roster?.[slot.operatorId];
      if (!r?.owned) return { ...slot };
      const rosterWeapon =
        opts?.materializeRosterWeapon && slot.weaponOverride === null
          ? resolveValidRosterWeaponId(slot.operatorId, r)
          : null;
      return {
        ...slot,
        elite: clampInt(r.elite, 0, 4, slot.elite),
        level: clampInt(r.level, 1, 90, slot.level),
        skillLevels: mapTuple4(slot.skillLevels, (fallback, k) =>
          clampInt(r.skills[k], 1, 12, fallback),
        ),
        weaponLevel: clampInt(r.weaponLevel, 1, 90, slot.weaponLevel),
        ...(rosterWeapon ? { weaponOverride: rosterWeapon } : {}),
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

export function buildCombatSolveRequest(
  state: CombatPlannerState,
  roster?: Readonly<Partial<Record<OperatorId, CombatRosterEntry>>>,
  options?: { pinCurrentProgram?: boolean },
): CombatSolveRequest {
  const workingSquad = applyProgressionSourceToSquad(state.squad, state.progressionSource, roster);
  const useRosterWeapons = state.progressionSource === "roster" && Boolean(roster);
  return {
    squad: workingSquad.map((slot) =>
      toSolverSlotInput(
        slot,
        useRosterWeapons
          ? resolveValidRosterWeaponId(slot.operatorId, roster?.[slot.operatorId])
          : null,
      ),
    ),
    target: buildTargetInput(state.target),
    scenario: state.scenario,
    timedSeconds: effectiveWindowSeconds(state),
    gearScope: state.gearScope,
    autoConsumables: hasAutoConsumables(workingSquad),
    pinnedMainControl: state.pinnedMainControl,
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
  return JSON.stringify([
    state.progressionSource,
    state.timedSeconds,
    state.hotBurstSeconds,
    request,
  ]);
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
    progressionSource: "benchmark_01",
    gearScope: "keep_weapons",
    pinnedMainControl: null,
    squad,
    target: defaultTargetConfig(),
    derivedPolicies: {},
    customProgram: null,
  };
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

function sanitizeConsumables(
  slot: Record<string, unknown> | SlotUserInput,
  legacyAutoConsumables = false,
) {
  const rawTactical = sanitizeConsumableId(slot.tacticalItemId, getTacticalItemById);
  const rawPotion = sanitizeConsumableId(slot.prebattlePotionId, getPrebattlePotionById);
  const resolveAuto = (autoFlag: unknown, legacyLocked: unknown, rawId: string | null) => {
    if (typeof autoFlag === "boolean") return autoFlag;
    if (!legacyAutoConsumables) return false;
    return typeof legacyLocked === "boolean" ? !legacyLocked : rawId === null;
  };
  const tacticalItemAuto = resolveAuto(
    "tacticalItemAuto" in slot ? slot.tacticalItemAuto : undefined,
    "tacticalItemLocked" in slot ? slot.tacticalItemLocked : undefined,
    rawTactical,
  );
  const prebattlePotionAuto = resolveAuto(
    "prebattlePotionAuto" in slot ? slot.prebattlePotionAuto : undefined,
    "prebattlePotionLocked" in slot ? slot.prebattlePotionLocked : undefined,
    rawPotion,
  );
  return {
    tacticalItemId: tacticalItemAuto ? null : rawTactical,
    tacticalItemAuto,
    prebattlePotionId: prebattlePotionAuto ? null : rawPotion,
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
    const legacyUltimate = item.action === "ultimate_p2";
    const rawAction = legacyUltimate ? "ultimate" : item.action;
    if (typeof rawAction !== "string" || !ACTIONS.has(rawAction as InstructionActionKind)) continue;
    const action = rawAction as InstructionActionKind;
    const opId = resolveOperatorId(optStr(item.operatorId));
    if (!opId) continue;
    const slot = squad.findIndex((s) => s.operatorId === opId);
    const formId = optStr(item.formId) ?? (legacyUltimate ? "ult_p2" : undefined);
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
      cue: item.cue === "after_p2_open" ? "on_ready" : inSet(CUES, item.cue, "on_ready"),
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

  const legacyAutoConsumables = raw.autoConsumables === true;
  const catalog = isCombatCatalogLoaded() ? getCombatCatalog() : null;
  const rawSquad = Array.isArray(raw.squad) && raw.squad.length === 4 ? raw.squad : null;
  const squad: CombatPlannerState["squad"] = rawSquad
    ? mapTuple4(fb.squad, (fallbackSlot, idx) => {
        const entry = rawSquad[idx];
        if (!isPlainObject(entry)) return fallbackSlot;
        const opId = resolveOperatorId(optStr(entry.operatorId));
        if (!opId) return fallbackSlot;
        const skills = Array.isArray(entry.skillLevels) ? entry.skillLevels : [12, 12, 12, 12];
        const ranks = Array.isArray(entry.weaponRanks) ? entry.weaponRanks : [9, 9, 4];
        const eqOv = Array.isArray(entry.equipOverrides) ? entry.equipOverrides : [];
        const rawEqTuple: [string | null, string | null, string | null, string | null] = [
          optStr(eqOv[0]),
          optStr(eqOv[1]),
          optStr(eqOv[2]),
          optStr(eqOv[3]),
        ];
        return {
          operatorId: opId,
          level: clampInt(entry.level, 1, 90, 90),
          elite: clampInt(entry.elite, 0, 4, 4),
          potential: clampInt(entry.potential, 0, 5, 0) as 0 | 1 | 2 | 3 | 4 | 5,
          skillLevels: [
            clampInt(skills[0], 1, 12, 12),
            clampInt(skills[1], 1, 12, 12),
            clampInt(skills[2], 1, 12, 12),
            clampInt(skills[3], 1, 12, 12),
          ],
          weaponLevel: clampInt(entry.weaponLevel, 1, 90, 90),
          weaponRanks: [
            clampInt(ranks[0], 1, 9, 9),
            clampInt(ranks[1], 1, 9, 9),
            clampInt(ranks[2], 1, 9, 4),
          ],
          equipForge: clampInt(entry.equipForge, 0, 3, 3) as 0 | 1 | 2 | 3,
          roleIntent: inSet(ROLES, entry.roleIntent, "auto"),
          ...validateOverrides(
            optStr(entry.weaponOverride),
            optStr(entry.suitOverride),
            rawEqTuple,
            catalog,
          ),
          ...sanitizeConsumables(entry, legacyAutoConsumables),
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
    gearScope: inSet(SCOPES, raw.gearScope, "keep_weapons"),
    pinnedMainControl: pinId && squad.some((s) => s.operatorId === pinId) ? pinId : null,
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
