import {
  formatSpBars,
  TIMELINE_ACTION_LABELS,
  type StartMode,
  type TimelineActionKind,
} from "./catalog";
import type { SingleModeSimulationResult } from "./evaluate";
import type { OperatorCombatLoadout, OperatorPanelStats } from "./panel";
import type { SimulatedTimelineStep } from "./runtime";

export type AuditSeverity = "error" | "warn" | "tip";

export type AuditCategory =
  | "非法触发"
  | "能量未满"
  | "卡技力空转"
  | "技力溢出"
  | "反应亏损"
  | "增益错位"
  | "驻场过多"
  | "配装阈值";

export interface RotationAuditIssue {
  id: string;
  severity: AuditSeverity;
  category: AuditCategory;
  stepIndex?: number;
  timeSec?: number;
  operatorName?: string;
  title: string;
  detail: string;
  fixKind?: "tune_gear" | "apply_optimal";
}

export interface RotationAuditReport {
  issues: RotationAuditIssue[];
  errorCount: number;
  warnCount: number;
  tipCount: number;
  totalForcedWaitSec: number;
  totalSpOverflow: number;
  healthScore: number;
  stepSeverityByIndex: Record<number, AuditSeverity>;
  stepIssuesByIndex: Record<number, RotationAuditIssue[]>;
}

export interface RoundSequenceDiffRow {
  roundKey: string;
  roundLabel: string;
  currentSteps: SimulatedTimelineStep[];
  candidateSteps: SimulatedTimelineStep[];
  currentDurationSec: number;
  candidateDurationSec: number;
  currentDamage: number;
  candidateDamage: number;
}

export interface OperatorComparisonRow {
  operatorName: string;
  currentDamage: number;
  candidateDamage: number;
  damageDelta: number;
  currentCasts: string;
  candidateCasts: string;
}

export interface RotationBenchmarkComparison {
  benchmarkLabel: string;
  dpsCurrent: number;
  dpsCandidate: number;
  dpsDelta: number;
  dpsGainPct: number;
  totalDamageCurrent: number;
  totalDamageCandidate: number;
  totalDamageDelta: number;
  totalDamageGainPct: number;
  durationCurrentSec: number;
  durationCandidateSec: number;
  durationDeltaSec: number;
  burstDpsCurrent: number;
  burstDpsCandidate: number;
  burstDpsGainPct: number;
  burstEntryCurrentSec: number | null;
  burstEntryCandidateSec: number | null;
  forcedWaitCurrentSec: number;
  forcedWaitCandidateSec: number;
  issueCountCurrent: number;
  issueCountCandidate: number;
  roundDiffs: RoundSequenceDiffRow[];
  byOperatorDiff: OperatorComparisonRow[];
  keyTakeaways: string[];
}

const SEVERITY_RANK: Record<AuditSeverity, number> = {
  error: 3,
  warn: 2,
  tip: 1,
};

function shortKindName(kind: TimelineActionKind): string {
  switch (kind) {
    case "attack_chain":
      return "驻场重击";
    case "plunging_attack":
      return "下落攻击";
    case "battle_skill":
      return "战技";
    case "liino_toggle":
      return "开关战技";
    case "stance_cancel":
      return "姿态收尾";
    case "combo_skill":
      return "连携技";
    case "ultimate_skill":
      return "终结技";
    case "ultimate_p2":
      return "二段终结";
    case "field_pickup":
      return "场地拾取";
    case "wait_sp":
      return "走位回技";
    default:
      return TIMELINE_ACTION_LABELS[kind] ?? "动作";
  }
}

