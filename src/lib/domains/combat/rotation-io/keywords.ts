import {
  ALL_OPERATOR_IDS,
  OPERATOR_ID,
  OPERATOR_META,
  resolveOperatorId,
  type OperatorId,
} from "#lib/domains/operators/operators.gen";
import {
  ACTION_KEY_LABELS,
  VARIANT_KEY_LABELS,
} from "#lib/i18n/combat-keys";
import { clamp } from "#lib/utils/math";
import type { CueConditionKind, HoldKind, InstructionActionKind, SkillSlotKey } from "../api.gen";
import { getCombatCatalog, isCombatCatalogLoaded } from "../catalog";

export const CUE_SUFFIXES = {
  on_ready: "就绪",
  after_final_strike: "重击后",
  inside_field: "领域内",
  immediate: "立即",
} satisfies Partial<Record<CueConditionKind, string>>;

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

interface OperatorVariantSpec {
  operatorId: OperatorId;
  action: InstructionActionKind;
  skillSlot: SkillSlotKey;
  variantKey: string;
  formId?: string;
}

const OPERATOR_VARIANT_SPECS: readonly OperatorVariantSpec[] = [
  { operatorId: OPERATOR_ID.arcane, action: "battle", skillSlot: "battle", variantKey: "arcane_detonate", formId: "arcane_detonate" },
  { operatorId: OPERATOR_ID.arcane, action: "ultimate", formId: "ult_p2", skillSlot: "ultimate", variantKey: "arcane_ult_p2" },
  { operatorId: OPERATOR_ID.ardelia, action: "pickup", skillSlot: "battle", variantKey: "ardelia_pickup" },
  { operatorId: OPERATOR_ID.argent_flow, action: "battle", skillSlot: "battle", variantKey: "argent_flow_benting", formId: "argent_flow_benting" },
  { operatorId: OPERATOR_ID.camille, action: "battle", skillSlot: "battle", variantKey: "camille_hunt", formId: "camille_hunt" },
  { operatorId: OPERATOR_ID.kay, action: "pickup", skillSlot: "battle", variantKey: "kay_pickup" },
  { operatorId: OPERATOR_ID.liino, action: "battle", skillSlot: "battle", variantKey: "liino_cancel", formId: "liino_cancel" },
  { operatorId: OPERATOR_ID.mifu, action: "battle", skillSlot: "battle", variantKey: "mifu_s2", formId: "mifu_s2" },
  { operatorId: OPERATOR_ID.mifu, action: "battle", skillSlot: "battle", variantKey: "mifu_s3", formId: "mifu_s3" },
  { operatorId: OPERATOR_ID.mimino, action: "battle", skillSlot: "battle", variantKey: "mimino_cancel", formId: "mimino_cancel" },
  { operatorId: OPERATOR_ID.purrchena, action: "battle", skillSlot: "battle", variantKey: "purrchena_headbutt", formId: "purrchena_headbutt" },
  { operatorId: OPERATOR_ID.rossi, action: "combo", skillSlot: "combo", variantKey: "rossi_combo_p2", formId: "rossi_combo_p2" },
  { operatorId: OPERATOR_ID.si, action: "battle", skillSlot: "battle", variantKey: "si_ink_open", formId: "si_ink_open" },
  { operatorId: OPERATOR_ID.si, action: "battle", skillSlot: "battle", variantKey: "si_ink_close", formId: "si_ink_close" },
];

export const PICKUP_OPERATOR_IDS: ReadonlySet<OperatorId> = new Set(
  OPERATOR_VARIANT_SPECS.filter((s) => s.action === "pickup").map((s) => s.operatorId),
);

/**
 * Compact community shorthand aliases that are not verbatim official skill names in `combat-ui.json`.
 */
const COMMUNITY_SKILL_ALIASES: Readonly<
  Partial<
    Record<
      OperatorId,
      readonly {
        keyword: string;
        action: InstructionActionKind;
        formId?: string;
      }[]
    >
  >
