import {
  OPERATOR_ID,
  OPERATOR_META,
  resolveOperatorId,
  type OperatorId,
} from "#lib/domains/operators/operators.gen";
import { clampInt } from "#lib/utils/math";
import type {
  HoldKind,
  InstructionActionKind,
  ProgramInstruction,
  ScenarioMode,
  SectionKind,
} from "../api.gen";
import { sanitizeProgram } from "../state";
import {
  CUE_SUFFIXES,
  getCatalogSkillRules,
  matchOperatorPrefix,
  resolveActionSuffix,
  resolveHoldKeyword,
  resolveOperatorIdToken,
  shieldMultiPartSkillKeywords,
  unshieldToken,
} from "./keywords";

interface SquadMemberLike {
  readonly operatorId: OperatorId;
}

export interface ParsedProgramResult {
  program: ProgramInstruction[];
  mentionedOperators: OperatorId[];
  missingFromSquad: OperatorId[];
  detectedSquad?: OperatorId[];
  detectedMainControl?: OperatorId;
  detectedScenario?: ScenarioMode;
  unparsedTokens: string[];
}

interface ParsedAtom {
  operatorId: OperatorId;
  action: InstructionActionKind | "ignore_normal";
  formId?: string;
  holdKind?: HoldKind;
  holdMs?: number;
}

function parseCueSuffix(suffix: string): Pick<ProgramInstruction, "cue" | "cueValue"> | null {
  const stacks = /^(附着|破防)(\d+)层$/.exec(suffix);
  if (stacks && Number(stacks[2]) <= 255) {
    return {
      cue: stacks[1] === "附着" ? "at_inflict_stacks" : "at_break_stacks",
      cueValue: Number(stacks[2]),
    };
  }
  const cue = (Object.keys(CUE_SUFFIXES) as (keyof typeof CUE_SUFFIXES)[])
    .find((key) => CUE_SUFFIXES[key] === suffix);
  return cue ? { cue, cueValue: 0 } : null;
}

