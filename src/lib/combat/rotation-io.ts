import { OPERATOR_ID, OPERATOR_META, resolveOperatorId, type OperatorId } from "../operators.gen";
import { COMBAT_CATALOG, getCombatOperator } from "./catalog";
import { normalizeCanonicalFormId } from "./state";
import type {
  HoldKind,
  InstructionActionKind,
  ProgramInstruction,
  ScenarioMode,
  SectionKind,
  SlotLoadoutState,
} from "./types";

export interface ParsedProgramResult {
  program: ProgramInstruction[];
  mentionedOperators: string[];
  missingFromSquad: string[];
  detectedMainControl?: string;
  detectedScenario?: ScenarioMode;
  unparsedTokens: string[];
}

const OPERATOR_ALIASES: Record<string, string> = {
  "42": OPERATOR_META[OPERATOR_ID.laevatain].name,
  安洁: OPERATOR_META[OPERATOR_ID.gilberta].name,
  安洁莉娜: OPERATOR_META[OPERATOR_ID.gilberta].name,
  jet: OPERATOR_META[OPERATOR_ID.typhoeus].name,
  JET: OPERATOR_META[OPERATOR_ID.typhoeus].name,
  爷: OPERATOR_META[OPERATOR_ID.endministrator].name,
  主角: OPERATOR_META[OPERATOR_ID.endministrator].name,
  刻: OPERATOR_META[OPERATOR_ID.kay].name,
};

interface SkillKeywordRule {
  keyword: string;
  operatorName: string;
  action: InstructionActionKind;
  formId?: string;
}

