import {
  OPERATOR_ID,
  OPERATOR_META,
} from "#lib/domains/operators/operators.gen";
import type {
  ProgramInstruction,
  ScenarioMode,
  SlotLoadoutInput,
  TierSolutionReport,
} from "../api.gen";

type SquadNameLike = Pick<SlotLoadoutInput, "operatorName">;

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
    if (inst.formId === "rossi_combo_p2") {
      return `${inst.operatorName}二段连携`;
    }
    return `${inst.operatorName}连携`;
  }
  switch (inst.formId) {
    case "si_ink_open":
      return `${inst.operatorName}起墨`;
    case "si_ink_close":
      return `${inst.operatorName}收笔`;
    case "liino_cancel":
      return `${inst.operatorName}中止`;
    case "camille_hunt":
      return `${inst.operatorName}追猎`;
    case "mimino_cancel":
      return `${inst.operatorName}肃清`;
    case "arcane_detonate":
      return `${inst.operatorName}引爆`;
    case "mifu_s2":
      return `${inst.operatorName}追形`;
    case "mifu_s3":
      return `${inst.operatorName}开天`;
    case "argent_flow_benting":
      return `${inst.operatorName}奔霆`;
    default:
      return `${inst.operatorName}战技`;
  }
}

export function formatProgramBlueprint(
  program: readonly ProgramInstruction[],
  squad: readonly SquadNameLike[],
  mainControlOp: string,
  scenario: ScenarioMode,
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

export function formatSolutionBlueprint(
  solution: TierSolutionReport,
  squad: readonly SquadNameLike[],
  scenario: ScenarioMode,
): string {
  const blueprint = formatProgramBlueprint(
    solution.program,
    squad,
    solution.mainControlOperator,
    scenario,
  );
  const metaLine = `# 挡位: ${solution.tierLabel} | ${solution.cycleBadge} | 综合DPS: ${Math.round(solution.elapsedDps)}`;
  return `${blueprint}\n${metaLine}`;
}

export function buildMisalignedSampleBlueprint(
  squad: readonly SquadNameLike[],
  mainControlOp: string,
): { title: string; text: string } {
  const names = squad.map((s) => s.operatorName).filter(Boolean);
  const has = (nm: string) => names.includes(nm);

  if (
    has(OPERATOR_META[OPERATOR_ID.si].name) &&
    has(OPERATOR_META[OPERATOR_ID.last_rite].name) &&
    has(OPERATOR_META[OPERATOR_ID.tangtang].name) &&
    has(OPERATOR_META[OPERATOR_ID.arcane].name)
  ) {
    return {
      title: "社区常见错轴：不满冰强开噬冬 + 主C先大丢破晦增幅",
      text: [
        "# 外部排轴示例（测试受阻定位与增益中断检查）",
        "充能第 1 轮: 祀战技 > 别礼连携 > 汤汤战技 > 祀连携 > 诀战技",
        "爆发轴: 别礼终结 > 祀终结 > 诀终结 > 汤汤终结 > 祀下落 > 诀二段",
      ].join("\n"),
    };
  }

  if (
    has(OPERATOR_META[OPERATOR_ID.zhuang_fangyi].name) &&
    has(OPERATOR_META[OPERATOR_ID.perlica].name)
  ) {
    const sup = has(OPERATOR_META[OPERATOR_ID.arclight].name)
      ? OPERATOR_META[OPERATOR_ID.arclight].name
      : (names[2] ?? OPERATOR_META[OPERATOR_ID.zhuang_fangyi].name);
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