export function auditRotation(
  simResult: SingleModeSimulationResult,
  squad: readonly OperatorCombatLoadout[],
  panels: Record<string, OperatorPanelStats>,
  startMode: StartMode
): RotationAuditReport {
  const issues: RotationAuditIssue[] = [];
  const stepSeverityByIndex: Record<number, AuditSeverity> = {};
  const stepIssuesByIndex: Record<number, RotationAuditIssue[]> = {};
  let totalForcedWaitSec = 0;
  let totalSpOverflow = 0;

  const pushIssue = (issue: RotationAuditIssue) => {
    issues.push(issue);
    if (issue.stepIndex != null) {
      const idx = issue.stepIndex;
      const prev = stepSeverityByIndex[idx];
      if (!prev || SEVERITY_RANK[issue.severity] > SEVERITY_RANK[prev]) {
        stepSeverityByIndex[idx] = issue.severity;
      }
      if (!stepIssuesByIndex[idx]) {
        stepIssuesByIndex[idx] = [];
      }
      stepIssuesByIndex[idx].push(issue);
    }
  };

  let consecutiveHeavyStart = -1;
  let consecutiveHeavyCount = 0;
  let consecutiveHeavyDur = 0;

  const flushHeavyRun = (endIdx: number) => {
    if (consecutiveHeavyCount >= 3) {
      const firstStep = simResult.steps[consecutiveHeavyStart];
      pushIssue({
        id: `heavy-run-${consecutiveHeavyStart}`,
        severity: "tip",
        category: "驻场过多",
        stepIndex: consecutiveHeavyStart,
        timeSec: firstStep?.timeStart,
        operatorName: firstStep?.operatorName,
        title: `#${consecutiveHeavyStart + 1}–#${endIdx + 1} 连打 ${consecutiveHeavyCount} 套普攻重击（耗时 ${consecutiveHeavyDur.toFixed(1)}s）`,
        detail: `连打 ${consecutiveHeavyCount} 套普攻太拖沓，实战容易被首领多动打断，中间穿插战技或连携攒能更快。`,
        fixKind: "apply_optimal",
      });
    }
    consecutiveHeavyStart = -1;
    consecutiveHeavyCount = 0;
    consecutiveHeavyDur = 0;
  };

  simResult.steps.forEach((step, idx) => {
    const isEnhancedUltAttack =
      step.kind === "attack_chain" &&
      (step.actionLabel.includes("小嘀嗒") ||
        step.actionLabel.includes("冷冻终结") ||
        step.actionLabel.includes("魔剑") ||
        step.actionLabel.includes("天理合真"));
    if (step.kind === "attack_chain" && !isEnhancedUltAttack) {
      if (consecutiveHeavyCount === 0) consecutiveHeavyStart = idx;
      consecutiveHeavyCount += 1;
      consecutiveHeavyDur += Math.max(0, step.timeEnd - step.timeStart);
    } else if (consecutiveHeavyCount > 0) {
      flushHeavyRun(idx - 1);
    }

    const d = step.diag;
    if (!d) return;
    const stepNo = idx + 1;
    const op = step.operatorName;
    const kindText = shortKindName(step.kind);

    if (d.missingComboReason) {
      pushIssue({
        id: `step-${idx}-combo-cond`,
        severity: "error",
        category: "非法触发",
        stepIndex: idx,
        timeSec: step.timeStart,
        operatorName: op,
        title: `#${stepNo} ${op} 连携技：触发条件没凑够`,
        detail: `${d.missingComboReason}。实战里这时连携图标不会亮，需要先在前面垫够附着/异常或重击。`,
        fixKind: "apply_optimal",
      });
    }

    if (d.comboCdRemainingSec != null && d.comboCdRemainingSec > 0) {
      pushIssue({
        id: `step-${idx}-combo-cd`,
        severity: "error",
        category: "非法触发",
        stepIndex: idx,
        timeSec: step.timeStart,
        operatorName: op,
        title: `#${stepNo} ${op} 连携技：冷却未转好（差 ${d.comboCdRemainingSec.toFixed(1)}s）`,
        detail: `距离上一次连携施放冷却尚余 ${d.comboCdRemainingSec.toFixed(1)}s，实战无法立即再触发，需穿插过渡动作或调整连携减冷却配装。`,
      });
    }

    if (d.ultPctBeforeCast != null && d.ultEnergyDeficit != null) {
      const reqEff = simResult.requiredChargeEffByOp[op];
      const curEff = panels[op]?.ultChargeEff ?? 1;
      const canBridgeByGear =
        reqEff != null && reqEff > curEff + 0.001 && reqEff <= 2.45;
      pushIssue({
        id: `step-${idx}-ult-short`,
        severity: "error",
        category: "能量未满",
        stepIndex: idx,
        timeSec: step.timeStart,
        operatorName: op,
        title: `#${stepNo} ${op} 终结技：能量仅 ${d.ultPctBeforeCast.toFixed(1)}%（差 ${Math.round(d.ultEnergyDeficit)} 点）`,
        detail: canBridgeByGear
          ? `进入此步时终结能量未满；将该干员充能效率从 ${(curEff * 100).toFixed(1)}% 调配至 ≥${(reqEff * 100).toFixed(1)}%（或增加充能动作）即可恰好满能。`
          : `进入此步时终结能量差 ${Math.round(d.ultEnergyDeficit)} 点，单轮蓄能不足，建议增加一轮充能循环或补充回能连携/战技。`,
        fixKind: canBridgeByGear ? "tune_gear" : "apply_optimal",
      });
    }

    if (d.ultCdRemainingSec != null && d.ultCdRemainingSec > 0) {
      pushIssue({
        id: `step-${idx}-ult-cd`,
        severity: "error",
        category: "非法触发",
        stepIndex: idx,
        timeSec: step.timeStart,
        operatorName: op,
        title: `#${stepNo} ${op} 终结技：冷却剩余 ${d.ultCdRemainingSec.toFixed(1)}s`,
        detail: `终结技内置冷却尚未结束，实战无法在此刻再次开启。`,
      });
    }

    if (d.missingDerivedReason) {
      pushIssue({
        id: `step-${idx}-derived`,
        severity: step.kind === "ultimate_p2" ? "error" : "warn",
        category: "非法触发",
        stepIndex: idx,
        timeSec: step.timeStart,
        operatorName: op,
        title: `#${stepNo} ${op} ${kindText}：前置窗口未就绪`,
        detail: d.missingDerivedReason,
      });
    }

    if (d.forcedSpWaitSec != null && d.forcedSpWaitSec >= 0.8) {
      totalForcedWaitSec += d.forcedSpWaitSec;
      pushIssue({
        id: `step-${idx}-sp-stall`,
        severity: "warn",
        category: "卡技力空转",
        stepIndex: idx,
        timeSec: step.timeStart,
        operatorName: op,
        title: `#${stepNo} ${op} 战技：差 ${formatSpBars(d.spDeficit ?? 0)}技力，卡手硬等了 ${d.forcedSpWaitSec.toFixed(1)}s`,
        detail: `按战技时技力不够，干等回技 ${d.forcedSpWaitSec.toFixed(1)}s；前面补一套平A重击或回技连携就能顺畅按出。`,
        fixKind: "apply_optimal",
      });
    }

    if (d.suboptimalReactionReason) {
      pushIssue({
        id: `step-${idx}-react`,
        severity: "warn",
        category: "反应亏损",
        stepIndex: idx,
        timeSec: step.timeStart,
        operatorName: op,
        title: `#${stepNo} ${op} ${kindText}：叠层或异常时机亏损`,
        detail: d.suboptimalReactionReason,
        fixKind: "apply_optimal",
      });
    }

    if (d.unfiredReadyBufferUlts && d.unfiredReadyBufferUlts.length > 0) {
      const namesStr = d.unfiredReadyBufferUlts.join(" / ");
      pushIssue({
        id: `step-${idx}-buff-order`,
        severity: "warn",
        category: "增益错位",
        stepIndex: idx,
        timeSec: step.timeStart,
        operatorName: op,
        title: `#${stepNo} ${op} 终结技：早于满能辅助「${namesStr}」施放`,
        detail: `核心输出开大时，队友「${namesStr}」终结技已满 100% 却未先手施放，导致主 C 爆发未吃满团队增幅/脆弱/减抗乘区。建议将辅助终结技拖动到此步之前。`,
        fixKind: "apply_optimal",
      });
    }

    if (d.spOverflow != null && d.spOverflow >= 18) {
      totalSpOverflow += d.spOverflow;
      pushIssue({
        id: `step-${idx}-sp-over`,
        severity: "tip",
        category: "技力溢出",
        stepIndex: idx,
        timeSec: step.timeStart,
        operatorName: op,
        title: `#${stepNo} ${op} ${kindText}：满 3 格技力溢出浪费 ${formatSpBars(d.spOverflow)}`,
        detail: `回技超出 3 格上限白白丢了 ${formatSpBars(d.spOverflow)}技力，少转了全队大招能量；建议提前开一次战技把技力用掉。`,
      });
    }
  });

  if (consecutiveHeavyCount > 0) {
    flushHeavyRun(simResult.steps.length - 1);
  }

  // Check operators whose Ultimate filled during the rotation yet never cast it
  for (const contrib of simResult.byOperator) {
    const nm = contrib.operatorName;
    const readyT = simResult.ultReadyTimeByOp[nm];
    if (readyT != null && contrib.casts.ult === 0 && simResult.steps.length >= 6) {
      pushIssue({
        id: `unused-ult-${nm}`,
        severity: "warn",
        category: "增益错位",
        operatorName: nm,
        timeSec: readyT,
        title: `${nm} 终结技于 ${readyT.toFixed(1)}s 充满，但整套轴全程未施放`,
        detail: `满能终结技闲置未放，白白浪费一次大招倍率或团队增益窗口；可在爆发轴补入「${nm} 终结技」。`,
      });
    }
  }

  // Check DPS/Sub-DPS charge efficiency over-cap (>25% wasted charge stats on gear)
  if (startMode === "cold") {
    for (const slot of squad) {
      const nm = slot.operatorName;
      const panel = panels[nm];
      if (!nm || !panel) continue;
      if (slot.role !== "main_dps" && slot.role !== "sub_dps") continue;
      const req = simResult.requiredChargeEffByOp[nm] ?? 1.0;
      if (panel.ultChargeEff - req >= 0.25) {
        pushIssue({
          id: `overcharge-${nm}`,
          severity: "tip",
          category: "配装阈值",
          operatorName: nm,
          title: `${nm} 充能效率 ${(panel.ultChargeEff * 100).toFixed(1)}% 超出本轴阈值 ${(req * 100).toFixed(1)}%`,
          detail: `输出位溢出了 +${((panel.ultChargeEff - req) * 100).toFixed(1)}% 充能词条，点击「卡阈值配装」可将多余充能件替换为输出装提升伤害。`,
          fixKind: "tune_gear",
        });
      }
    }
  }

  const errorCount = issues.filter((i) => i.severity === "error").length;
  const warnCount = issues.filter((i) => i.severity === "warn").length;
  const tipCount = issues.filter((i) => i.severity === "tip").length;
  const penalty = errorCount * 22 + warnCount * 10 + tipCount * 4;
  const healthScore = Math.max(15, Math.min(100, 100 - penalty));

  return {
    issues,
    errorCount,
    warnCount,
    tipCount,
    totalForcedWaitSec: Math.round(totalForcedWaitSec * 10) / 10,
    totalSpOverflow: Math.round(totalSpOverflow),
    healthScore,
    stepSeverityByIndex,
    stepIssuesByIndex,
  };
}

