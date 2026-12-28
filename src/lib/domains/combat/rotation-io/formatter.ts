import {
  OPERATOR_ID,
  OPERATOR_META,
  resolveOperatorId,
  type OperatorId,
} from "#lib/domains/operators/operators.gen";
import { resolveOperatorName, TIER_LABELS } from "#lib/i18n/combat-core";
import { CUE_SUFFIXES } from "./keywords";
import { deriveCombatPlaybook } from "../playbook";
import { formatCycleBadge } from "#lib/i18n/combat-reports";
import type {
  ProgramInstruction,
  ScenarioMode,
  TierSolutionReport,
} from "../api.gen";

interface SquadMemberLike {
  readonly operatorId: OperatorId;
}

function formatActionToken(inst: ProgramInstruction): string {
  if (inst.action === "hold") {
    if (inst.holdKind === "pool_settle") return "等笔意结算";
    if (inst.holdKind === "max_stacks") return "等满层";
    const sec = (inst.holdMs ?? 1500) / 1000;
    return `等待${sec}s`;
  }
  const opName = resolveOperatorName(inst.operatorId);
  if (inst.action === "switch_controller") return `${opName}切主控`;
  if (inst.action === "plunge") return `${opName}下落`;
  if (inst.action === "pickup") return `${opName}拾取`;
  if (inst.action === "ultimate" && inst.formId === "ult_p2") return `${opName}二段`;
  if (inst.action === "ultimate") return `${opName}终结`;
  if (inst.action === "combo") {
    if (inst.formId === "rossi_combo_p2") {
      return `${opName}二段连携`;
    }
    return `${opName}连携`;
  }
  switch (inst.formId) {
    case "si_ink_open":
      return `${opName}起墨`;
    case "si_ink_close":
      return `${opName}收笔`;
    case "liino_cancel":
      return `${opName}中止`;
    case "camille_hunt":
      return `${opName}追猎`;
    case "mimino_cancel":
      return `${opName}肃清`;
    case "arcane_detonate":
      return `${opName}引爆`;
    case "mifu_s2":
      return `${opName}追形`;
    case "mifu_s3":
      return `${opName}开天`;
    case "argent_flow_benting":
      return `${opName}奔霆`;
    case "purrchena_headbutt":
      return `${opName}头槌`;
    default:
      return `${opName}战技`;
  }
}

export function formatInstructionToken(inst: ProgramInstruction): string {
  const action = formatActionToken(inst);
  if (inst.cue === "on_ready" && inst.action !== "hold") return action;
  if (inst.cue === "at_inflict_stacks") return `${action}@附着${inst.cueValue}层`;
  if (inst.cue === "at_break_stacks") return `${action}@破防${inst.cueValue}层`;
  if (inst.cue === "after_final_strike" && inst.cueValue >= 2) {
    return `${action}@重击${inst.cueValue}次后`;
  }
  return `${action}@${CUE_SUFFIXES[inst.cue]}`;
}

export function formatProgramJson(
  program: readonly ProgramInstruction[],
  squad: readonly SquadMemberLike[],
  mainControlOperatorId: OperatorId,
  scenario: ScenarioMode,
): string {
  return JSON.stringify({
    version: 1,
    scenario,
    mainControlOperatorId,
    squad: squad.map((slot) => slot.operatorId),
    program,
  }, null, 2);
}

function sameLoopInstruction(a: ProgramInstruction, b: ProgramInstruction): boolean {
  return (
    a.slot === b.slot &&
    a.operatorId === b.operatorId &&
    a.action === b.action &&
    (a.formId ?? undefined) === (b.formId ?? undefined) &&
    a.cue === b.cue &&
    a.cueValue === b.cueValue &&
    (a.holdKind ?? undefined) === (b.holdKind ?? undefined) &&
    (a.holdMs ?? undefined) === (b.holdMs ?? undefined)
  );
}

export function formatProgramBlueprint(
  program: readonly ProgramInstruction[],
  squad: readonly SquadMemberLike[],
  mainControlOperatorId: OperatorId,
  scenario: ScenarioMode,
): string {
  const squadNames = squad.map((s) => OPERATOR_META[s.operatorId].name);
  const mainControlName = OPERATOR_META[mainControlOperatorId].name;
  const scenarioLabel =
    scenario === "hot_burst"
      ? "满能爆发"
      : scenario === "timed"
        ? "限时挑战"
        : "常态循环";
  const header = `# efkit 排轴 | 编队: ${squadNames.join(" / ")} | 主控: ${mainControlName} | ${scenarioLabel}`;

  const rawGroups: Array<{
    section: ProgramInstruction["section"];
    loopRound: number;
    label: string;
    items: ProgramInstruction[];
    tokens: string[];
  }> = [];
  for (const inst of program) {
    const loopRound =
      inst.section === "charge_loop" || inst.section === "charge_tail"
        ? Math.max(1, inst.loopRound)
        : 0;
    const label =
      inst.section === "burst_payoff"
        ? "爆发轴"
        : inst.section === "opener"
          ? "起手铺垫"
          : `充能第 ${loopRound} 轮${inst.section === "charge_tail" ? "微调" : ""}`;
    const token = formatInstructionToken(inst);
    const last = rawGroups[rawGroups.length - 1];
    if (last && last.section === inst.section && last.label === label) {
      last.items.push(inst);
      last.tokens.push(token);
    } else {
      rawGroups.push({
        section: inst.section,
        loopRound,
        label,
        items: [inst],
        tokens: [token],
      });
    }
  }

  const lines: string[] = [];
  let idx = 0;
  while (idx < rawGroups.length) {
    const first = rawGroups[idx]!;
    if (first.section === "charge_loop" && first.loopRound === 1 && first.items.length > 0) {
      let end = idx + 1;
      while (
        end < rawGroups.length &&
        rawGroups[end]!.section === "charge_loop" &&
        rawGroups[end]!.loopRound === end - idx + 1 &&
        rawGroups[end]!.items.length === first.items.length &&
        rawGroups[end]!.items.every((inst, k) => sameLoopInstruction(inst, first.items[k]!))
      ) {
        end += 1;
      }
      const repeatCount = end - idx;
      const hasMoreChargeRounds =
        end < rawGroups.length &&
        (rawGroups[end]!.section === "charge_loop" ||
          rawGroups[end]!.section === "charge_tail");
      if (repeatCount >= 2 && !hasMoreChargeRounds) {
        lines.push(`充能小循环 ×${repeatCount}: ${first.tokens.join(" > ")}`);
        idx = end;
        continue;
      }
    }
    lines.push(`${first.label}: ${first.tokens.join(" > ")}`);
    idx += 1;
  }
  return [header, ...lines].join("\n");
}

