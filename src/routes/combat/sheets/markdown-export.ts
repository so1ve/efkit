import type { CombatTablesResponse, TierSolutionReport } from "#lib/domains/combat/api.gen";
import { formatInstructionToken } from "#lib/domains/combat/rotation-io/formatter";
import { buildCueDisplayRows } from "../track/track-rows";
import { deriveCombatPlaybook } from "#lib/domains/combat/playbook";
import { COMBAT_TRACK_LABELS, RESOLVED_ROLE_LABELS, ROLE_BADGE_LABELS, SKILL_SLOT_LABELS, TIER_LABELS } from "#lib/i18n/combat-core";
import { formatChargeStatus, formatMasteryExpression, formatSkillMasteryNote, formatWeaponDisplayName } from "#lib/i18n/combat-reports";
import type { ResolvedSlotLoadout } from "#lib/domains/combat/types";
import { OPERATOR_META, resolveOperatorName } from "#lib/domains/operators/operators.gen";
import { EMPTY_CELL, formatWan } from "#lib/utils/format";

export function buildTheorycraftMarkdown(opts: {
  focusSlot: ResolvedSlotLoadout;
  squad: readonly ResolvedSlotLoadout[];
  solution: TierSolutionReport;
  tables: CombatTablesResponse | null;
}): string {
  const { focusSlot, squad, solution, tables } = opts;
  const focusName = OPERATOR_META[focusSlot.operatorId].name;
  const scenarioForPlaybook =
    solution.cycleKind === "hot_burst"
      ? "hot_burst"
      : solution.cycleKind === "timed"
        ? "timed"
        : "sustained";
  const playbook = deriveCombatPlaybook(solution, scenarioForPlaybook);
  const lines: string[] = [
    `## ${focusName} 拉表数据 (${TIER_LABELS[solution.tier]} / 实机秒伤 ${formatWan(solution.elapsedDps)}/s)`,
    "",
  ];
  if (playbook.length > 0) {
    lines.push("### 实战打法要点");
    for (const item of playbook) {
      lines.push(`- **${item.label}**：${item.summary}`);
    }
    lines.push("");
  }
  const rows = buildCueDisplayRows(solution.sections, solution.cycleKind);
  if (solution.program.length && rows.length) {
    lines.push(`### ${COMBAT_TRACK_LABELS.rotation}`);
    for (const row of rows) {
      const repeat = row.isCollapsedLoop ? ` ×${row.repeatCount}` : "";
      const tokens = row.indices.map((idx) => formatInstructionToken(solution.program[idx]!));
      lines.push(`- **${row.title}${repeat}** ${tokens.join(" → ")}`);
    }
    lines.push("");
  }
  lines.push(
    "### 全队充能阈值",
    "| 干员 | 定位 | 大招能量 | 战技回能 | 连携回能 | 耗技转化 | 固定返能 | 战术道具回能 | 所需充能 | 当前充能 | 状态 |",
    "| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |",
  );

  for (let i = 0; i < squad.length; i++) {
    const ch = solution.chargeBySlot.find((c) => c.slot === i);
    const rl = solution.resolvedRoles.find((r) => r.slot === i);
    if (!ch) continue;
    const spText = ch.acceptsSpConvert ? `+${ch.baseFromSpConvert.toFixed(1)}` : EMPTY_CELL;
    const fixedEnergy = Math.max(0, ch.flatEnergy - ch.tacticalItemEnergy);
    const fixedText = fixedEnergy > 0.05 ? `+${fixedEnergy.toFixed(1)}` : "0.0";
    const itemText =
      ch.tacticalItemEnergy > 0
        ? `+${ch.tacticalItemEnergy.toFixed(1)}`
        : ch.tacticalItemUses > 0
          ? `×${ch.tacticalItemUses}`
          : EMPTY_CELL;
    const reqText = ch.status === "no_target" || ch.status === "unreachable" ? EMPTY_CELL : `${(ch.requiredEff * 100).toFixed(1)}%`;
    const costText = ch.ultCasts > 1 ? `${Math.round(ch.ultCost)} (×${ch.ultCasts}大)` : `${Math.round(ch.ultCost)}`;
    lines.push(
      `| ${OPERATOR_META[squad[i].operatorId].name} | ${rl?.badge ? ROLE_BADGE_LABELS[rl.badge] : RESOLVED_ROLE_LABELS[rl?.resolved ?? "sub_core"]} | ${costText} | +${ch.baseFromBattle.toFixed(1)} | +${ch.baseFromCombo.toFixed(1)} | ${spText} | ${fixedText} | ${itemText} | ${reqText} | ${(ch.actualEff * 100).toFixed(1)}% | ${formatChargeStatus(ch)} |`,
    );
  }

  lines.push("");

  if (solution.masteryBySlot.length > 0) {
    lines.push("### 全队技能专精优先级 (= 表示同优先级)");
    lines.push("| 干员 | 专精优先级 | 全专三总提升 | 核心收益说明 |");
    lines.push("| --- | --- | ---: | --- |");
    for (const m of solution.masteryBySlot) {
      const topNotes = m.skills
        .filter((s) => s.rank === 1)
        .map((s) => `${SKILL_SLOT_LABELS[s.skillSlot]}: ${formatSkillMasteryNote(s)}`)
        .join("; ");
      lines.push(
        `| ${resolveOperatorName(m.operatorId)} | ${formatMasteryExpression(m.tierGroups)} | +${m.fullM3TeamGainPct.toFixed(1)}% | ${topNotes || "常规提升"} |`,
      );
    }
    lines.push("");
  }

  const weaponRows =
    tables?.ok && (!tables.focusOperatorId || tables.focusOperatorId === focusSlot.operatorId)
      ? tables.weaponRows
      : [];
  if (weaponRows.length > 0) {
    lines.push(`### ${focusName} 武器对比`);
    lines.push("| 武器 | 0潜全队秒伤 | 0潜相对% | 满潜全队秒伤 | 满潜相对% | 面板攻 | 充能 |");
    lines.push("| --- | ---: | ---: | ---: | ---: | ---: | ---: |");
    for (const w of weaponRows) {
      const t0 = w.tiers[0];
      const t5 = w.tiers[5] ?? t0;
      if (!t0 || !t5) continue;
      lines.push(
        `| ${formatWeaponDisplayName(w.weaponId)} (${w.rarity}★) | ${formatWan(t0.teamElapsedDps)}/s | ${t0.relTeamPct.toFixed(1)}% | ${formatWan(t5.teamElapsedDps)}/s | ${t5.relTeamPct.toFixed(1)}% | ${Math.round(t0.panelAtk)} | ${(t0.ultChargeEff * 100).toFixed(1)}% |`,
      );
    }
  }

  return lines.join("\n");
}
