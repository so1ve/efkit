import { OPERATOR_ID, resolveOperatorId, type OperatorId } from "#lib/domains/operators/operators.gen";
import { clamp, clampInt } from "#lib/utils/math";
import { getCombatCatalog, getEquipById, getPrebattlePotionById, getTacticalItemById, isCombatCatalogLoaded, type CombatCatalog } from "./catalog";
import { clearAllSlotOverrides, createSlotUserInput, hasAutoConsumables, resolveValidRosterWeaponId, toPlainSlotLoadoutInput, toSolverSlotInput, weaponRanksFromRefine } from "./loadout";
import { getCombatPresets, isCombatPresetsLoaded } from "./presets";
import type {
  CombatPlannerState, CombatReplayRequest, CombatRosterEntry, CombatSolveRequest,
  CombatTablesRequest, CueConditionKind, DerivedMovePolicyMode, EnemyTargetConfig,
  GearScope, HoldKind, InstructionActionKind, ProgramInstruction, ProgressionSource,
  ResolvedSlotLoadout, RoleIntent, ScenarioMode, SceneConditions, SectionKind, SlotLoadoutInput,
  SlotRoleReport, SlotUserInput, TargetCount, TierKey, TierSolutionReport,
} from "./types";

export const EXTRA_STAT_BOUNDS = {
  extraAtkPct: { min: -50, max: 500 },
  extraElemDmg: { min: -50, max: 500 },
  extraCritRate: { min: -50, max: 100 },
  extraCritDmg: { min: -50, max: 500 },
  extraUltCharge: { min: -50, max: 300 },
  extraArtsIntensity: { min: 0, max: 1000 },
} as const;

const DEFAULT_PRESET_ID = "cryst_si_last_rite";
const ROLES = new Set<RoleIntent>(["auto", "primary_core", "sub_core", "pure_support"]);
const SCENARIOS = new Set<ScenarioMode>(["sustained", "hot_burst", "timed"]);
const TIERS = new Set<TierKey>(["easy", "standard", "limit"]);
const SOURCES = new Set<ProgressionSource>(["roster", "benchmark_01", "benchmark_56", "custom"]);
const SCOPES = new Set<GearScope>(["keep_weapons", "weapons_and_equips", "locked_only"]);
const POLICIES = new Set<DerivedMovePolicyMode>(["auto", "prefer", "once_per_round", "forbid"]);
const ACTIONS = new Set<InstructionActionKind>(["battle", "combo", "ultimate", "plunge", "pickup", "switch_controller", "hold"]);
const CUES = new Set<CueConditionKind>(["on_ready", "after_final_strike", "at_inflict_stacks", "at_break_stacks", "inside_field", "immediate"]);
const HOLDS = new Set<HoldKind>(["max_stacks", "pool_settle", "custom_duration"]);
const SECTIONS = new Set<SectionKind>(["opener", "charge_loop", "charge_tail", "burst_payoff"]);

const inSet = <T extends string>(set: ReadonlySet<T>, v: unknown, fb: T): T => (typeof v === "string" && set.has(v as T) ? (v as T) : fb);
const finiteOr = (v: unknown, fb: number) => (typeof v === "number" && Number.isFinite(v) ? v : fb);
const optStr = (v: unknown): string | null => (typeof v === "string" && v.trim() ? v.trim() : null);

export const DEFAULT_PICKUP_FOOTWORK_MS = 1100;

export function sanitizeTargetCount(raw: unknown): TargetCount {
  const n = Math.round(Number(raw));
  return n === 2 || n === 3 || n === 4 ? n : 1;
}