const EXPLICIT_SKILL_KEYWORDS: readonly SkillKeywordRule[] = [
  { keyword: "破晦诀明", operatorName: OPERATOR_META[OPERATOR_ID.arcane].name, action: "ultimate_p2" },
  { keyword: "诀明", operatorName: OPERATOR_META[OPERATOR_ID.arcane].name, action: "ultimate_p2" },
  { keyword: "破晦", operatorName: OPERATOR_META[OPERATOR_ID.arcane].name, action: "ultimate" },
  { keyword: "应龙", operatorName: OPERATOR_META[OPERATOR_ID.arcane].name, action: "combo" },
  { keyword: "拉球", operatorName: OPERATOR_META[OPERATOR_ID.arcane].name, action: "combo" },
  { keyword: "摧玉", operatorName: OPERATOR_META[OPERATOR_ID.arcane].name, action: "battle" },
  { keyword: "河山", operatorName: OPERATOR_META[OPERATOR_ID.si].name, action: "battle" },
  { keyword: "起墨", operatorName: OPERATOR_META[OPERATOR_ID.si].name, action: "battle", formId: "si_ink_open" },
  {
    keyword: "收笔结算",
    operatorName: OPERATOR_META[OPERATOR_ID.si].name,
    action: "battle",
    formId: "si_ink_close",
  },
  {
    keyword: "收笔引爆",
    operatorName: OPERATOR_META[OPERATOR_ID.si].name,
    action: "battle",
    formId: "si_ink_close",
  },
  {
    keyword: "收笔",
    operatorName: OPERATOR_META[OPERATOR_ID.si].name,
    action: "battle",
    formId: "si_ink_close",
  },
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
  { keyword: "惊霆", operatorName: OPERATOR_META[OPERATOR_ID.zhuang_fangyi].name, action: "battle" },
  { keyword: "万钧", operatorName: OPERATOR_META[OPERATOR_ID.zhuang_fangyi].name, action: "ultimate" },
  { keyword: "破茧", operatorName: OPERATOR_META[OPERATOR_ID.zhuang_fangyi].name, action: "ultimate" },
  { keyword: "闪链", operatorName: OPERATOR_META[OPERATOR_ID.perlica].name, action: "combo" },
  { keyword: "鸣雷", operatorName: OPERATOR_META[OPERATOR_ID.arclight].name, action: "combo" },
  { keyword: "轰雷", operatorName: OPERATOR_META[OPERATOR_ID.arclight].name, action: "ultimate" },
  { keyword: "焚灭", operatorName: OPERATOR_META[OPERATOR_ID.laevatain].name, action: "battle" },
  { keyword: "沸腾", operatorName: OPERATOR_META[OPERATOR_ID.laevatain].name, action: "combo" },
  { keyword: "黄昏", operatorName: OPERATOR_META[OPERATOR_ID.laevatain].name, action: "ultimate" },
  { keyword: "衔火", operatorName: OPERATOR_META[OPERATOR_ID.camille].name, action: "battle" },
  {
    keyword: "血影追猎",
    operatorName: OPERATOR_META[OPERATOR_ID.camille].name,
    action: "battle",
    formId: "camille_hunt",
  },
  {
    keyword: "追猎",
    operatorName: OPERATOR_META[OPERATOR_ID.camille].name,
    action: "battle",
    formId: "camille_hunt",
  },
  { keyword: "猩红", operatorName: OPERATOR_META[OPERATOR_ID.camille].name, action: "ultimate" },
  { keyword: "冰冰弹", operatorName: OPERATOR_META[OPERATOR_ID.yvonne].name, action: "battle" },
  { keyword: "冷冻射手", operatorName: OPERATOR_META[OPERATOR_ID.yvonne].name, action: "ultimate" },
  { keyword: "风矢", operatorName: OPERATOR_META[OPERATOR_ID.typhoeus].name, action: "battle" },
  { keyword: "野棘", operatorName: OPERATOR_META[OPERATOR_ID.typhoeus].name, action: "combo" },
  { keyword: "冰山", operatorName: OPERATOR_META[OPERATOR_ID.typhoeus].name, action: "ultimate" },
  {
    keyword: "开关闪耀",
    operatorName: OPERATOR_META[OPERATOR_ID.liino].name,
    action: "battle",
    formId: "liino_cancel",
  },
  {
    keyword: "姿态中止",
    operatorName: OPERATOR_META[OPERATOR_ID.liino].name,
    action: "battle",
    formId: "liino_cancel",
  },
  {
    keyword: "停唱",
    operatorName: OPERATOR_META[OPERATOR_ID.liino].name,
    action: "battle",
    formId: "liino_cancel",
  },
  { keyword: "闪耀焦点", operatorName: OPERATOR_META[OPERATOR_ID.liino].name, action: "battle" },
  {
    keyword: "抗敌突击战术 区域肃清",
    operatorName: OPERATOR_META[OPERATOR_ID.mimino].name,
    action: "battle",
    formId: "mimino_cancel",
  },
  {
    keyword: "抗敌突击战术 区域标记",
    operatorName: OPERATOR_META[OPERATOR_ID.mimino].name,
    action: "battle",
  },
  {
    keyword: "区域肃清",
    operatorName: OPERATOR_META[OPERATOR_ID.mimino].name,
    action: "battle",
    formId: "mimino_cancel",
  },
  {
    keyword: "区域标记",
    operatorName: OPERATOR_META[OPERATOR_ID.mimino].name,
    action: "battle",
  },
  {
    keyword: "摧玉网格 引爆囹圄",
    operatorName: OPERATOR_META[OPERATOR_ID.arcane].name,
    action: "battle",
    formId: "arcane_detonate",
  },
  {
    keyword: "引爆囹圄",
    operatorName: OPERATOR_META[OPERATOR_ID.arcane].name,
    action: "battle",
    formId: "arcane_detonate",
  },
  {
    keyword: "清波三艺 断云",
    operatorName: OPERATOR_META[OPERATOR_ID.mifu].name,
    action: "battle",
  },
  {
    keyword: "清波三艺 追形",
    operatorName: OPERATOR_META[OPERATOR_ID.mifu].name,
    action: "battle",
    formId: "mifu_s2",
  },
  {
    keyword: "清波三艺 开天",
    operatorName: OPERATOR_META[OPERATOR_ID.mifu].name,
    action: "battle",
    formId: "mifu_s3",
  },
  {
    keyword: "断云",
    operatorName: OPERATOR_META[OPERATOR_ID.mifu].name,
    action: "battle",
  },
  {
    keyword: "追形",
    operatorName: OPERATOR_META[OPERATOR_ID.mifu].name,
    action: "battle",
    formId: "mifu_s2",
  },
  {
    keyword: "开天",
    operatorName: OPERATOR_META[OPERATOR_ID.mifu].name,
    action: "battle",
    formId: "mifu_s3",
  },
  {
    keyword: "燎影时刻 二段",
    operatorName: OPERATOR_META[OPERATOR_ID.rossi].name,
    action: "combo",
    formId: "rossi_combo_p2",
  },
  {
    keyword: "终结追猎",
    operatorName: OPERATOR_META[OPERATOR_ID.rossi].name,
    action: "combo",
    formId: "rossi_combo_p2",
  },
  {
    keyword: "奔霆",
    operatorName: OPERATOR_META[OPERATOR_ID.argent_flow].name,
    action: "battle",
    formId: "argent_flow_benting",
  },
  {
    keyword: "焚灭 满熔火",
    operatorName: OPERATOR_META[OPERATOR_ID.laevatain].name,
    action: "battle",
  },
  {
    keyword: "焚灭 强化",
    operatorName: OPERATOR_META[OPERATOR_ID.laevatain].name,
    action: "battle",
  },
  {
    keyword: "惊霆诀 免费",
    operatorName: OPERATOR_META[OPERATOR_ID.zhuang_fangyi].name,
    action: "battle",
  },
  {
    keyword: "惊霆诀 天理合真",
    operatorName: OPERATOR_META[OPERATOR_ID.zhuang_fangyi].name,
    action: "battle",
  },
  {
    keyword: "顺路拾武捡点心",
    operatorName: OPERATOR_META[OPERATOR_ID.kay].name,
    action: "pickup",
  },
  { keyword: "构成序列", operatorName: OPERATOR_META[OPERATOR_ID.endministrator].name, action: "battle" },
  { keyword: "锁闭序列", operatorName: OPERATOR_META[OPERATOR_ID.endministrator].name, action: "combo" },
  { keyword: "轰击序列", operatorName: OPERATOR_META[OPERATOR_ID.endministrator].name, action: "ultimate" },
];

