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
  matchSwitchControllerPrefix,
  PICKUP_OPERATOR_IDS,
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
  warnings: string[];
}

export interface RotationImportPlan {
  canSyncSquad: boolean;
  targetSquad: OperatorId[];
  missingInstructionOperators: OperatorId[];
  reindexedProgram: ProgramInstruction[];
}

export function resolveRotationImportSquad(
  parsed: ParsedProgramResult,
  currentSquad: readonly OperatorId[],
  syncSquad: boolean,
): RotationImportPlan {
  const orderedCandidates =
    parsed.detectedSquad && parsed.detectedSquad.length > 0
      ? parsed.detectedSquad
      : parsed.mentionedOperators;
  const canSyncSquad =
    (parsed.missingFromSquad.length > 0 ||
      Boolean(parsed.detectedSquad?.some((id, i) => id !== currentSquad[i]))) &&
    orderedCandidates.length >= 1 &&
    orderedCandidates.length <= 4;

  const targetSquad =
    canSyncSquad && syncSquad
      ? [...new Set([...orderedCandidates, ...currentSquad])].slice(0, 4)
      : [...currentSquad];

  const missingSet = new Set<OperatorId>();
  const reindexedProgram: ProgramInstruction[] = [];
  for (const inst of parsed.program) {
    const opId = resolveOperatorId(inst.operatorId);
    const idx = opId ? targetSquad.indexOf(opId) : -1;
    if (!opId || idx < 0) {
      if (opId) missingSet.add(opId);
      continue;
    }
    reindexedProgram.push({ ...inst, slot: idx, operatorId: opId });
  }

  return {
    canSyncSquad,
    targetSquad,
    missingInstructionOperators: [...missingSet],
    reindexedProgram,
  };
}

export function resolveImportedPinnedMainControl(opts: {
  prevPinnedMainControl: OperatorId | null;
  prevSquad: readonly OperatorId[];
  nextSquad: readonly OperatorId[];
  prevScenario: ScenarioMode;
  nextScenario: ScenarioMode;
  activeMainControlId: OperatorId;
  detectedMainControl?: OperatorId;
}): OperatorId | null {
  const {
    prevPinnedMainControl,
    prevSquad,
    nextSquad,
    prevScenario,
    nextScenario,
    activeMainControlId,
    detectedMainControl,
  } = opts;
  const detectedId = detectedMainControl ?? null;
  const squadUnchanged =
    nextSquad.length === prevSquad.length &&
    nextSquad.every((id, idx) => id === prevSquad[idx]);
  if (
    prevPinnedMainControl === null &&
    squadUnchanged &&
    nextScenario === prevScenario &&
    (detectedId === null || detectedId === activeMainControlId)
  ) {
    return null;
  }
  if (detectedId && nextSquad.includes(detectedId)) {
    return detectedId;
  }
  if (prevPinnedMainControl && nextSquad.includes(prevPinnedMainControl)) {
    return prevPinnedMainControl;
  }
  return null;
}

interface ParsedAtom {
  operatorId: OperatorId;
  action: InstructionActionKind | "ignore_normal";
  formId?: string;
  holdKind?: HoldKind;
  holdMs?: number;
}

function parseCueSuffix(suffix: string): Pick<ProgramInstruction, "cue" | "cueValue"> | null {
  if (suffix === "二段解锁" || suffix === "after_p2_open") return { cue: "on_ready", cueValue: 0 };
  const stacks = /^(附着|破防)(\d+)层$/.exec(suffix);
  if (stacks && Number(stacks[2]) <= 255) {
    return {
      cue: stacks[1] === "附着" ? "at_inflict_stacks" : "at_break_stacks",
      cueValue: Number(stacks[2]),
    };
  }
  const finalStrikes = /^重击(\d+)次后$/.exec(suffix);
  if (finalStrikes) {
    const count = Number(finalStrikes[1]);
    if (count >= 1 && count <= 255) {
      return {
        cue: "after_final_strike",
        cueValue: count === 1 ? 0 : count,
      };
    }
    return null;
  }
  const cue = (Object.keys(CUE_SUFFIXES) as (keyof typeof CUE_SUFFIXES)[])
    .find((key) => CUE_SUFFIXES[key] === suffix);
  return cue ? { cue, cueValue: 0 } : null;
}

