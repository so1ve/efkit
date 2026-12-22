import {
  OPERATOR_ID,
  OPERATOR_META,
  resolveOperatorId,
} from "#lib/domains/operators/operators.gen";
import { clamp } from "#lib/utils/math";
import type { HoldKind, InstructionActionKind } from "../api.gen";
import {
  getCombatCatalog,
  isCombatCatalogLoaded,
} from "../catalog";

export const OPERATOR_ALIASES: Record<string, string> = {
  "42": OPERATOR_META[OPERATOR_ID.laevatain].name,
  安洁: OPERATOR_META[OPERATOR_ID.gilberta].name,
  安洁莉娜: OPERATOR_META[OPERATOR_ID.gilberta].name,
  爷: OPERATOR_META[OPERATOR_ID.endministrator].name,
  主角: OPERATOR_META[OPERATOR_ID.endministrator].name,
  刻: OPERATOR_META[OPERATOR_ID.kay].name,
};

export interface SkillKeywordRule {
  keyword: string;
  operatorName: string;
  action: InstructionActionKind;
  formId?: string;
}

export const EXPLICIT_SKILL_KEYWORDS: readonly SkillKeywordRule[] = [
  { keyword: "破晦诀明", operatorName: OPERATOR_META[OPERATOR_ID.arcane].name, action: "ultimate_p2" },
  { keyword: "诀明", operatorName: OPERATOR_META[OPERATOR_ID.arcane].name, action: "ultimate_p2" },
  { keyword: "破晦", operatorName: OPERATOR_META[OPERATOR_ID.arcane].name, action: "ultimate" },
  { keyword: "应龙", operatorName: OPERATOR_META[OPERATOR_ID.arcane].name, action: "combo" },
  { keyword: "拉球", operatorName: OPERATOR_META[OPERATOR_ID.arcane].name, action: "combo" },
  { keyword: "摧玉网格 引爆", operatorName: OPERATOR_META[OPERATOR_ID.arcane].name, action: "battle", formId: "arcane_detonate" },
  { keyword: "摧玉", operatorName: OPERATOR_META[OPERATOR_ID.arcane].name, action: "battle" },
  { keyword: "河山", operatorName: OPERATOR_META[OPERATOR_ID.si].name, action: "battle" },
  { keyword: "起墨", operatorName: OPERATOR_META[OPERATOR_ID.si].name, action: "battle", formId: "si_ink_open" },
  { keyword: "收笔结算", operatorName: OPERATOR_META[OPERATOR_ID.si].name, action: "battle", formId: "si_ink_close" },
  { keyword: "收笔引爆", operatorName: OPERATOR_META[OPERATOR_ID.si].name, action: "battle", formId: "si_ink_close" },
  { keyword: "收笔", operatorName: OPERATOR_META[OPERATOR_ID.si].name, action: "battle", formId: "si_ink_close" },
  { keyword: "成竹", operatorName: OPERATOR_META[OPERATOR_ID.si].name, action: "combo" },
  { keyword: "墨龙", operatorName: OPERATOR_META[OPERATOR_ID.si].name, action: "combo" },
  { keyword: "谁都不许", operatorName: OPERATOR_META[OPERATOR_ID.si].name, action: "ultimate" },
  { keyword: "流华", operatorName: OPERATOR_META[OPERATOR_ID.si].name, action: "ultimate" },
  { keyword: "塞什", operatorName: OPERATOR_META[OPERATOR_ID.last_rite].name, action: "battle" },
  { keyword: "噬冬", operatorName: OPERATOR_META[OPERATOR_ID.last_rite].name, action: "combo" },
  { keyword: "临终", operatorName: OPERATOR_META[OPERATOR_ID.last_rite].name, action: "ultimate" },
  { keyword: "安魂", operatorName: OPERATOR_META[OPERATOR_ID.last_rite].name, action: "ultimate" },
  { keyword: "踏潮", operatorName: OPERATOR_META[OPERATOR_ID.tangtang].name, action: "battle" },
  { keyword: "河水", operatorName: OPERATOR_META[OPERATOR_ID.tangtang].name, action: "combo" },
  { keyword: "涡流", operatorName: OPERATOR_META[OPERATOR_ID.tangtang].name, action: "combo" },
  { keyword: "大当家", operatorName: OPERATOR_META[OPERATOR_ID.tangtang].name, action: "ultimate" },
  { keyword: "惊霆诀 免费", operatorName: OPERATOR_META[OPERATOR_ID.zhuang_fangyi].name, action: "battle" },
  { keyword: "惊霆诀 天理合真", operatorName: OPERATOR_META[OPERATOR_ID.zhuang_fangyi].name, action: "battle" },
  { keyword: "惊霆", operatorName: OPERATOR_META[OPERATOR_ID.zhuang_fangyi].name, action: "battle" },
  { keyword: "万钧", operatorName: OPERATOR_META[OPERATOR_ID.zhuang_fangyi].name, action: "ultimate" },
  { keyword: "破茧", operatorName: OPERATOR_META[OPERATOR_ID.zhuang_fangyi].name, action: "ultimate" },
  { keyword: "闪链", operatorName: OPERATOR_META[OPERATOR_ID.perlica].name, action: "combo" },
  { keyword: "鸣雷", operatorName: OPERATOR_META[OPERATOR_ID.arclight].name, action: "combo" },
  { keyword: "轰雷", operatorName: OPERATOR_META[OPERATOR_ID.arclight].name, action: "ultimate" },
  { keyword: "焚灭 满熔火", operatorName: OPERATOR_META[OPERATOR_ID.laevatain].name, action: "battle" },
  { keyword: "焚灭 强化", operatorName: OPERATOR_META[OPERATOR_ID.laevatain].name, action: "battle" },
  { keyword: "焚灭", operatorName: OPERATOR_META[OPERATOR_ID.laevatain].name, action: "battle" },
  { keyword: "沸腾", operatorName: OPERATOR_META[OPERATOR_ID.laevatain].name, action: "combo" },
  { keyword: "黄昏", operatorName: OPERATOR_META[OPERATOR_ID.laevatain].name, action: "ultimate" },
  { keyword: "衔火", operatorName: OPERATOR_META[OPERATOR_ID.camille].name, action: "battle" },
  { keyword: "血影追猎", operatorName: OPERATOR_META[OPERATOR_ID.camille].name, action: "battle", formId: "camille_hunt" },
  { keyword: "追猎", operatorName: OPERATOR_META[OPERATOR_ID.camille].name, action: "battle", formId: "camille_hunt" },
  { keyword: "猩红", operatorName: OPERATOR_META[OPERATOR_ID.camille].name, action: "ultimate" },
  { keyword: "冰冰弹", operatorName: OPERATOR_META[OPERATOR_ID.yvonne].name, action: "battle" },
  { keyword: "冷冻射手", operatorName: OPERATOR_META[OPERATOR_ID.yvonne].name, action: "ultimate" },
  { keyword: "风矢", operatorName: OPERATOR_META[OPERATOR_ID.typhoeus].name, action: "battle" },
  { keyword: "野棘", operatorName: OPERATOR_META[OPERATOR_ID.typhoeus].name, action: "combo" },
  { keyword: "冰山", operatorName: OPERATOR_META[OPERATOR_ID.typhoeus].name, action: "ultimate" },
  { keyword: "开关闪耀", operatorName: OPERATOR_META[OPERATOR_ID.liino].name, action: "battle", formId: "liino_cancel" },
  { keyword: "姿态中止", operatorName: OPERATOR_META[OPERATOR_ID.liino].name, action: "battle", formId: "liino_cancel" },
  { keyword: "停唱", operatorName: OPERATOR_META[OPERATOR_ID.liino].name, action: "battle", formId: "liino_cancel" },
  { keyword: "闪耀焦点", operatorName: OPERATOR_META[OPERATOR_ID.liino].name, action: "battle" },
  { keyword: "抗敌突击战术 区域肃清", operatorName: OPERATOR_META[OPERATOR_ID.mimino].name, action: "battle", formId: "mimino_cancel" },
  { keyword: "抗敌突击战术 区域标记", operatorName: OPERATOR_META[OPERATOR_ID.mimino].name, action: "battle" },
  { keyword: "区域肃清", operatorName: OPERATOR_META[OPERATOR_ID.mimino].name, action: "battle", formId: "mimino_cancel" },
  { keyword: "区域标记", operatorName: OPERATOR_META[OPERATOR_ID.mimino].name, action: "battle" },
  { keyword: "清波三艺 断云", operatorName: OPERATOR_META[OPERATOR_ID.mifu].name, action: "battle" },
  { keyword: "清波三艺 追形", operatorName: OPERATOR_META[OPERATOR_ID.mifu].name, action: "battle", formId: "mifu_s2" },
  { keyword: "清波三艺 开天", operatorName: OPERATOR_META[OPERATOR_ID.mifu].name, action: "battle", formId: "mifu_s3" },
  { keyword: "断云", operatorName: OPERATOR_META[OPERATOR_ID.mifu].name, action: "battle" },
  { keyword: "追形", operatorName: OPERATOR_META[OPERATOR_ID.mifu].name, action: "battle", formId: "mifu_s2" },
  { keyword: "开天", operatorName: OPERATOR_META[OPERATOR_ID.mifu].name, action: "battle", formId: "mifu_s3" },
  { keyword: "燎影时刻 二段", operatorName: OPERATOR_META[OPERATOR_ID.rossi].name, action: "combo", formId: "rossi_combo_p2" },
  { keyword: "终结追猎", operatorName: OPERATOR_META[OPERATOR_ID.rossi].name, action: "combo", formId: "rossi_combo_p2" },
  { keyword: "奔霆", operatorName: OPERATOR_META[OPERATOR_ID.argent_flow].name, action: "battle", formId: "argent_flow_benting" },
  { keyword: "顺路拾武捡点心", operatorName: OPERATOR_META[OPERATOR_ID.kay].name, action: "pickup" },
  { keyword: "构成序列", operatorName: OPERATOR_META[OPERATOR_ID.endministrator].name, action: "battle" },
  { keyword: "锁闭序列", operatorName: OPERATOR_META[OPERATOR_ID.endministrator].name, action: "combo" },
  { keyword: "轰击序列", operatorName: OPERATOR_META[OPERATOR_ID.endministrator].name, action: "ultimate" },
];