export function formatSolutionBlueprint(
  solution: TierSolutionReport,
  squad: readonly SquadMemberLike[],
  scenario: ScenarioMode,
): string {
  const mainControlId =
    resolveOperatorId(solution.mainControlOperatorId) ??
    squad[solution.mainControlSlot]?.operatorId ??
    squad[0]?.operatorId ??
    OPERATOR_ID.endministrator;
  const blueprint = formatProgramBlueprint(
    solution.program,
    squad,
    mainControlId,
    scenario,
  );
  const cycleBadge = formatCycleBadge(solution.cycleKind, solution.elapsedMs, solution.combatMs);
  const metaLine = `# 挡位: ${TIER_LABELS[solution.tier]} | ${cycleBadge} | 综合DPS: ${Math.round(solution.elapsedDps)}`;
  const playbookLines = deriveCombatPlaybook(solution, scenario).map(
    (rule) => `# ${rule.label}: ${rule.summary}`,
  );
  return [blueprint, metaLine, ...playbookLines].join("\n");
}

export function buildMisalignedSampleBlueprint(
  squad: readonly SquadMemberLike[],
  mainControlOperatorId: OperatorId,
): { title: string; text: string } {
  const ids = squad.map((s) => s.operatorId);
  const has = (id: OperatorId) => ids.includes(id);
  const nameOf = (id: OperatorId) => OPERATOR_META[id].name;

  if (
    has(OPERATOR_ID.si) &&
    has(OPERATOR_ID.last_rite) &&
    has(OPERATOR_ID.tangtang) &&
    has(OPERATOR_ID.arcane)
  ) {
    const si = nameOf(OPERATOR_ID.si);
    const lr = nameOf(OPERATOR_ID.last_rite);
    const tt = nameOf(OPERATOR_ID.tangtang);
    const ar = nameOf(OPERATOR_ID.arcane);
    return {
      title: "社区常见错轴：不满冰强开噬冬 + 主C先大丢破晦增幅",
      text: [
        "# 外部排轴示例（测试受阻定位与增益中断检查）",
        `充能第 1 轮: ${si}战技 > ${lr}连携 > ${tt}战技 > ${si}连携 > ${ar}战技`,
        `爆发轴: ${lr}终结 > ${si}终结 > ${ar}终结 > ${tt}终结 > ${si}下落 > ${ar}二段`,
      ].join("\n"),
    };
  }

  if (has(OPERATOR_ID.zhuang_fangyi) && has(OPERATOR_ID.perlica)) {
    const zfy = nameOf(OPERATOR_ID.zhuang_fangyi);
    const per = nameOf(OPERATOR_ID.perlica);
    const sup = nameOf(
      has(OPERATOR_ID.arclight)
        ? OPERATOR_ID.arclight
        : (ids[2] ?? OPERATOR_ID.zhuang_fangyi),
    );
    const fourth = nameOf(ids[3] ?? mainControlOperatorId);
    return {
      title: "社区常见错轴：未触发连携硬按 + 主C先大丢拐",
      text: [
        "# 外部电队错轴示例",
        `充能第 1 轮: ${per}连携 > ${sup}战技 > ${zfy}战技 > ${zfy}战技`,
        `爆发轴: ${zfy}终结 > ${fourth}终结 > ${zfy}战技`,
      ].join("\n"),
    };
  }

  const carryId = ids[0] ?? mainControlOperatorId;
  const sup1Id = ids.find((id) => id !== carryId) ?? carryId;
  const sup2Id = ids.find((id) => id !== carryId && id !== sup1Id) ?? sup1Id;
  const carry = nameOf(carryId);
  const sup1 = nameOf(sup1Id);
  const sup2 = nameOf(sup2Id);
  return {
    title: "常见错轴示例：无前置强开连携 + 主C裸开终结技",
    text: [
      `充能第 1 轮: ${carry}连携 > ${sup1}战技 > ${sup2}战技 > ${carry}战技`,
      `爆发轴: ${carry}终结 > ${sup1}终结 > ${sup2}终结 > ${carry}战技`,
    ].join("\n"),
  };
}