const ALL_OPERATOR_NAMES = Object.values(COMBAT_CATALOG.operators)
  .map((op) => op.name)
  .sort((a, b) => b.length - a.length);

const CATALOG_SKILL_RULES: SkillKeywordRule[] = (() => {
  const rules: SkillKeywordRule[] = [...EXPLICIT_SKILL_KEYWORDS];
  for (const opName of ALL_OPERATOR_NAMES) {
    const op = getCombatOperator(opName);
    if (!op) continue;
    const addSlot = (
      entry: (typeof op.skills)["battle"],
      action: InstructionActionKind
    ) => {
      if (entry.name.length >= 2) {
        rules.push({
          keyword: entry.name,
          operatorName: opName,
          action,
        });
      }
      for (const df of entry.dualForms ?? []) {
        if (df.name.length >= 2) {
          rules.push({
            keyword: df.name,
            operatorName: opName,
            action,
          });
        }
      }
    };
    addSlot(op.skills.battle, "battle");
    addSlot(op.skills.combo, "combo");
    addSlot(op.skills.ultimate, "ultimate");
  }
  return rules.sort((a, b) => b.keyword.length - a.keyword.length);
})();

const MULTI_PART_SKILL_KEYWORDS: readonly string[] = [
  ...new Set(
    CATALOG_SKILL_RULES.map((r) => r.keyword).filter((k) =>
      /[\s,，]/.test(k)
    )
  ),
].sort((a, b) => b.length - a.length);

const SPACE_SENTINEL = "\uE000";
const COMMA_SENTINEL = "\uE001";
const FCOMMA_SENTINEL = "\uE002";

function shieldMultiPartSkillKeywords(input: string): string {
  let out = input;
  for (const kw of MULTI_PART_SKILL_KEYWORDS) {
    if (!out.includes(kw)) continue;
    const shielded = kw
      .replace(/ /g, SPACE_SENTINEL)
      .replace(/,/g, COMMA_SENTINEL)
      .replace(/，/g, FCOMMA_SENTINEL);
    out = out.split(kw).join(shielded);
  }
  return out;
}

function unshieldToken(tok: string): string {
  return tok
    .replace(/\uE000/g, " ")
    .replace(/\uE001/g, ",")
    .replace(/\uE002/g, "，");
}