export const ALL_OPERATOR_NAMES: readonly string[] = Object.values(OPERATOR_META)
  .map((m) => m.name)
  .sort((a, b) => b.length - a.length);

let cachedSkillRules: readonly SkillKeywordRule[] | null = null;
let cachedMultiPartKeywords: readonly string[] | null = null;

export function getCatalogSkillRules(): readonly SkillKeywordRule[] {
  if (cachedSkillRules) return cachedSkillRules;
  const rules: SkillKeywordRule[] = [...EXPLICIT_SKILL_KEYWORDS];
  if (!isCombatCatalogLoaded()) {
    return rules.sort((a, b) => b.keyword.length - a.keyword.length);
  }
  const catalog = getCombatCatalog();
  for (const op of Object.values(catalog.operators)) {
    const addSlot = (
      entry: (typeof op.skills)["battle"],
      action: InstructionActionKind,
    ) => {
      if (entry.name.length >= 2) {
        rules.push({ keyword: entry.name, operatorName: op.name, action });
      }
      for (const df of entry.dualForms ?? []) {
        if (df.name.length >= 2) {
          rules.push({ keyword: df.name, operatorName: op.name, action });
        }
      }
    };
    addSlot(op.skills.battle, "battle");
    addSlot(op.skills.combo, "combo");
    addSlot(op.skills.ultimate, "ultimate");
  }
  rules.sort((a, b) => b.keyword.length - a.keyword.length);
  cachedSkillRules = rules;
  cachedMultiPartKeywords = [
    ...new Set(
      rules.map((r) => r.keyword).filter((k) => /[\s,，]/.test(k)),
    ),
  ].sort((a, b) => b.length - a.length);
  return cachedSkillRules;
}

