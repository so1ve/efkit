import type { OperatorId } from "#lib/domains/operators/operators.gen";
import { clamp, clampInt, mapTuple4 } from "#lib/utils/math";
import type { GearScope } from "./api.gen";
import {
  getCombatCatalog,
  getCombatOperator,
  getEquipsByPart,
  isCombatCatalogLoaded,
  type AttrKey,
  type CombatT4Equip,
} from "./catalog";
import type {
  CombatRosterEntry,
  GearOverrideSource,
  ResolvedSlotLoadout,
  RoleIntent,
  SlotGearChoice,
  SlotLoadoutInput,
  SlotUserInput,
} from "./types";

export type WeaponEssencePreset = "flawless" | "transitional" | "none" | "custom";

const ESSENCE_BASE: Record<Exclude<WeaponEssencePreset, "custom">, readonly [number, number, number]> = {
  flawless: [9, 9, 4],
  transitional: [6, 6, 2],
  none: [4, 4, 1],
};

export function weaponRanksFromRefine(refine: number): [number, number, number] {
  return [9, 9, 3 + clampInt(refine, 1, 6, 1)];
}

export function decomposeWeaponRanks(ranks: readonly number[]): {
  potential: 0 | 1 | 2 | 3 | 4 | 5;
  essencePreset: WeaponEssencePreset;
  ess3: number;
  ranks: [number, number, number];
} {
  const r0 = clampInt(ranks[0], 1, 9, 9);
  const r1 = clampInt(ranks[1], 1, 9, 9);
  const r2 = clampInt(ranks[2], 1, 9, 4);
  const ess3 = r0 >= 8 && r1 >= 8 ? clamp(r2 - 1, 0, 3) : r0 <= 4 && r1 <= 4 ? 0 : clamp(r2 - 1, 0, 1);
  const potential = clamp(r2 - 1 - ess3, 0, 5) as 0 | 1 | 2 | 3 | 4 | 5;
  let essencePreset: WeaponEssencePreset = "custom";
  for (const [k, [b0, b1, b2]] of Object.entries(ESSENCE_BASE) as [
    Exclude<WeaponEssencePreset, "custom">,
    readonly [number, number, number],
  ][]) {
    if (r0 === b0 && r1 === b1 && r2 === b2 + potential) {
      essencePreset = k;
      break;
    }
  }
  return { potential, essencePreset, ess3, ranks: [r0, r1, r2] };
}

export function weaponRanksForEssencePreset(
  preset: Exclude<WeaponEssencePreset, "custom">,
  potential: number,
): [number, number, number] {
  const [b0, b1, b2] = ESSENCE_BASE[preset];
  return [b0, b1, b2 + clampInt(potential, 0, 5, 0)];
}

export function weaponRanksForPotential(
  potential: number,
  prevRanks?: readonly number[],
): [number, number, number] {
  const pot = clampInt(potential, 0, 5, 0);
  if (!prevRanks) return [9, 9, 4 + pot];
  const { essencePreset, ess3, ranks } = decomposeWeaponRanks(prevRanks);
  return essencePreset !== "custom"
    ? weaponRanksForEssencePreset(essencePreset, pot)
    : [ranks[0], ranks[1], clamp(1 + ess3 + pot, 1, 9)];
}

export function formatWeaponPotentialLabel(pot: number): string {
  return pot >= 5 ? "满潜" : `${pot}潜`;
}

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

function createNeutralWeaponId(opId: OperatorId): string {
  const op = getCombatOperator(opId);
  return op ? (op.recommendedWeapons[0] ?? op.defaultWeaponId ?? "") : "";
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
  return {
    operatorId,
    level: r ? clampInt(r.level, 1, 90, 90) : 90,
    elite: r ? clampInt(r.elite, 0, 4, 4) : 4,
    potential: 0,
    skillLevels: r
      ? mapTuple4(r.skills, (v) => clampInt(v, 1, 12, 12))
      : [12, 12, 12, 12],
    weaponLevel: r ? clampInt(r.weaponLevel, 1, 90, 90) : 90,
    weaponRanks: [9, 9, 4],
    equipForge: 3,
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
  const fbWeapon = defaultWeaponId || createNeutralWeaponId(slot.operatorId);
  const fbEquips =
    suitOverride && suitOverride !== "__scatter__"
      ? pickRecommendedEquipSetForSuit(slot, suitOverride)
      : createNeutralEquipIds(slot.operatorId);
  return {
    ...rest,
    ...(tactical != null ? { tacticalItemId: tactical } : {}),
    tacticalItemLocked: !tacticalItemAuto,
    ...(potion != null ? { prebattlePotionId: potion } : {}),
    prebattlePotionLocked: !prebattlePotionAuto,
    skillLevels: [...slot.skillLevels],
    weaponRanks: [...slot.weaponRanks],
    weaponId: weaponOverride ?? solverChoice?.weaponId ?? fbWeapon,
    equipIds: mapTuple4(
      equipOverrides,
      (ov, i) => ov ?? solverChoice?.equipIds[i] ?? fbEquips[i],
    ),
    weaponLocked: weaponOverride !== null,
    ...(suitOverride !== null ? { lockedSuitId: suitOverride } : {}),
    equipLocked: mapTuple4(equipOverrides, (ov) => ov !== null),
  };
}

export function toSolverSlotInput(
  slot: SlotUserInput,
  defaultWeaponId?: string | null,
): SlotLoadoutInput {
  return buildResolvedCore(slot, null, defaultWeaponId);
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
): ResolvedSlotLoadout {
  const src = (v: string | null): GearOverrideSource => (v !== null ? "locked" : "auto");
  return {
    ...buildResolvedCore(slot, solverChoice, defaultWeaponId),
    weaponSource: src(slot.weaponOverride),
    suitSource: src(slot.suitOverride),
    equipSources: mapTuple4(slot.equipOverrides, src),
    tacticalItemSource: slot.tacticalItemAuto ? "auto" : "locked",
    prebattlePotionSource: slot.prebattlePotionAuto ? "auto" : "locked",
    userInput: slot,
  };
}

export function resolveSquadLoadout(
  squad: readonly [SlotUserInput, SlotUserInput, SlotUserInput, SlotUserInput],
  solverLoadout?: readonly SlotGearChoice[] | null,
  rosterForWeaponFallback?: Readonly<Partial<Record<OperatorId, CombatRosterEntry>>>,
): [ResolvedSlotLoadout, ResolvedSlotLoadout, ResolvedSlotLoadout, ResolvedSlotLoadout] {
  return mapTuple4(squad, (slot, idx) => {
    const choice = solverLoadout?.find(
      (c) => c.slot === idx && c.operatorId === slot.operatorId,
    );
    const rosterWeaponId = rosterForWeaponFallback
      ? resolveValidRosterWeaponId(slot.operatorId, rosterForWeaponFallback[slot.operatorId])
      : null;
    return resolveSlotLoadout(slot, choice, rosterWeaponId);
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
