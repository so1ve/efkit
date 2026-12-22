import {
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
  SlotLoadoutInput,
} from "../api.gen";
import { getCombatOperator } from "../catalog";
import {
  getCatalogSkillRules,
  matchOperatorPrefix,
  resolveActionSuffix,
  resolveHoldKeyword,
  resolveOperatorNameToken,
  shieldMultiPartSkillKeywords,
  unshieldToken,
} from "./keywords";

type SquadMemberLike = Pick<SlotLoadoutInput, "operatorId" | "operatorName">;

export interface ParsedProgramResult {
  program: ProgramInstruction[];
  mentionedOperators: string[];
  missingFromSquad: string[];
  detectedMainControl?: string;
  detectedScenario?: ScenarioMode;
  unparsedTokens: string[];
}

interface ParsedAtom {
  operatorName: string;
  action: InstructionActionKind | "ignore_normal";
  formId?: string;
  holdKind?: HoldKind;
  holdMs?: number;
}

const VALID_ACTIONS = new Set<string>([
  "battle",
  "combo",
  "ultimate",
  "ultimate_p2",
  "plunge",
  "pickup",
  "hold",
]);

function parseSingleToken(
  rawToken: string,
  squadNames: readonly string[],
  defaultControlOp: string,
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
        operatorName: defaultControlOp,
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
      operatorName: defaultControlOp,
      action: "plunge" as const,
    }));
  }

  const rules = getCatalogSkillRules();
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
    for (const rule of rules) {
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

  for (const rule of rules) {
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

function tryParseJsonProgram(
  trimmed: string,
  squad: readonly SquadMemberLike[],
  squadNames: readonly string[],
): ParsedProgramResult | null {
  if (!trimmed.startsWith("[") && !trimmed.startsWith("{")) return null;
  try {
    const parsed = JSON.parse(trimmed) as unknown;
    const arr = Array.isArray(parsed)
      ? parsed
      : parsed &&
          typeof parsed === "object" &&
          Array.isArray((parsed as { program?: unknown[] }).program)
        ? (parsed as { program: unknown[] }).program
        : null;
    if (!arr) return null;

    const program: ProgramInstruction[] = [];
    const mentioned = new Set<string>();
    for (const item of arr) {
      if (!item || typeof item !== "object") continue;
      const rec = item as Partial<ProgramInstruction>;
      const resolvedId = resolveOperatorId(rec.operatorId || rec.operatorName);
      if (!resolvedId || typeof rec.action !== "string" || !VALID_ACTIONS.has(rec.action)) {
        continue;
      }
      const opName = OPERATOR_META[resolvedId].name;
      mentioned.add(opName);
      const slotIdx = Math.max(
        0,
        squad.findIndex(
          (s) => s.operatorId === resolvedId || s.operatorName === opName,
        ),
      );
      const cleanFormId =
        typeof rec.formId === "string" && rec.formId.trim()
          ? rec.formId.trim()
          : undefined;
      program.push({
        slot: slotIdx,
        operatorId: resolvedId,
        operatorName: opName,
        action: rec.action as InstructionActionKind,
        formId: cleanFormId,
        cue: rec.cue ?? "on_ready",
        cueValue: rec.cueValue ?? 0,
        holdKind: rec.holdKind,
        holdMs: rec.holdMs,
        section: rec.section ?? "charge_loop",
        loopRound: rec.loopRound ?? 0,
      });
    }
    const mentionedOperators = [...mentioned];
    return {
      program,
      mentionedOperators,
      missingFromSquad: mentionedOperators.filter((n) => !squadNames.includes(n)),
      unparsedTokens: [],
    };
  } catch {
    return null;
  }
}

export function parseRotationText(
  rawText: string,
  squad: readonly SquadMemberLike[],
  preferredMainControlOp?: string,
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

  const jsonResult = tryParseJsonProgram(trimmed, squad, squadNames);
  if (jsonResult) return jsonResult;

  const program: ProgramInstruction[] = [];
  const unparsedTokens: string[] = [];
  const mentioned = new Set<string>();
  let detectedMainControl: string | undefined;
  let detectedScenario: ScenarioMode | undefined;
  let currentSection: SectionKind = "charge_loop";
  let currentRound = 0;

  const rules = getCatalogSkillRules();
  for (const rawLine of trimmed.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line) continue;

    if (line.startsWith("#") || line.startsWith("//") || line.startsWith("[efkit")) {
      const ctrlMatch = /主控\s*[:：]\s*([^\s|,，/]+)/.exec(line);
      const ctrlId = ctrlMatch ? resolveOperatorId(ctrlMatch[1]) : null;
      if (ctrlId) {
        const ctrlName = OPERATOR_META[ctrlId].name;
        detectedMainControl = ctrlName;
        mainCtrl = ctrlName;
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
          const id = resolveOperatorId(chunk.trim());
          if (id) mentioned.add(OPERATOR_META[id].name);
        }
      }
      continue;
    }

    let body = line;
    const chargeHeader =
      /^(?:充能轴?\s*第?\s*(\d+)\s*轮?|第\s*(\d+)\s*轮|轮次\s*(\d+)|R(\d+))\s*[:：|-]\s*(.*)$/i.exec(line);
    const cnRoundHeader =
      /^(?:充能轴?\s*第?\s*([一二三四])\s*轮|第\s*([一二三四])\s*轮)\s*[:：|-]\s*(.*)$/.exec(line);
    const openerHeader = /^(?:起手铺垫|起手)\s*[:：|-]\s*(.*)$/.exec(line);
    const genericChargeHeader = /^(?:充能轴|充能阶段|充能循环|蓄能轴)\s*[:：|-]\s*(.*)$/.exec(line);
    const burstHeader = /^(?:爆发轴|爆发收尾|爆发阶段|爆发期|爆发|Burst)\s*[:：|-]\s*(.*)$/i.exec(line);

    if (chargeHeader) {
      const rNum = Number(chargeHeader[1] || chargeHeader[2] || chargeHeader[3] || chargeHeader[4] || 1);
      currentSection = "charge_loop";
      currentRound = Math.max(0, rNum - 1);
      body = chargeHeader[5] ?? "";
    } else if (cnRoundHeader) {
      const mapCn: Record<string, number> = { 一: 1, 二: 2, 三: 3, 四: 4 };
      currentSection = "charge_loop";
      currentRound = Math.max(0, (mapCn[cnRoundHeader[1] || cnRoundHeader[2] || "一"] ?? 1) - 1);
      body = cnRoundHeader[3] ?? "";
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
      body.replace(/->|=>|→|➡|›|»/g, "|"),
    )
      .split(/[|,，;；/、>]+|\s{1,}/)
      .map((t) => unshieldToken(t).trim())
      .filter(Boolean);

    const mergedTokens: string[] = [];
    for (let i = 0; i < rawTokens.length; i += 1) {
      const cur = rawTokens[i];
      const next = rawTokens[i + 1];
      const curOp = resolveOperatorNameToken(cur);
      const nextMatchesCurOpSkill =
        Boolean(curOp && next) &&
        (resolveActionSuffix(next) !== null ||
          rules.some(
            (r) =>
              r.operatorName === curOp &&
              (next === r.keyword || next.includes(r.keyword)),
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
        const atomId: OperatorId | "" = resolveOperatorId(atom.operatorName) ?? "";
        const canonicalName = atomId
          ? OPERATOR_META[atomId].name
          : (getCombatOperator(atom.operatorName)?.name ?? atom.operatorName);
        const slotIdx = Math.max(
          0,
          squad.findIndex(
            (s) =>
              (atomId && s.operatorId === atomId) ||
              s.operatorName === canonicalName,
          ),
        );
        const inferredSection: SectionKind =
          atom.action === "ultimate" || atom.action === "ultimate_p2"
            ? "burst_payoff"
            : currentSection;
        program.push({
          slot: slotIdx,
          operatorId: atomId,
          operatorName: canonicalName,
          action: atom.action,
          formId: atom.formId,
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
  return {
    program,
    mentionedOperators,
    missingFromSquad: mentionedOperators.filter((nm) => !squadNames.includes(nm)),
    detectedMainControl,
    detectedScenario,
    unparsedTokens,
  };
}