export function formatInstructionToken(inst: ProgramInstruction): string {
  if (inst.action === "hold") {
    if (inst.holdKind === "pool_settle") return "等笔意结算";
    if (inst.holdKind === "end_takeover") return "提前切出";
    if (inst.holdKind === "max_stacks") return "等满层";
    const sec = ((inst.holdMs ?? 1500) / 1000).toFixed(1);
    return `停手${sec}s`;
  }
  if (inst.action === "plunge") return `${inst.operatorName}下落`;
  if (inst.action === "pickup") return `${inst.operatorName}拾取`;
  if (inst.action === "ultimate_p2") return `${inst.operatorName}二段`;
  if (inst.action === "ultimate") return `${inst.operatorName}终结`;
  if (inst.action === "combo") {
    if (inst.formId === "rossi_combo_p2" || inst.formId === "combo_p2") return `${inst.operatorName}二段连携`;
    return `${inst.operatorName}连携`;
  }
  if (inst.formId === "si_ink_open" || inst.formId === "ink_open") return `${inst.operatorName}起墨`;
  if (inst.formId === "si_ink_close" || inst.formId === "ink_close") return `${inst.operatorName}收笔`;
  if (inst.formId === "liino_cancel" || inst.formId === "toggle") {
    return `${inst.operatorName}中止`;
  }
  if (inst.formId === "camille_hunt" || inst.formId === "hunt") {
    return `${inst.operatorName}追猎`;
  }
  if (inst.formId === "mimino_cancel") return `${inst.operatorName}肃清`;
  if (inst.formId === "arcane_detonate" || inst.formId === "battle_detonate" || inst.formId === "detonate") {
    return `${inst.operatorName}引爆`;
  }
  if (inst.formId === "mifu_s2") return `${inst.operatorName}追形`;
  if (inst.formId === "mifu_s3") return `${inst.operatorName}开天`;
  if (inst.formId === "argent_flow_benting") return `${inst.operatorName}奔霆`;
  return `${inst.operatorName}战技`;
}

export function formatProgramBlueprint(
  program: readonly ProgramInstruction[],
  squad: readonly SlotLoadoutState[],
  mainControlOp: string,
  scenario: ScenarioMode
): string {
  const squadNames = squad.map((s) => s.operatorName).filter(Boolean);
  const scenarioLabel =
    scenario === "hot_burst"
      ? "满能爆发"
      : scenario === "timed"
        ? "限时挑战"
        : "常态循环";
  const header = `# efkit 排轴 | 编队: ${squadNames.join(" / ")} | 主控: ${mainControlOp} | ${scenarioLabel}`;

  const groups: Array<{ label: string; tokens: string[] }> = [];
  for (const inst of program) {
    const label =
      inst.section === "burst_payoff"
        ? "爆发轴"
        : inst.section === "opener"
          ? "起手铺垫"
          : `充能第 ${Math.max(1, inst.loopRound + 1)} 轮`;
    const token = formatInstructionToken(inst);
    const last = groups[groups.length - 1];
    if (last && last.label === label) {
      last.tokens.push(token);
    } else {
      groups.push({ label, tokens: [token] });
    }
  }
  const lines = groups.map((g) => `${g.label}: ${g.tokens.join(" > ")}`);
  return [header, ...lines].join("\n");
}

function resolveActionSuffix(raw: string): {
  action: InstructionActionKind | "ignore_normal";
  formId?: string;
} | null {
  const s = raw.trim();
  if (!s) return null;
  if (/^(二段终结技|二段终结|二段大招|二段大|二段|P2|p2)$/i.test(s)) {
    return { action: "ultimate_p2" };
  }
  if (/^(终结技|终结|大招|开大|大|ult|ULT|R|U)$/.test(s)) {
    return { action: "ultimate" };
  }
  if (/^(二段连携|燎影时刻\s*二段|终结追猎)$/.test(s)) {
    return { action: "combo", formId: "rossi_combo_p2" };
  }
  if (/^(连携技|连携|连|combo|Q|C)$/i.test(s)) {
    return { action: "combo" };
  }
  if (/^(开关战技|开关|穿插开关|姿态中止|中止|停唱|切姿态)$/.test(s)) {
    return { action: "battle", formId: "liino_cancel" };
  }
  if (/^(起墨)$/.test(s)) {
    return { action: "battle", formId: "si_ink_open" };
  }
  if (/^(收笔结算|收笔引爆|笔意引爆|笔意结算|收笔)$/.test(s)) {
    return { action: "battle", formId: "si_ink_close" };
  }
  if (/^(血影追猎|追猎)$/.test(s)) {
    return { action: "battle", formId: "camille_hunt" };
  }
  if (/^(肃清|抗敌突击战术\s*区域肃清|区域肃清)$/.test(s)) {
    return { action: "battle", formId: "mimino_cancel" };
  }
  if (/^(抗敌突击战术\s*区域标记|区域标记)$/.test(s)) {
    return { action: "battle" };
  }
  if (/^(摧玉网格\s*引爆囹圄|引爆囹圄|收尾|引爆)$/.test(s)) {
    return { action: "battle", formId: "arcane_detonate" };
  }
  if (/^(清波三艺\s*断云|清波\s*断云|断云)$/.test(s)) {
    return { action: "battle" };
  }
  if (/^(清波三艺\s*追形|清波\s*追形|追形)$/.test(s)) {
    return { action: "battle", formId: "mifu_s2" };
  }
  if (/^(清波三艺\s*开天|清波\s*开天|开天)$/.test(s)) {
    return { action: "battle", formId: "mifu_s3" };
  }
  if (/^(奔霆)$/.test(s)) {
    return { action: "battle", formId: "argent_flow_benting" };
  }
  if (/^(顺路拾武捡点心|拾取|捡武器|捡蜜饼|捡包|捡)$/.test(s)) {
    return { action: "pickup" };
  }
  if (/^(下落攻击|下落|跳劈|爆浪)$/.test(s)) {
    return { action: "plunge" };
  }
  if (/^(战技|技能|战|skill|E)$/i.test(s)) {
    return { action: "battle" };
  }
  if (/^(普攻连段\+重击|驻场重击|普攻连段|重击|普攻|平A|平a|重|A)$/.test(s)) {
    return { action: "ignore_normal" };
  }
  return null;
}

