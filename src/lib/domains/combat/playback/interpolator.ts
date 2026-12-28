import type { OperatorId } from "#lib/domains/operators/operators.gen";
import {
  formatBuffKey,
  formatCueActionLabel,
  formatUltP2Label,
} from "#lib/i18n/combat-keys";
import { formatBuffCoverageValue } from "#lib/i18n/combat-reports";
import { clamp } from "#lib/utils/math";
import type { BuffCoverageSpan, HudEnemySnap, TierSolutionReport } from "../api.gen";
import { getCombatOperator, SP_NATURAL_REGEN_PER_SEC } from "../catalog";
import type {
  CombatElement,
  OperatorCombatLoadout,
  SimulatedTimelineStep,
  StepEnemySnapshot,
  StepHudSnapshot,
  UltP2HudState,
} from "../types";
import {
  buildChainOperationGuide,
  buildLitComboPrompts,
  buildRecentKeyTokens,
  buildStepOperationGuide,
  type LitComboPrompt,
  type PlaybackSubBeat,
  type RecentKeyToken,
  type StepOperationGuide,
} from "./cue-guide";
import type {
  PlaybackChainStage,
  PlaybackHudKeyframe,
  PlaybackWindow,
} from "./window";

export interface PlaybackFrameSnapshot {
  timeSec: number;
  combatTimeSec: number;
  progressPct: number;
  activeStep: SimulatedTimelineStep | null;
  prevStep: SimulatedTimelineStep | null;
  nextStep: SimulatedTimelineStep | null;
  activeChainStage: PlaybackChainStage | null;
  operation: StepOperationGuide | null;
  activeBeat: PlaybackSubBeat | null;
  activeBeatLocalProgress: number;
  litComboPrompts: readonly LitComboPrompt[];
  recentKeys: readonly RecentKeyToken[];
  hitPulse: number;
  isHeavyImpactMoment: boolean;
  consumedStacksFlash: { element: CombatElement | "Break"; count: number } | null;
  stepProgress: number;
  stepRemainingSec: number;
  liveSp: number;
  liveUltPctByOp: Partial<Record<OperatorId, number>>;
  liveCumulativeDamage: number;
  liveStepDamage: number;
  liveBeatDamage: number;
  liveDps: number;
  liveHpRemainingPct: number;
  liveHpCutPct: number;
  livePoisePct: number;
  liveHud: StepHudSnapshot;
  liveMainControlOperatorId: OperatorId;
  ultHoldProgress: number;
  followUpOperatorId: OperatorId | null;
  enemyVisual: StepEnemySnapshot;
}

const EMPTY_ENEMY_VISUAL: StepEnemySnapshot = {
  inflictElement: null, inflictStacks: 0, armorBreakStacks: 0,
  isStaggered: false, isFrozen: false, isBurning: false,
  isConduct: false, isOmniConduct: false, conductLevel: 0,
  isCorrupt: false, corruptResShred: 0, fractureBonus: 0,
  damagePoolAmount: 0, damagePoolRemainSec: 0,
  attachments: [], fields: [], vulnLabels: [],
};

const EMPTY_HUD_SNAPSHOT: StepHudSnapshot = {
  mechanisms: [], hudBuffChips: [], activeUltDurations: {},
  battleSkillOverride: {}, battleReadyByOp: {}, ultP2BySlot: {},
};

export function sampleHudKeyframe(
  keyframes: readonly PlaybackHudKeyframe[],
  timeMs: number,
): PlaybackHudKeyframe | null {
  if (keyframes.length === 0) return null;
  let lo = 0;
  let hi = keyframes.length - 1;
  let best = keyframes[0];
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    if (keyframes[mid].elapsedMs <= timeMs + 1) {
      best = keyframes[mid];
      lo = mid + 1;
    } else {
      hi = mid - 1;
    }
  }
  return best;
}

