import {
  OPERATOR_META,
  resolveOperatorId,
  type OperatorId,
  type OperatorSlug,
} from "#lib/domains/operators/operators.gen";
import { ensureWeaponsMeta } from "#lib/domains/weapons/catalog";
import { createLazyCatalog, loadJsonModule } from "#lib/utils/json";
import { clamp } from "#lib/utils/math";
import { getOperatorFormSpec } from "./forms.gen";
import type {
  AttrKey,
  CombatElement,
  EnemyTargetConfig,
  InstructionActionKind,
} from "./types";

export type { AttrKey, CombatElement, EnemyTargetConfig };

/** Official Endfield SP bar natural recovery: 1 bar (100 SP) per 12.5s = 8.0 SP/s */
export const SP_NATURAL_REGEN_PER_SEC = 8.0;
/** Base Ultimate Energy earned per 100 SP (1 bar) consumed by the team */
export const SP_TO_ULT_BASE_PER_BAR = 6.5;

export const ELEMENT_COLORS: Record<CombatElement, string> = {
  Physical: "var(--ink-secondary)",
  Fire: "#d94e34",
  Pulse: "#c78d0a",
  Cryst: "#2d87b8",
  Natural: "#2c9665",
};

export interface CombatSkillSubIcon {
  index: number;
  id: string;
  icon: string;
}

export interface CombatSkillDualForm {
  name: string;
  triggerHint?: string;
}

export interface CombatSkillEntry {
  name: string;
  icon: string;
  tags: string[];
  spCost: number;
  triggerHint: string;
  dualForms?: CombatSkillDualForm[];
  subIcons?: CombatSkillSubIcon[];
}

export interface CombatCatalogOperator {
  id: OperatorId;
  slug: OperatorSlug;
  name: string;
  enName: string;
  portrait: string;
  rarity: number;
  element: CombatElement;
  profession: number;
  weaponType: number;
  mainAttr: AttrKey;
  subAttr: AttrKey;
  recommendedWeapons: string[];
  defaultWeaponId: string;
  skills: {
    attack: CombatSkillEntry;
    battle: CombatSkillEntry;
    combo: CombatSkillEntry;
    ultimate: CombatSkillEntry;
  };
}

export interface CombatCatalogWeaponSkill {
  id: string;
  name: string;
  rawDesc: string;
  ranks: Record<string, number>[];
}

export interface CombatCatalogWeapon {
  id: string;
  name: string;
  rarity: number;
  weaponType: number;
  icon: string;
  skills: CombatCatalogWeaponSkill[];
}

export interface CombatEquipSuit {
  id: string;
  name: string;
  icon?: string;
  equipCount: number;
  desc: string;
}

export interface CombatT4Equip {
  id: string;
  name: string;
  icon?: string;
  /** 0 = 护甲, 1 = 护手, 2 = 配件 */
  part: number;
  suitId: string;
  baseDef?: number;
  mods: Array<{
    attr: string;
    values: [number, number, number, number];
  }>;
}

export interface CombatEnemyTemplate {
  id: string;
  name: string;
  tier: "dummy" | "boss" | "elite";
  def: number;
  poise: number;
  breakAtb: number;
  res: Record<CombatElement, number>;
}

export interface CombatTacticalItem {
  id: string;
  name: string;
  rarity: number;
  icon: string;
  thresholdRatio: number;
  energyRatio: number;
  isTeam: boolean;
  charges: number;
  castTimeSec: number;
  cooldownSec: number;
  recoverTimeSec: number;
}

export type PrebattlePotionCategory = "atk" | "dmg" | "crit" | "charge" | "cdr" | "attrs";

export interface CombatPrebattlePotion {
  id: string;
  name: string;
  rarity: number;
  icon: string;
  category: PrebattlePotionCategory;
  durationSec: number;
  atkPct: number;
  flatAtk: number;
  allDmgBonus: number;
  physDmgBonus: number;
  critRate: number;
  ultChargeEff: number;
  comboCdMult: number;
  allAttrs: number;
  defPct: number;
}