export function sanitizeConditions(raw?: unknown): SceneConditions {
  const flags = raw && typeof raw === "object" ? raw as Record<string, unknown> : {};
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

export function resolveTargetForEnemy(enemyId?: string, prev?: Partial<EnemyTargetConfig>): EnemyTargetConfig {
  const enemies = isCombatCatalogLoaded() ? getCombatCatalog().enemies : undefined;
  const e = enemies ? (enemies.find((x) => x.id === enemyId) ?? enemies[0]) : undefined;
  return {
    enemyId: e?.id ?? (enemyId || "dummy_standard"),
    level: clampInt(prev?.level, 1, 90, 90),
    def: e?.def ?? 100, poise: e?.poise ?? 280,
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
  if (source === "custom") return squad.map((s) => ({ ...s })) as CombatPlannerState["squad"];
  if (source === "roster") {
    return squad.map((slot) => {
      const r = roster?.[slot.operatorId];
      if (!r?.owned) return { ...slot };
      const rosterWeapon = opts?.materializeRosterWeapon && slot.weaponOverride === null
        ? resolveValidRosterWeaponId(slot.operatorId, r)
        : null;
      return {
        ...slot, elite: clampInt(r.elite, 0, 4, slot.elite), level: clampInt(r.level, 1, 90, slot.level),
        skillLevels: [0, 1, 2, 3].map((k) => clampInt(r.skills[k], 1, 12, slot.skillLevels[k])) as [number, number, number, number],
        weaponLevel: clampInt(r.weaponLevel, 1, 90, slot.weaponLevel),
        ...(rosterWeapon ? { weaponOverride: rosterWeapon } : {}),
      };
    }) as CombatPlannerState["squad"];
  }
  const is56 = source === "benchmark_56";
  return squad.map((slot) => ({
    ...slot, elite: 4, level: 90, potential: (is56 ? 5 : 0) as 0 | 1 | 2 | 3 | 4 | 5,
    skillLevels: [12, 12, 12, 12], weaponLevel: 90, weaponRanks: weaponRanksFromRefine(is56 ? 6 : 1), equipForge: 3,
  })) as CombatPlannerState["squad"];
}

function buildTargetInput(target: EnemyTargetConfig): EnemyTargetConfig {
  return { ...target, res: { ...target.res }, conditions: { ...target.conditions }, targetCount: sanitizeTargetCount(target.targetCount) };
}

function effectiveWindowSeconds(state: CombatPlannerState): number {
  return state.scenario === "hot_burst" ? state.hotBurstSeconds : state.timedSeconds;
}

function buildExecBase(
  state: CombatPlannerState,
  opts: { squad: readonly (ResolvedSlotLoadout | SlotLoadoutInput)[]; mainControlOperatorId?: OperatorId; program: ProgramInstruction[] },
) {
  const plainSquad = opts.squad.map(toPlainSlotLoadoutInput);
  const firstId = resolveOperatorId(plainSquad[0]?.operatorId) ?? OPERATOR_ID.endministrator;
  const id: OperatorId = opts.mainControlOperatorId ?? state.pinnedMainControl ?? firstId;
  return {
    squad: plainSquad,
    target: buildTargetInput(state.target),
    scenario: state.scenario, timedSeconds: effectiveWindowSeconds(state),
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
        useRosterWeapons ? resolveValidRosterWeaponId(slot.operatorId, roster?.[slot.operatorId]) : null,
      ),
    ),
    target: buildTargetInput(state.target),
    scenario: state.scenario, timedSeconds: effectiveWindowSeconds(state), gearScope: state.gearScope,
    autoConsumables: hasAutoConsumables(workingSquad),
    pinnedMainControl: state.pinnedMainControl,
    derivedPolicies: Object.entries(state.derivedPolicies)
      .filter(([, m]) => m && m !== "auto")
      .sort(([a], [b]) => a.localeCompare(b))
      .map(([key, mode]) => ({ key, mode })),
    ...(options?.pinCurrentProgram && state.customProgram ? { pinnedProgram: state.customProgram } : {}),
  };
}