function matchOperatorPrefix(
  token: string,
  squadNames: readonly string[]
): { operatorName: string; rest: string } | null {
  for (const full of ALL_OPERATOR_NAMES) {
    if (token.startsWith(full)) {
      return { operatorName: full, rest: token.slice(full.length).trim() };
    }
  }
  for (const [alias, target] of Object.entries(OPERATOR_ALIASES)) {
    if (token.startsWith(alias)) {
      const rest = token.slice(alias.length).trim();
      if (rest.length > 0) {
        return { operatorName: target, rest };
      }
    }
  }
  const firstChar = token.slice(0, 1);
  if (firstChar && token.length >= 2) {
    const squadMatch = squadNames.find((nm) => nm.startsWith(firstChar));
    if (squadMatch) {
      return { operatorName: squadMatch, rest: token.slice(1).trim() };
    }
    const catMatches = ALL_OPERATOR_NAMES.filter((nm) =>
      nm.startsWith(firstChar)
    );
    if (catMatches.length === 1) {
      return { operatorName: catMatches[0], rest: token.slice(1).trim() };
    }
  }
  return null;
}

interface ParsedAtom {
  operatorName: string;
  action: InstructionActionKind | "ignore_normal";
  formId?: string;
  holdKind?: HoldKind;
  holdMs?: number;
}

