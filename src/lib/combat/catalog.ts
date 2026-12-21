import rawCombatCatalog from "../../data/combat-catalog.json";
import { OPERATOR_ID, resolveOperatorId, type OperatorId, type OperatorSlug } from "../operators.gen";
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
  TimelineActionKind,
} from "./types";

export type {
  AttrKey,
  CombatElement,
  EnemyTargetConfig,
  TimelineActionKind,
};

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

export const DERIVED_POLICY_MODE_LABELS: Record<DerivedMovePolicyMode, string> =
  {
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

export const INSTRUCTION_ACTION_LABELS: Record<InstructionActionKind, string> =
  {
    battle: "战技",
    combo: "连携技",
    ultimate: "终结技",
    ultimate_p2: "二段终结技",
    plunge: "下落攻击",
    pickup: "顺路拾取",
    hold: "停手等待",
  };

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

export interface CombatSubSkillDescRow {
  label: string;
  values: string[];
}

export interface CombatSubSkill {
  id: string;
  name?: string;
  icon?: string;
  costType: number;
  costValue: number;
  cds: number[];
  levels: Record<string, number>[];
  subDescs?: CombatSubSkillDescRow[];
}

export interface CombatSkillEntry {
  name: string;
  icon: string;
  desc: string;
  rawDesc?: string;
  triggerHint: string;
  tags: string[];
  spCost: number;
  ultCost: number;
  cd: number;
  subSkills: CombatSubSkill[];
  dualForms?: Array<{
    name: string;
    desc: string;
    rawDesc?: string;
    tags: string[];
  }>;
}

export interface CombatTalentTier {
  name: string;
  level: number;
  breakStage: number;
  desc: string;
  tags: string[];
  bb: Record<string, number>;
}

export interface CombatPotentialBbMod {
  slot: "attack" | "battle" | "combo" | "ultimate";
  key: string;
  op: "add" | "mul" | "set";
  value: number;
}

export interface CombatPotentialTier {
  level: number;
  name: string;
  desc: string;
  attrMods: Array<{ attr: string; value: number }>;
  ultCostMult?: number;
  comboCdDelta?: number;
  bbMods?: CombatPotentialBbMod[];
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
  attrNodeBonuses: [number, number, number, number];
  baseCurves: {
    atk: number[];
    hp: number[];
    str: number[];
    agi: number[];
    wisd: number[];
    will: number[];
  };
  skills: {
    attack: CombatSkillEntry;
    battle: CombatSkillEntry;
    combo: CombatSkillEntry;
    ultimate: CombatSkillEntry;
  };
  talents: CombatTalentTier[][];
  potentials?: CombatPotentialTier[];
}

export interface CombatCatalogWeaponSkill {
  id: string;
  name: string;
  desc: string;
  rawDesc: string;
  tags: string[];
  ranks: Record<string, number>[];
}

export interface CombatCatalogWeapon {
  id: string;
  name: string;
  rarity: number;
  weaponType: number;
  icon: string;
  baseAtk: number[];
  skills: CombatCatalogWeaponSkill[];
}

export interface CombatEquipSuit {
  id: string;
  name: string;
  icon?: string;
  equipCount: number;
  skillId: string;
  desc: string;
  tags: string[];
  bb: Record<string, number>;
}

export interface CombatT4Equip {
  id: string;
  name: string;
  icon?: string;
  /** 0 = 护甲, 1 = 护手, 2 = 配件 */
  part: number;
  suitId: string;
  minWearLv?: number;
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
  hpByLevel: number[];
}

export interface CombatCatalog {
  version: string;
  battleConst: {
    atkRateOfMain: number;
    atkRateOfSub: number;
    efficiencyOfDEF: number;
    maxResistance: number;
    equipEnhanceRatios: number[];
  };
  operators: Record<string, CombatCatalogOperator>;
  weapons: Record<string, CombatCatalogWeapon>;
  suits: Record<string, CombatEquipSuit>;
  t4Equips: CombatT4Equip[];
  enemies: CombatEnemyTemplate[];
}

function normalizeCatalogStrings<T>(value: T): T {
  if (typeof value === "string") {
    return (
      value.includes("\u00b7") ? value.replace(/\u00b7/g, " ") : value
    ) as unknown as T;
  }
  if (Array.isArray(value)) {
    return value.map((item) => normalizeCatalogStrings(item)) as unknown as T;
  }
  if (value && typeof value === "object") {
    const out: Record<string, unknown> = {};
    for (const [k, v] of Object.entries(value as Record<string, unknown>)) {
      out[k] = normalizeCatalogStrings(v);
    }
    return out as T;
  }
  return value;
}

export const COMBAT_CATALOG: CombatCatalog = normalizeCatalogStrings(
  rawCombatCatalog as unknown as CombatCatalog
);

export function getCombatOperator(
  idOrName: string | null | undefined
): CombatCatalogOperator | undefined {
  const id = resolveOperatorId(idOrName);
  return id ? COMBAT_CATALOG.operators[id] : undefined;
}

export const RAW_COMBAT_CATALOG_JSON: string = JSON.stringify(COMBAT_CATALOG);

export const EQUIP_BY_ID = new Map<string, CombatT4Equip>(
  COMBAT_CATALOG.t4Equips.map((e) => [e.id, e])
);

export const EQUIPS_BY_PART: Record<0 | 1 | 2, CombatT4Equip[]> = {
  0: COMBAT_CATALOG.t4Equips.filter((e) => e.part === 0),
  1: COMBAT_CATALOG.t4Equips.filter((e) => e.part === 1),
  2: COMBAT_CATALOG.t4Equips.filter((e) => e.part === 2),
};

const EQUIP_COUNT_BY_SUIT = new Map<string, number>();
for (const partEquips of Object.values(EQUIPS_BY_PART)) {
  for (const eq of partEquips) {
    if (!eq.suitId) continue;
    EQUIP_COUNT_BY_SUIT.set(
      eq.suitId,
      (EQUIP_COUNT_BY_SUIT.get(eq.suitId) ?? 0) + 1
    );
  }
}

export const ACTIVE_T4_SUITS: readonly CombatEquipSuit[] = Object.values(
  COMBAT_CATALOG.suits
).filter((suit) => (EQUIP_COUNT_BY_SUIT.get(suit.id) ?? 0) >= 3);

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

export function actionKindToTimelineKind(
  action: InstructionActionKind,
  formId?: string
): TimelineActionKind {
  switch (action) {
    case "plunge":
      return "plunging_attack";
    case "combo":
      return "combo_skill";
    case "ultimate":
      return "ultimate_skill";
    case "ultimate_p2":
      return "ultimate_p2";
    case "pickup":
      return "field_pickup";
    case "hold":
      return "wait_sp";
    case "battle":
      if (
        formId === "liino_cancel" ||
        formId === "toggle" ||
        formId === "cancel"
      ) {
        return "liino_toggle";
      }
      if (
        formId === "arcane_detonate" ||
        formId === "mimino_cancel" ||
        formId === "detonate" ||
        formId === "si_ink_close"
      ) {
        return "stance_cancel";
      }
      return "battle_skill";
  }
}

export function timelineKindToInstructionAction(kind: TimelineActionKind): {
  action: InstructionActionKind;
  formId?: string;
} {
  switch (kind) {
    case "plunging_attack":
      return { action: "plunge" };
    case "combo_skill":
      return { action: "combo" };
    case "ultimate_skill":
      return { action: "ultimate" };
    case "ultimate_p2":
      return { action: "ultimate_p2" };
    case "field_pickup":
      return { action: "pickup" };
    case "wait_sp":
      return { action: "hold" };
    case "liino_toggle":
      return { action: "battle", formId: "liino_cancel" };
    case "stance_cancel":
      return { action: "battle", formId: "arcane_detonate" };
    case "battle_skill":
    case "attack_chain":
      return { action: "battle" };
  }
}

export function resolveStepSkillIcon(
  operatorIdOrName: string,
  kind: TimelineActionKind,
  actionLabel?: string
): string {
  const op = getCombatOperator(operatorIdOrName);
  if (!op) return "/images/skills/icon_attack_sword.png";

  if (kind === "plunging_attack") {
    return "/images/skills/icon_attackskillbig_down.png";
  }
  if (kind === "attack_chain") {
    return op.skills.attack.icon;
  }
  if (kind === "combo_skill") {
    return op.skills.combo.icon;
  }
  if (kind === "ultimate_p2") {
    return (
      op.skills.ultimate.subSkills.find((s) => s.icon)?.icon ??
      op.skills.ultimate.icon
    );
  }
  if (kind === "ultimate_skill") {
    return op.skills.ultimate.icon;
  }
  if (kind === "liino_toggle" || kind === "stance_cancel") {
    return (
      op.skills.battle.subSkills.find((s) => s.icon)?.icon ??
      op.skills.battle.icon
    );
  }
  if (kind === "battle_skill") {
    if (op.id === OPERATOR_ID.mifu) {
      if (
        actionLabel?.startsWith("清波 追形") ||
        (actionLabel?.includes("追形") && !actionLabel?.startsWith("清波 开天"))
      ) {
        return (
          op.skills.battle.subSkills[1]?.icon ??
          "/images/skills/icon_skill_mifu_02.png"
        );
      }
      if (actionLabel?.includes("开天")) {
        return (
          op.skills.battle.subSkills[2]?.icon ??
          "/images/skills/icon_skill_mifu_03.png"
        );
      }
    }
    if (op.id === OPERATOR_ID.camille && actionLabel?.includes("追猎")) {
      return op.skills.combo.icon;
    }
    if (
      (op.id === OPERATOR_ID.laevatain &&
        (actionLabel?.includes("强化") || actionLabel?.includes("黄昏"))) ||
      (op.id === OPERATOR_ID.argent_flow && actionLabel?.includes("奔霆")) ||
      (op.id === OPERATOR_ID.si &&
        (actionLabel?.includes("起墨") || actionLabel?.includes("收笔"))) ||
      (op.id === OPERATOR_ID.mimino && actionLabel?.includes("区域肃清")) ||
      (op.id === OPERATOR_ID.purrchena && actionLabel?.includes("离我的朋友远点"))
    ) {
      return (
        op.skills.battle.subSkills.find((s) => s.icon)?.icon ??
        op.skills.battle.icon
      );
    }
    return op.skills.battle.icon;
  }
  return op.skills.attack.icon;
}

export function resolveCueSkillIcon(
  operatorName: string,
  action: InstructionActionKind,
  formId?: string,
  actionLabel?: string
): string {
  return resolveStepSkillIcon(
    operatorName,
    actionKindToTimelineKind(action, formId),
    actionLabel
  );
}

export function resolveEquipPartIcon(part: number): string {
  const clamped = Math.max(0, Math.min(2, Math.round(part)));
  return `/images/equips/icon_equip_part_${clamped + 1}.png`;
}

export function resolveEquipIcon(
  equipOrId: CombatT4Equip | string | null | undefined,
  fallbackPart = 0
): string {
  const eq =
    typeof equipOrId === "string"
      ? EQUIP_BY_ID.get(equipOrId)
      : equipOrId ?? undefined;
  if (eq?.icon) return eq.icon;
  if (eq?.id) return `/images/equips/${eq.id}.png`;
  return resolveEquipPartIcon(eq?.part ?? fallbackPart);
}

export function resolveSuitIcon(suitId: string | null | undefined): string {
  if (!suitId || suitId === "__custom__") {
    return resolveEquipPartIcon(0);
  }
  const suit = COMBAT_CATALOG.suits[suitId];
  if (suit?.icon) return suit.icon;
  const firstBody = EQUIPS_BY_PART[0].find((e) => e.suitId === suitId);
  if (firstBody) return resolveEquipIcon(firstBody, 0);
  const firstAny = COMBAT_CATALOG.t4Equips.find((e) => e.suitId === suitId);
  return firstAny ? resolveEquipIcon(firstAny, firstAny.part) : resolveEquipPartIcon(0);
}

function evalCatalogBbExpr(
  expr: string,
  bb: Record<string, number>,
  bbLower: Record<string, number>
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
  fallbackDesc = ""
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
 * Interpolates a combo skill trigger rule using the operator's catalog blackboard values
 * (resolving `{trigger_hp_ratio:0%}`, `{count:0}`, etc.) and strips any middle-dot chars.
 */
export function resolveInterpolatedTriggerHint(
  op: CombatCatalogOperator | null | undefined,
  overrideRawHint?: string,
  activeStance?: string | null
): string {
  if (!op) return "满足队伍附着、异常或破防前置条件后触发。";
  const combo = op.skills.combo;
  let stanceRaw = "";
  if (activeStance && combo.dualForms?.length) {
    const matched = combo.dualForms.find((f) => f.name === activeStance);
    const firstLine = (matched?.desc ?? "").split(/\r?\n/)[0]?.trim() ?? "";
    if (firstLine.includes("发动")) {
      stanceRaw = firstLine;
    }
  }
  const raw = (stanceRaw || overrideRawHint || combo.triggerHint || "").trim();
  if (!raw) return "满足队伍附着、异常或破防前置条件后触发。";
  const bb = combo.subSkills[0]?.levels[combo.subSkills[0].levels.length - 1] ?? combo.subSkills[0]?.levels[0];
  const text = interpolateGameDesc(raw, bb, raw)
    .replace(/\u00b7/g, " ")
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
  triggerHint: string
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
