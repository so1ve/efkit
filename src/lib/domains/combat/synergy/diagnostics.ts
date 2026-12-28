import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
import { formatAuditIssue } from "#lib/i18n/combat-audit";
import { ELEM_LABELS, formatSpBars } from "#lib/i18n/combat-core";
import { formatWan } from "#lib/utils/format";
import type { Slot0Recommendation } from "../slot0-advice";
import type {
  SquadSynergyFacts,
  SynergyDiagnosticItem,
  SynergyScoreResult,
} from "./types";

export function buildSynergyDiagnostics(
  facts: SquadSynergyFacts,
  slot0Recommendation: Slot0Recommendation | null = null,
): SynergyDiagnosticItem[] {
  const diagnostics: SynergyDiagnosticItem[] = [];
  const idleCount = Math.max(0, facts.totalSlots - facts.activeNonIdleSlots);

  for (const loop of facts.operatorLoops) {
    if (loop.comboStatus === "idle") {
      diagnostics.push({
        severity: "warn",
        title: `0${loop.slot + 1} ${OPERATOR_META[loop.operatorId].name} 全程未出手（挂机占格）`,
        detail:
          "本轮 0 战技 / 0 连携 / 0 终结，与当前队伍机制脱节。建议更换可与队伍互相触发连携或提供团队增益的干员。",
      });
    }
  }

  for (const loop of facts.operatorLoops) {
    if (
      loop.slot0CdReduceSec > 0 &&
      facts.slot0OperatorId &&
      loop.comboStatus !== "idle"
    ) {
      const providerName = OPERATOR_META[loop.operatorId].name;
      if (
        slot0Recommendation &&
        slot0Recommendation.providerOperatorId === loop.operatorId
      ) {
        const recName = OPERATOR_META[slot0Recommendation.recommendedOperatorId].name;
        const extra =
          slot0Recommendation.reasonTags.length > 0
            ? `（${slot0Recommendation.reasonTags.join("，")}）`
            : "";
        if (slot0Recommendation.fixesInfeasible) {
          diagnostics.push({
            severity: "warn",
            title: `01 号位建议放 ${recName}（当前循环可闭环）`,
            detail: `${providerName} 为 01 号位提供 ${loop.slot0CdReduceSec.toFixed(0)}s 连携冷却缩减；将 ${recName} 换至 01 号位后循环可闭环，实机秒伤预计达 ${formatWan(slot0Recommendation.recommendedDps)}/s${extra}。`,
          });
        } else {
          const pctStr = `+${(slot0Recommendation.dpsGainPct * 100).toFixed(1)}%`;
          diagnostics.push({
            severity: "warn",
            title: `01 号位建议放 ${recName}（预计 ${pctStr} 秒伤）`,
            detail: `${providerName} 为 01 号位提供 ${loop.slot0CdReduceSec.toFixed(0)}s 连携冷却缩减；将 ${recName} 换至 01 号位后，实机秒伤预计由 ${formatWan(slot0Recommendation.currentDps)}/s 提升至 ${formatWan(slot0Recommendation.recommendedDps)}/s${extra}。`,
          });
        }
      } else {
        const slot0Name = OPERATOR_META[facts.slot0OperatorId].name;
        diagnostics.push({
          severity: "ok",
          title: `01 号位联动生效（${slot0Name}）`,
          detail: `${providerName} 与 01 号位 ${slot0Name} 联动，冷却缩减 ${loop.slot0CdReduceSec.toFixed(1)}s。`,
        });
      }
    }
  }

  for (const c of facts.deficitChargeRows) {
    diagnostics.push({
      severity: "warn",
      title: `${OPERATOR_META[c.operatorId].name} 终结技充能存在缺口`,
      detail: `当前充能 ${(c.actualEff * 100).toFixed(1)}%，本轴需求 ${(
        c.requiredEff * 100
      ).toFixed(1)}%（差 ${Math.abs(c.marginPctPoints).toFixed(1)} 百分点）。`,
    });
  }

  if (
    facts.battleInflictElemCount >= 3 &&
    (facts.activeUnmetCount > 0 || idleCount > 0)
  ) {
    diagnostics.push({
      severity: "warn",
      title: "多属性法术附着竞争",
      detail: `队伍战技同时包含 ${facts.battleInflictElems
        .map((e) => ELEM_LABELS[e])
        .join(" / ")} ${facts.battleInflictElemCount} 种法术附着，容易互相消耗附着层数。`,
    });
  }

  if (facts.spOverflow >= 80) {
    diagnostics.push({
      severity: "info",
      title: `存在 ${formatSpBars(facts.spOverflow)} 技力溢出`,
      detail:
        "循环中技力达到上限后仍有富余，可考虑增加输出位战技频次或切换更激进的挡位。",
    });
  }

  const seenIssueTitles = new Set<string>();
  for (const issue of facts.nonInfoIssues) {
    const formatted = formatAuditIssue(issue);
    if (seenIssueTitles.has(formatted.title)) continue;
    seenIssueTitles.add(formatted.title);
    diagnostics.push({
      severity: "warn",
      title: formatted.title,
      detail: formatted.detail,
    });
    if (diagnostics.length >= 6) break;
  }

  return diagnostics;
}

export function buildSynergySummary(
  facts: SquadSynergyFacts,
  score: SynergyScoreResult,
): string {
  const idleNames = facts.operatorLoops
    .filter((o) => o.comboStatus === "idle")
    .map((o) => OPERATOR_META[o.operatorId].name);
  if (idleNames.length > 0) {
    return `${idleNames.join("、")} 全程 0 次技能出手且未参与联动（存在挂机占格），建议更换同体系干员。`;
  }

  const activeUnmet = facts.unmetTriggers.filter(
    (u) => u.kind === "missing_prereq" || u.kind === "unused_prompt",
  );
  if (activeUnmet.length > 0) {
    return `${activeUnmet
      .map((u) => OPERATOR_META[u.operatorId].name)
      .join("、")} 连携未在当前轴触发，建议检查前置附着或替换站位。`;
  }

  if (facts.deficitChargeRows.length > 0) {
    return `连携可以正常衔接，但 ${facts.deficitChargeRows
      .map((c) => OPERATOR_META[c.operatorId].name)
      .join("、")} 终结技充能不足。`;
  }

  if (score.compatibilityScore >= 85) {
    return `全员参战，${facts.edges.length} 条连携触发顺畅，团队增益、技力回转与终结技循环均达标。`;
  }

  return "全员可正常运行，但在跨干员连携、技力回转或终结技参与度上仍有提升空间。";
}
