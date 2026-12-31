import { defaultWeaponForOperator, type OperatorId } from "#lib/domains/operators/operators.gen";
import {
  clampEquipForge,
  clampPotential,
  clampSkillsForElite,
  clampStageAndLevel,
  clampWeaponRanks,
} from "#lib/domains/operators/progression";
import { mapTuple4 } from "#lib/utils/math";
import type { GearScope } from "./api.gen";
import {
  getCombatCatalog,
  getCombatOperator,
  getEquipById,
  getEquipsByPart,
  isCombatCatalogLoaded,
  type AttrKey,
  type CombatT4Equip,
} from "./catalog";
import {
  resolveEffectiveRosterWeaponId,
  resolveWeaponProgressionForSlot,
  type ProgressionProfile,
} from "./progression";
import type {
  CombatRosterEntry,
  GearOverrideSource,
  ResolvedSlotLoadout,
  RoleIntent,
  SlotGearChoice,
  SlotLoadoutInput,
  SlotUserInput,
} from "./types";

const ATTR_CAP: Record<AttrKey, string> = { str: "Str", agi: "Agi", wisd: "Wisd", will: "Will" };
const DMG_MOD_ATTRS = new Set([
  "AllSkillDamageIncrease",
  "PhysicalDamageIncrease",
  "CrystAndPulseDamageIncrease",
  "FireAndNaturalDamageIncrease",
  "SpellDamageIncrease",
  "NormalSkillDamageIncrease",
  "ComboSkillDamageIncrease",
  "UltimateSkillDamageIncrease",
]);

function pickEquipsByAttrs(
  opMainAttr: AttrKey,
  opSubAttr: AttrKey,
  suitId: string | null,
  wantCharge: boolean,
): [string, string, string, string] {
  if (!isCombatCatalogLoaded()) return ["", "", "", ""];
  const mainCap = ATTR_CAP[opMainAttr];
  const subCap = ATTR_CAP[opSubAttr];
  const score = (e: CombatT4Equip, preferSuit: boolean): number => {
    let s = preferSuit && suitId && e.suitId === suitId ? 1000 : 0;
    for (const m of e.mods) {
      const v3 = m.values[3] ?? m.values[0] ?? 0;
      const resolved = m.attr === "Main" ? mainCap : m.attr === "Sub" ? subCap : m.attr;
      if (resolved === mainCap) s += v3 < 2 ? v3 * 720 : v3 * 2.4;
      else if (resolved === subCap) s += v3 < 2 ? v3 * 220 : v3 * 0.5;
      if (wantCharge && m.attr === "UltimateSpGainScalar") s += 190;
      if (!wantCharge && (m.attr === "CriticalRate" || DMG_MOD_ATTRS.has(m.attr))) s += 150;
    }
    return s;
  };
  const sortBy = (part: 0 | 1 | 2, preferSuit: boolean) =>
    [...getEquipsByPart(part)].sort((a, b) => score(b, preferSuit) - score(a, preferSuit));

  if (!suitId) {
    const edcs = sortBy(2, false);
    const edc1 = edcs[0]?.id ?? "";
    return [
      sortBy(0, false)[0]?.id ?? "",
      sortBy(1, false)[0]?.id ?? "",
      edc1,
      (edcs.find((e) => e.id !== edc1) ?? edcs[0])?.id ?? "",
    ];
  }
  const bBest = sortBy(0, true)[0];
  const hBest = sortBy(1, true)[0];
  const edcSuit = sortBy(2, true).filter((e) => e.suitId === suitId);
  const edcOff = sortBy(2, false);
  const needEdc = Math.max(
    0,
    3 - (bBest?.suitId === suitId ? 1 : 0) - (hBest?.suitId === suitId ? 1 : 0),
  );
  const edc1 = (needEdc >= 1 && edcSuit[0] ? edcSuit[0] : edcOff[0])?.id ?? "";
  const edc2 =
    (needEdc >= 2 && (edcSuit[1] ?? edcSuit[0])
      ? (edcSuit[1] ?? edcSuit[0])
      : (edcOff.find((e) => e.id !== edc1) ?? edcOff[0]))?.id ?? "";
  return [bBest?.id ?? "", hBest?.id ?? "", edc1, edc2];
}

export function resolveValidRosterWeaponId(
  operatorId: OperatorId,
  rosterEntry?: CombatRosterEntry | null,
): string | null {
  if (!rosterEntry?.owned || !rosterEntry.weaponId) return null;
  if (!isCombatCatalogLoaded()) return rosterEntry.weaponId;
  const op = getCombatOperator(operatorId);
  const wpn = getCombatCatalog().weapons[rosterEntry.weaponId];
  return op && wpn && wpn.weaponType === op.weaponType ? wpn.id : null;
}