export function projectEnemySnapshot(
  enemy: HudEnemySnap | undefined,
  activeBuffs: readonly BuffCoverageSpan[],
): StepEnemySnapshot {
  if (!enemy) return EMPTY_ENEMY_VISUAL;
  const vulnLabels = activeBuffs
    .filter((b) => b.category === "vuln")
    .map((b) => {
      const val = formatBuffCoverageValue(b);
      return `${formatBuffKey(b.buffKey)}${val ? ` ${val}` : ""}`;
    });
  return {
    inflictElement: enemy.inflictElem && enemy.inflictElem !== "Physical" ? enemy.inflictElem : null,
    inflictStacks: enemy.inflictStacks,
    armorBreakStacks: enemy.armorBreakStacks,
    isStaggered: enemy.staggerRemainSec > 0.01,
    isFrozen: enemy.frozenRemainSec > 0.01,
    isBurning: enemy.burningRemainSec > 0.01,
    isConduct: enemy.conductRemainSec > 0.01,
    isOmniConduct: Boolean(enemy.conductIsOmni),
    conductLevel: enemy.conductLevel,
    isCorrupt: enemy.corruptRemainSec > 0.01,
    corruptResShred: enemy.corruptRemainSec > 0.01 ? Math.round((enemy.corruptShred ?? 0.12) * 100) : 0,
    fractureBonus: enemy.fractureRemainSec > 0.01 ? (enemy.fractureVuln ?? 0.24) : 0,
    damagePoolAmount: enemy.damagePoolAmount,
    damagePoolRemainSec: enemy.damagePoolRemainSec,
    attachments: enemy.attachments,
    fields: enemy.fields,
    vulnLabels,
  };
}

export function projectStepHudSnapshot(
  kf: PlaybackHudKeyframe | null,
  activeBuffs: readonly BuffCoverageSpan[],
  squad: readonly OperatorCombatLoadout[],
  timeMs: number,
  dtFromKfSec: number,
): StepHudSnapshot {
  const mechanisms = (kf?.medallions ?? []).map((m) => ({ ...m }));
  const hudBuffChips = activeBuffs.slice(0, 7).map((b) => {
    const val = formatBuffCoverageValue(b);
    return `${formatBuffKey(b.buffKey)}${val ? ` ${val}` : ""}`;
  });
  const activeUltDurations: StepHudSnapshot["activeUltDurations"] = {};
  if (kf && kf.ultWindows.length > 0) {
    for (const uw of kf.ultWindows) {
      if (!activeUltDurations[uw.operatorId]) {
        activeUltDurations[uw.operatorId] = {
          label: uw.label,
          remainSec: Math.max(0, uw.remainSec - dtFromKfSec),
          totalSec: Math.max(1, uw.totalSec),
        };
      }
    }
  } else {
    for (const b of activeBuffs) {
      if (b.ownerSlot == null || (b.category !== "amp" && b.category !== "field")) continue;
      const opId = squad[b.ownerSlot]?.operatorId;
      if (opId && !activeUltDurations[opId]) {
        activeUltDurations[opId] = {
          label: formatBuffKey(b.buffKey),
          remainSec: Math.max(0, (b.endElapsedMs - timeMs) / 1000),
          totalSec: Math.max(1, (b.endElapsedMs - b.startElapsedMs) / 1000),
        };
      }
    }
  }

  const battleSkillOverride: StepHudSnapshot["battleSkillOverride"] = {};
  const battleReadyByOp: StepHudSnapshot["battleReadyByOp"] = {};
  const ultP2BySlot: Record<number, UltP2HudState> = {};
  for (const sk of kf?.skillStates ?? []) {
    const member = squad[sk.slot];
    if (!member) continue;
    const opId = member.operatorId;
    battleReadyByOp[opId] = sk.battleReady;
    const baseBattleName = getCombatOperator(opId)?.skills.battle.name;
    if (sk.battleActionKey && sk.battleActionKey !== "battle") {
      const resolvedLabel = formatCueActionLabel(opId, "battle", sk.battleActionKey).actionLabel;
      if (!baseBattleName || resolvedLabel !== baseBattleName) {
        battleSkillOverride[opId] = resolvedLabel;
      }
    }
    if (sk.p2Active) {
      ultP2BySlot[sk.slot] = {
        slot: sk.slot, operatorId: opId,
        active: true, ready: sk.p2Ready, progressHits: sk.p2ProgressHits,
        remainSec: Math.max(0, sk.p2RemainSec - dtFromKfSec),
        totalSec: Math.max(1, sk.p2TotalSec), label: formatUltP2Label(sk.ultP2Key),
      };
    }
  }
  return { mechanisms, hudBuffChips, activeUltDurations, battleSkillOverride, battleReadyByOp, ultP2BySlot };
}