function groupStepsByRound(
  steps: readonly SimulatedTimelineStep[]
): Map<string, { label: string; steps: SimulatedTimelineStep[] }> {
  const map = new Map<string, { label: string; steps: SimulatedTimelineStep[] }>();
  for (const st of steps) {
    const existing = map.get(st.roundKey);
    if (existing) {
      existing.steps.push(st);
    } else {
      map.set(st.roundKey, { label: st.roundLabel, steps: [st] });
    }
  }
  return map;
}

export function compareRotations(
  current: SingleModeSimulationResult,
  currentAudit: RotationAuditReport,
  candidate: SingleModeSimulationResult,
  candidateAudit: RotationAuditReport,
  benchmarkLabel: string
): RotationBenchmarkComparison {
  const dpsDelta = candidate.dps - current.dps;
  const dpsGainPct = current.dps > 0 ? (dpsDelta / current.dps) * 100 : 0;
  const totalDamageDelta = candidate.totalDamage - current.totalDamage;
  const totalDamageGainPct =
    current.totalDamage > 0 ? (totalDamageDelta / current.totalDamage) * 100 : 0;
  const durationDeltaSec = candidate.durationSeconds - current.durationSeconds;
  const burstDpsGainPct =
    current.burstAxis.dps > 0
      ? ((candidate.burstAxis.dps - current.burstAxis.dps) /
          current.burstAxis.dps) *
        100
      : 0;

  // Build aligned round-by-round sequence comparison
  const curMap = groupStepsByRound(current.steps);
  const candMap = groupStepsByRound(candidate.steps);
  const orderedKeys: string[] = [];
  for (const k of curMap.keys()) {
    if (k !== "burst" && !orderedKeys.includes(k)) orderedKeys.push(k);
  }
  for (const k of candMap.keys()) {
    if (k !== "burst" && !orderedKeys.includes(k)) orderedKeys.push(k);
  }
  orderedKeys.sort((a, b) => a.localeCompare(b, undefined, { numeric: true }));
  if (curMap.has("burst") || candMap.has("burst")) {
    orderedKeys.push("burst");
  }

  const roundDiffs: RoundSequenceDiffRow[] = orderedKeys.map((rk) => {
    const cGroup = curMap.get(rk);
    const bGroup = candMap.get(rk);
    const cSteps = cGroup?.steps ?? [];
    const bSteps = bGroup?.steps ?? [];
    const cDur =
      cSteps.length > 0
        ? Math.max(0, cSteps[cSteps.length - 1].timeEnd - cSteps[0].timeStart)
        : 0;
    const bDur =
      bSteps.length > 0
        ? Math.max(0, bSteps[bSteps.length - 1].timeEnd - bSteps[0].timeStart)
        : 0;
    const cDmg = cSteps.reduce((acc, s) => acc + s.totalDamage, 0);
    const bDmg = bSteps.reduce((acc, s) => acc + s.totalDamage, 0);
    return {
      roundKey: rk,
      roundLabel:
        bGroup?.label ?? cGroup?.label ?? (rk === "burst" ? "爆发轴" : rk),
      currentSteps: cSteps,
      candidateSteps: bSteps,
      currentDurationSec: Math.round(cDur * 10) / 10,
      candidateDurationSec: Math.round(bDur * 10) / 10,
      currentDamage: cDmg,
      candidateDamage: bDmg,
    };
  });

  // Per-operator comparison
  const byOperatorDiff: OperatorComparisonRow[] = candidate.byOperator.map(
    (candOp) => {
      const curOp = current.byOperator.find(
        (x) => x.operatorName === candOp.operatorName
      );
      const curDmg = curOp?.totalDamage ?? 0;
      return {
        operatorName: candOp.operatorName,
        currentDamage: curDmg,
        candidateDamage: candOp.totalDamage,
        damageDelta: candOp.totalDamage - curDmg,
        currentCasts: curOp
          ? `战${curOp.casts.battle}/连${curOp.casts.combo}/终${curOp.casts.ult}`
          : "—",
        candidateCasts: `战${candOp.casts.battle}/连${candOp.casts.combo}/终${candOp.casts.ult}`,
      };
    }
  );

  // Concrete takeaways explaining why the candidate rotation differs
  const keyTakeaways: string[] = [];
  if (currentAudit.errorCount > candidateAudit.errorCount) {
    keyTakeaways.push(
      `消除了 ${currentAudit.errorCount - candidateAudit.errorCount} 处非法连携触发或未满能强开终结技的机制断链`
    );
  }
  if (
    currentAudit.totalForcedWaitSec - candidateAudit.totalForcedWaitSec >=
    0.8
  ) {
    const saved =
      currentAudit.totalForcedWaitSec - candidateAudit.totalForcedWaitSec;
    keyTakeaways.push(
      `通过穿插重击与回技连携消除了 ${saved.toFixed(1)}s 的卡技力被动空转等待`
    );
  }
  if (
    current.burstTransitionTime != null &&
    candidate.burstTransitionTime != null &&
    current.burstTransitionTime - candidate.burstTransitionTime >= 1.2
  ) {
    keyTakeaways.push(
      `充能回转更紧凑，提前 ${(current.burstTransitionTime - candidate.burstTransitionTime).toFixed(1)}s 满能切入爆发轴`
    );
  }
  if (burstDpsGainPct >= 6) {
    keyTakeaways.push(
      `在主 C 爆发窗口前完整对齐团队增幅/脆弱/减抗乘区，爆发期秒伤提升 +${burstDpsGainPct.toFixed(1)}%`
    );
  }
  if (dpsGainPct >= 1 && keyTakeaways.length === 0) {
    keyTakeaways.push(
      `优化了附着叠层与技能衔接密度，全程秒伤提升 +${dpsGainPct.toFixed(1)}%`
    );
  }

  return {
    benchmarkLabel,
    dpsCurrent: current.dps,
    dpsCandidate: candidate.dps,
    dpsDelta,
    dpsGainPct,
    totalDamageCurrent: current.totalDamage,
    totalDamageCandidate: candidate.totalDamage,
    totalDamageDelta,
    totalDamageGainPct,
    durationCurrentSec: current.durationSeconds,
    durationCandidateSec: candidate.durationSeconds,
    durationDeltaSec,
    burstDpsCurrent: current.burstAxis.dps,
    burstDpsCandidate: candidate.burstAxis.dps,
    burstDpsGainPct,
    burstEntryCurrentSec: current.burstTransitionTime,
    burstEntryCandidateSec: candidate.burstTransitionTime,
    forcedWaitCurrentSec: currentAudit.totalForcedWaitSec,
    forcedWaitCandidateSec: candidateAudit.totalForcedWaitSec,
    issueCountCurrent:
      currentAudit.errorCount + currentAudit.warnCount,
    issueCountCandidate:
      candidateAudit.errorCount + candidateAudit.warnCount,
    roundDiffs,
    byOperatorDiff,
    keyTakeaways,
  };
}