const EQUIP_PARTS = [0, 1, 2, 2] as const;

export function resolveValidRosterEquipIds(
  rosterEntry?: CombatRosterEntry | null,
): [string | null, string | null, string | null, string | null] | null {
  if (!rosterEntry?.owned || !rosterEntry.equipIds) return null;
  const catalog = isCombatCatalogLoaded() ? getCombatCatalog() : null;
  const out: [string | null, string | null, string | null, string | null] = [null, null, null, null];
  let any = false;
  for (let i = 0; i < 4; i++) {
    const id = rosterEntry.equipIds[i];
    if (!id) continue;
    if (catalog) {
      const eq = getEquipById(id);
      if (!eq || eq.part !== EQUIP_PARTS[i]) continue;
    }
    out[i] = id;
    any = true;
  }
  return any ? out : null;
}

function createNeutralEquipIds(opId: OperatorId): [string, string, string, string] {
  const op = getCombatOperator(opId);
  return op ? pickEquipsByAttrs(op.mainAttr, op.subAttr, null, false) : ["", "", "", ""];
}

export function pickRecommendedEquipSetForSuit(
  slot: {
    operatorId: OperatorId;
    roleIntent: RoleIntent;
    equipIds?: readonly [string, string, string, string];
  },
  suitId: string,
): [string, string, string, string] {
  const op = getCombatOperator(slot.operatorId);
  if (!op) return slot.equipIds ? [...slot.equipIds] : ["", "", "", ""];
  const wantCharge =
    slot.roleIntent === "pure_support" || suitId === "suit_atb01" || suitId === "suit_usp02";
  return pickEquipsByAttrs(op.mainAttr, op.subAttr, suitId, wantCharge);
}

export function createBareSlotLoadoutInput(
  operatorId: OperatorId,
  level: number,
  elite: number,
): SlotLoadoutInput {
  return {
    operatorId,
    level,
    elite,
    potential: 0,
    skillLevels: [1, 1, 1, 1],
    weaponId: "",
    weaponLevel: 1,
    weaponRanks: [1, 1, 1],
    equipIds: ["", "", "", ""],
    equipForge: 0,
    roleIntent: "auto",
    weaponLocked: false,
    tacticalItemLocked: false,
    prebattlePotionLocked: false,
    equipLocked: [false, false, false, false],
    lockedSuitId: undefined,
    extraAtkPct: 0,
    extraElemDmg: 0,
    extraCritRate: 0,
    extraCritDmg: 0,
    extraUltCharge: 0,
    extraArtsIntensity: 0,
  };
}

export function createSlotUserInput(
  operatorId: OperatorId,
  opts?: {
    rosterEntry?: CombatRosterEntry;
    roleIntent?: RoleIntent;
    weaponOverride?: string | null;
    suitOverride?: string | null;
    equipOverrides?: [string | null, string | null, string | null, string | null];
  },
): SlotUserInput {
  const r = opts?.rosterEntry?.owned ? opts.rosterEntry : undefined;
  const { level, stage: elite } = r
    ? clampStageAndLevel(r.level, r.elite, 90, 4)
    : { level: 90, stage: 4 };
  const weaponLv = r ? clampStageAndLevel(r.weaponLevel, undefined, 90).level : 90;
  return {
    operatorId,
    level,
    elite,
    potential: r ? clampPotential(r.potential, 0) : 0,
    skillLevels: r ? clampSkillsForElite(r.skills, elite, 12) : [12, 12, 12, 12],
    weaponLevel: weaponLv,
    weaponRanks: r ? clampWeaponRanks(r.weaponRanks, [9, 9, 4]) : [9, 9, 4],
    equipForge: r ? clampEquipForge(r.equipForge, 3) : 3,
    roleIntent: opts?.roleIntent ?? "auto",
    weaponOverride: opts?.weaponOverride ?? null,
    suitOverride: opts?.suitOverride ?? null,
    equipOverrides: opts?.equipOverrides ? [...opts.equipOverrides] : [null, null, null, null],
    tacticalItemId: null,
    tacticalItemAuto: false,
    prebattlePotionId: null,
    prebattlePotionAuto: false,
    extraAtkPct: 0,
    extraElemDmg: 0,
    extraCritRate: 0,
    extraCritDmg: 0,
    extraUltCharge: 0,
    extraArtsIntensity: 0,
  };
}