const SPACE_SENTINEL = "\uE000";
const COMMA_SENTINEL = "\uE001";
const FCOMMA_SENTINEL = "\uE002";

export function shieldMultiPartSkillKeywords(input: string): string {
  const rules = getCatalogSkillRules();
  const multiPart =
    cachedMultiPartKeywords ??
    [...new Set(rules.map((r) => r.keyword).filter((k) => /[\s,，]/.test(k)))].sort(
      (a, b) => b.length - a.length,
    );

  // Preserve compound arcane detonation phrase without hardcoding target status nouns
  let out = input.replace(
    /摧玉网格\s+引爆[^\s|,，;；/、>]*/g,
    (match) => match.replace(/\s+/g, SPACE_SENTINEL),
  );
  for (const kw of multiPart) {
    if (!out.includes(kw)) continue;
    const shielded = kw
      .replace(/ /g, SPACE_SENTINEL)
      .replace(/,/g, COMMA_SENTINEL)
      .replace(/，/g, FCOMMA_SENTINEL);
    out = out.split(kw).join(shielded);
  }
  return out;
}

export function unshieldToken(tok: string): string {
  return tok
    .replace(/\uE000/g, " ")
    .replace(/\uE001/g, ",")
    .replace(/\uE002/g, "，");
}

export interface ActionSuffixMatch {
  action: InstructionActionKind | "ignore_normal";
  formId?: string;
}