function parseSingleToken(
  rawToken: string,
  squadIds: readonly OperatorId[],
  defaultControlId: OperatorId,
): ParsedAtom[] | null {
  let tok = rawToken
    .trim()
    .replace(/^(?:#?\d+[.)、:：]\s*)/, "")
    .replace(/[（(][^）)]*[）)]$/g, (m) =>
      /\d+(?:\.\d+)?\s*(?:s|秒)/i.test(m) ? m : "",
    )
    .trim();
  if (!tok) return [];

  let repeat = 1;
  const repMatch = /^(.*?)\s*(?:[*xX×])\s*(\d+)$/.exec(tok);
  if (repMatch && repMatch[1].trim().length > 0) {
    tok = repMatch[1].trim();
    repeat = clampInt(repMatch[2], 1, 8, 1);
  }

  const hold = resolveHoldKeyword(tok);
  if (hold) {
    return [
      {
        operatorId: defaultControlId,
        action: "hold",
        holdKind: hold.holdKind,
        holdMs: hold.holdMs,
      },
    ];
  }

  const bare = resolveActionSuffix(tok);
  if (bare?.action === "ignore_normal") return [];
  if (bare?.action === "plunge") {
    return Array.from({ length: repeat }, () => ({
      operatorId: defaultControlId,
      action: "plunge" as const,
    }));
  }

  const rules = getCatalogSkillRules();
  const opPref = matchOperatorPrefix(tok, squadIds);
  if (opPref) {
    const cleanedRest = opPref.rest.replace(/^[-_:：\s]+/, "");
    const suffix = resolveActionSuffix(cleanedRest);
    if (suffix) {
      if (suffix.action === "ignore_normal") return [];
      return Array.from({ length: repeat }, () => ({
        operatorId: opPref.operatorId,
        action: suffix.action as InstructionActionKind,
        formId: suffix.formId,
      }));
    }
    for (const rule of rules) {
      if (
        rule.operatorId === opPref.operatorId &&
        cleanedRest.includes(rule.keyword)
      ) {
        return Array.from({ length: repeat }, () => ({
          operatorId: opPref.operatorId,
          action: rule.action,
          formId: rule.formId,
        }));
      }
    }
  }

  for (const rule of rules) {
    if (tok === rule.keyword || tok.includes(rule.keyword)) {
      return Array.from({ length: repeat }, () => ({
        operatorId: rule.operatorId,
        action: rule.action,
        formId: rule.formId,
      }));
    }
  }

  return null;
}

function tryParseJsonProgram(
  trimmed: string,
  squad: readonly SquadMemberLike[],
  squadIds: readonly OperatorId[],
): ParsedProgramResult | null {
  if (!trimmed.startsWith("[") && !trimmed.startsWith("{")) return null;
  let parsed: unknown;
  try {
    parsed = JSON.parse(trimmed);
  } catch {
    return null;
  }
  const data = parsed && typeof parsed === "object" && !Array.isArray(parsed)
    ? parsed as Record<string, unknown>
    : null;
  const detectedSquad = Array.isArray(data?.squad)
    ? data.squad.map((id) => typeof id === "string" ? resolveOperatorId(id) : null)
        .filter((id) => id != null)
    : undefined;
  const program = sanitizeProgram(
    data ? data.program : parsed,
    detectedSquad?.map((operatorId) => ({ operatorId })) ?? squad,
  );
  if (!program) return null;
  const mentioned = new Set(detectedSquad);
  for (const inst of program) {
    const id = resolveOperatorId(inst.operatorId);
    if (id) mentioned.add(id);
  }
  const scenario = data?.scenario;
  const mentionedOperators = [...mentioned];
  return {
    program,
    mentionedOperators,
    detectedSquad,
    detectedScenario: scenario === "hot_burst" || scenario === "sustained" || scenario === "timed"
      ? scenario : undefined,
    detectedMainControl: typeof data?.mainControlOperatorId === "string"
      ? resolveOperatorId(data.mainControlOperatorId) ?? undefined : undefined,
    missingFromSquad: mentionedOperators.filter((id) => !squadIds.includes(id)),
    unparsedTokens: [],
  };
}

export function parseRotationText(
  rawText: string,
  squad: readonly SquadMemberLike[],
  preferredMainControlId?: OperatorId,
): ParsedProgramResult {
  const trimmed = rawText.trim();
  const squadIds = squad.map((s) => s.operatorId);
  let mainCtrlId: OperatorId =
    preferredMainControlId && squadIds.includes(preferredMainControlId)
      ? preferredMainControlId
      : (squadIds[0] ?? OPERATOR_ID.endministrator);

  if (!trimmed) {
    return {
      program: [],
      mentionedOperators: [],
      missingFromSquad: [],
      unparsedTokens: [],
    };
  }

  const jsonResult = tryParseJsonProgram(trimmed, squad, squadIds);
  if (jsonResult) return jsonResult;

  const program: ProgramInstruction[] = [];
  const unparsedTokens: string[] = [];
  const mentioned = new Set<OperatorId>();
  let detectedMainControl: OperatorId | undefined;
  let detectedScenario: ScenarioMode | undefined;
  let currentSection: SectionKind | undefined;
  let currentRound = 1;

  const rules = getCatalogSkillRules();
  for (const rawLine of trimmed.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line) continue;

    if (line.startsWith("#") || line.startsWith("//") || line.startsWith("[efkit")) {
      const ctrlMatch = /主控\s*[:：]\s*([^\s|,，/]+)/.exec(line);
      const ctrlId = ctrlMatch ? resolveOperatorIdToken(ctrlMatch[1]) : null;
      if (ctrlId) {
        detectedMainControl = ctrlId;
        mainCtrlId = ctrlId;
      }
      if (line.includes("热启动") || line.includes("满能爆发")) {
        detectedScenario = "hot_burst";
      } else if (line.includes("限时挑战")) {
        detectedScenario = "timed";
      } else if (line.includes("冷启动") || line.includes("常态循环")) {
        detectedScenario = "sustained";
      }
      const squadMatch = /编队\s*[:：]\s*([^|#]+)/.exec(line);
      if (squadMatch) {
        for (const chunk of squadMatch[1].split(/[/、,，+\s]+/)) {
          const id = resolveOperatorIdToken(chunk.trim());
          if (id) mentioned.add(id);
        }
      }
      continue;
    }

    let body = line;
    const tailHeader = /^充能第\s*(\d+)\s*轮微调\s*[:：|-]\s*(.*)$/.exec(line);
    const chargeHeader =
      /^(?:充能轴?\s*第?\s*(\d+)\s*轮?|第\s*(\d+)\s*轮|轮次\s*(\d+)|R(\d+))\s*[:：|-]\s*(.*)$/i.exec(line);
    const cnRoundHeader =
      /^(?:充能轴?\s*第?\s*([一二三四])\s*轮|第\s*([一二三四])\s*轮)\s*[:：|-]\s*(.*)$/.exec(line);
    const openerHeader = /^(?:起手铺垫|起手)\s*[:：|-]\s*(.*)$/.exec(line);
    const genericChargeHeader = /^(?:充能(?:轴|阶段|循环)?|蓄能轴)\s*[:：|-]\s*(.*)$/.exec(line);
    const burstHeader = /^(?:爆发轴|爆发收尾|爆发阶段|爆发期|爆发|Burst)\s*[:：|-]\s*(.*)$/i.exec(line);

    if (tailHeader) {
      currentSection = "charge_tail";
      currentRound = Math.max(1, Number(tailHeader[1]));
      body = tailHeader[2];
    } else if (chargeHeader) {
      const rNum = Number(chargeHeader[1] || chargeHeader[2] || chargeHeader[3] || chargeHeader[4] || 1);
      currentSection = "charge_loop";
      currentRound = Math.max(1, rNum);
      body = chargeHeader[5] ?? "";
    } else if (cnRoundHeader) {
      const mapCn: Record<string, number> = { 一: 1, 二: 2, 三: 3, 四: 4 };
      currentSection = "charge_loop";
      currentRound = mapCn[cnRoundHeader[1] || cnRoundHeader[2] || "一"] ?? 1;
      body = cnRoundHeader[3] ?? "";
    } else if (openerHeader) {
      currentSection = "opener";
      currentRound = 0;
      body = openerHeader[1] ?? "";
    } else if (genericChargeHeader) {
      currentSection = "charge_loop";
      currentRound = 1;
      body = genericChargeHeader[1] ?? "";
    } else if (burstHeader) {
      currentSection = "burst_payoff";
      currentRound = 0;
      body = burstHeader[1] ?? "";
    }

    if (!body.trim()) continue;

    const rawTokens = shieldMultiPartSkillKeywords(
      body.replace(/->|=>|→|➡|›|»/g, "|"),
    )
      .split(/[|,，;；/、>]+|\s{1,}/)
      .map((t) => unshieldToken(t).trim())
      .filter(Boolean);

    const mergedTokens: string[] = [];
    for (let i = 0; i < rawTokens.length; i += 1) {
      const cur = rawTokens[i];
      const next = rawTokens[i + 1];
      const curOpId = resolveOperatorIdToken(cur);
      const nextMatchesCurOpSkill =
        Boolean(curOpId && next) &&
        (resolveActionSuffix(next.split("@")[0]) !== null ||
          rules.some(
            (r) =>
              r.operatorId === curOpId &&
              (next === r.keyword || next.includes(r.keyword)),
          ));
      if (curOpId && next && nextMatchesCurOpSkill) {
        mergedTokens.push(`${OPERATOR_META[curOpId].name}${next}`);
        i += 1;
      } else {
        mergedTokens.push(cur);
      }
    }

    for (const tok of mergedTokens) {
      const at = tok.indexOf("@");
      const condition = at < 0 ? null : parseCueSuffix(tok.slice(at + 1));
      const parsedList = parseSingleToken(at < 0 ? tok : tok.slice(0, at), squadIds, mainCtrlId);
      if (!parsedList || (at >= 0 && !condition)) {
        unparsedTokens.push(tok);
        continue;
      }
      for (const atom of parsedList) {
        if (atom.action === "ignore_normal") continue;
        mentioned.add(atom.operatorId);
        const slotIdx = Math.max(
          0,
          squad.findIndex((s) => s.operatorId === atom.operatorId),
        );
        const section = currentSection ??
          (atom.action === "ultimate" || atom.action === "ultimate_p2" ? "burst_payoff" : "charge_loop");
        program.push({
          slot: slotIdx,
          operatorId: atom.operatorId,
          action: atom.action,
          formId: atom.formId,
          cue: condition?.cue ?? (atom.action === "hold" ? "immediate" : "on_ready"),
          cueValue: condition?.cueValue ?? 0,
          holdKind: atom.holdKind,
          holdMs: atom.holdMs,
          section,
          loopRound: section === "charge_loop" || section === "charge_tail" ? currentRound : 0,
        });
      }
    }
  }

  const mentionedOperators = [...mentioned];
  return {
    program,
    mentionedOperators,
    missingFromSquad: mentionedOperators.filter((id) => !squadIds.includes(id)),
    detectedMainControl,
    detectedScenario,
    unparsedTokens,
  };
}