> = {
  [OPERATOR_ID.arcane]: [
    { keyword: "诀明", action: "ultimate", formId: "ult_p2" },
    { keyword: "拉球", action: "combo" },
  ],
  [OPERATOR_ID.ardelia]: [
    { keyword: "触碰多利影子", action: "pickup" },
    { keyword: "多利影子", action: "pickup" },
    { keyword: "捡影子", action: "pickup" },
    { keyword: "碰影子", action: "pickup" },
  ],
  [OPERATOR_ID.kay]: [
    { keyword: "捡武器", action: "pickup" },
    { keyword: "捡蜜饼", action: "pickup" },
    { keyword: "捡点心", action: "pickup" },
  ],
  [OPERATOR_ID.si]: [
    { keyword: "收笔结算", action: "battle", formId: "si_ink_close" },
    { keyword: "收笔引爆", action: "battle", formId: "si_ink_close" },
    { keyword: "墨龙", action: "combo" },
    { keyword: "流华", action: "ultimate" },
  ],
  [OPERATOR_ID.last_rite]: [
    { keyword: "安魂", action: "ultimate" },
  ],
  [OPERATOR_ID.tangtang]: [
    { keyword: "涡流", action: "combo" },
  ],
  [OPERATOR_ID.zhuang_fangyi]: [
    { keyword: "破茧", action: "ultimate" },
  ],
  [OPERATOR_ID.perlica]: [
    { keyword: "闪链", action: "combo" },
  ],
  [OPERATOR_ID.laevatain]: [
    { keyword: "黄昏", action: "ultimate" },
  ],
  [OPERATOR_ID.camille]: [
    { keyword: "血影追猎", action: "battle", formId: "camille_hunt" },
    { keyword: "衔火", action: "battle" },
  ],
  [OPERATOR_ID.yvonne]: [
    { keyword: "冰冰弹", action: "battle" },
  ],
  [OPERATOR_ID.liino]: [
    { keyword: "开关闪耀", action: "battle", formId: "liino_cancel" },
    { keyword: "停唱", action: "battle", formId: "liino_cancel" },
  ],
  [OPERATOR_ID.mifu]: [
    { keyword: "断云", action: "battle" },
  ],
  [OPERATOR_ID.mimino]: [
    { keyword: "区域标记", action: "battle" },
  ],
  [OPERATOR_ID.purrchena]: [
    { keyword: "离我的朋友远点", action: "battle", formId: "purrchena_headbutt" },
    { keyword: "头槌撞击", action: "battle", formId: "purrchena_headbutt" },
    { keyword: "头槌", action: "battle", formId: "purrchena_headbutt" },
  ],
  [OPERATOR_ID.rossi]: [
    { keyword: "终结追猎", action: "combo", formId: "rossi_combo_p2" },
  ],
};

const OPERATOR_NAME_ENTRIES: ReadonlyArray<{ id: OperatorId; name: string }> =
  ALL_OPERATOR_IDS.map((id) => ({ id, name: OPERATOR_META[id].name })).sort(
    (a, b) => b.name.length - a.name.length,
  );

let cachedSkillRules: readonly SkillKeywordRule[] | null = null;
let cachedMultiPartKeywords: readonly string[] | null = null;

function pushUniqueRule(
  rules: SkillKeywordRule[],
  seen: Set<string>,
  rule: SkillKeywordRule,
): void {
  const kw = rule.keyword.trim();
  if (kw.length < 2) return;
  const dedup = `${kw}::${rule.operatorId}::${rule.action}::${rule.formId ?? ""}`;
  if (seen.has(dedup)) return;
  seen.add(dedup);
  rules.push({ ...rule, keyword: kw });
}