export function computeLiveCombatMetrics(
  solution: TierSolutionReport,
  timeSec: number,
  timeMs: number,
  targetMaxHp: number,
) {
  let liveCumulativeDamage = 0;
  let liveBeatDamage = 0;
  let hitPulse = 0;
  let isHeavyImpactMoment = false;
  for (const hit of solution.multiLane.hits) {
    if (hit.elapsedMs > timeMs) break;
    liveCumulativeDamage += hit.damage;
    const ageMs = timeMs - hit.elapsedMs;
    if (ageMs >= 0 && ageMs <= 340 && hit.damage > 0) {
      const pulse = 1 - ageMs / 340;
      if (pulse >= hitPulse) {
        hitPulse = pulse;
        liveBeatDamage = hit.damage;
        isHeavyImpactMoment = hit.isAnchorHit || hit.isReaction;
      }
    }
  }
  const liveDps = timeSec > 0 ? liveCumulativeDamage / timeSec : 0;
  const liveHpCutPct = targetMaxHp > 0 ? (liveCumulativeDamage / targetMaxHp) * 100 : solution.hpCutPct;
  return { liveCumulativeDamage, liveBeatDamage, hitPulse, isHeavyImpactMoment, liveDps, liveHpCutPct, liveHpRemainingPct: clamp(100 - liveHpCutPct, 0, 100) };
}