export function solveContextSignature(state: CombatPlannerState, request: CombatSolveRequest): string {
  return JSON.stringify([state.progressionSource, state.timedSeconds, state.hotBurstSeconds, request]);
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
  opts: { squad: readonly (ResolvedSlotLoadout | SlotLoadoutInput)[]; mainControlOperatorId?: OperatorId; focusSlot: number; program: ProgramInstruction[] },
): CombatTablesRequest {
  return { ...buildExecBase(state, opts), focusSlot: clampInt(opts.focusSlot, 0, 3, 0) };
}

export function createDefaultCombatState(roster?: Readonly<Partial<Record<OperatorId, CombatRosterEntry>>>): CombatPlannerState {
  const preset = isCombatPresetsLoaded() ? getCombatPresets()[0] : undefined;
  const squad: CombatPlannerState["squad"] = preset
    ? preset.buildSquad(roster)
    : [createSlotUserInput(OPERATOR_ID.si), createSlotUserInput(OPERATOR_ID.last_rite), createSlotUserInput(OPERATOR_ID.tangtang), createSlotUserInput(OPERATOR_ID.arcane)];
  return {
    version: 10, presetId: preset?.id ?? DEFAULT_PRESET_ID, scenario: "sustained", hotBurstSeconds: 20, timedSeconds: 45,
    activeTier: "standard", progressionSource: "benchmark_01", gearScope: "keep_weapons",
    pinnedMainControl: null,
    squad, target: defaultTargetConfig(), derivedPolicies: {}, customProgram: null,
  };
}

function validateOverrides(wOv: string | null, sOv: string | null, eqOv: readonly (string | null)[], catalog: CombatCatalog | null) {
  return {
    weaponOverride: wOv && (!catalog || Boolean(catalog.weapons[wOv])) ? wOv : null,
    suitOverride: sOv && (!catalog || Boolean(catalog.suits[sOv]) || sOv === "__scatter__") ? sOv : null,
    equipOverrides: [0, 1, 2, 3].map((k) => (eqOv[k] && (!catalog || Boolean(getEquipById(eqOv[k]!))) ? eqOv[k]! : null)) as [string | null, string | null, string | null, string | null],
  };
}

function sanitizeConsumableId(raw: unknown, lookup: (id: string) => unknown): string | null {
  const id = optStr(raw);
  return id && (!isCombatCatalogLoaded() || lookup(id)) ? id : null;
}

