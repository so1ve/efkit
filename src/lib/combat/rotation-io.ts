import {
  COMBAT_CATALOG,
  type RotationStepSpec,
  type StartMode,
  type TimelineActionKind,
} from "./catalog";
import { normalizeCustomTimelineMeta } from "./evaluate";
import { resolveMainControlOp, resolvePrimaryCarryLoadout } from "./loadout";
import type { OperatorCombatLoadout } from "./panel";
import type { RotationPhase } from "./runtime";

export interface ParsedRotationResult {
  steps: RotationStepSpec[];
  mentionedOperators: string[];
  missingFromSquad: string[];
  detectedMainControl?: string;
  detectedStartMode?: StartMode;
  unparsedTokens: string[];
}

const ACTION_SHORT_TEXT: Record<TimelineActionKind, string> = {
  attack_chain: "重击",
  plunging_attack: "下落",
  battle_skill: "战技",
  liino_toggle: "开关",
  stance_cancel: "收尾",
  combo_skill: "连携",
  ultimate_skill: "终结",
  ultimate_p2: "二段",
  field_pickup: "拾取",
  finisher: "重击",
  wait_sp: "走位",
};

const OPERATOR_ALIASES: Record<string, string> = {
  "42": "莱万汀",
  安洁: "洁尔佩塔",
  安洁莉娜: "洁尔佩塔",
  jet: "提弗洛斯",
  JET: "提弗洛斯",
  爷: "管理员",
  主角: "管理员",
  刻: "小刻",
};

interface SkillKeywordRule {
  keyword: string;
  operatorName: string;
  kind: TimelineActionKind;
}

const EXPLICIT_SKILL_KEYWORDS: readonly SkillKeywordRule[] = [
  { keyword: "破晦诀明", operatorName: "诀", kind: "ultimate_p2" },
  { keyword: "诀明", operatorName: "诀", kind: "ultimate_p2" },
  { keyword: "破晦", operatorName: "诀", kind: "ultimate_skill" },
  { keyword: "应龙", operatorName: "诀", kind: "combo_skill" },
  { keyword: "拉球", operatorName: "诀", kind: "combo_skill" },
  { keyword: "摧玉", operatorName: "诀", kind: "battle_skill" },
  { keyword: "河山", operatorName: "祀", kind: "battle_skill" },
  { keyword: "起墨", operatorName: "祀", kind: "battle_skill" },
  { keyword: "收笔结算", operatorName: "祀", kind: "stance_cancel" },
  { keyword: "收笔引爆", operatorName: "祀", kind: "stance_cancel" },
  { keyword: "笔意引爆", operatorName: "祀", kind: "stance_cancel" },
  { keyword: "笔意结算", operatorName: "祀", kind: "stance_cancel" },
  { keyword: "收笔", operatorName: "祀", kind: "stance_cancel" },
  { keyword: "成竹", operatorName: "祀", kind: "combo_skill" },
  { keyword: "墨龙", operatorName: "祀", kind: "combo_skill" },
  { keyword: "谁都不许", operatorName: "祀", kind: "ultimate_skill" },
  { keyword: "塞什", operatorName: "别礼", kind: "battle_skill" },
  { keyword: "噬冬", operatorName: "别礼", kind: "combo_skill" },
  { keyword: "临终", operatorName: "别礼", kind: "ultimate_skill" },
  { keyword: "踏潮", operatorName: "汤汤", kind: "battle_skill" },
  { keyword: "河水", operatorName: "汤汤", kind: "combo_skill" },
  { keyword: "涡流", operatorName: "汤汤", kind: "combo_skill" },
  { keyword: "大当家", operatorName: "汤汤", kind: "ultimate_skill" },
  { keyword: "惊霆", operatorName: "庄方宜", kind: "battle_skill" },
  { keyword: "万钧", operatorName: "庄方宜", kind: "ultimate_skill" },
  { keyword: "闪链", operatorName: "佩丽卡", kind: "combo_skill" },
  { keyword: "鸣雷", operatorName: "弧光", kind: "combo_skill" },
  { keyword: "轰雷", operatorName: "弧光", kind: "ultimate_skill" },
  { keyword: "焚灭", operatorName: "莱万汀", kind: "battle_skill" },
  { keyword: "沸腾", operatorName: "莱万汀", kind: "combo_skill" },
  { keyword: "黄昏", operatorName: "莱万汀", kind: "ultimate_skill" },
  { keyword: "衔火", operatorName: "卡缪", kind: "battle_skill" },
  { keyword: "追猎", operatorName: "卡缪", kind: "battle_skill" },
  { keyword: "猩红", operatorName: "卡缪", kind: "ultimate_skill" },
  { keyword: "冰冰弹", operatorName: "伊冯", kind: "battle_skill" },
  { keyword: "冷冻射手", operatorName: "伊冯", kind: "ultimate_skill" },
  { keyword: "风矢", operatorName: "提弗洛斯", kind: "battle_skill" },
  { keyword: "野棘", operatorName: "提弗洛斯", kind: "combo_skill" },
  { keyword: "冰山", operatorName: "提弗洛斯", kind: "ultimate_skill" },
  { keyword: "开关闪耀", operatorName: "梨诺", kind: "liino_toggle" },
  { keyword: "闪耀焦点", operatorName: "梨诺", kind: "battle_skill" },
  { keyword: "区域肃清", operatorName: "米米诺", kind: "stance_cancel" },
  { keyword: "构成序列", operatorName: "管理员", kind: "battle_skill" },
  { keyword: "锁闭序列", operatorName: "管理员", kind: "combo_skill" },
  { keyword: "轰击序列", operatorName: "管理员", kind: "ultimate_skill" },
];