export function interpolatePlaybackFrame(
  solution: TierSolutionReport | null,
  window: PlaybackWindow,
  squad: readonly OperatorCombatLoadout[],
  mainControlOperatorId: OperatorId,
  rawTimeSec: number,
  targetMaxHp?: number,
  pinnedStepIndex?: number | null,
): PlaybackFrameSnapshot {
  const timeSec = clamp(rawTimeSec, window.startSec, window.endSec);
  const timeMs = timeSec * 1000;
  const progressPct = window.durationSec > 0 ? clamp(((timeSec - window.startSec) / window.durationSec) * 100, 0, 100) : 0;

  if (!solution) {
    return {
      timeSec, combatTimeSec: timeSec, progressPct,
      activeStep: null, prevStep: null, nextStep: null, activeChainStage: null,
      operation: null, activeBeat: null, activeBeatLocalProgress: 0,
      litComboPrompts: [], recentKeys: [], hitPulse: 0, isHeavyImpactMoment: false,
      consumedStacksFlash: null, stepProgress: 0, stepRemainingSec: 0,
      liveSp: 200, liveUltPctByOp: {}, liveCumulativeDamage: 0, liveStepDamage: 0,
      liveBeatDamage: 0, liveDps: 0, liveHpRemainingPct: 100, liveHpCutPct: 0,
      livePoisePct: 100, liveHud: EMPTY_HUD_SNAPSHOT,
      liveMainControlOperatorId: mainControlOperatorId,
      ultHoldProgress: 0, followUpOperatorId: null, enemyVisual: EMPTY_ENEMY_VISUAL,
    };
  }

  const ml = solution.multiLane;
  const effectiveMainId = window.mainControlOperatorId ?? mainControlOperatorId;
  const kf = sampleHudKeyframe(window.keyframes, timeMs);
  const liveMainControlOperatorId = (kf && squad[kf.controllerSlot]?.operatorId) ?? effectiveMainId;
  const inCinematic = ml.cinematicSpans.some((c) => timeMs >= c.startElapsedMs && timeMs <= c.endElapsedMs);
  const dtFromKfSec = kf && !inCinematic ? Math.max(0, (timeMs - kf.elapsedMs) / 1000) : 0;
  const liveSp = kf ? clamp(kf.sp + dtFromKfSec * SP_NATURAL_REGEN_PER_SEC, 0, 300) : 200;
  const liveUltPctByOp: Partial<Record<OperatorId, number>> = {};
  squad.forEach((slot, idx) => {
    liveUltPctByOp[slot.operatorId] = kf ? clamp(((kf.ultEnergy[idx] ?? 0) / Math.max(1, kf.ultMax[idx] ?? 100)) * 100, 0, 100) : 0;
  });

  const effectiveMaxHp = targetMaxHp ?? (solution.enemyHp > 0 ? solution.enemyHp : 1_500_000);
  const metrics = computeLiveCombatMetrics(solution, timeSec, timeMs, effectiveMaxHp);
  let activeCueIdx = -1;
  if (pinnedStepIndex != null) {
    const pinnedPos = window.steps.findIndex((s) => s.programIndex === pinnedStepIndex);
    if (
      pinnedPos >= 0 &&
      timeSec >= window.steps[pinnedPos].timeStart - 1e-4 &&
      timeSec <= window.steps[pinnedPos].timeEnd + 1e-4
    ) {
      activeCueIdx = pinnedPos;
    }
  }
  if (activeCueIdx < 0) {
    for (let i = 0; i < window.steps.length; i += 1) {
      if (timeSec >= window.steps[i].timeStart && timeSec <= window.steps[i].timeEnd) activeCueIdx = i;
    }
  }

  let activeStep: SimulatedTimelineStep | null = null;
  let prevStep: SimulatedTimelineStep | null = null;
  let nextStep: SimulatedTimelineStep | null = null;
  let activeChainStage: PlaybackChainStage | null = null;
  let operation: StepOperationGuide | null = null;
  let activeBeat: PlaybackSubBeat | null = null;
  let activeBeatLocalProgress = 0;
  let stepProgress = 0;
  let stepRemainingSec = 0;
  let ultHoldProgress = 0;
  let followUpOperatorId: OperatorId | null = null;

  if (activeCueIdx >= 0) {
    activeStep = window.steps[activeCueIdx];
    prevStep = activeCueIdx > 0 ? window.steps[activeCueIdx - 1] : null;
    nextStep = activeCueIdx + 1 < window.steps.length ? window.steps[activeCueIdx + 1] : null;
    stepProgress = clamp((timeSec - activeStep.timeStart) / Math.max(0.08, activeStep.timeEnd - activeStep.timeStart), 0, 1);
    stepRemainingSec = Math.max(0, activeStep.timeEnd - timeSec);
    if (!activeStep.blockedReason) {
      operation = buildStepOperationGuide(activeStep, squad, liveMainControlOperatorId);
      activeBeat = operation.beats.find((b) => stepProgress >= b.startFrac && stepProgress <= b.endFrac) ?? operation.beats[operation.beats.length - 1];
      if (activeBeat) {
        activeBeatLocalProgress = clamp((stepProgress - activeBeat.startFrac) / Math.max(0.05, activeBeat.endFrac - activeBeat.startFrac), 0, 1);
        if (activeBeat.motion === "ult_hold") ultHoldProgress = activeBeatLocalProgress;
      }
      if (activeStep.followUpOperatorId && activeStep.followUpDamage > 0 && (activeStep.action !== "plunge" || activeBeat?.motion === "plunge_slam")) {
        followUpOperatorId = activeStep.followUpOperatorId;
      }
    }
  } else {
    activeChainStage = window.chains.find((c) => timeMs >= c.startElapsedMs && timeMs <= c.endElapsedMs) ?? null;
    const nextIdx = window.steps.findIndex((s) => s.timeStart > timeSec);
    nextStep = nextIdx >= 0 ? window.steps[nextIdx] : null;
    prevStep = nextIdx > 0 ? window.steps[nextIdx - 1] : nextIdx < 0 && window.steps.length > 0 ? window.steps[window.steps.length - 1] : null;
    if (activeChainStage) {
      const startS = activeChainStage.startElapsedMs / 1000;
      const endS = Math.max(startS + 0.1, activeChainStage.endElapsedMs / 1000);
      stepProgress = clamp((timeSec - startS) / (endS - startS), 0, 1);
      stepRemainingSec = Math.max(0, endS - timeSec);
      const guide = buildChainOperationGuide(activeChainStage);
      operation = guide.operation;
      activeBeat = guide.beat;
      activeBeatLocalProgress = stepProgress;
    }
  }

  const activeBuffs = ml.buffSpans.filter((b) => timeMs >= b.startElapsedMs && timeMs <= b.endElapsedMs);
  return {
    timeSec, combatTimeSec: kf ? kf.combatMs / 1000 : timeSec, progressPct,
    activeStep, prevStep, nextStep, activeChainStage, operation, activeBeat, activeBeatLocalProgress,
    litComboPrompts: buildLitComboPrompts(activeStep, stepProgress, kf, window, squad, timeSec, dtFromKfSec),
    recentKeys: buildRecentKeyTokens(window, timeMs),
    ...metrics,
    consumedStacksFlash: null, stepProgress, stepRemainingSec, liveSp, liveUltPctByOp,
    liveStepDamage: activeStep?.totalDamage ?? activeChainStage?.damage ?? 0,
    livePoisePct: kf?.enemy ? clamp(kf.enemy.poiseRatio * 100, 0, 100) : 100,
    liveHud: projectStepHudSnapshot(kf, activeBuffs, squad, timeMs, dtFromKfSec),
    liveMainControlOperatorId,
    ultHoldProgress, followUpOperatorId,
    enemyVisual: projectEnemySnapshot(kf?.enemy, activeBuffs),
  };
}
