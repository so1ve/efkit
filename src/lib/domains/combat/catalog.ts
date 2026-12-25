import {
  OPERATOR_META,
  resolveOperatorId,
  type OperatorId,
  type OperatorSlug,
} from "#lib/domains/operators/operators.gen";
import { ensureWeaponsMeta } from "#lib/domains/weapons/catalog";
import { loadJsonModule } from "#lib/utils/json";
import { clamp } from "#lib/utils/math";
import type {
  AttrKey,
  CombatElement,
  CueConditionKind,
  DerivedMovePolicyMode,
  EnemyTargetConfig,
  GearScope,
  HoldKind,
  InstructionActionKind,
  ProgressionSource,
  ResolvedRole,
  RoleIntent,
  ScenarioMode,
  SectionKind,
  TierKey,
} from "./types";

export type { AttrKey, CombatElement, EnemyTargetConfig };
export {
  formatPrebattlePotionEffects,
  formatTacticalItemRule,
  formatTacticalItemSummary,
  PREBATTLE_POTION_CATEGORY_LABELS,
} from "#lib/i18n/combat-consumables";

/** Official Endfield SP bar natural recovery: 1 bar (100 SP) per 12.5s = 8.0 SP/s */
export const SP_NATURAL_REGEN_PER_SEC = 8.0;
/** Base Ultimate Energy earned per 100 SP (1 bar) consumed by the team */
export const SP_TO_ULT_BASE_PER_BAR = 6.5;

export const ELEMENT_LABELS: Record<CombatElement, string> = {
  Physical: "物理",
  Fire: "灼热",
  Pulse: "电磁",
  Cryst: "寒冷",
  Natural: "自然",
};

export const ELEMENT_COLORS: Record<CombatElement, string> = {
  Physical: "var(--ink-secondary)",
  Fire: "#d94e34",
  Pulse: "#c78d0a",
  Cryst: "#2d87b8",
  Natural: "#2c9665",
};

export const ATTR_LABELS: Record<AttrKey, string> = {
  str: "力量",
  agi: "敏捷",
  wisd: "智识",
  will: "意志",
};

export const ROLE_INTENT_LABELS: Record<RoleIntent, string> = {
  auto: "自动识别",
  primary_core: "主C",
  sub_core: "副C",
  pure_support: "辅助",
};

export const RESOLVED_ROLE_LABELS: Record<ResolvedRole, string> = {
  primary_core: "主C",
  sub_core: "副C",
  pure_support: "辅助",
};

export const PROFESSION_LABELS: Record<number, string> = {
  0: "近卫",
  2: "重装",
  4: "辅助",
  5: "术师",
  7: "先锋",
  8: "突击",
};

export const PROGRESSION_SOURCE_LABELS: Record<ProgressionSource, string> = {
  roster: "我的名册",
  benchmark_01: "0+1基准",
  benchmark_56: "5+6满配",
  custom: "自定义",
};

export const GEAR_SCOPE_LABELS: Record<GearScope, string> = {
  keep_weapons: "仅配装备",
  weapons_and_equips: "武器+装备全自动",
  locked_only: "全部手动",
};

export const SCENARIO_MODE_LABELS: Record<ScenarioMode, string> = {
  sustained: "常态循环",
  hot_burst: "满能爆发",
  timed: "限时挑战",
};

export const TIER_LABELS: Record<TierKey, string> = {
  easy: "省心循环",
  standard: "进阶标准",
  limit: "极限上限",
};

export const DERIVED_POLICY_MODE_LABELS: Record<DerivedMovePolicyMode, string> = {
  auto: "自动权衡",
  prefer: "偏好编入",
  once_per_round: "每轮限1次",
  forbid: "不使用",
};

export const SECTION_KIND_LABELS: Record<SectionKind, string> = {
  opener: "起手铺垫",
  charge_loop: "充能循环",
  charge_tail: "末轮微调",
  burst_payoff: "爆发收尾",
};

export const CUE_CONDITION_LABELS: Record<CueConditionKind, string> = {
  on_ready: "亮起即按",
  after_final_strike: "重击后按",
  at_inflict_stacks: "叠够附着层数后按",
  at_break_stacks: "叠够破防层数后按",
  inside_field: "领域内按",
  after_p2_open: "二段解锁后按",
  immediate: "立即衔接",
};