export interface CombatCatalog {
  version: string;
  operators: Record<string, CombatCatalogOperator>;
  weapons: Record<string, CombatCatalogWeapon>;
  suits: Record<string, CombatEquipSuit>;
  t4Equips: CombatT4Equip[];
  enemies: CombatEnemyTemplate[];
  tacticalItems: CombatTacticalItem[];
  prebattlePotions: CombatPrebattlePotion[];
}

interface RawUiSkillEntry {
  name: string;
  icon: string;
  tags?: string[];
  spCost?: number;
  triggerHint?: string;
  dualForms?: CombatSkillDualForm[];
  subIcons?: CombatSkillSubIcon[];
}

interface RawUiOperator {
  element: CombatElement;
  mainAttr: AttrKey;
  subAttr: AttrKey;
  weaponType: number;
  rarity: number;
  recommendedWeapons: string[];
  defaultWeaponId: string;
  skills: {
    attack: RawUiSkillEntry;
    battle: RawUiSkillEntry;
    combo: RawUiSkillEntry;
    ultimate: RawUiSkillEntry;
  };
}

interface RawUiWeapon {
  skills: CombatCatalogWeaponSkill[];
}

interface RawCombatUiJson {
  version: string;
  operators: Record<string, RawUiOperator>;
  weapons: Record<string, RawUiWeapon>;
  suits: Record<string, CombatEquipSuit>;
  t4Equips: CombatT4Equip[];
  enemies: CombatEnemyTemplate[];
  tacticalItems?: CombatTacticalItem[];
  prebattlePotions?: CombatPrebattlePotion[];
}

interface LoadedCombatCatalog {
  catalog: CombatCatalog;
  equipById: Map<string, CombatT4Equip>;
  equipsByPart: Record<0 | 1 | 2, CombatT4Equip[]>;
  activeT4Suits: readonly CombatEquipSuit[];
  tacticalItemById: Map<string, CombatTacticalItem>;
  prebattlePotionById: Map<string, CombatPrebattlePotion>;
}

function hydrateSkill(raw: RawUiSkillEntry): CombatSkillEntry {
  return {
    name: raw.name,
    icon: raw.icon,
    tags: raw.tags ?? [],
    spCost: raw.spCost ?? 0,
    triggerHint: raw.triggerHint ?? "",
    ...(raw.dualForms ? { dualForms: raw.dualForms } : {}),
    ...(raw.subIcons ? { subIcons: raw.subIcons } : {}),
  };
}

function buildLoadedCatalog(catalog: CombatCatalog): LoadedCombatCatalog {
  const equipById = new Map(catalog.t4Equips.map((e) => [e.id, e]));
  const equipsByPart: Record<0 | 1 | 2, CombatT4Equip[]> = {
    0: catalog.t4Equips.filter((e) => e.part === 0),
    1: catalog.t4Equips.filter((e) => e.part === 1),
    2: catalog.t4Equips.filter((e) => e.part === 2),
  };
  const countBySuit = new Map<string, number>();
  for (const eq of catalog.t4Equips) {
    if (!eq.suitId) continue;
    countBySuit.set(eq.suitId, (countBySuit.get(eq.suitId) ?? 0) + 1);
  }
  const activeT4Suits = Object.values(catalog.suits).filter(
    (suit) => (countBySuit.get(suit.id) ?? 0) >= 3,
  );
  return {
    catalog,
    equipById,
    equipsByPart,
    activeT4Suits,
    tacticalItemById: new Map(catalog.tacticalItems.map((item) => [item.id, item])),
    prebattlePotionById: new Map(catalog.prebattlePotions.map((potion) => [potion.id, potion])),
  };
}