const ALL_OPERATOR_NAMES = Object.keys(COMBAT_CATALOG.operators).sort(
  (a, b) => b.length - a.length
);

const CATALOG_SKILL_RULES: SkillKeywordRule[] = (() => {
  const rules: SkillKeywordRule[] = [...EXPLICIT_SKILL_KEYWORDS];
  for (const opName of ALL_OPERATOR_NAMES) {
    const op = COMBAT_CATALOG.operators[opName];
    if (!op) continue;
    if (op.skills.battle.name.length >= 2) {
      rules.push({
        keyword: op.skills.battle.name,
        operatorName: opName,
        kind: "battle_skill",
      });
    }
    if (op.skills.combo.name.length >= 2) {
      rules.push({
        keyword: op.skills.combo.name,
        operatorName: opName,
        kind: "combo_skill",
      });
    }
    if (op.skills.ultimate.name.length >= 2) {
      rules.push({
        keyword: op.skills.ultimate.name,
        operatorName: opName,
        kind: "ultimate_skill",
      });
    }
  }
  return rules.sort((a, b) => b.keyword.length - a.keyword.length);
})();

export function formatStepShortToken(step: RotationStepSpec): string {
  if (step.kind === "wait_sp") {
    return `走位${(step.waitSeconds ?? 1.5).toFixed(1)}s`;
  }
  if (step.operatorName === "祀" && step.kind === "stance_cancel") {
    return "祀收笔";
  }
  if (step.operatorName === "米米诺" && step.kind === "stance_cancel") {
    return "米米诺肃清";
  }
  return `${step.operatorName}${ACTION_SHORT_TEXT[step.kind] ?? "战技"}`;
}

export function formatRotationBlueprint(
  steps: readonly RotationStepSpec[],
  squad: readonly OperatorCombatLoadout[],
  mainControlOp: string,
  startMode: StartMode
): string {
  const normalized = normalizeCustomTimelineMeta(steps, startMode);
  const squadNames = squad.map((s) => s.operatorName).filter(Boolean);
  const header = `# efkit 排轴 | 编队: ${squadNames.join(" / ")} | 主控: ${mainControlOp} | ${
    startMode === "hot" ? "热启动" : "冷启动"
  }`;

  const groups: Array<{ label: string; tokens: string[] }> = [];
  for (const item of normalized) {
    const token = formatStepShortToken(item.spec);
    const last = groups[groups.length - 1];
    if (last && last.label === item.roundLabel) {
      last.tokens.push(token);
    } else {
      groups.push({ label: item.roundLabel, tokens: [token] });
    }
  }

  const lines = groups.map((g) => `${g.label}: ${g.tokens.join(" > ")}`);
  return [header, ...lines].join("\n");
}