export const HOLD_KIND_LABELS: Record<HoldKind, string> = {
  max_stacks: "等满层附着/破防",
  pool_settle: "等笔意真伤结算",
  custom_duration: "自定义停手等待",
};

export const RESISTANCE_GRADES: readonly {
  grade: string;
  label: string;
  value: number;
  multiplierLabel: string;
}[] = [
  { grade: "弱点", label: "弱点 (-20)", value: -20, multiplierLabel: "120%" },
  { grade: "D", label: "D级 (0)", value: 0, multiplierLabel: "100%" },
  { grade: "C", label: "C级 (20)", value: 20, multiplierLabel: "80%" },
  { grade: "B", label: "B级 (35)", value: 35, multiplierLabel: "65%" },
  { grade: "A", label: "A级 (50)", value: 50, multiplierLabel: "50%" },
  { grade: "S", label: "S级 (70)", value: 70, multiplierLabel: "30%" },
];

export function resistanceToGrade(res: number): string {
  if (res < 0) return "弱点";
  if (res <= 5) return "D";
  if (res <= 25) return "C";
  if (res <= 42) return "B";
  if (res <= 58) return "A";
  return "S";
}

/**
 * Formats internal 0..300 SP points into Endfield HUD SP bars (`1 格 = 100 技力`, max `3 格`).
 */
export function formatSpBars(spPoints: number, withUnit = true): string {
  const bars = Math.max(0, spPoints) / 100;
  let numStr: string;
  if (Math.abs(bars - Math.round(bars)) < 0.04) {
    numStr = String(Math.round(bars));
  } else if (Math.abs(bars * 4 - Math.round(bars * 4)) < 0.04 && bars < 1) {
    numStr = bars.toFixed(2).replace(/0$/, "");
  } else {
    numStr = bars.toFixed(1).replace(/\.0$/, "");
  }
  return withUnit ? `${numStr}格` : numStr;
}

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

let catalogCache: CombatCatalog | null = null;
let catalogPromise: Promise<CombatCatalog> | null = null;
let equipByIdCache: Map<string, CombatT4Equip> | null = null;
let equipsByPartCache: Record<0 | 1 | 2, CombatT4Equip[]> | null = null;
let activeT4SuitsCache: readonly CombatEquipSuit[] | null = null;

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

function hydrateCatalogCaches(catalog: CombatCatalog): void {
  catalogCache = catalog;
  equipByIdCache = new Map(catalog.t4Equips.map((e) => [e.id, e]));
  equipsByPartCache = {
    0: catalog.t4Equips.filter((e) => e.part === 0),
    1: catalog.t4Equips.filter((e) => e.part === 1),
    2: catalog.t4Equips.filter((e) => e.part === 2),
  };
  const countBySuit = new Map<string, number>();
  for (const eq of catalog.t4Equips) {
    if (!eq.suitId) continue;
    countBySuit.set(eq.suitId, (countBySuit.get(eq.suitId) ?? 0) + 1);
  }
  activeT4SuitsCache = Object.values(catalog.suits).filter(
    (suit) => (countBySuit.get(suit.id) ?? 0) >= 3,
  );
}

export async function ensureCombatCatalog(): Promise<CombatCatalog> {
  if (catalogCache) return catalogCache;
  if (!catalogPromise) {
    catalogPromise = Promise.all([
      loadJsonModule<RawCombatUiJson>(() => import("#lib/data/combat-ui.json")),
      ensureWeaponsMeta(),
    ])
      .then(([raw, weaponsMeta]) => {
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

        const catalog: CombatCatalog = {
          version: raw.version,
          operators,
          weapons,
          suits: raw.suits,
          t4Equips: raw.t4Equips,
          enemies: raw.enemies,
          tacticalItems: raw.tacticalItems ?? [],
          prebattlePotions: raw.prebattlePotions ?? [],
        };
        hydrateCatalogCaches(catalog);
        return catalog;
      })
      .catch((err: unknown) => {
        catalogPromise = null;
        throw err;
      });
  }
  return catalogPromise;
}