function parseSingleToken(
  rawToken: string,
  squadNames: readonly string[],
  defaultControlOp: string
): ParsedAtom[] | null {
  let tok = rawToken
    .trim()
    .replace(/^(?:#?\d+[.)、:：]\s*)/, "")
    .replace(/[（(][^）)]*[）)]$/g, (m) =>
      /\d+(?:\.\d+)?\s*(?:s|秒)/i.test(m) ? m : ""
    )
    .trim();
  if (!tok) return [];

  let repeat = 1;
  const repMatch = /^(.*?)\s*(?:[*xX×])\s*(\d+)$/.exec(tok);
  if (repMatch && repMatch[1].trim().length > 0) {
    tok = repMatch[1].trim();
    repeat = Math.max(1, Math.min(8, Number(repMatch[2]) || 1));
  }

  // Semantic holds: 等满层, 等笔意结算, 停手 2s
  if (/^(等满层|等4层|等满冰|等满火|等满破防)$/.test(tok)) {
    return [
      {
        operatorName: defaultControlOp,
        action: "hold",
        holdKind: "max_stacks",
      },
    ];
  }
  if (/^(等笔意到期|等笔意结算|等笔意)$/.test(tok)) {
    return [
      {
        operatorName: defaultControlOp,
        action: "hold",
        holdKind: "pool_settle",
      },
    ];
  }
  if (/^(提前切出|提前切出循环|切出循环|切出接管)$/.test(tok)) {
    return [
      {
        operatorName: defaultControlOp,
        action: "hold",
        holdKind: "end_takeover",
      },
    ];
  }
  const waitMatch =
    /^(?:停手|走位回技|走位|等待|等|发呆|空等|wait)\s*[（(]?\s*(\d+(?:\.\d+)?)?\s*(?:s|sec|秒)?\s*[）)]?$/i.exec(
      tok
    );
  if (waitMatch) {
    const sec = waitMatch[1]
      ? Math.max(0.3, Math.min(15, Number(waitMatch[1]) || 1.5))
      : 1.5;
    return [
      {
        operatorName: defaultControlOp,
        action: "hold",
        holdKind: "custom_duration",
        holdMs: Math.round(sec * 1000),
      },
    ];
  }

  const bare = resolveActionSuffix(tok);
  if (bare?.action === "ignore_normal") {
    return [];
  }
  if (bare?.action === "plunge") {
    return Array.from({ length: repeat }, () => ({
      operatorName: defaultControlOp,
      action: "plunge" as const,
    }));
  }

  const opPref = matchOperatorPrefix(tok, squadNames);
  if (opPref) {
    const cleanedRest = opPref.rest.replace(/^[-_:：\s]+/, "");
    const suffix = resolveActionSuffix(cleanedRest);
    if (suffix) {
      if (suffix.action === "ignore_normal") return [];
      return Array.from({ length: repeat }, () => ({
        operatorName: opPref.operatorName,
        action: suffix.action as InstructionActionKind,
        formId: suffix.formId,
      }));
    }
    for (const rule of CATALOG_SKILL_RULES) {
      if (
        rule.operatorName === opPref.operatorName &&
        cleanedRest.includes(rule.keyword)
      ) {
        return Array.from({ length: repeat }, () => ({
          operatorName: opPref.operatorName,
          action: rule.action,
          formId: rule.formId,
        }));
      }
    }
  }

  for (const rule of CATALOG_SKILL_RULES) {
    if (tok === rule.keyword || tok.includes(rule.keyword)) {
      return Array.from({ length: repeat }, () => ({
        operatorName: rule.operatorName,
        action: rule.action,
        formId: rule.formId,
      }));
    }
  }

  return null;
}

export function parseRotationText(
  rawText: string,
  squad: readonly SlotLoadoutState[],
  preferredMainControlOp?: string
): ParsedProgramResult {
  const trimmed = rawText.trim();
  const squadNames = squad.map((s) => s.operatorName).filter(Boolean);
  let mainCtrl =
    preferredMainControlOp && squadNames.includes(preferredMainControlOp)
      ? preferredMainControlOp
      : (squadNames[0] ?? "");

  if (!trimmed) {
    return {
      program: [],
      mentionedOperators: [],
      missingFromSquad: [],
      unparsedTokens: [],
    };
  }

  // 1. Direct JSON ProgramInstruction[] support
  if (trimmed.startsWith("[") || trimmed.startsWith("{")) {
    try {
      const parsed = JSON.parse(trimmed) as unknown;
      const arr = Array.isArray(parsed)
        ? parsed
        : parsed &&
            typeof parsed === "object" &&
            Array.isArray((parsed as { program?: unknown[] }).program)
          ? (parsed as { program: unknown[] }).program
          : null;
      if (arr) {
        const program: ProgramInstruction[] = [];
        const mentioned = new Set<string>();
        arr.forEach((item, idx) => {
          if (!item || typeof item !== "object") return;
          const rec = item as Partial<ProgramInstruction>;
          const resolvedOp = getCombatOperator(rec.operatorId || rec.operatorName);
          if (resolvedOp && typeof rec.action === "string") {
            mentioned.add(resolvedOp.name);
            const slotIdx = Math.max(
              0,
              squad.findIndex(
                (s) =>
                  s.operatorId === resolvedOp.id ||
                  s.operatorName === resolvedOp.name
              )
            );
            program.push({
              id: `imp-${Date.now()}-${idx + 1}`,
              slot: slotIdx,
              operatorId: resolvedOp.id,
              operatorName: resolvedOp.name,
              action: rec.action,
              formId: normalizeCanonicalFormId(rec.formId),
              cue: rec.cue ?? "on_ready",
              cueValue: rec.cueValue ?? 0,
              holdKind: rec.holdKind,
              holdMs: rec.holdMs,
              section: rec.section ?? "charge_loop",
              loopRound: rec.loopRound ?? 0,
            });
          }
        });
        const mentionedOperators = [...mentioned];
        return {
          program,
          mentionedOperators,
          missingFromSquad: mentionedOperators.filter(
            (n) => !squadNames.includes(n)
          ),
          unparsedTokens: [],
        };
      }
    } catch {
      // fall through to shorthand parser
    }
  }

  const program: ProgramInstruction[] = [];
  const unparsedTokens: string[] = [];
  const mentioned = new Set<string>();
  let detectedMainControl: string | undefined;
  let detectedScenario: ScenarioMode | undefined;
  let seq = 0;

  let currentSection: SectionKind = "charge_loop";
  let currentRound = 0;

  const lines = trimmed.split(/\r?\n/);
  for (const rawLine of lines) {
    const line = rawLine.trim();
    if (!line) continue;

    if (
      line.startsWith("#") ||
      line.startsWith("//") ||
      line.startsWith("[efkit")
    ) {
      const ctrlMatch = /主控\s*[:：]\s*([^\s|,，/]+)/.exec(line);
      const ctrlOp = ctrlMatch ? getCombatOperator(ctrlMatch[1]) : undefined;
      if (ctrlOp) {
        detectedMainControl = ctrlOp.name;
        mainCtrl = ctrlOp.name;
      }
      if (line.includes("热启动") || line.includes("满能爆发")) {
        detectedScenario = "hot_burst";
      } else if (line.includes("冷启动") || line.includes("常态循环")) {
        detectedScenario = "sustained";
      }
      const squadMatch = /编队\s*[:：]\s*([^|#]+)/.exec(line);
      if (squadMatch) {
        squadMatch[1]
          .split(/[/、,，+\s]+/)
          .map((x) => getCombatOperator(x.trim()))
          .filter((x): x is NonNullable<typeof x> => Boolean(x))
          .forEach((op) => mentioned.add(op.name));
      }
      continue;
    }

    let body = line;
    const chargeHeader =
      /^(?:充能轴?\s*第?\s*(\d+)\s*轮?|第\s*(\d+)\s*轮|轮次\s*(\d+)|R(\d+))\s*[:：|-]\s*(.*)$/i.exec(
        line
      );
    const chineseRoundHeader =
      /^(?:充能轴?\s*第?\s*([一二三四])\s*轮|第\s*([一二三四])\s*轮)\s*[:：|-]\s*(.*)$/.exec(
        line
      );
    const openerHeader = /^(?:起手铺垫|起手)\s*[:：|-]\s*(.*)$/.exec(line);
    const genericChargeHeader =
      /^(?:充能轴|充能阶段|充能循环|蓄能轴)\s*[:：|-]\s*(.*)$/.exec(line);
    const burstHeader =
      /^(?:爆发轴|爆发收尾|爆发阶段|爆发期|爆发|Burst)\s*[:：|-]\s*(.*)$/i.exec(
        line
      );

    if (chargeHeader) {
      const rNum = Number(
        chargeHeader[1] ||
          chargeHeader[2] ||
          chargeHeader[3] ||
          chargeHeader[4] ||
          1
      );
      currentSection = "charge_loop";
      currentRound = Math.max(0, rNum - 1);
      body = chargeHeader[5] ?? "";
    } else if (chineseRoundHeader) {
      const mapCn: Record<string, number> = { 一: 1, 二: 2, 三: 3, 四: 4 };
      const rNum =
        mapCn[chineseRoundHeader[1] || chineseRoundHeader[2] || "一"] ?? 1;
      currentSection = "charge_loop";
      currentRound = Math.max(0, rNum - 1);
      body = chineseRoundHeader[3] ?? "";
    } else if (openerHeader) {
      currentSection = "opener";
      currentRound = 0;
      body = openerHeader[1] ?? "";
    } else if (genericChargeHeader) {
      currentSection = "charge_loop";
      currentRound = 0;
      body = genericChargeHeader[1] ?? "";
    } else if (burstHeader) {
      currentSection = "burst_payoff";
      currentRound = 0;
      body = burstHeader[1] ?? "";
    }

    if (!body.trim()) continue;

    const rawTokens = shieldMultiPartSkillKeywords(
      body.replace(/->|=>|→|➡|›|»/g, "|")
    )
      .split(/[|,，;；/、>]+|\s{1,}/)
      .map((t) => unshieldToken(t).trim())
      .filter(Boolean);

    const mergedTokens: string[] = [];
    for (let i = 0; i < rawTokens.length; i++) {
      const cur = rawTokens[i];
      const next = rawTokens[i + 1];
      const curOp = getCombatOperator(cur)?.name ?? OPERATOR_ALIASES[cur];
      const nextMatchesCurOpSkill =
        Boolean(curOp && next) &&
        (resolveActionSuffix(next) !== null ||
          CATALOG_SKILL_RULES.some(
            (r) =>
              r.operatorName === curOp &&
              (next === r.keyword || next.includes(r.keyword))
          ));
      if (curOp && next && nextMatchesCurOpSkill) {
        mergedTokens.push(`${curOp}${next}`);
        i += 1;
      } else {
        mergedTokens.push(cur);
      }
    }

    for (const tok of mergedTokens) {
      const parsedList = parseSingleToken(tok, squadNames, mainCtrl);
      if (!parsedList) {
        unparsedTokens.push(tok);
        continue;
      }
      for (const atom of parsedList) {
        if (atom.action === "ignore_normal") continue;
        mentioned.add(atom.operatorName);
        const slotIdx = Math.max(
          0,
          squad.findIndex((s) => s.operatorName === atom.operatorName)
        );
        const inferredSection: SectionKind =
          atom.action === "ultimate" || atom.action === "ultimate_p2"
            ? "burst_payoff"
            : currentSection;
        const atomId: OperatorId | "" = resolveOperatorId(atom.operatorName) ?? "";
        program.push({
          id: `imp-${Date.now()}-${++seq}`,
          slot: slotIdx,
          operatorId: atomId,
          operatorName: atomId ? OPERATOR_META[atomId].name : atom.operatorName,
          action: atom.action,
          formId: normalizeCanonicalFormId(atom.formId),
          cue: atom.action === "hold" ? "immediate" : "on_ready",
          cueValue: 0,
          holdKind: atom.holdKind,
          holdMs: atom.holdMs,
          section: inferredSection,
          loopRound: inferredSection === "charge_loop" ? currentRound : 0,
        });
      }
    }
  }

  const mentionedOperators = [...mentioned];
  const missingFromSquad = mentionedOperators.filter(
    (nm) => !squadNames.includes(nm)
  );

  return {
    program,
    mentionedOperators,
    missingFromSquad,
    detectedMainControl,
    detectedScenario,
    unparsedTokens,
  };
}

export function buildSampleFlawedRotationText(
  squad: readonly SlotLoadoutState[],
  mainControlOp: string
): { title: string; text: string } {
  const names = squad.map((s) => s.operatorName).filter(Boolean);
  const has = (nm: string) => names.includes(nm);

  if (has(OPERATOR_META[OPERATOR_ID.si].name) && has(OPERATOR_META[OPERATOR_ID.last_rite].name) && has(OPERATOR_META[OPERATOR_ID.tangtang].name) && has(OPERATOR_META[OPERATOR_ID.arcane].name)) {
    return {
      title: "社区常见错轴：不满冰强开噬冬 + 主C先大丢破晦增幅",
      text: [
        "# 外部排轴示例（测试受阻定位与增益中断检查）",
        "充能第 1 轮: 祀战技 > 别礼连携 > 汤汤战技 > 祀连携 > 诀战技",
        "爆发轴: 别礼终结 > 祀终结 > 诀终结 > 汤汤终结 > 祀下落 > 诀二段",
      ].join("\n"),
    };
  }

  if (has(OPERATOR_META[OPERATOR_ID.zhuang_fangyi].name) && has(OPERATOR_META[OPERATOR_ID.perlica].name)) {
    const sup = has(OPERATOR_META[OPERATOR_ID.arclight].name) ? OPERATOR_META[OPERATOR_ID.arclight].name : (names[2] ?? OPERATOR_META[OPERATOR_ID.zhuang_fangyi].name);
    const fourth = names[3] ?? mainControlOp;
    return {
      title: "社区常见错轴：未触发连携硬按 + 主C先大丢拐",
      text: [
        "# 外部电队错轴示例",
        `充能第 1 轮: 佩丽卡连携 > ${sup}战技 > 庄方宜战技 > 庄方宜战技`,
        `爆发轴: 庄方宜终结 > ${fourth}终结 > 庄方宜战技`,
      ].join("\n"),
    };
  }

  const carry = names[0] ?? mainControlOp;
  const sup1 = names.find((n) => n !== carry) ?? carry;
  const sup2 = names.find((n) => n !== carry && n !== sup1) ?? sup1;
  return {
    title: "常见错轴示例：无前置强开连携 + 主C裸开终结技",
    text: [
      `充能第 1 轮: ${carry}连携 > ${sup1}战技 > ${sup2}战技 > ${carry}战技`,
      `爆发轴: ${carry}终结 > ${sup1}终结 > ${sup2}终结 > ${carry}战技`,
    ].join("\n"),
  };
}