function resolveActionSuffix(raw: string): TimelineActionKind | null {
  const s = raw.trim();
  if (!s) return null;
  if (/^(二段终结技|二段终结|二段大招|二段大|二段|P2|p2)$/i.test(s)) {
    return "ultimate_p2";
  }
  if (/^(终结技|终结|大招|开大|大|ult|ULT|R|U)$/.test(s)) {
    return "ultimate_skill";
  }
  if (/^(连携技|连携|连|combo|Q|C)$/i.test(s)) {
    return "combo_skill";
  }
  if (/^(开关战技|开关|穿插开关)$/.test(s)) {
    return "liino_toggle";
  }
  if (/^(收笔结算|收笔引爆|笔意引爆|笔意结算|收笔|姿态中止|收尾|中止|切姿态|肃清|区域肃清)$/.test(s)) {
    return "stance_cancel";
  }
  if (/^(拾取|捡武器|捡蜜饼|捡包|捡)$/.test(s)) {
    return "field_pickup";
  }
  if (/^(下落攻击|下落|跳劈|爆浪)$/.test(s)) {
    return "plunging_attack";
  }
  if (/^(战技|技能|战|起墨|skill|E)$/i.test(s)) {
    return "battle_skill";
  }
  if (/^(普攻连段\+重击|驻场重击|普攻连段|重击|普攻|平A|平a|重|A)$/.test(s)) {
    return "attack_chain";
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
  // 1-char shorthand: prioritize current squad first, then unique catalog match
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

function parseSingleToken(
  rawToken: string,
  squadNames: readonly string[],
  defaultControlOp: string
): Array<Omit<RotationStepSpec, "id">> | null {
  let tok = rawToken
    .trim()
    .replace(/^(?:#?\d+[.)、:：]\s*)/, "")
    .replace(/[（(][^）)]*[）)]$/g, (m) =>
      /\d+(?:\.\d+)?\s*(?:s|秒)/i.test(m) ? m : ""
    )
    .trim();
  if (!tok) return [];

  // Repetition suffix: *2, x2, ×2
  let repeat = 1;
  const repMatch = /^(.*?)\s*(?:[*xX×])\s*(\d+)$/.exec(tok);
  if (repMatch && repMatch[1].trim().length > 0) {
    tok = repMatch[1].trim();
    repeat = Math.max(1, Math.min(8, Number(repMatch[2]) || 1));
  }

  // Wait / reposition token: 走位2s, 等笔意3.6s, 等1.5秒, wait 2s, 走位
  const waitMatch =
    /^(?:等笔意到期|等笔意结算|等笔意|走位回技|走位|等待|等|发呆|空等|wait)\s*[（(]?\s*(\d+(?:\.\d+)?)?\s*(?:s|sec|秒)?\s*[）)]?$/i.exec(
      tok
    );
  if (waitMatch) {
    const sec = waitMatch[1]
      ? Math.max(0.4, Math.min(12, Number(waitMatch[1]) || 1.5))
      : 1.5;
    return Array.from({ length: repeat }, () => ({
      operatorName: defaultControlOp,
      kind: "wait_sp" as const,
      waitSeconds: Math.round(sec * 10) / 10,
    }));
  }

  // Standalone main-control actions: 重击, 下落
  const bareKind = resolveActionSuffix(tok);
  if (bareKind === "attack_chain" || bareKind === "plunging_attack") {
    return Array.from({ length: repeat }, () => ({
      operatorName: defaultControlOp,
      kind: bareKind,
    }));
  }

  // Operator prefix + action suffix (e.g. "祀战技", "别连", "42大", "诀 二段")
  const opPref = matchOperatorPrefix(tok, squadNames);
  if (opPref) {
    const cleanedRest = opPref.rest.replace(/^[-_:：\s]+/, "");
    const suffixKind = resolveActionSuffix(cleanedRest);
    if (suffixKind) {
      const normalizedKind: TimelineActionKind =
        suffixKind === "liino_toggle" && opPref.operatorName !== "梨诺"
          ? "battle_skill"
          : suffixKind;
      return Array.from({ length: repeat }, () => ({
        operatorName: opPref.operatorName,
        kind: normalizedKind,
      }));
    }
    for (const rule of CATALOG_SKILL_RULES) {
      if (
        rule.operatorName === opPref.operatorName &&
        cleanedRest.includes(rule.keyword)
      ) {
        return Array.from({ length: repeat }, () => ({
          operatorName: opPref.operatorName,
          kind: rule.kind,
        }));
      }
    }
  }

  // Skill keyword without operator name (e.g. "噬冬", "墨龙", "河山", "起墨", "破晦诀明")
  for (const rule of CATALOG_SKILL_RULES) {
    if (tok === rule.keyword || tok.includes(rule.keyword)) {
      return Array.from({ length: repeat }, () => ({
        operatorName: rule.operatorName,
        kind: rule.kind,
      }));
    }
  }

  return null;
}

export function parseRotationText(
  rawText: string,
  squad: readonly OperatorCombatLoadout[],
  preferredMainControlOp?: string
): ParsedRotationResult {
  const trimmed = rawText.trim();
  const squadNames = squad.map((s) => s.operatorName).filter(Boolean);
  let mainCtrl = resolveMainControlOp(squad, preferredMainControlOp);

  if (!trimmed) {
    return {
      steps: [],
      mentionedOperators: [],
      missingFromSquad: [],
      unparsedTokens: [],
    };
  }

  // 1. Direct JSON array support
  if (trimmed.startsWith("[") || trimmed.startsWith("{")) {
    try {
      const parsed = JSON.parse(trimmed) as unknown;
      const arr = Array.isArray(parsed)
        ? parsed
        : parsed &&
            typeof parsed === "object" &&
            Array.isArray((parsed as { timeline?: unknown[] }).timeline)
          ? (parsed as { timeline: unknown[] }).timeline
          : null;
      if (arr) {
        const steps: RotationStepSpec[] = [];
        const mentioned = new Set<string>();
        arr.forEach((item, idx) => {
          if (!item || typeof item !== "object") return;
          const rec = item as Partial<RotationStepSpec>;
          if (
            typeof rec.operatorName === "string" &&
            COMBAT_CATALOG.operators[rec.operatorName] &&
            typeof rec.kind === "string"
          ) {
            mentioned.add(rec.operatorName);
            steps.push({
              id: `imp-${Date.now()}-${idx + 1}`,
              operatorName: rec.operatorName,
              kind: rec.kind as TimelineActionKind,
              ...(typeof rec.waitSeconds === "number"
                ? { waitSeconds: rec.waitSeconds }
                : {}),
              ...(rec.phase ? { phase: rec.phase } : {}),
              ...(rec.roundKey ? { roundKey: rec.roundKey } : {}),
              ...(rec.roundLabel ? { roundLabel: rec.roundLabel } : {}),
            });
          }
        });
        const mentionedOperators = [...mentioned];
        return {
          steps,
          mentionedOperators,
          missingFromSquad: mentionedOperators.filter(
            (n) => !squadNames.includes(n)
          ),
          unparsedTokens: [],
        };
      }
    } catch {
      // Fall through to text shorthand parser
    }
  }

  // 2. Shorthand / Blueprint line-by-line parser
  const steps: RotationStepSpec[] = [];
  const unparsedTokens: string[] = [];
  const mentioned = new Set<string>();
  let detectedMainControl: string | undefined;
  let detectedStartMode: StartMode | undefined;
  let seq = 0;

  let explicitRoundKey: string | undefined;
  let explicitRoundLabel: string | undefined;
  let explicitPhase: RotationPhase | undefined;

  const lines = trimmed.split(/\r?\n/);
  for (const rawLine of lines) {
    const line = rawLine.trim();
    if (!line) continue;

    // Header comment metadata (# efkit 排轴 | 编队: ... | 主控: ... | 冷启动)
    if (line.startsWith("#") || line.startsWith("//") || line.startsWith("[efkit")) {
      const ctrlMatch = /主控\s*[:：]\s*([^\s|,，/]+)/.exec(line);
      if (ctrlMatch && COMBAT_CATALOG.operators[ctrlMatch[1]]) {
        detectedMainControl = ctrlMatch[1];
        mainCtrl = ctrlMatch[1];
      }
      if (line.includes("热启动")) detectedStartMode = "hot";
      else if (line.includes("冷启动")) detectedStartMode = "cold";

      const squadMatch = /编队\s*[:：]\s*([^|#]+)/.exec(line);
      if (squadMatch) {
        squadMatch[1]
          .split(/[/、,，+\s]+/)
          .map((x) => x.trim())
          .filter((x) => Boolean(COMBAT_CATALOG.operators[x]))
          .forEach((op) => mentioned.add(op));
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
    const genericChargeHeader = /^(?:充能轴|充能阶段|蓄能轴)\s*[:：|-]\s*(.*)$/.exec(
      line
    );
    const burstHeader =
      /^(?:爆发轴|爆发阶段|爆发期|爆发|Burst)\s*[:：|-]\s*(.*)$/i.exec(line);

    if (chargeHeader) {
      const rNum = Number(
        chargeHeader[1] ||
          chargeHeader[2] ||
          chargeHeader[3] ||
          chargeHeader[4] ||
          1
      );
      explicitRoundKey = `charge-${Math.max(1, rNum)}`;
      explicitRoundLabel = `充能第 ${Math.max(1, rNum)} 轮`;
      explicitPhase = "charge";
      body = chargeHeader[5] ?? "";
    } else if (chineseRoundHeader) {
      const mapCn: Record<string, number> = { 一: 1, 二: 2, 三: 3, 四: 4 };
      const rNum =
        mapCn[chineseRoundHeader[1] || chineseRoundHeader[2] || "一"] ?? 1;
      explicitRoundKey = `charge-${rNum}`;
      explicitRoundLabel = `充能第 ${rNum} 轮`;
      explicitPhase = "charge";
      body = chineseRoundHeader[3] ?? "";
    } else if (genericChargeHeader) {
      explicitRoundKey = "charge-1";
      explicitRoundLabel = "充能第 1 轮";
      explicitPhase = "charge";
      body = genericChargeHeader[1] ?? "";
    } else if (burstHeader) {
      explicitRoundKey = "burst";
      explicitRoundLabel = "爆发轴";
      explicitPhase = "burst";
      body = burstHeader[1] ?? "";
    }

    if (!body.trim()) continue;

    // Split step tokens by arrows, commas, pipes, slashes, or whitespace
    const rawTokens = body
      .replace(/->|=>|→|➡|›|»/g, "|")
      .split(/[|,，;；/、>]+|\s{1,}/)
      .map((t) => t.trim())
      .filter(Boolean);

    // Re-join split "operator + space + action" pairs like ["祀", "战技"]
    const mergedTokens: string[] = [];
    for (let i = 0; i < rawTokens.length; i++) {
      const cur = rawTokens[i];
      const next = rawTokens[i + 1];
      const curOp =
        COMBAT_CATALOG.operators[cur] ? cur : OPERATOR_ALIASES[cur];
      if (curOp && next && resolveActionSuffix(next) !== null) {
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
      for (const item of parsedList) {
        mentioned.add(item.operatorName);
        steps.push({
          id: `imp-${Date.now()}-${++seq}`,
          operatorName: item.operatorName,
          kind: item.kind,
          ...(item.waitSeconds != null ? { waitSeconds: item.waitSeconds } : {}),
          ...(explicitPhase ? { phase: explicitPhase } : {}),
          ...(explicitRoundKey ? { roundKey: explicitRoundKey } : {}),
          ...(explicitRoundLabel ? { roundLabel: explicitRoundLabel } : {}),
        });
      }
    }
  }

  const mentionedOperators = [...mentioned];
  const missingFromSquad = mentionedOperators.filter(
    (nm) => !squadNames.includes(nm)
  );

  return {
    steps,
    mentionedOperators,
    missingFromSquad,
    detectedMainControl,
    detectedStartMode,
    unparsedTokens,
  };
}

/**
 * Generates a realistic flawed external rotation for the user's current squad
 * so users can immediately test-drive solver problem detection and side-by-side comparison.
 */
export function buildSampleFlawedRotationText(
  squad: readonly OperatorCombatLoadout[],
  mainControlOp: string
): { title: string; text: string } {
  const names = squad.map((s) => s.operatorName).filter(Boolean);
  const has = (nm: string) => names.includes(nm);

  if (has("祀") && has("别礼") && has("汤汤") && has("诀")) {
    return {
      title: "社区常见错轴：不满冰强开噬冬 + 卡技力连按战技 + 主C先大丢拐",
      text: [
        "# 外部排轴示例（含多处实战卡手与乘区错位）",
        "充能第 1 轮: 祀战技 > 汤汤战技 > 别礼连携 > 祀连携 > 汤汤战技 > 诀战技 > 祀重击*3",
        "爆发轴: 别礼终结 > 祀终结 > 诀终结 > 祀下落 > 汤汤终结 > 诀二段",
      ].join("\n"),
    };
  }

  if (has("庄方宜") && has("佩丽卡")) {
    const sup = has("弧光") ? "弧光" : names[2] ?? "庄方宜";
    const fourth = names[3] ?? mainControlOp;
    return {
      title: "社区常见错轴：辅助抢吃导电 + 无导电空放惊霆诀 + 不满9剑提前开大",
      text: [
        "# 外部电队错轴示例",
        `充能第 1 轮: 佩丽卡战技 > 庄方宜重击 > 佩丽卡连携 > ${sup}战技 > 庄方宜战技 > 庄方宜战技 > 庄方宜战技 > 庄方宜重击*3`,
        `爆发轴: 庄方宜终结 > ${fourth}终结 > 庄方宜战技 > 庄方宜战技`,
      ].join("\n"),
    };
  }

  if (has("莱万汀")) {
    const sub1 = names.find((n) => n !== "莱万汀") ?? "莱万汀";
    const sub2 = names.find((n) => n !== "莱万汀" && n !== sub1) ?? sub1;
    return {
      title: "社区常见错轴：连按高耗战技卡技力 + 未满能/未叠满熔火抢开黄昏",
      text: [
        "# 外部火队错轴示例",
        `充能第 1 轮: ${sub1}战技 > 莱万汀战技 > ${sub2}战技 > 莱万汀连携 > 莱万汀重击*3`,
        `爆发轴: 莱万汀终结 > ${sub1}终结 > 莱万汀战技 > 莱万汀重击*2`,
      ].join("\n"),
    };
  }

  const carry = resolvePrimaryCarryLoadout(squad).operatorName;
  const sup1 = names.find((n) => n !== carry) ?? carry;
  const sup2 = names.find((n) => n !== carry && n !== sup1) ?? sup1;
  return {
    title: "常见错轴示例：无前置强开连携 + 连放战技卡技力 + 主C裸开终结技",
    text: [
      `充能第 1 轮: ${carry}连携 > ${sup1}战技 > ${sup2}战技 > ${carry}战技 > ${mainControlOp}重击*3`,
      `爆发轴: ${carry}终结 > ${sup1}终结 > ${sup2}终结 > ${carry}战技`,
    ].join("\n"),
  };
}