const combatCatalog = createLazyCatalog<LoadedCombatCatalog>(async () => {
  const [raw, weaponsMeta] = await Promise.all([
    loadJsonModule<RawCombatUiJson>(() => import("#lib/data/combat-ui.json")),
    ensureWeaponsMeta(),
  ]);

  const operators: Record<string, CombatCatalogOperator> = {};
  for (const [rawId, rawOp] of Object.entries(raw.operators)) {
    const id = resolveOperatorId(rawId);
    if (!id) continue;
    const meta = OPERATOR_META[id];
    operators[id] = {
      id,
      slug: meta.slug,
      name: meta.name,
      enName: meta.enName,
      portrait: meta.portrait,
      rarity: rawOp.rarity,
      element: rawOp.element,
      profession: meta.profession,
      weaponType: rawOp.weaponType,
      mainAttr: rawOp.mainAttr,
      subAttr: rawOp.subAttr,
      recommendedWeapons: rawOp.recommendedWeapons,
      defaultWeaponId: rawOp.defaultWeaponId,
      skills: {
        attack: hydrateSkill(rawOp.skills.attack),
        battle: hydrateSkill(rawOp.skills.battle),
        combo: hydrateSkill(rawOp.skills.combo),
        ultimate: hydrateSkill(rawOp.skills.ultimate),
      },
    };
  }

  const weapons: Record<string, CombatCatalogWeapon> = {};
  for (const [wid, rawW] of Object.entries(raw.weapons)) {
    const wMeta = weaponsMeta.weapons[wid];
    if (!wMeta) continue;
    weapons[wid] = {
      id: wMeta.id,
      name: wMeta.name,
      rarity: wMeta.rarity,
      weaponType: wMeta.weaponType,
      icon: wMeta.icon,
      skills: rawW.skills,
    };
  }

  return buildLoadedCatalog({
    version: raw.version,
    operators,
    weapons,
    suits: raw.suits,
    t4Equips: raw.t4Equips,
    enemies: raw.enemies,
    tacticalItems: raw.tacticalItems ?? [],
    prebattlePotions: raw.prebattlePotions ?? [],
  });
}, "Combat catalog not loaded; call ensureCombatCatalog() first");

export async function ensureCombatCatalog(): Promise<CombatCatalog> {
  return (await combatCatalog.ensure()).catalog;
}

export function isCombatCatalogLoaded(): boolean {
  return combatCatalog.isLoaded();
}

export function getCombatCatalog(): CombatCatalog {
  return combatCatalog.get().catalog;
}

export function getCombatOperator(
  idOrName: string | null | undefined,
): CombatCatalogOperator | undefined {
  const loaded = combatCatalog.peek();
  if (!loaded) return undefined;
  const id = resolveOperatorId(idOrName);
  return id ? loaded.catalog.operators[id] : undefined;
}

export function getEquipById(id: string): CombatT4Equip | undefined {
  return combatCatalog.peek()?.equipById.get(id);
}

export function getTacticalItemById(id: string | null | undefined): CombatTacticalItem | undefined {
  if (!id) return undefined;
  return combatCatalog.peek()?.tacticalItemById.get(id);
}

export function getPrebattlePotionById(id: string | null | undefined): CombatPrebattlePotion | undefined {
  if (!id) return undefined;
  return combatCatalog.peek()?.prebattlePotionById.get(id);
}

export function getEquipsByPart(part: 0 | 1 | 2): readonly CombatT4Equip[] {
  return combatCatalog.peek()?.equipsByPart[part] ?? [];
}

export function getActiveT4Suits(): readonly CombatEquipSuit[] {
  return combatCatalog.peek()?.activeT4Suits ?? [];
}