export function getCatalogSkillRules(): readonly SkillKeywordRule[] {
  if (cachedSkillRules) return cachedSkillRules;
  const rules: SkillKeywordRule[] = [];
  const seen = new Set<string>();

  for (const [opId, aliases] of Object.entries(COMMUNITY_SKILL_ALIASES) as Array<
    [OperatorId, readonly { keyword: string; action: InstructionActionKind; formId?: string }[]]
  >) {
    for (const a of aliases) {
      pushUniqueRule(rules, seen, {
        keyword: a.keyword,
        operatorId: opId,
        action: a.action,
        formId: a.formId,
      });
    }
  }

  const catalog = isCombatCatalogLoaded() ? getCombatCatalog() : null;
  for (const spec of OPERATOR_VARIANT_SPECS) {
    const varLabel = VARIANT_KEY_LABELS[spec.variantKey];
    const actLabel = ACTION_KEY_LABELS[spec.variantKey];
    const baseName = catalog?.operators[spec.operatorId]?.skills[spec.skillSlot].name;
    if (actLabel) {
      pushUniqueRule(rules, seen, {
        keyword: actLabel,
        operatorId: spec.operatorId,
        action: spec.action,
        formId: spec.formId,
      });
    }
    if (varLabel && varLabel !== "二段" && varLabel !== "拾取" && varLabel !== "中止" && varLabel !== "引爆") {
      pushUniqueRule(rules, seen, {
        keyword: varLabel,
        operatorId: spec.operatorId,
        action: spec.action,
        formId: spec.formId,
      });
    }
    if (baseName && varLabel) {
      pushUniqueRule(rules, seen, {
        keyword: `${baseName} ${varLabel}`,
        operatorId: spec.operatorId,
        action: spec.action,
        formId: spec.formId,
      });
    }
    if (baseName && actLabel && !actLabel.startsWith(baseName)) {
      pushUniqueRule(rules, seen, {
        keyword: `${baseName} ${actLabel}`,
        operatorId: spec.operatorId,
        action: spec.action,
        formId: spec.formId,
      });
    }
  }

  if (catalog) {
    for (const op of Object.values(catalog.operators)) {
      const addSlot = (
        entry: (typeof op.skills)["battle"],
        action: InstructionActionKind,
      ) => {
        pushUniqueRule(rules, seen, {
          keyword: entry.name,
          operatorId: op.id,
          action,
        });
        for (const df of entry.dualForms ?? []) {
          pushUniqueRule(rules, seen, {
            keyword: df.name,
            operatorId: op.id,
            action,
          });
        }
      };
      addSlot(op.skills.battle, "battle");
      addSlot(op.skills.combo, "combo");
      addSlot(op.skills.ultimate, "ultimate");
    }
  }

  rules.sort((a, b) => b.keyword.length - a.keyword.length);
  if (catalog) {
    cachedSkillRules = rules;
    cachedMultiPartKeywords = [
      ...new Set(
        rules.map((r) => r.keyword).filter((k) => /[\s,，]/.test(k)),
      ),
    ].sort((a, b) => b.length - a.length);
  }
  return rules;
}

const SPACE_SENTINEL = "\uE000";
const COMMA_SENTINEL = "\uE001";
const FCOMMA_SENTINEL = "\uE002";
const PIPE_SENTINEL = "\uE003";
const SLASH_SENTINEL = "\uE004";
const SEMI_SENTINEL = "\uE005";
const FSEMI_SENTINEL = "\uE006";
const DUN_SENTINEL = "\uE007";
const GT_SENTINEL = "\uE008";
const RARROW_SENTINEL = "\uE009";