function stripNonHoldTrailingParens(input: string): string {
  let cur = input.trim();
  while (/[（(][^）)]*[）)]$/.test(cur)) {
    if (resolveHoldKeyword(cur)) break;
    cur = cur.replace(/\s*[（(][^）)]*[）)]$/, "").trim();
  }
  return cur;
}

function parseSingleToken(
  rawToken: string,
  squadIds: readonly OperatorId[],
  defaultControlId: OperatorId,
): ParsedAtom[] | null {
  let tok = stripNonHoldTrailingParens(
    rawToken
      .trim()
      .replace(/^(?:#?\d+[.)、:：]\s*)/, "")
      .trim(),
  );
  if (!tok) return [];

  let repeat = 1;
  const repMatch = /^(.*?)\s*(?:[*xX×])\s*(\d+)$/.exec(tok);
  if (repMatch && repMatch[1].trim().length > 0) {
    tok = stripNonHoldTrailingParens(repMatch[1]);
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
  if (bare?.action === "ultimate" && bare.formId === "ult_p2") {
    return Array.from({ length: repeat }, () => ({
      operatorId: OPERATOR_ID.arcane, action: "ultimate" as const, formId: bare.formId,
    }));
  }
  if (bare?.action === "plunge") {
    return Array.from({ length: repeat }, () => ({
      operatorId: defaultControlId,
      action: "plunge" as const,
    }));
  }

  const rules = getCatalogSkillRules();
  const switchTarget = matchSwitchControllerPrefix(tok, squadIds);
  if (switchTarget) {
    return Array.from({ length: repeat }, () => ({
      operatorId: switchTarget,
      action: "switch_controller" as const,
    }));
  }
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

  if (bare?.action === "pickup") {
    const pickupOwners = squadIds.filter((id) => PICKUP_OPERATOR_IDS.has(id));
    if (pickupOwners.length === 1) {
      return Array.from({ length: repeat }, () => ({
        operatorId: pickupOwners[0],
        action: "pickup" as const,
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
  const rawProgram = data ? data.program : parsed;
  const warnings: string[] = [];
  if (Array.isArray(rawProgram)) {
    let legacyEndTakeoverCount = 0;
    for (const item of rawProgram) {
      if (
        item &&
        typeof item === "object" &&
        (item as Record<string, unknown>).action === "hold" &&
        (item as Record<string, unknown>).holdKind === "end_takeover"
      ) {
        legacyEndTakeoverCount += 1;
      }
    }
    if (legacyEndTakeoverCount > 0) {
      warnings.push(
        `检测到 ${legacyEndTakeoverCount} 处旧版「结束接管 (end_takeover)」等待步骤，已统一转换为 1.5s 自定义等待`,
      );
    }
  }
  const program = sanitizeProgram(
    rawProgram,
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
    warnings,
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
      warnings: [],
    };
  }

  const jsonResult = tryParseJsonProgram(trimmed, squad, squadIds);
  if (jsonResult) return jsonResult;

  const program: ProgramInstruction[] = [];
  const unparsedTokens: string[] = [];
  const mentioned = new Set<OperatorId>();
  let detectedSquad: OperatorId[] | undefined;
  let detectedMainControl: OperatorId | undefined;
  let detectedScenario: ScenarioMode | undefined;
  let currentSection: SectionKind | undefined;
  let currentRound = 1;
  let activeLoopRepeat = 1;
  let activeLoopTemplate: ProgramInstruction[] = [];

  const flushActiveLoop = () => {
    if (activeLoopTemplate.length === 0) {
      activeLoopRepeat = 1;
      return;
    }
    for (let r = 1; r <= activeLoopRepeat; r += 1) {
      for (const inst of activeLoopTemplate) {
        program.push({ ...inst, section: "charge_loop", loopRound: r });
      }
    }
    activeLoopTemplate = [];
    activeLoopRepeat = 1;
  };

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
        const headerSquad: OperatorId[] = [];
        for (const chunk of squadMatch[1].split(/[/、,，+\s]+/)) {
          const id = resolveOperatorIdToken(chunk.trim());
          if (id) {
            mentioned.add(id);
            if (!headerSquad.includes(id)) headerSquad.push(id);
          }
        }
        if (headerSquad.length > 0 && !detectedSquad) {
          detectedSquad = headerSquad;
        }
      }
      continue;
    }

    let body = line;
    const miniLoopHeader =
      /^(?:充能小循环|充能循环|充能轴|充能|小循环)\s*(?:[*xX×])\s*(\d+)\s*[:：|-]\s*(.*)$/i.exec(line);
    const tailHeader = /^充能第\s*(\d+)\s*轮微调\s*[:：|-]\s*(.*)$/.exec(line);
    const chargeHeader =
      /^(?:充能轴?\s*第?\s*(\d+)\s*轮?|第\s*(\d+)\s*轮|轮次\s*(\d+)|R(\d+))\s*[:：|-]\s*(.*)$/i.exec(line);
    const cnRoundHeader =
      /^(?:充能轴?\s*第?\s*([一二三四])\s*轮|第\s*([一二三四])\s*轮)\s*[:：|-]\s*(.*)$/.exec(line);
    const openerHeader = /^(?:起手铺垫|起手)\s*[:：|-]\s*(.*)$/.exec(line);
    const genericChargeHeader = /^(?:充能(?:轴|阶段|循环)?|蓄能轴)\s*[:：|-]\s*(.*)$/.exec(line);
    const burstHeader = /^(?:爆发轴|爆发收尾|爆发阶段|爆发期|爆发|Burst)\s*[:：|-]\s*(.*)$/i.exec(line);

    if (miniLoopHeader) {
      flushActiveLoop();
      currentSection = "charge_loop";
      currentRound = 1;
      activeLoopRepeat = clampInt(miniLoopHeader[1], 1, 255, 1);
      body = miniLoopHeader[2] ?? "";
    } else if (tailHeader) {
      flushActiveLoop();
      currentSection = "charge_tail";
      currentRound = clampInt(tailHeader[1], 1, 255, 1);
      body = tailHeader[2];
    } else if (chargeHeader) {
      flushActiveLoop();
      const rRaw = chargeHeader[1] || chargeHeader[2] || chargeHeader[3] || chargeHeader[4] || "1";
      currentSection = "charge_loop";
      currentRound = clampInt(rRaw, 1, 255, 1);
      body = chargeHeader[5] ?? "";
    } else if (cnRoundHeader) {
      flushActiveLoop();
      const mapCn: Record<string, number> = { 一: 1, 二: 2, 三: 3, 四: 4 };
      currentSection = "charge_loop";
      currentRound = mapCn[cnRoundHeader[1] || cnRoundHeader[2] || "一"] ?? 1;
      body = cnRoundHeader[3] ?? "";
    } else if (openerHeader) {
      flushActiveLoop();
      currentSection = "opener";
      currentRound = 0;
      body = openerHeader[1] ?? "";
    } else if (genericChargeHeader) {
      flushActiveLoop();
      currentSection = "charge_loop";
      currentRound = 1;
      body = genericChargeHeader[1] ?? "";
    } else if (burstHeader) {
      flushActiveLoop();
      currentSection = "burst_payoff";
      currentRound = 0;
      body = burstHeader[1] ?? "";
    }

    if (!body.trim()) continue;

    const shieldedBody = shieldMultiPartSkillKeywords(body).replace(
      /->|=>|→|➡|›|»/g,
      "|",
    );
    const splitTokens = shieldedBody
      .split(/[|,，;；/、>]+|\s{1,}/)
      .map((t) => unshieldToken(t).trim())
      .filter(Boolean);

    const rawTokens: string[] = [];
    for (const part of splitTokens) {
      if (/^[（(][^）)]*[）)]$/.test(part)) {
        const prev = rawTokens[rawTokens.length - 1];
        if (prev && resolveHoldKeyword(`${prev}${part}`)) {
          rawTokens[rawTokens.length - 1] = `${prev}${part}`;
        }
        continue;
      }
      rawTokens.push(part);
    }

    const mergedTokens: string[] = [];
    for (let i = 0; i < rawTokens.length; i += 1) {
      const cur = rawTokens[i];
      const next = rawTokens[i + 1];
      if (next && /^(?:切换主控|切主控|切换|切|换主控)$/.test(cur)) {
        const atIdx = next.indexOf("@");
        const nextOpRaw = stripNonHoldTrailingParens(atIdx < 0 ? next : next.slice(0, atIdx));
        const nextOpId = resolveOperatorIdToken(nextOpRaw);
        if (nextOpId) {
          const suffix = atIdx < 0 ? "" : next.slice(atIdx);
          mergedTokens.push(`${OPERATOR_META[nextOpId].name}切主控${suffix}`);
          i += 1;
          continue;
        }
      }
      const curOpId = resolveOperatorIdToken(cur);
      const nextClean = next ? stripNonHoldTrailingParens(next.split("@")[0]) : "";
      const nextMatchesCurOpSkill =
        Boolean(curOpId && nextClean) &&
        (resolveActionSuffix(nextClean) !== null ||
          rules.some(
            (r) =>
              r.operatorId === curOpId &&
              (nextClean === r.keyword || nextClean.includes(r.keyword)),
          ));
      if (curOpId && next && nextMatchesCurOpSkill) {
        mergedTokens.push(`${OPERATOR_META[curOpId].name}${next}`);
        i += 1;
      } else {
        mergedTokens.push(cur);
      }
    }

    const slotSource = detectedSquad ?? squadIds;
    for (const rawMergedTok of mergedTokens) {
      const tok = stripNonHoldTrailingParens(rawMergedTok);
      if (!tok) continue;
      const at = tok.indexOf("@");
      const condition = at < 0 ? null : parseCueSuffix(tok.slice(at + 1));
      const parsedList = parseSingleToken(at < 0 ? tok : tok.slice(0, at), slotSource, mainCtrlId);
      if (!parsedList || (at >= 0 && !condition)) {
        unparsedTokens.push(tok);
        continue;
      }
      for (const atom of parsedList) {
        if (atom.action === "ignore_normal") continue;
        mentioned.add(atom.operatorId);
        const matchedSlot = slotSource.indexOf(atom.operatorId);
        const slotIdx = matchedSlot >= 0 ? matchedSlot : 0;
        const section = currentSection ??
          (atom.action === "ultimate" ? "burst_payoff" : "charge_loop");
        const nextInst: ProgramInstruction = {
          slot: slotIdx,
          operatorId: atom.operatorId,
          action: atom.action,
          formId: atom.formId,
          cue: condition?.cue ?? (atom.action === "hold" ? "immediate" : "on_ready"),
          cueValue: condition?.cueValue ?? 0,
          holdKind: atom.holdKind,
          holdMs: atom.holdMs,
          section,
          loopRound: section === "charge_loop" || section === "charge_tail" ? clampInt(currentRound, 1, 255, 1) : 0,
        };
        if (activeLoopRepeat > 1 && section === "charge_loop") {
          activeLoopTemplate.push(nextInst);
        } else {
          if (activeLoopTemplate.length > 0) flushActiveLoop();
          program.push(nextInst);
        }
      }
    }
  }
  flushActiveLoop();

  const mentionedOperators = [...mentioned];
  return {
    program,
    mentionedOperators,
    missingFromSquad: mentionedOperators.filter((id) => !squadIds.includes(id)),
    ...(detectedSquad ? { detectedSquad } : {}),
    detectedMainControl,
    detectedScenario,
    unparsedTokens,
    warnings: [],
  };
}