export function resolveCueSkillIcon(
  operatorIdOrName: string,
  action: InstructionActionKind,
  formId?: string,
  iconKind?: string,
): string {
  const op = getCombatOperator(operatorIdOrName);
  if (!op) {
    return action === "plunge" || iconKind === "plunge"
      ? "/images/skills/icon_attackskillbig_down.png"
      : "/images/skills/icon_attack_sword.png";
  }

  const battleSubIcon = (index: number): string => {
    const subs = op.skills.battle.subIcons ?? [];
    return (
      subs.find((s) => s.index === index)?.icon ??
      subs[0]?.icon ??
      op.skills.battle.icon
    );
  };

  const ultSubIcon = (): string =>
    op.skills.ultimate.subIcons?.[0]?.icon ?? op.skills.ultimate.icon;

  if (iconKind) {
    switch (iconKind) {
      case "plunge":
        return "/images/skills/icon_attackskillbig_down.png";
      case "attack":
      case "pickup":
      case "switch_controller":
      case "hold":
        return op.skills.attack.icon;
      case "battle":
        return op.skills.battle.icon;
      case "battle_sub1":
        return battleSubIcon(1);
      case "battle_sub2":
        return battleSubIcon(2);
      case "combo":
        return op.skills.combo.icon;
      case "ult":
      case "ultimate":
        return op.skills.ultimate.icon;
      case "ult_sub":
        return ultSubIcon();
    }
  }

  switch (action) {
    case "plunge":
      return "/images/skills/icon_attackskillbig_down.png";
    case "combo":
      return op.skills.combo.icon;
    case "ultimate":
      return formId === "ult_p2" ? ultSubIcon() : op.skills.ultimate.icon;
    case "pickup":
    case "switch_controller":
    case "hold":
      return op.skills.attack.icon;
    case "battle": {
      const fid = formId?.trim();
      if (!fid || fid === "battle" || fid === "normal_skill") {
        return op.skills.battle.icon;
      }
      const spec = getOperatorFormSpec(fid);
      if (spec) {
        if (spec.iconSlot === "combo") return op.skills.combo.icon;
        if (spec.iconSlot === "battle_sub2") return battleSubIcon(2);
        if (spec.iconSlot === "battle_sub1") return battleSubIcon(1);
      }
      const matchedSub = op.skills.battle.subIcons?.find((s) => s.id === fid);
      return matchedSub?.icon ?? op.skills.battle.icon;
    }
  }
}

export function resolveEquipPartIcon(part: number): string {
  const clamped = clamp(Math.round(part), 0, 2);
  return `/images/equips/icon_equip_part_${clamped + 1}.png`;
}

export function resolveEquipIcon(
  equipOrId: CombatT4Equip | string | null | undefined,
  fallbackPart = 0,
): string {
  const eq =
    typeof equipOrId === "string"
      ? getEquipById(equipOrId)
      : (equipOrId ?? undefined);
  if (eq?.icon) return eq.icon;
  if (eq?.id) return `/images/equips/${eq.id}.png`;
  if (typeof equipOrId === "string" && equipOrId.trim()) {
    return `/images/equips/${equipOrId.trim()}.png`;
  }
  return resolveEquipPartIcon(eq?.part ?? fallbackPart);
}

export function resolveSuitIcon(suitId: string | null | undefined): string {
  if (!suitId || suitId === "__custom__" || suitId === "__scatter__") {
    return resolveEquipPartIcon(0);
  }
  const loaded = combatCatalog.peek();
  if (!loaded) return resolveEquipPartIcon(0);
  const suit = loaded.catalog.suits[suitId];
  if (suit?.icon) return suit.icon;
  const firstBody = getEquipsByPart(0).find((e) => e.suitId === suitId);
  if (firstBody) return resolveEquipIcon(firstBody, 0);
  const firstAny = loaded.catalog.t4Equips.find((e) => e.suitId === suitId);
  return firstAny
    ? resolveEquipIcon(firstAny, firstAny.part)
    : resolveEquipPartIcon(0);
}

