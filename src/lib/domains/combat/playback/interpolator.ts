import { clamp } from "#lib/utils/math";
import type { BuffCoverageSpan, ChainStageSpan, HudEnemySnap, HudKeyframe, TierSolutionReport } from "../api.gen";
import { getCombatOperator, SP_NATURAL_REGEN_PER_SEC } from "../catalog";
import type { CombatElement, OperatorCombatLoadout, SimulatedTimelineStep, StepEnemySnapshot, StepHudSnapshot, UltP2HudState } from "../types";
import { buildChainOperationGuide, buildLitComboPrompts, buildRecentKeyTokens, buildStepOperationGuide, type LitComboPrompt, type PlaybackSubBeat, type RecentKeyToken, type StepOperationGuide } from "./cue-guide";
import type { PlaybackWindow } from "./window";

export interface PlaybackFrameSnapshot {
  timeSec: number;
  combatTimeSec: number;
  progressPct: number;
  activeStep: SimulatedTimelineStep | null;
  prevStep: SimulatedTimelineStep | null;
  nextStep: SimulatedTimelineStep | null;
  activeChainStage: ChainStageSpan | null;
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
  liveUltPctByOp: Record<string, number>;
  liveCumulativeDamage: number;
  liveStepDamage: number;
  liveBeatDamage: number;
  liveDps: number;
  liveHpRemainingPct: number;
  liveHpCutPct: number;
  livePoisePct: number;
  liveHud: StepHudSnapshot;
  liveMainControlOp: string;
  ultHoldProgress: number;
  followUpOperator: string | null;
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
  keyframes: readonly HudKeyframe[],
  timeMs: number,
): HudKeyframe | null {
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
    .filter((b) => b.category === "vuln" || b.category === "fragile")
    .map((b) => `${b.label}${b.valueLabel ? ` ${b.valueLabel}` : ""}`);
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
  kf: HudKeyframe | null,
  activeBuffs: readonly BuffCoverageSpan[],
  squad: readonly OperatorCombatLoadout[],
  timeMs: number,
  dtFromKfSec: number,
): StepHudSnapshot {
  const mechanisms = (kf?.medallions ?? []).map((m) => ({ ...m }));
  const hudBuffChips = activeBuffs.slice(0, 7).map((b) => `${b.label}${b.valueLabel ? ` ${b.valueLabel}` : ""}`);
  const activeUltDurations: StepHudSnapshot["activeUltDurations"] = {};
  if (kf && kf.ultWindows.length > 0) {
    for (const uw of kf.ultWindows) {
      if (!activeUltDurations[uw.operatorName]) {
        activeUltDurations[uw.operatorName] = {
          label: uw.label,
          remainSec: Math.max(0, uw.remainSec - dtFromKfSec),
          totalSec: Math.max(1, uw.totalSec),
        };
      }
    }
  } else {
    for (const b of activeBuffs) {
      if (b.ownerSlot == null || (b.category !== "amp" && b.category !== "field")) continue;
      const nm = squad[b.ownerSlot]?.operatorName;
      if (nm && !activeUltDurations[nm]) {
        activeUltDurations[nm] = {
          label: b.label,
          remainSec: Math.max(0, (b.endElapsedMs - timeMs) / 1000),
          totalSec: Math.max(1, (b.endElapsedMs - b.startElapsedMs) / 1000),
        };
      }
    }
  }

  const battleSkillOverride: Record<string, string> = {};
  const battleReadyByOp: Record<string, boolean> = {};
  const ultP2BySlot: Record<number, UltP2HudState> = {};
  for (const sk of kf?.skillStates ?? []) {
    const member = squad[sk.slot];
    const opName = member?.operatorName ?? "";
    const opId = member?.operatorId ?? "";
    if (opName) {
      battleReadyByOp[opName] = sk.battleReady;
      const baseBattleName = getCombatOperator(opId || opName)?.skills.battle.name;
      if (sk.battleLabel && baseBattleName && sk.battleLabel !== baseBattleName) {
        battleSkillOverride[opName] = sk.battleLabel;
      }
    }
    if (sk.p2Active) {
      ultP2BySlot[sk.slot] = {
        slot: sk.slot, operatorId: opId, operatorName: opName,
        active: true, ready: sk.p2Ready, progressHits: sk.p2ProgressHits,
        remainSec: Math.max(0, sk.p2RemainSec - dtFromKfSec),
        totalSec: Math.max(1, sk.p2TotalSec), label: sk.ultP2Label,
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
    if (hit.elapsedMs > timeMs + 1) break;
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
  const liveDps = timeSec > 0.15 ? liveCumulativeDamage / timeSec : solution.elapsedDps;
  const liveHpCutPct = targetMaxHp > 0 ? (liveCumulativeDamage / targetMaxHp) * 100 : solution.hpCutPct;
  return { liveCumulativeDamage, liveBeatDamage, hitPulse, isHeavyImpactMoment, liveDps, liveHpCutPct, liveHpRemainingPct: clamp(100 - liveHpCutPct, 0, 100) };
}

export function interpolatePlaybackFrame(
  solution: TierSolutionReport | null,
  window: PlaybackWindow,
  squad: readonly OperatorCombatLoadout[],
  mainControlOp: string,
  rawTimeSec: number,
  targetMaxHp = 1_500_000,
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
      livePoisePct: 100, liveHud: EMPTY_HUD_SNAPSHOT, liveMainControlOp: mainControlOp,
      ultHoldProgress: 0, followUpOperator: null, enemyVisual: EMPTY_ENEMY_VISUAL,
    };
  }

  const ml = solution.multiLane;
  const kf = sampleHudKeyframe(ml.hudKeyframes, timeMs);
  const inCinematic = ml.cinematicSpans.some((c) => timeMs >= c.startElapsedMs && timeMs <= c.endElapsedMs);
  const dtFromKfSec = kf && !inCinematic ? Math.max(0, (timeMs - kf.elapsedMs) / 1000) : 0;
  const liveSp = kf ? clamp(kf.sp + dtFromKfSec * SP_NATURAL_REGEN_PER_SEC, 0, 300) : 200;
  const liveUltPctByOp: Record<string, number> = {};
  squad.forEach((slot, idx) => {
    liveUltPctByOp[slot.operatorName] = kf ? clamp(((kf.ultEnergy[idx] ?? 0) / Math.max(1, kf.ultMax[idx] ?? 100)) * 100, 0, 100) : 0;
  });

  const metrics = computeLiveCombatMetrics(solution, timeSec, timeMs, targetMaxHp);
  let activeCueIdx = -1;
  for (let i = 0; i < window.steps.length; i += 1) {
    if (timeSec >= window.steps[i].timeStart && timeSec <= window.steps[i].timeEnd) activeCueIdx = i;
  }

  let activeStep: SimulatedTimelineStep | null = null;
  let prevStep: SimulatedTimelineStep | null = null;
  let nextStep: SimulatedTimelineStep | null = null;
  let activeChainStage: ChainStageSpan | null = null;
  let operation: StepOperationGuide | null = null;
  let activeBeat: PlaybackSubBeat | null = null;
  let activeBeatLocalProgress = 0;
  let stepProgress = 0;
  let stepRemainingSec = 0;
  let ultHoldProgress = 0;
  let followUpOperator: string | null = null;

  if (activeCueIdx >= 0) {
    activeStep = window.steps[activeCueIdx];
    prevStep = activeCueIdx > 0 ? window.steps[activeCueIdx - 1] : null;
    nextStep = activeCueIdx + 1 < window.steps.length ? window.steps[activeCueIdx + 1] : null;
    stepProgress = clamp((timeSec - activeStep.timeStart) / Math.max(0.08, activeStep.timeEnd - activeStep.timeStart), 0, 1);
    stepRemainingSec = Math.max(0, activeStep.timeEnd - timeSec);
    operation = buildStepOperationGuide(activeStep, squad, solution.mainControlOperator);
    activeBeat = operation.beats.find((b) => stepProgress >= b.startFrac && stepProgress <= b.endFrac) ?? operation.beats[operation.beats.length - 1];
    if (activeBeat) {
      activeBeatLocalProgress = clamp((stepProgress - activeBeat.startFrac) / Math.max(0.05, activeBeat.endFrac - activeBeat.startFrac), 0, 1);
      if (activeBeat.motion === "ult_hold") ultHoldProgress = activeBeatLocalProgress;
    }
    const rawCue = solution.cues[activeCueIdx];
    if (rawCue?.followUpOperator && rawCue.followUpDamage > 0 && (activeStep.action !== "plunge" || activeBeat?.motion === "plunge_slam")) {
      followUpOperator = rawCue.followUpOperator;
    }
  } else {
    activeChainStage = ml.controllerChains.find((c) => timeMs >= c.startElapsedMs && timeMs <= c.endElapsedMs) ?? null;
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
    litComboPrompts: buildLitComboPrompts(activeStep, prevStep, stepProgress, kf, window, squad, timeSec),
    recentKeys: buildRecentKeyTokens(solution, timeMs),
    ...metrics,
    consumedStacksFlash: null, stepProgress, stepRemainingSec, liveSp, liveUltPctByOp,
    liveStepDamage: activeStep?.totalDamage ?? activeChainStage?.damage ?? 0,
    livePoisePct: kf?.enemy ? clamp(kf.enemy.poiseRatio * 100, 0, 100) : 100,
    liveHud: projectStepHudSnapshot(kf, activeBuffs, squad, timeMs, dtFromKfSec),
    liveMainControlOp: solution.mainControlOperator || mainControlOp,
    ultHoldProgress, followUpOperator,
    enemyVisual: projectEnemySnapshot(kf?.enemy, activeBuffs),
  };
}