export function countAutoConsumableSlots(squad: readonly SlotUserInput[]): number {
  let count = 0;
  for (const slot of squad) {
    if (slot.tacticalItemAuto) count += 1;
    if (slot.prebattlePotionAuto) count += 1;
  }
  return count;
}

export function hasAutoConsumables(squad: readonly SlotUserInput[]): boolean {
  return squad.some((slot) => slot.tacticalItemAuto || slot.prebattlePotionAuto);
}

function buildResolvedCore(
  slot: SlotUserInput,
  solverChoice?: SlotGearChoice | null,
  defaultWeaponId?: string | null,
  defaultEquipIds?: readonly [string | null, string | null, string | null, string | null] | null,
  gearScope: GearScope = "weapons_and_equips",
): SlotLoadoutInput & { operatorId: OperatorId } {
  const {
    weaponOverride,
    suitOverride,
    equipOverrides,
    tacticalItemId,
    tacticalItemAuto,
    prebattlePotionId,
    prebattlePotionAuto,
    ...rest
  } = slot;
  const tactical = tacticalItemAuto ? solverChoice?.tacticalItemId : tacticalItemId;
  const potion = prebattlePotionAuto ? solverChoice?.prebattlePotionId : prebattlePotionId;
  const fbWeapon = defaultWeaponId || defaultWeaponForOperator(slot.operatorId);
  const neutralEquips =
    suitOverride && suitOverride !== "__scatter__"
      ? pickRecommendedEquipSetForSuit(slot, suitOverride)
      : createNeutralEquipIds(slot.operatorId);
  const fbEquips: [string, string, string, string] =
    !suitOverride && defaultEquipIds
      ? mapTuple4(neutralEquips, (fb, i) => defaultEquipIds[i] || fb)
      : neutralEquips;
  const solverWeaponId = gearScope === "weapons_and_equips" ? solverChoice?.weaponId : undefined;
  const solverEquips = gearScope !== "locked_only" ? solverChoice?.equipIds : undefined;
  return {
    ...rest,
    ...(tactical != null ? { tacticalItemId: tactical } : {}),
    tacticalItemLocked: !tacticalItemAuto,
    ...(potion != null ? { prebattlePotionId: potion } : {}),
    prebattlePotionLocked: !prebattlePotionAuto,
    skillLevels: [...slot.skillLevels],
    weaponRanks: [...slot.weaponRanks],
    weaponId: weaponOverride ?? solverWeaponId ?? fbWeapon,
    equipIds: mapTuple4(
      equipOverrides,
      (ov, i) => ov ?? solverEquips?.[i] ?? fbEquips[i],
    ),
    weaponLocked: weaponOverride !== null,
    ...(suitOverride !== null ? { lockedSuitId: suitOverride } : {}),
    equipLocked: mapTuple4(equipOverrides, (ov) => ov !== null),
  };
}

export function toSolverSlotInput(
  slot: SlotUserInput,
  defaultWeaponId?: string | null,
  defaultEquipIds?: readonly [string | null, string | null, string | null, string | null] | null,
): SlotLoadoutInput {
  return buildResolvedCore(slot, null, defaultWeaponId, defaultEquipIds);
}

export function toPlainSlotLoadoutInput(
  s: ResolvedSlotLoadout | SlotLoadoutInput,
): SlotLoadoutInput {
  if ("userInput" in s) {
    const {
      weaponSource: _w,
      suitSource: _s,
      equipSources: _e,
      tacticalItemSource: _t,
      prebattlePotionSource: _p,
      userInput: _u,
      ...rest
    } = s;
    return rest;
  }
  return s;
}

function resolveSlotLoadout(
  slot: SlotUserInput,
  solverChoice: SlotGearChoice | undefined,
  defaultWeaponId?: string | null,
  defaultEquipIds?: readonly [string | null, string | null, string | null, string | null] | null,
  gearScope: GearScope = "weapons_and_equips",
  progression?: ProgressionProfile,
): ResolvedSlotLoadout {
  const src = (v: string | null): GearOverrideSource => (v !== null ? "locked" : "auto");
  const core = buildResolvedCore(slot, solverChoice, defaultWeaponId, defaultEquipIds, gearScope);
  const weaponStats =
    progression &&
    progression.source === "roster" &&
    gearScope === "weapons_and_equips" &&
    slot.weaponOverride === null &&
    core.weaponId
      ? resolveWeaponProgressionForSlot(core.weaponId, slot, progression)
      : null;
  return {
    ...core,
    ...(weaponStats
      ? {
          weaponLevel: weaponStats.weaponLevel,
          weaponRanks: weaponStats.weaponRanks,
        }
      : {}),
    weaponSource: src(slot.weaponOverride),
    suitSource: src(slot.suitOverride),
    equipSources: mapTuple4(slot.equipOverrides, src),
    tacticalItemSource: slot.tacticalItemAuto ? "auto" : "locked",
    prebattlePotionSource: slot.prebattlePotionAuto ? "auto" : "locked",
    userInput: slot,
  };
}