function shieldDelimitersInSegment(segment: string): string {
  return segment
    .replace(/\s/g, SPACE_SENTINEL)
    .replace(/,/g, COMMA_SENTINEL)
    .replace(/，/g, FCOMMA_SENTINEL)
    .replace(/\|/g, PIPE_SENTINEL)
    .replace(/\//g, SLASH_SENTINEL)
    .replace(/;/g, SEMI_SENTINEL)
    .replace(/；/g, FSEMI_SENTINEL)
    .replace(/、/g, DUN_SENTINEL)
    .replace(/>/g, GT_SENTINEL)
    .replace(/[→➡›»]/g, RARROW_SENTINEL);
}

export function shieldMultiPartSkillKeywords(input: string): string {
  const rules = getCatalogSkillRules();
  const multiPart =
    cachedMultiPartKeywords ??
    [...new Set(rules.map((r) => r.keyword).filter((k) => /[\s,，]/.test(k)))].sort(
      (a, b) => b.length - a.length,
    );

  // Shield delimiters inside single-line parenthetical annotations or hold durations
  // before arrow/delimiter splitting so `(切主控 7.0s → 尾刀)` stays intact as one unit.
  let out = input.replace(/[（(][^）)\r\n]*[）)]/g, (m) => shieldDelimitersInSegment(m));

  out = out.replace(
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
    .replace(/\uE002/g, "，")
    .replace(/\uE003/g, "|")
    .replace(/\uE004/g, "/")
    .replace(/\uE005/g, ";")
    .replace(/\uE006/g, "；")
    .replace(/\uE007/g, "、")
    .replace(/\uE008/g, ">")
    .replace(/\uE009/g, "→");
}

export interface ActionSuffixMatch {
  action: InstructionActionKind | "ignore_normal";
  formId?: string;
}

export const ACTION_SUFFIX_PATTERNS: ReadonlyArray<{
  pattern: RegExp;
  match: ActionSuffixMatch;
}> = [
  { pattern: /^(二段终结技|二段终结|二段大招|二段大|二段|诀明|P2|ultimate_p2)$/i, match: { action: "ultimate", formId: "ult_p2" } },
  { pattern: /^(终结技|终结|大招|开大|大|ult|ULT|R|U)$/, match: { action: "ultimate" } },
  { pattern: /^(二段连携|二段连|燎影时刻\s*二段|终结追猎)$/, match: { action: "combo", formId: "rossi_combo_p2" } },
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
  { pattern: /^(离我的朋友远点[！!]?|头槌撞击|头槌)$/, match: { action: "battle", formId: "purrchena_headbutt" } },
  { pattern: /^(顺路拾武捡点心|触碰多利影子|多利影子|拾取掉落|场地拾取|拾取|捡武器|捡蜜饼|捡点心|捡影子|碰影子|捡包|捡)$/, match: { action: "pickup" } },
  { pattern: /^(切换主控|切主控|切驻场|驻场主控|换主控|接管主控|switch_controller|switch)$/i, match: { action: "switch_controller" } },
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
];

const CUSTOM_WAIT_PATTERN =
  /^(?:停手|走位回技|走位|等待|等|发呆|空等|wait|hold)\s*[（(]?\s*(\d+(?:\.\d+)?)?\s*(?:s|sec|秒)?\s*[）)]?$/i;

export function resolveHoldKeyword(
  tok: string,
): { holdKind: HoldKind; holdMs?: number } | null {
  for (const rule of HOLD_KEYWORD_PATTERNS) {
    if (rule.pattern.test(tok)) return { holdKind: rule.holdKind };
  }
  const waitMatch = CUSTOM_WAIT_PATTERN.exec(tok);
  if (!waitMatch) return null;
  const sec = waitMatch[1] ? clamp(Number(waitMatch[1]), 0.1, 20) : 1.5;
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

export function matchSwitchControllerPrefix(
  token: string,
  squadIds: readonly OperatorId[],
): OperatorId | null {
  const m = /^(?:切换主控|切主控|切换至|切换到|切换|切至|切|换主控|换)\s*[:：-]?\s*(.+?)(?:主控)?$/.exec(
    token.trim(),
  );
  if (!m) return null;
  const candidate = m[1].trim();
  if (!candidate) return null;
  const direct = resolveOperatorIdToken(candidate);
  if (direct) return direct;
  if (candidate.length === 1) {
    const squadMatch = squadIds.find((id) =>
      OPERATOR_META[id].name.startsWith(candidate),
    );
    if (squadMatch) return squadMatch;
  }
  return null;
}
