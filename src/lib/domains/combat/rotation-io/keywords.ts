import {
  OPERATOR_ID,
  ALL_OPERATOR_IDS,
  OPERATOR_META,
  resolveOperatorId,
  type OperatorId,
} from "#lib/domains/operators/operators.gen";
import { clamp } from "#lib/utils/math";
import type { HoldKind, InstructionActionKind } from "../api.gen";
import {
  getCombatCatalog,
  isCombatCatalogLoaded,
} from "../catalog";

export const OPERATOR_ALIASES: Record<string, OperatorId> = {
  "42": OPERATOR_ID.laevatain,
  安洁: OPERATOR_ID.gilberta,
  安洁莉娜: OPERATOR_ID.gilberta,
  爷: OPERATOR_ID.endministrator,
  主角: OPERATOR_ID.endministrator,
  刻: OPERATOR_ID.kay,
};

export interface SkillKeywordRule {
  keyword: string;
  operatorId: OperatorId;
  action: InstructionActionKind;
  formId?: string;
}

export const EXPLICIT_SKILL_KEYWORDS: readonly SkillKeywordRule[] = [
  { keyword: "破晦诀明", operatorId: OPERATOR_ID.arcane, action: "ultimate_p2" },
  { keyword: "诀明", operatorId: OPERATOR_ID.arcane, action: "ultimate_p2" },
  { keyword: "破晦", operatorId: OPERATOR_ID.arcane, action: "ultimate" },
  { keyword: "应龙", operatorId: OPERATOR_ID.arcane, action: "combo" },
  { keyword: "拉球", operatorId: OPERATOR_ID.arcane, action: "combo" },
  { keyword: "摧玉网格 引爆", operatorId: OPERATOR_ID.arcane, action: "battle", formId: "arcane_detonate" },
  { keyword: "摧玉", operatorId: OPERATOR_ID.arcane, action: "battle" },
  { keyword: "河山", operatorId: OPERATOR_ID.si, action: "battle" },
  { keyword: "起墨", operatorId: OPERATOR_ID.si, action: "battle", formId: "si_ink_open" },
  { keyword: "收笔结算", operatorId: OPERATOR_ID.si, action: "battle", formId: "si_ink_close" },
  { keyword: "收笔引爆", operatorId: OPERATOR_ID.si, action: "battle", formId: "si_ink_close" },
  { keyword: "收笔", operatorId: OPERATOR_ID.si, action: "battle", formId: "si_ink_close" },
  { keyword: "成竹", operatorId: OPERATOR_ID.si, action: "combo" },
  { keyword: "墨龙", operatorId: OPERATOR_ID.si, action: "combo" },
  { keyword: "谁都不许", operatorId: OPERATOR_ID.si, action: "ultimate" },
  { keyword: "流华", operatorId: OPERATOR_ID.si, action: "ultimate" },
  { keyword: "塞什", operatorId: OPERATOR_ID.last_rite, action: "battle" },
  { keyword: "噬冬", operatorId: OPERATOR_ID.last_rite, action: "combo" },
  { keyword: "临终", operatorId: OPERATOR_ID.last_rite, action: "ultimate" },
  { keyword: "安魂", operatorId: OPERATOR_ID.last_rite, action: "ultimate" },
  { keyword: "踏潮", operatorId: OPERATOR_ID.tangtang, action: "battle" },
  { keyword: "河水", operatorId: OPERATOR_ID.tangtang, action: "combo" },
  { keyword: "涡流", operatorId: OPERATOR_ID.tangtang, action: "combo" },
  { keyword: "大当家", operatorId: OPERATOR_ID.tangtang, action: "ultimate" },
  { keyword: "惊霆诀 免费", operatorId: OPERATOR_ID.zhuang_fangyi, action: "battle" },
  { keyword: "惊霆诀 天理合真", operatorId: OPERATOR_ID.zhuang_fangyi, action: "battle" },
  { keyword: "惊霆", operatorId: OPERATOR_ID.zhuang_fangyi, action: "battle" },
  { keyword: "万钧", operatorId: OPERATOR_ID.zhuang_fangyi, action: "ultimate" },
  { keyword: "破茧", operatorId: OPERATOR_ID.zhuang_fangyi, action: "ultimate" },
  { keyword: "闪链", operatorId: OPERATOR_ID.perlica, action: "combo" },
  { keyword: "鸣雷", operatorId: OPERATOR_ID.arclight, action: "combo" },
  { keyword: "轰雷", operatorId: OPERATOR_ID.arclight, action: "ultimate" },
  { keyword: "焚灭 满熔火", operatorId: OPERATOR_ID.laevatain, action: "battle" },
  { keyword: "焚灭 强化", operatorId: OPERATOR_ID.laevatain, action: "battle" },
  { keyword: "焚灭", operatorId: OPERATOR_ID.laevatain, action: "battle" },
  { keyword: "沸腾", operatorId: OPERATOR_ID.laevatain, action: "combo" },
  { keyword: "黄昏", operatorId: OPERATOR_ID.laevatain, action: "ultimate" },
  { keyword: "衔火", operatorId: OPERATOR_ID.camille, action: "battle" },
  { keyword: "血影追猎", operatorId: OPERATOR_ID.camille, action: "battle", formId: "camille_hunt" },
  { keyword: "追猎", operatorId: OPERATOR_ID.camille, action: "battle", formId: "camille_hunt" },
  { keyword: "猩红", operatorId: OPERATOR_ID.camille, action: "ultimate" },
  { keyword: "冰冰弹", operatorId: OPERATOR_ID.yvonne, action: "battle" },
  { keyword: "冷冻射手", operatorId: OPERATOR_ID.yvonne, action: "ultimate" },
  { keyword: "风矢", operatorId: OPERATOR_ID.typhoeus, action: "battle" },
  { keyword: "野棘", operatorId: OPERATOR_ID.typhoeus, action: "combo" },
  { keyword: "冰山", operatorId: OPERATOR_ID.typhoeus, action: "ultimate" },
  { keyword: "开关闪耀", operatorId: OPERATOR_ID.liino, action: "battle", formId: "liino_cancel" },
  { keyword: "姿态中止", operatorId: OPERATOR_ID.liino, action: "battle", formId: "liino_cancel" },
  { keyword: "停唱", operatorId: OPERATOR_ID.liino, action: "battle", formId: "liino_cancel" },
  { keyword: "闪耀焦点", operatorId: OPERATOR_ID.liino, action: "battle" },
  { keyword: "抗敌突击战术 区域肃清", operatorId: OPERATOR_ID.mimino, action: "battle", formId: "mimino_cancel" },
  { keyword: "抗敌突击战术 区域标记", operatorId: OPERATOR_ID.mimino, action: "battle" },
  { keyword: "区域肃清", operatorId: OPERATOR_ID.mimino, action: "battle", formId: "mimino_cancel" },
  { keyword: "区域标记", operatorId: OPERATOR_ID.mimino, action: "battle" },
  { keyword: "清波三艺 断云", operatorId: OPERATOR_ID.mifu, action: "battle" },
  { keyword: "清波三艺 追形", operatorId: OPERATOR_ID.mifu, action: "battle", formId: "mifu_s2" },
  { keyword: "清波三艺 开天", operatorId: OPERATOR_ID.mifu, action: "battle", formId: "mifu_s3" },
  { keyword: "断云", operatorId: OPERATOR_ID.mifu, action: "battle" },
  { keyword: "追形", operatorId: OPERATOR_ID.mifu, action: "battle", formId: "mifu_s2" },
  { keyword: "开天", operatorId: OPERATOR_ID.mifu, action: "battle", formId: "mifu_s3" },
  { keyword: "燎影时刻 二段", operatorId: OPERATOR_ID.rossi, action: "combo", formId: "rossi_combo_p2" },
  { keyword: "终结追猎", operatorId: OPERATOR_ID.rossi, action: "combo", formId: "rossi_combo_p2" },
  { keyword: "奔霆", operatorId: OPERATOR_ID.argent_flow, action: "battle", formId: "argent_flow_benting" },
  { keyword: "顺路拾武捡点心", operatorId: OPERATOR_ID.kay, action: "pickup" },
  { keyword: "构成序列", operatorId: OPERATOR_ID.endministrator, action: "battle" },
  { keyword: "锁闭序列", operatorId: OPERATOR_ID.endministrator, action: "combo" },
  { keyword: "轰击序列", operatorId: OPERATOR_ID.endministrator, action: "ultimate" },
];