function isProgressionProfile(
  value: ProgressionProfile | Readonly<Partial<Record<OperatorId, CombatRosterEntry>>> | undefined,
): value is ProgressionProfile {
  return (
    value !== undefined &&
    "source" in value &&
    typeof (value as ProgressionProfile).source === "string" &&
    "rosterStage" in value
  );
}

export function resolveSquadLoadout(
  squad: readonly [SlotUserInput, SlotUserInput, SlotUserInput, SlotUserInput],
  solverLoadout?: readonly SlotGearChoice[] | null,
  progressionOrRoster?:
    | ProgressionProfile
    | Readonly<Partial<Record<OperatorId, CombatRosterEntry>>>,
  gearScope: GearScope = "weapons_and_equips",
): [ResolvedSlotLoadout, ResolvedSlotLoadout, ResolvedSlotLoadout, ResolvedSlotLoadout] {
  const profile: ProgressionProfile | undefined = isProgressionProfile(progressionOrRoster)
    ? progressionOrRoster
    : progressionOrRoster
      ? { source: "roster", rosterStage: "actual", roster: progressionOrRoster }
      : undefined;
  const activeRoster = profile?.source === "roster" ? profile.roster : undefined;

  return mapTuple4(squad, (slot, idx) => {
    const choice = solverLoadout?.find(
      (c) => c.slot === idx && c.operatorId === slot.operatorId,
    );
    const rosterEntry = activeRoster?.[slot.operatorId];
    const plannedGoal =
      profile?.source === "roster" && profile.rosterStage === "planned"
        ? profile.plannedGoals?.[slot.operatorId]
        : undefined;
    const defaultWeaponId =
      profile?.source === "roster"
        ? resolveEffectiveRosterWeaponId(slot, rosterEntry, plannedGoal)
        : null;
    const rosterEquipIds = rosterEntry ? resolveValidRosterEquipIds(rosterEntry) : null;
    return resolveSlotLoadout(slot, choice, defaultWeaponId, rosterEquipIds, gearScope, profile);
  });
}

export function lockResolvedIntoUserInput(
  slot: SlotUserInput,
  resolved: ResolvedSlotLoadout,
  gearScope: GearScope = "weapons_and_equips",
): SlotUserInput {
  const lockWeapon = gearScope === "weapons_and_equips";
  const lockEquips = gearScope !== "locked_only";
  return {
    ...slot,
    weaponOverride: lockWeapon
      ? (resolved.weaponId || slot.weaponOverride)
      : slot.weaponOverride,
    suitOverride: lockEquips ? null : slot.suitOverride,
    equipOverrides: lockEquips
      ? mapTuple4(slot.equipOverrides, (ov, i) => resolved.equipIds[i] || ov)
      : [...slot.equipOverrides],
    tacticalItemId: slot.tacticalItemAuto ? (resolved.tacticalItemId ?? null) : slot.tacticalItemId,
    tacticalItemAuto: false,
    prebattlePotionId: slot.prebattlePotionAuto
      ? (resolved.prebattlePotionId ?? null)
      : slot.prebattlePotionId,
    prebattlePotionAuto: false,
  };
}

export function clearAllSlotOverrides(
  slot: SlotUserInput,
  gearScope: GearScope = "weapons_and_equips",
): SlotUserInput {
  const clearWeapon = gearScope === "weapons_and_equips";
  const clearEquips = gearScope !== "locked_only";
  return {
    ...slot,
    roleIntent: "auto",
    weaponOverride: clearWeapon ? null : slot.weaponOverride,
    suitOverride: clearEquips ? null : slot.suitOverride,
    equipOverrides: clearEquips ? [null, null, null, null] : [...slot.equipOverrides],
    tacticalItemId: null,
    tacticalItemAuto: false,
    prebattlePotionId: null,
    prebattlePotionAuto: false,
  };
}

export function hasExtraStats(slot: SlotUserInput): boolean {
  return (
    slot.extraAtkPct !== 0 ||
    slot.extraElemDmg !== 0 ||
    slot.extraCritRate !== 0 ||
    slot.extraCritDmg !== 0 ||
    slot.extraUltCharge !== 0 ||
    slot.extraArtsIntensity !== 0
  );
}