export const ACTION_SUFFIX_PATTERNS: ReadonlyArray<{
  pattern: RegExp;
  match: ActionSuffixMatch;
}> = [
  { pattern: /^(二段终结技|二段终结|二段大招|二段大|二段|P2|p2)$/i, match: { action: "ultimate_p2" } },
  { pattern: /^(终结技|终结|大招|开大|大|ult|ULT|R|U)$/, match: { action: "ultimate" } },
  { pattern: /^(二段连携|燎影时刻\s*二段|终结追猎)$/, match: { action: "combo", formId: "rossi_combo_p2" } },
  { pattern: /^(连携技|连携|连|combo|Q|C)$/i, match: { action: "combo" } },
  { pattern: /^(开关战技|开关|穿插开关|姿态中止|中止|停唱|切姿态)$/, match: { action: "battle", formId: "liino_cancel" } },
  { pattern: /^(起墨)$/, match: { action: "battle", formId: "si_ink_open" } },
  { pattern: /^(收笔结算|收笔引爆|笔意引爆|笔意结算|收笔)$/, match: { action: "battle", formId: "si_ink_close" } },
  { pattern: /^(血影追猎|追猎)$/, match: { action: "battle", formId: "camille_hunt" } },
  { pattern: /^(肃清|抗敌突击战术\s*区域肃清|区域肃清)$/, match: { action: "battle", formId: "mimino_cancel" } },
  { pattern: /^(抗敌突击战术\s*区域标记|区域标记)$/, match: { action: "battle" } },
  { pattern: /^(摧玉网格\s*引爆\S*|引爆\S*|收尾)$/, match: { action: "battle", formId: "arcane_detonate" } },
  { pattern: /^(清波三艺\s*断云|清波\s*断云|断云)$/, match: { action: "battle" } },
  { pattern: /^(清波三艺\s*追形|清波\s*追形|追形)$/, match: { action: "battle", formId: "mifu_s2" } },
  { pattern: /^(清波三艺\s*开天|清波\s*开天|开天)$/, match: { action: "battle", formId: "mifu_s3" } },
  { pattern: /^(奔霆)$/, match: { action: "battle", formId: "argent_flow_benting" } },
  { pattern: /^(顺路拾武捡点心|拾取|捡武器|捡蜜饼|捡包|捡)$/, match: { action: "pickup" } },
  { pattern: /^(下落攻击|下落|跳劈|爆浪)$/, match: { action: "plunge" } },
  { pattern: /^(战技|技能|战|skill|E)$/i, match: { action: "battle" } },
  { pattern: /^(普攻连段\+重击|驻场重击|普攻连段|重击|普攻|平A|平a|重|A)$/, match: { action: "ignore_normal" } },
];

export function resolveActionSuffix(raw: string): ActionSuffixMatch | null {
  const s = raw.trim();
  if (!s) return null;
  for (const rule of ACTION_SUFFIX_PATTERNS) {
    if (rule.pattern.test(s)) return rule.match;
  }
  return null;
}

export const HOLD_KEYWORD_PATTERNS: ReadonlyArray<{
  pattern: RegExp;
  holdKind: HoldKind;
}> = [
  { pattern: /^(等满层|等4层|等满冰|等满火|等满破防)$/, holdKind: "max_stacks" },
  { pattern: /^(等笔意到期|等笔意结算|等笔意)$/, holdKind: "pool_settle" },
  { pattern: /^(提前切出|提前切出循环|切出循环|切出接管)$/, holdKind: "end_takeover" },
];

const CUSTOM_WAIT_PATTERN =
  /^(?:停手|走位回技|走位|等待|等|发呆|空等|wait)\s*[（(]?\s*(\d+(?:\.\d+)?)?\s*(?:s|sec|秒)?\s*[）)]?$/i;

export function resolveHoldKeyword(
  tok: string,
): { holdKind: HoldKind; holdMs?: number } | null {
  for (const rule of HOLD_KEYWORD_PATTERNS) {
    if (rule.pattern.test(tok)) return { holdKind: rule.holdKind };
  }
  const waitMatch = CUSTOM_WAIT_PATTERN.exec(tok);
  if (!waitMatch) return null;
  const sec = waitMatch[1] ? clamp(Number(waitMatch[1]) || 1.5, 0.3, 15) : 1.5;
  return { holdKind: "custom_duration", holdMs: Math.round(sec * 1000) };
}

export function matchOperatorPrefix(
  token: string,
  squadNames: readonly string[],
): { operatorName: string; rest: string } | null {
  for (const full of ALL_OPERATOR_NAMES) {
    if (token.startsWith(full)) {
      return { operatorName: full, rest: token.slice(full.length).trim() };
    }
  }
  for (const [alias, target] of Object.entries(OPERATOR_ALIASES)) {
    if (token.startsWith(alias)) {
      const rest = token.slice(alias.length).trim();
      if (rest.length > 0) return { operatorName: target, rest };
    }
  }
  const firstChar = token.slice(0, 1);
  if (firstChar && token.length >= 2) {
    const squadMatch = squadNames.find((nm) => nm.startsWith(firstChar));
    if (squadMatch) {
      return { operatorName: squadMatch, rest: token.slice(1).trim() };
    }
    const catMatches = ALL_OPERATOR_NAMES.filter((nm) =>
      nm.startsWith(firstChar),
    );
    if (catMatches.length === 1) {
      return { operatorName: catMatches[0], rest: token.slice(1).trim() };
    }
  }
  return null;
}

export function resolveOperatorNameToken(tok: string): string | undefined {
  const id = resolveOperatorId(tok);
  return id ? OPERATOR_META[id].name : OPERATOR_ALIASES[tok];
}