function evalCatalogBbExpr(
  expr: string,
  bb: Record<string, number>,
  bbLower: Record<string, number>,
): number | undefined {
  const s = expr.trim();
  if (!s) return undefined;

  const atom = (tok: string): number | undefined => {
    const t = tok.trim();
    if (!t) return undefined;
    const num = Number(t);
    if (!Number.isNaN(num)) return num;
    if (t.startsWith("-") && t.length > 1) {
      const inner = atom(t.slice(1));
      return inner !== undefined ? -inner : undefined;
    }
    if (bb[t] !== undefined) return bb[t];
    return bbLower[t.toLowerCase()];
  };

  const mulDiv = (expr: string): number | undefined => {
    const t = expr.trim();
    if (!t) return undefined;
    let acc: number | undefined;
    let op: "*" | "/" = "*";
    let start = 0;
    for (let i = 0; i <= t.length; i++) {
      const ch = t[i];
      if (i === t.length || ch === "*" || ch === "/") {
        const val = atom(t.slice(start, i));
        if (val === undefined) return undefined;
        if (acc === undefined) {
          acc = val;
        } else if (op === "*") {
          acc *= val;
        } else {
          if (val === 0) return undefined;
          acc /= val;
        }
        if (ch === "*" || ch === "/") op = ch;
        start = i + 1;
      }
    }
    return acc;
  };

  let total = 0;
  let sign = 1;
  let start = 0;
  for (let i = 0; i <= s.length; i++) {
    const ch = s[i];
    const isBinaryAddSub =
      (ch === "+" || ch === "-") &&
      i > start &&
      !/[*+/(-]\s*$/.test(s.slice(start, i));
    if (i === s.length || isBinaryAddSub) {
      const term = mulDiv(s.slice(start, i));
      if (term === undefined) return undefined;
      total += sign * term;
      sign = ch === "-" ? -1 : 1;
      start = i + 1;
    }
  }
  return total;
}

export function interpolateGameDesc(
  rawDesc: string | undefined,
  bb: Record<string, number> | undefined,
  fallbackDesc = "",
): string {
  if (!rawDesc || !bb) return fallbackDesc || rawDesc || "";
  const bbLower: Record<string, number> = {};
  for (const [k, v] of Object.entries(bb)) {
    bbLower[k.toLowerCase()] = v;
  }
  return rawDesc.replace(/\{([^{}]+)\}/g, (full, inner: string) => {
    const [keyPart = "", fmtPart = ""] = inner.split(":");
    const val = evalCatalogBbExpr(keyPart, bb, bbLower);
    if (val === undefined) return full;
    const fmt = fmtPart.trim();
    if (fmt.includes("%")) {
      const digits = fmt.includes(".00%") ? 2 : fmt.includes(".0%") ? 1 : 0;
      return `${(val * 100).toFixed(digits)}%`;
    }
    if (fmt.includes(".0")) {
      return val.toFixed(1);
    }
    if (Math.abs(val - Math.round(val)) < 1e-4) {
      return String(Math.round(val));
    }
    return val.toFixed(2);
  });
}

/**
 * Resolves the pre-interpolated combo skill trigger rule (honoring stance dual forms when active).
 */
export function resolveInterpolatedTriggerHint(
  op: Pick<CombatCatalogOperator, "skills"> | null | undefined,
  overrideRawHint?: string,
  activeStance?: string | null,
): string {
  if (!op) return "满足队伍附着、异常或破防前置条件后触发。";
  const combo = op.skills.combo;
  let stanceHint = "";
  if (activeStance && combo.dualForms?.length) {
    const matched = combo.dualForms.find((f) => f.name === activeStance);
    if (matched?.triggerHint) {
      stanceHint = matched.triggerHint;
    }
  }
  const text = (stanceHint || overrideRawHint || combo.triggerHint || "")
    .replace(/\s+/g, " ")
    .trim();
  return text || "满足队伍附着、异常或破防前置条件后触发。";
}

/**
 * Strips the leading trigger sentence from an official skill description so the Atlas page
 * never duplicates the trigger rule inside the skill effect body.
 */
export function stripTriggerSentenceFromDesc(
  desc: string,
  triggerHint: string,
): string {
  const cleanedDesc = (desc ?? "").trim();
  const hint = (triggerHint ?? "").trim();
  if (!cleanedDesc || !hint) return cleanedDesc;
  const lines = cleanedDesc.split(/\r?\n/);
  const first = (lines[0] ?? "").trim();
  const normalizedHint = hint.replace(/^【[^】]+】\s*/, "").trim();
  if (
    first === hint ||
    first === normalizedHint ||
    (normalizedHint.length >= 6 &&
      (first.startsWith(normalizedHint) ||
        first.replace(/^【[^】]+】\s*/, "").startsWith(normalizedHint)))
  ) {
    return lines.slice(1).join("\n").trim() || cleanedDesc;
  }
  return cleanedDesc;
}