export function isCombatCatalogLoaded(): boolean {
  return catalogCache !== null;
}

export function getCombatCatalog(): CombatCatalog {
  if (!catalogCache) {
    throw new Error("Combat catalog not loaded; call ensureCombatCatalog() first");
  }
  return catalogCache;
}

export function getCombatOperator(
  idOrName: string | null | undefined,
): CombatCatalogOperator | undefined {
  if (!catalogCache) return undefined;
  const id = resolveOperatorId(idOrName);
  return id ? catalogCache.operators[id] : undefined;
}

export function getEquipById(id: string): CombatT4Equip | undefined {
  return equipByIdCache?.get(id);
}

export function getTacticalItemById(id: string | null | undefined): CombatTacticalItem | undefined {
  return catalogCache?.tacticalItems.find((item) => item.id === id);
}

export function getPrebattlePotionById(id: string | null | undefined): CombatPrebattlePotion | undefined {
  return catalogCache?.prebattlePotions.find((potion) => potion.id === id);
}

export function getEquipsByPart(part: 0 | 1 | 2): readonly CombatT4Equip[] {
  return equipsByPartCache?.[part] ?? [];
}

export function getActiveT4Suits(): readonly CombatEquipSuit[] {
  return activeT4SuitsCache ?? [];
}

const BATTLE_SUB1_FORM_IDS = new Set([
  "mifu_s2",
  "liino_cancel",
  "mimino_cancel",
  "arcane_detonate",
  "si_ink_open",
  "si_ink_close",
  "argent_flow_benting",
  "purrchena_headbutt",
]);

export function resolveCueSkillIcon(
  operatorIdOrName: string,
  action: InstructionActionKind,
  formId?: string,
  iconKind?: string,
  _visualTag?: string,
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
      case "battle_sub_1":
      case "battle_alt":
        return battleSubIcon(1);
      case "battle_sub2":
      case "battle_sub_2":
        return battleSubIcon(2);
      case "combo":
      case "combo_icon":
        return op.skills.combo.icon;
      case "ult":
      case "ultimate":
        return op.skills.ultimate.icon;
      case "ult_sub":
      case "ultimate_p2":
        return ultSubIcon();
    }
  }

  switch (action) {
    case "plunge":
      return "/images/skills/icon_attackskillbig_down.png";
    case "combo":
      return op.skills.combo.icon;
    case "ultimate":
      return op.skills.ultimate.icon;
    case "ultimate_p2":
      return ultSubIcon();
    case "pickup":
    case "switch_controller":
    case "hold":
      return op.skills.attack.icon;
    case "battle": {
      const fid = formId?.trim();
      if (!fid || fid === "battle" || fid === "normal_skill") {
        return op.skills.battle.icon;
      }
      if (fid === "camille_hunt") {
        return op.skills.combo.icon;
      }
      if (fid === "mifu_s3") {
        return battleSubIcon(2);
      }
      if (BATTLE_SUB1_FORM_IDS.has(fid)) {
        return battleSubIcon(1);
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
  if (!catalogCache) return resolveEquipPartIcon(0);
  const suit = catalogCache.suits[suitId];
  if (suit?.icon) return suit.icon;
  const firstBody = getEquipsByPart(0).find((e) => e.suitId === suitId);
  if (firstBody) return resolveEquipIcon(firstBody, 0);
  const firstAny = catalogCache.t4Equips.find((e) => e.suitId === suitId);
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

  if (s.includes("*")) {
    let acc = 1;
    for (const part of s.split("*")) {
      const v = atom(part);
      if (v === undefined) return undefined;
      acc *= v;
    }
    return acc;
  }
  if (s.includes("+")) {
    let acc = 0;
    for (const part of s.split("+")) {
      const v = atom(part);
      if (v === undefined) return undefined;
      acc += v;
    }
    return acc;
  }
  const dashIdx = s.indexOf("-", 1);
  if (dashIdx > 0) {
    const lv = atom(s.slice(0, dashIdx));
    const rv = atom(s.slice(dashIdx + 1));
    if (lv !== undefined && rv !== undefined) return lv - rv;
  }
  return atom(s);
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