const OPERATOR_NAME_ENTRIES: ReadonlyArray<{ id: OperatorId; name: string }> =
  ALL_OPERATOR_IDS.map((id) => ({ id, name: OPERATOR_META[id].name })).sort(
    (a, b) => b.name.length - a.name.length,
  );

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
        rules.push({ keyword: entry.name, operatorId: op.id, action });
      }
      for (const df of entry.dualForms ?? []) {
        if (df.name.length >= 2) {
          rules.push({ keyword: df.name, operatorId: op.id, action });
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
  squadIds: readonly OperatorId[],
): { operatorId: OperatorId; rest: string } | null {
  for (const entry of OPERATOR_NAME_ENTRIES) {
    if (token.startsWith(entry.name)) {
      return { operatorId: entry.id, rest: token.slice(entry.name.length).trim() };
    }
  }
  for (const [alias, targetId] of Object.entries(OPERATOR_ALIASES)) {
    if (token.startsWith(alias)) {
      const rest = token.slice(alias.length).trim();
      if (rest.length > 0) return { operatorId: targetId, rest };
    }
  }
  const firstChar = token.slice(0, 1);
  if (firstChar && token.length >= 2) {
    const squadMatch = squadIds.find((id) =>
      OPERATOR_META[id].name.startsWith(firstChar),
    );
    if (squadMatch) {
      return { operatorId: squadMatch, rest: token.slice(1).trim() };
    }
    const catMatches = OPERATOR_NAME_ENTRIES.filter((entry) =>
      entry.name.startsWith(firstChar),
    );
    if (catMatches.length === 1) {
      return { operatorId: catMatches[0].id, rest: token.slice(1).trim() };
    }
  }
  return null;
}

export function resolveOperatorIdToken(tok: string): OperatorId | null {
  return resolveOperatorId(tok) ?? OPERATOR_ALIASES[tok] ?? null;
}