function sanitizeConsumables(slot: Record<string, unknown> | SlotUserInput, legacyAutoConsumables = false) {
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

export function sanitizeProgram(raw: unknown, squad: readonly Pick<SlotUserInput, "operatorId">[]): ProgramInstruction[] | null {
  if (!Array.isArray(raw)) return null;
  const out: ProgramInstruction[] = [];
  for (const item of raw) {
    if (!item || typeof item !== "object") continue;
    const r = item as Record<string, unknown>;
    const legacyUltimate = r.action === "ultimate_p2";
    const rawAction = legacyUltimate ? "ultimate" : r.action;
    if (typeof rawAction !== "string" || !ACTIONS.has(rawAction as InstructionActionKind)) continue;
    const action = rawAction as InstructionActionKind;
    const opId = resolveOperatorId(optStr(r.operatorId));
    if (!opId) continue;
    const slot = squad.findIndex((s) => s.operatorId === opId);
    const formId = optStr(r.formId) ?? (legacyUltimate ? "ult_p2" : undefined);
    const rawHoldKind = typeof r.holdKind === "string" ? r.holdKind : undefined;
    const holdKind: HoldKind | undefined =
      action !== "hold"
        ? undefined
        : rawHoldKind && HOLDS.has(rawHoldKind as HoldKind)
          ? (rawHoldKind as HoldKind)
          : "custom_duration";
    const holdMs =
      action === "hold" && holdKind === "custom_duration"
        ? clampInt(r.holdMs, 100, 20000, 1500)
        : typeof r.holdMs === "number"
          ? clampInt(r.holdMs, 100, 20000, 1500)
          : undefined;
    out.push({
      slot: slot >= 0 ? slot : clampInt(r.slot, 0, 3, 0),
      operatorId: opId,
      action, ...(formId ? { formId } : {}),
      cue: r.cue === "after_p2_open" ? "on_ready" : inSet(CUES, r.cue, "on_ready"), cueValue: clampInt(r.cueValue, 0, 255, 0),
      ...(holdKind ? { holdKind } : {}), ...(holdMs !== undefined ? { holdMs } : {}),
      section: inSet(SECTIONS, r.section, "charge_loop"), loopRound: clampInt(r.loopRound, 0, 255, 0),
    });
  }
  return raw.length === 0 || out.length > 0 ? out : null;
}

export function sanitizeCombatState(raw: unknown, roster?: Readonly<Partial<Record<OperatorId, CombatRosterEntry>>>): CombatPlannerState {
  const fb = createDefaultCombatState(roster);
  if (!raw || typeof raw !== "object") return fb;
  const rec = raw as Record<string, unknown>;
  if (rec.version !== undefined && rec.version !== 10) return fb;

  const legacyAutoConsumables = rec.autoConsumables === true;
  const catalog = isCombatCatalogLoaded() ? getCombatCatalog() : null;
  const rawSquad = Array.isArray(rec.squad) && rec.squad.length === 4 ? rec.squad : null;
  const squad = (
    rawSquad
      ? rawSquad.map((entry, idx) => {
          if (!entry || typeof entry !== "object") return fb.squad[idx];
          const s = entry as Record<string, unknown>;
          const opId = resolveOperatorId(optStr(s.operatorId));
          if (!opId) return fb.squad[idx];
          const skills = Array.isArray(s.skillLevels) ? s.skillLevels : [12, 12, 12, 12];
          const ranks = Array.isArray(s.weaponRanks) ? s.weaponRanks : [9, 9, 4];
          const eqOv = Array.isArray(s.equipOverrides) ? s.equipOverrides : [];
          return {
            operatorId: opId,
            level: clampInt(s.level, 1, 90, 90), elite: clampInt(s.elite, 0, 4, 4),
            potential: clampInt(s.potential, 0, 5, 0) as 0 | 1 | 2 | 3 | 4 | 5,
            skillLevels: [0, 1, 2, 3].map((k) => clampInt(skills[k], 1, 12, 12)) as [number, number, number, number],
            weaponLevel: clampInt(s.weaponLevel, 1, 90, 90),
            weaponRanks: [0, 1, 2].map((k) => clampInt(ranks[k], 1, 9, k === 2 ? 4 : 9)) as [number, number, number],
            equipForge: clampInt(s.equipForge, 0, 3, 3) as 0 | 1 | 2 | 3,
            roleIntent: inSet(ROLES, s.roleIntent, "auto"),
            ...validateOverrides(optStr(s.weaponOverride), optStr(s.suitOverride), [0, 1, 2, 3].map((k) => optStr(eqOv[k])), catalog),
            ...sanitizeConsumables(s, legacyAutoConsumables),
            extraAtkPct: clamp(finiteOr(s.extraAtkPct, 0), EXTRA_STAT_BOUNDS.extraAtkPct.min, EXTRA_STAT_BOUNDS.extraAtkPct.max),
            extraElemDmg: clamp(finiteOr(s.extraElemDmg, 0), EXTRA_STAT_BOUNDS.extraElemDmg.min, EXTRA_STAT_BOUNDS.extraElemDmg.max),
            extraCritRate: clamp(finiteOr(s.extraCritRate, 0), EXTRA_STAT_BOUNDS.extraCritRate.min, EXTRA_STAT_BOUNDS.extraCritRate.max),
            extraCritDmg: clamp(finiteOr(s.extraCritDmg, 0), EXTRA_STAT_BOUNDS.extraCritDmg.min, EXTRA_STAT_BOUNDS.extraCritDmg.max),
            extraUltCharge: clamp(finiteOr(s.extraUltCharge, 0), EXTRA_STAT_BOUNDS.extraUltCharge.min, EXTRA_STAT_BOUNDS.extraUltCharge.max),
            extraArtsIntensity: clamp(finiteOr(s.extraArtsIntensity, 0), EXTRA_STAT_BOUNDS.extraArtsIntensity.min, EXTRA_STAT_BOUNDS.extraArtsIntensity.max),
          };
        })
      : fb.squad
  ) as CombatPlannerState["squad"];

  const pinId = resolveOperatorId(optStr(rec.pinnedMainControl));
  const rawTarget = (rec.target as Record<string, unknown> | undefined) ?? {};
  const bt = resolveTargetForEnemy(optStr(rawTarget.enemyId) ?? fb.target.enemyId);
  const rr = (rawTarget.res as Record<string, unknown> | undefined) ?? {};
  const cRes = (v: unknown, d: number) => clamp(finiteOr(v, d), -80, 90);
  const derivedPolicies: Record<string, DerivedMovePolicyMode> = {};
  if (rec.derivedPolicies && typeof rec.derivedPolicies === "object") {
    for (const [k, v] of Object.entries(rec.derivedPolicies as Record<string, unknown>)) {
      if (POLICIES.has(v as DerivedMovePolicyMode)) derivedPolicies[k] = v as DerivedMovePolicyMode;
    }
  }
  return {
    version: 10, presetId: optStr(rec.presetId) ?? fb.presetId,
    scenario: inSet(SCENARIOS, rec.scenario, "sustained"), hotBurstSeconds: clampInt(rec.hotBurstSeconds, 3, 300, 20), timedSeconds: clampInt(rec.timedSeconds, 3, 300, 45),
    activeTier: inSet(TIERS, rec.activeTier, "standard"), progressionSource: inSet(SOURCES, rec.progressionSource, "benchmark_01"),
    gearScope: inSet(SCOPES, rec.gearScope, "keep_weapons"),
    pinnedMainControl: pinId && squad.some((s) => s.operatorId === pinId) ? pinId : null,
    squad,
    target: {
      enemyId: bt.enemyId, level: clampInt(rawTarget.level, 1, 90, 90),
      def: clamp(finiteOr(rawTarget.def, bt.def), 0, 2000), poise: clamp(finiteOr(rawTarget.poise, bt.poise), 0, 10000),
      res: { Physical: cRes(rr.Physical, bt.res.Physical), Fire: cRes(rr.Fire, bt.res.Fire), Pulse: cRes(rr.Pulse, bt.res.Pulse), Cryst: cRes(rr.Cryst, bt.res.Cryst), Natural: cRes(rr.Natural, bt.res.Natural) },
      targetCount: sanitizeTargetCount(rawTarget.targetCount),
      conditions: sanitizeConditions(rawTarget.conditions),
    },
    derivedPolicies, customProgram: sanitizeProgram(rec.customProgram, squad),
  };
}

export function hydrateCombatStateWithCatalog(state: CombatPlannerState, _roster?: Readonly<Partial<Record<OperatorId, CombatRosterEntry>>>): CombatPlannerState {
  if (!isCombatCatalogLoaded()) return state;
  const catalog = getCombatCatalog();
  let changed = false;
  const squad = state.squad.map((slot) => {
    const next = validateOverrides(slot.weaponOverride, slot.suitOverride, slot.equipOverrides, catalog);
    const consumables = sanitizeConsumables(slot);
    if (next.weaponOverride !== slot.weaponOverride || next.suitOverride !== slot.suitOverride ||
        next.equipOverrides.some((v, i) => v !== slot.equipOverrides[i]) ||
        consumables.tacticalItemId !== slot.tacticalItemId || consumables.prebattlePotionId !== slot.prebattlePotionId ||
        consumables.tacticalItemAuto !== slot.tacticalItemAuto || consumables.prebattlePotionAuto !== slot.prebattlePotionAuto) {
      changed = true;
      return { ...slot, ...next, ...consumables };
    }
    return slot;
  }) as CombatPlannerState["squad"];
  const enemyExists = catalog.enemies.some((e) => e.id === state.target.enemyId);
  const target = enemyExists ? state.target : resolveTargetForEnemy(catalog.enemies[0]?.id, state.target);
  if (!enemyExists) changed = true;
  const presetId = !state.presetId && isCombatPresetsLoaded() ? (getCombatPresets()[0]?.id ?? DEFAULT_PRESET_ID) : state.presetId;
  if (presetId !== state.presetId) changed = true;
  return changed ? { ...state, presetId, squad, target } : state;
}

export function summarizeCombatOverrides(state: CombatPlannerState) {
  return {
    pinnedMainControl: state.pinnedMainControl,
    roleCount: state.squad.filter((slot) => slot.roleIntent !== "auto").length,
    weaponCount: state.gearScope === "weapons_and_equips"
      ? state.squad.filter((slot) => slot.weaponOverride !== null).length
      : 0,
    equipLockCount: state.gearScope === "locked_only" ? 0 : state.squad.reduce((count, slot) =>
      count + Number(slot.suitOverride !== null) + slot.equipOverrides.filter((id) => id !== null).length, 0),
    policyCount: Object.values(state.derivedPolicies).filter((mode) => mode !== "auto").length,
    customProgram: state.customProgram !== null,
  };
}

export function resetCombatOverridesToAuto(state: CombatPlannerState): CombatPlannerState {
  return {
    ...state, pinnedMainControl: null,
    squad: state.squad.map(clearAllSlotOverrides) as CombatPlannerState["squad"],
    derivedPolicies: {}, customProgram: null,
  };
}

export interface TierAvailabilityInfo { disabled: boolean; sameAsStandard: boolean; tooltip?: string; }

export function areTierSolutionsIdentical(a: TierSolutionReport | null | undefined, b: TierSolutionReport | null | undefined): boolean {
  if (!a || !b || a.mainControlOperatorId !== b.mainControlOperatorId) return false;
  if (a.program.length !== b.program.length || a.squadLoadout.length !== b.squadLoadout.length) return false;
  for (let i = 0; i < a.program.length; i++) {
    const pa = a.program[i]!, pb = b.program[i]!;
    if (pa.slot !== pb.slot || pa.action !== pb.action || (pa.formId ?? "") !== (pb.formId ?? "") ||
      pa.cue !== pb.cue || pa.cueValue !== pb.cueValue || (pa.holdKind ?? "") !== (pb.holdKind ?? "") || (pa.holdMs ?? 0) !== (pb.holdMs ?? 0)) return false;
  }
  for (let i = 0; i < a.squadLoadout.length; i++) {
    const ga = a.squadLoadout[i]!, gb = b.squadLoadout[i]!;
    if (ga.slot !== gb.slot || ga.weaponId !== gb.weaponId ||
      (ga.tacticalItemId ?? "") !== (gb.tacticalItemId ?? "") ||
      (ga.prebattlePotionId ?? "") !== (gb.prebattlePotionId ?? "")) return false;
    for (let k = 0; k < 4; k++) if (ga.equipIds[k] !== gb.equipIds[k]) return false;
  }
  return true;
}

export function getTierAvailability(tiers: readonly TierSolutionReport[]): Record<TierKey, TierAvailabilityInfo> {
  const std = tiers.find((t) => t.tier === "standard");
  const easySame = areTierSolutionsIdentical(tiers.find((t) => t.tier === "easy"), std);
  const limitSame = areTierSolutionsIdentical(tiers.find((t) => t.tier === "limit"), std);
  return {
    easy: easySame ? { disabled: true, sameAsStandard: true, tooltip: "标准轴本身已满足高容错要求" } : { disabled: false, sameAsStandard: false },
    standard: { disabled: false, sameAsStandard: false },
    limit: limitSame ? { disabled: true, sameAsStandard: true, tooltip: "标准轴已达当前配置上限，无需额外微操" } : { disabled: false, sameAsStandard: false },
  };
}
