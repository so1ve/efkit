import { OPERATOR_ID, resolveOperatorId } from "../operators.gen";
import {
  actionKindToTimelineKind,
  getCombatOperator,
  ELEMENT_COLORS,
  resolveStepSkillIcon,
  type CombatElement,
} from "./catalog";
import type {
  CueInstructionReport,
  HudKeyframe,
  OperatorCombatLoadout,
  OperatorMechanismBadge,
  SimulatedTimelineStep,
  StepEnemySnapshot,
  StepHudSnapshot,
  TierSolutionReport,
} from "./types";

export const PLAYBACK_SPEED_OPTIONS = [0.5, 1, 1.5, 2] as const;
export type PlaybackSpeed = (typeof PLAYBACK_SPEED_OPTIONS)[number];

export interface PlaybackRoundZone {
  roundKey: string;
  label: string;
  startTime: number;
  endTime: number;
  axis: "charge" | "burst";
}

export interface PlaybackWindow {
  startSec: number;
  endSec: number;
  durationSec: number;
  steps: readonly SimulatedTimelineStep[];
  rounds: readonly PlaybackRoundZone[];
}

export type BeatMotionKind =
  | "light_slash"
  | "heavy_windup"
  | "heavy_strike"
  | "jump_rise"
  | "plunge_slam"
  | "skill_cast"
  | "qte_dash"
  | "ult_hold"
  | "ult_burst"
  | "micro_cancel"
  | "footwork_wait";

export interface PlaybackSubBeat {
  index: number;
  segmentNumber?: number;
  subHitCount: number;
  label: string;
  keyToken: string;
  startFrac: number;
  endFrac: number;
  impactFrac: number;
  motion: BeatMotionKind;
  isHeavyFinal: boolean;
  damageWeight: number;
  poiseHit?: number;
  spBurstGain?: number;
}

export interface StepOperationGuide {
  slotNumber: number;
  isOnFieldMain: boolean;
  weaponType: number;
  actionElement: CombatElement;
  attackSegmentCount: number;
  beats: readonly PlaybackSubBeat[];
}

export interface LitComboPrompt {
  stepIndex: number;
  operatorName: string;
  slotNumber: number;
  skillName: string;
  skillIcon: string;
  element: CombatElement;
  triggerSource: string;
  state: "ready" | "firing";
  progress: number;
  isPrimaryNextE: boolean;
}

export type KeyTokenCategory =
  | "skill"
  | "ult"
  | "combo"
  | "attack"
  | "heavy"
  | "move"
  | "wait";

export interface RecentKeyToken {
  id: string;
  key: string;
  category: KeyTokenCategory;
  operatorName: string;
  actionTag?: string;
  slotNumber: number;
  timeSec: number;
  isLatest: boolean;
}

export interface PlaybackFrameSnapshot {
  timeSec: number;
  combatTimeSec: number;
  progressPct: number;
  activeStep: SimulatedTimelineStep | null;
  prevStep: SimulatedTimelineStep | null;
  nextStep: SimulatedTimelineStep | null;
  operation: StepOperationGuide | null;
  activeBeat: PlaybackSubBeat | null;
  activeBeatLocalProgress: number;
  litComboPrompts: readonly LitComboPrompt[];
  recentKeys: readonly RecentKeyToken[];
  hitPulse: number;
  isHeavyImpactMoment: boolean;
  consumedStacksFlash: {
    element: CombatElement | "Break";
    count: number;
  } | null;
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
  enemyVisual: StepEnemySnapshot;
}

const EMPTY_ENEMY_VISUAL: StepEnemySnapshot = {
  inflictElement: null,
  inflictStacks: 0,
  armorBreakStacks: 0,
  isStaggered: false,
  isFrozen: false,
  isBurning: false,
  isConduct: false,
  isOmniConduct: false,
  conductLevel: 0,
  isCorrupt: false,
  corruptResShred: 0,
  fractureBonus: 0,
  hasJsspsiInkPool: false,
  jsspsiInkPoolText: "",
  hasTangWaterField: false,
  hasJueMatrix: false,
  hasJuePrison: false,
  hasEndminCrystal: false,
  hasBoundaBomb: false,
  hasMiminoUnit: false,
  mingheYinleiStacks: 0,
  hasRossiClaw: false,
  vulnLabels: [],
};

const EMPTY_HUD_SNAPSHOT: StepHudSnapshot = {
  mechanisms: [],
  hudBuffChips: [],
  activeUltDurations: {},
  battleSkillOverride: {},
  battleReadyByOp: {},
};

function clamp(v: number, lo: number, hi: number): number {
  return Math.max(lo, Math.min(hi, v));
}

export function cueToSimulatedStep(
  cue: CueInstructionReport
): SimulatedTimelineStep {
  const kind = actionKindToTimelineKind(cue.action, cue.formId);
  const startSec = cue.pressElapsedMs / 1000;
  const minDur =
    cue.action === "ultimate" || cue.action === "ultimate_p2"
      ? Math.max(0.6, cue.cinematicMs / 1000)
      : 0.45;
  const endSec = Math.max(startSec + minDur, cue.releaseElapsedMs / 1000);
  return {
    index: cue.programIndex,
    programIndex: cue.programIndex,
    operatorName: cue.operatorName,
    kind,
    actionLabel: cue.actionLabel,
    timeStart: startSec,
    timeEnd: endSec,
    spBefore: cue.spBefore,
    spAfter: cue.spAfter,
    totalDamage: cue.totalDamage,
    cumulativeDamage: cue.cumulativeDamage,
    triggerSource: cue.cueBadge,
    orbHint: cue.cueBadge,
    creditedFollowUpOperator: cue.followUpOperator,
    creditedFollowUpDamage: cue.followUpDamage,
    primaryBreakdown: cue.primaryBreakdown,
    reactionBreakdown: cue.reactionBreakdown,
  };
}

export function resolvePlaybackWindow(
  solution: TierSolutionReport | null
): PlaybackWindow {
  if (!solution || solution.elapsedMs <= 0) {
    return {
      startSec: 0,
      endSec: 1,
      durationSec: 1,
      steps: [],
      rounds: [],
    };
  }
  const endSec = Math.max(0.5, solution.elapsedMs / 1000);
  const steps = solution.cues.map(cueToSimulatedStep);
  const rounds: PlaybackRoundZone[] = solution.sections.map((s) => ({
    roundKey: s.key,
    label: s.title,
    startTime: s.startElapsedMs / 1000,
    endTime: Math.max(s.startElapsedMs / 1000 + 0.1, s.endElapsedMs / 1000),
    axis: s.kind === "burst_payoff" ? "burst" : "charge",
  }));
  return {
    startSec: 0,
    endSec,
    durationSec: endSec,
    steps,
    rounds,
  };
}

function buildCueGuide(
  step: SimulatedTimelineStep,
  squad: readonly OperatorCombatLoadout[],
  mainControlOp: string
): StepOperationGuide {
  const slotIdx = squad.findIndex((s) => s.operatorName === step.operatorName);
  const slotNumber = slotIdx >= 0 ? slotIdx + 1 : 1;
  const op = getCombatOperator(step.operatorName);
  const weaponType = op?.weaponType ?? 1;
  const actionElement =
    step.primaryBreakdown?.element ??
    step.reactionBreakdown?.element ??
    op?.element ??
    "Physical";
  const isOnFieldMain = step.operatorName === mainControlOp;

  if (step.kind === "plunging_attack") {
    return {
      slotNumber,
      isOnFieldMain: true,
      weaponType,
      actionElement,
      attackSegmentCount: 0,
      beats: [
        {
          index: 0,
          subHitCount: 1,
          label: "起跳",
          keyToken: "跳",
          startFrac: 0,
          endFrac: 0.38,
          impactFrac: 0.2,
          motion: "jump_rise",
          isHeavyFinal: false,
          damageWeight: 0,
        },
        {
          index: 1,
          subHitCount: 1,
          label: "下落爆浪",
          keyToken: "下落",
          startFrac: 0.38,
          endFrac: 1,
          impactFrac: 0.52,
          motion: "plunge_slam",
          isHeavyFinal: true,
          damageWeight: 1,
          poiseHit: 20,
        },
      ],
    };
  }

  if (step.kind === "combo_skill") {
    return {
      slotNumber,
      isOnFieldMain,
      weaponType,
      actionElement,
      attackSegmentCount: 0,
      beats: [
        {
          index: 0,
          subHitCount: 1,
          label: "连携",
          keyToken: "E",
          startFrac: 0,
          endFrac: 1,
          impactFrac: 0.3,
          motion: "qte_dash",
          isHeavyFinal: true,
          damageWeight: 1,
          poiseHit: 10,
        },
      ],
    };
  }

  if (step.kind === "ultimate_skill") {
    return {
      slotNumber,
      isOnFieldMain,
      weaponType,
      actionElement,
      attackSegmentCount: 0,
      beats: [
        {
          index: 0,
          subHitCount: 0,
          label: "长按蓄力",
          keyToken: `长按${slotNumber}`,
          startFrac: 0,
          endFrac: 0.26,
          impactFrac: 0.25,
          motion: "ult_hold",
          isHeavyFinal: false,
          damageWeight: 0,
        },
        {
          index: 1,
          subHitCount: 1,
          label: "终结技",
          keyToken: "",
          startFrac: 0.26,
          endFrac: 1,
          impactFrac: 0.42,
          motion: "ult_burst",
          isHeavyFinal: true,
          damageWeight: 1,
          poiseHit: 22,
        },
      ],
    };
  }

  if (step.kind === "ultimate_p2") {
    return {
      slotNumber,
      isOnFieldMain,
      weaponType,
      actionElement,
      attackSegmentCount: 0,
      beats: [
        {
          index: 0,
          subHitCount: 1,
          label: "二段",
          keyToken: String(slotNumber),
          startFrac: 0,
          endFrac: 1,
          impactFrac: 0.35,
          motion: "ult_burst",
          isHeavyFinal: true,
          damageWeight: 1,
          poiseHit: 20,
        },
      ],
    };
  }

  if (step.kind === "liino_toggle" || step.kind === "stance_cancel") {
    return {
      slotNumber,
      isOnFieldMain,
      weaponType,
      actionElement,
      attackSegmentCount: 0,
      beats: [
        {
          index: 0,
          subHitCount: 1,
          label: "派生",
          keyToken: String(slotNumber),
          startFrac: 0,
          endFrac: 1,
          impactFrac: 0.32,
          motion: "micro_cancel",
          isHeavyFinal: false,
          damageWeight: 1,
        },
      ],
    };
  }

  if (step.kind === "wait_sp" || step.kind === "field_pickup") {
    return {
      slotNumber,
      isOnFieldMain: true,
      weaponType,
      actionElement,
      attackSegmentCount: 0,
      beats: [
        {
          index: 0,
          subHitCount: 1,
          label: step.kind === "field_pickup" ? "拾取" : "停手等待",
          keyToken: step.kind === "field_pickup" ? "拾取" : "等待",
          startFrac: 0,
          endFrac: 1,
          impactFrac: 0.5,
          motion: "footwork_wait",
          isHeavyFinal: false,
          damageWeight: 0,
        },
      ],
    };
  }

  return {
    slotNumber,
    isOnFieldMain,
    weaponType,
    actionElement,
    attackSegmentCount: 0,
    beats: [
      {
        index: 0,
        subHitCount: 1,
        label: "战技",
        keyToken: String(slotNumber),
        startFrac: 0,
        endFrac: 1,
        impactFrac: 0.32,
        motion: "skill_cast",
        isHeavyFinal: false,
        damageWeight: 1,
      },
    ],
  };
}

function findKeyframeAt(
  keyframes: readonly HudKeyframe[],
  timeMs: number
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

function resolveMedallionIcon(opName: string, iconSlot: string): string {
  const op = getCombatOperator(opName);
  if (!op) return "/images/status/icon_term_ba_vulnerable.png";
  if (iconSlot === "ultimate") return op.skills.ultimate.icon;
  if (iconSlot === "combo") return op.skills.combo.icon;
  if (iconSlot === "attack") return op.skills.attack.icon;
  return op.skills.battle.icon;
}

export function interpolatePlaybackFrame(
  solution: TierSolutionReport | null,
  window: PlaybackWindow,
  squad: readonly OperatorCombatLoadout[],
  mainControlOp: string,
  rawTimeSec: number,
  targetMaxHp = 1_500_000
): PlaybackFrameSnapshot {
  const timeSec = clamp(rawTimeSec, window.startSec, window.endSec);
  const timeMs = timeSec * 1000;
  const progressPct =
    window.durationSec > 0
      ? clamp(((timeSec - window.startSec) / window.durationSec) * 100, 0, 100)
      : 0;

  if (!solution) {
    return {
      timeSec,
      combatTimeSec: timeSec,
      progressPct,
      activeStep: null,
      prevStep: null,
      nextStep: null,
      operation: null,
      activeBeat: null,
      activeBeatLocalProgress: 0,
      litComboPrompts: [],
      recentKeys: [],
      hitPulse: 0,
      isHeavyImpactMoment: false,
      consumedStacksFlash: null,
      stepProgress: 0,
      stepRemainingSec: 0,
      liveSp: 200,
      liveUltPctByOp: {},
      liveCumulativeDamage: 0,
      liveStepDamage: 0,
      liveBeatDamage: 0,
      liveDps: 0,
      liveHpRemainingPct: 100,
      liveHpCutPct: 0,
      livePoisePct: 100,
      liveHud: EMPTY_HUD_SNAPSHOT,
      liveMainControlOp: mainControlOp,
      ultHoldProgress: 0,
      enemyVisual: EMPTY_ENEMY_VISUAL,
    };
  }

  const ml = solution.multiLane;
  const kf = findKeyframeAt(ml.hudKeyframes, timeMs);
  const combatTimeSec = kf ? kf.combatMs / 1000 : timeSec;

  // Interpolate natural SP recovery between keyframes when not inside cinematic freeze
  const inCinematic = ml.cinematicSpans.some(
    (c) => timeMs >= c.startElapsedMs && timeMs <= c.endElapsedMs
  );
  const dtFromKfSec = kf && !inCinematic ? Math.max(0, (timeMs - kf.elapsedMs) / 1000) : 0;
  const liveSp = kf ? clamp(kf.sp + dtFromKfSec * 8.0, 0, 300) : 200;

  const liveUltPctByOp: Record<string, number> = {};
  squad.forEach((slot, idx) => {
    if (!kf) {
      liveUltPctByOp[slot.operatorName] = 0;
      return;
    }
    const cap = Math.max(1, kf.ultMax[idx] ?? 100);
    const cur = kf.ultEnergy[idx] ?? 0;
    liveUltPctByOp[slot.operatorName] = clamp((cur / cap) * 100, 0, 100);
  });

  // Cumulative damage & recent hit flash from real hit ticks
  let liveCumulativeDamage = 0;
  let liveBeatDamage = 0;
  let hitPulse = 0;
  let isHeavyImpactMoment = false;
  for (const hit of ml.hits) {
    if (hit.elapsedMs <= timeMs + 1) {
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
    } else {
      break;
    }
  }

  const liveDps = timeSec > 0.15 ? liveCumulativeDamage / timeSec : solution.elapsedDps;
  const liveHpCutPct =
    targetMaxHp > 0 ? (liveCumulativeDamage / targetMaxHp) * 100 : solution.hpCutPct;
  const liveHpRemainingPct = clamp(100 - liveHpCutPct, 0, 100);

  // Active cue step vs continuous controller normal attack stage
  let activeCueIdx = -1;
  for (let i = 0; i < window.steps.length; i++) {
    const st = window.steps[i];
    if (timeSec >= st.timeStart && timeSec <= st.timeEnd) {
      activeCueIdx = i;
    }
  }

  let activeStep: SimulatedTimelineStep | null = null;
  let prevStep: SimulatedTimelineStep | null = null;
  let nextStep: SimulatedTimelineStep | null = null;
  let operation: StepOperationGuide | null = null;
  let activeBeat: PlaybackSubBeat | null = null;
  let activeBeatLocalProgress = 0;
  let stepProgress = 0;
  let stepRemainingSec = 0;
  let ultHoldProgress = 0;

  if (activeCueIdx >= 0) {
    activeStep = window.steps[activeCueIdx];
    prevStep = activeCueIdx > 0 ? window.steps[activeCueIdx - 1] : null;
    nextStep =
      activeCueIdx + 1 < window.steps.length
        ? window.steps[activeCueIdx + 1]
        : null;
    const dur = Math.max(0.08, activeStep.timeEnd - activeStep.timeStart);
    stepProgress = clamp((timeSec - activeStep.timeStart) / dur, 0, 1);
    stepRemainingSec = Math.max(0, activeStep.timeEnd - timeSec);
    operation = buildCueGuide(activeStep, squad, solution.mainControlOperator);
    activeBeat =
      operation.beats.find(
        (b) => stepProgress >= b.startFrac && stepProgress <= b.endFrac
      ) ?? operation.beats[operation.beats.length - 1];
    if (activeBeat) {
      const span = Math.max(0.05, activeBeat.endFrac - activeBeat.startFrac);
      activeBeatLocalProgress = clamp(
        (stepProgress - activeBeat.startFrac) / span,
        0,
        1
      );
      if (activeBeat.motion === "ult_hold") {
        ultHoldProgress = activeBeatLocalProgress;
      }
    }
  } else {
    // Project active controller normal-attack stage from bottom lane
    const chainStage = ml.controllerChains.find(
      (c) => timeMs >= c.startElapsedMs && timeMs <= c.endElapsedMs
    );
    const nextIdx = window.steps.findIndex((s) => s.timeStart > timeSec);
    nextStep = nextIdx >= 0 ? window.steps[nextIdx] : null;
    prevStep =
      nextIdx > 0
        ? window.steps[nextIdx - 1]
        : nextIdx < 0 && window.steps.length > 0
          ? window.steps[window.steps.length - 1]
          : null;

    if (chainStage) {
      const startS = chainStage.startElapsedMs / 1000;
      const endS = Math.max(startS + 0.1, chainStage.endElapsedMs / 1000);
      stepProgress = clamp((timeSec - startS) / (endS - startS), 0, 1);
      stepRemainingSec = Math.max(0, endS - timeSec);
      const slotNumber = chainStage.slot + 1;
      const opMeta = getCombatOperator(chainStage.operatorName);
      const elem: CombatElement = chainStage.isEnhancedForm
        ? (opMeta?.element ?? "Physical")
        : "Physical";
      const stageNum = Math.max(1, chainStage.stageIndex);
      const beat: PlaybackSubBeat = {
        index: 0,
        segmentNumber: stageNum,
        subHitCount: 1,
        label: chainStage.isFinalStrike
          ? `第${stageNum}段 重击`
          : `普攻${stageNum}段`,
        keyToken: chainStage.isFinalStrike ? "重" : "A",
        startFrac: 0,
        endFrac: 1,
        impactFrac: 0.55,
        motion: chainStage.isFinalStrike ? "heavy_strike" : "light_slash",
        isHeavyFinal: chainStage.isFinalStrike,
        damageWeight: 1,
      };
      activeStep = {
        index: prevStep?.index ?? 0,
        programIndex: null,
        operatorName: chainStage.operatorName,
        kind: "attack_chain",
        actionLabel: beat.label,
        timeStart: startS,
        timeEnd: endS,
        spBefore: liveSp,
        spAfter: liveSp,
        totalDamage: chainStage.damage,
        cumulativeDamage: liveCumulativeDamage,
        triggerSource: "驻场主控连段",
      };
      operation = {
        slotNumber,
        isOnFieldMain: true,
        weaponType: opMeta?.weaponType ?? 1,
        actionElement: elem,
        attackSegmentCount: chainStage.totalStages,
        beats: [beat],
      };
      activeBeat = beat;
      activeBeatLocalProgress = stepProgress;
    }
  }

  // Recent key history tokens (normal attacks + player button cues)
  const recentKeys: RecentKeyToken[] = [];
  for (const c of ml.controllerChains) {
    if (c.startElapsedMs > timeMs) break;
    if (timeMs - c.startElapsedMs > 9000) continue;
    recentKeys.push({
      id: `ch-${c.startElapsedMs}`,
      key: c.isFinalStrike ? "重" : "A",
      category: c.isFinalStrike ? "heavy" : "attack",
      operatorName: c.operatorName,
      actionTag: c.isFinalStrike ? "重击" : `A${Math.max(1, c.stageIndex)}`,
      slotNumber: c.slot + 1,
      timeSec: c.startElapsedMs / 1000,
      isLatest: false,
    });
  }
  for (const cue of solution.cues) {
    if (cue.pressElapsedMs > timeMs) break;
    if (timeMs - cue.pressElapsedMs > 12000) continue;
    const sNum = cue.slot + 1;
    let cat: KeyTokenCategory = "skill";
    let key = String(sNum);
    let tag = "战技";
    if (cue.action === "combo") {
      cat = "combo";
      key = "E";
      tag = "连携";
    } else if (cue.action === "ultimate") {
      cat = "ult";
      key = `长按${sNum}`;
      tag = "终结";
    } else if (cue.action === "ultimate_p2") {
      cat = "ult";
      key = String(sNum);
      tag = "二段";
    } else if (cue.action === "plunge") {
      cat = "heavy";
      key = "下落";
      tag = "下落";
    } else if (cue.action === "hold") {
      cat = "wait";
      key = "等";
      tag = cue.actionLabel;
    } else if (cue.action === "pickup") {
      cat = "move";
      key = "拾取";
      tag = "拾取";
    }
    recentKeys.push({
      id: `cue-${cue.programIndex}`,
      key,
      category: cat,
      operatorName: cue.operatorName,
      actionTag: tag,
      slotNumber: sNum,
      timeSec: cue.pressElapsedMs / 1000,
      isLatest: false,
    });
  }
  recentKeys.sort((a, b) => a.timeSec - b.timeSec);
  const trimmedKeys = recentKeys.slice(-14);
  if (trimmedKeys.length > 0) {
    trimmedKeys[trimmedKeys.length - 1] = {
      ...trimmedKeys[trimmedKeys.length - 1],
      isLatest: true,
    };
  }

  // Lit QTE combo prompts from active HudKeyframe + firing combo cues
  const litComboPrompts: LitComboPrompt[] = [];
  if (activeStep?.kind === "combo_skill") {
    const op = getCombatOperator(activeStep.operatorName);
    const sIdx = squad.findIndex(
      (s) => s.operatorName === activeStep!.operatorName
    );
    litComboPrompts.push({
      stepIndex: activeStep.index,
      operatorName: activeStep.operatorName,
      slotNumber: sIdx >= 0 ? sIdx + 1 : 1,
      skillName: op?.skills.combo.name ?? activeStep.actionLabel,
      skillIcon: resolveStepSkillIcon(
        activeStep.operatorName,
        "combo_skill",
        activeStep.actionLabel
      ),
      element: op?.element ?? "Physical",
      triggerSource: activeStep.triggerSource,
      state: "firing",
      progress: stepProgress,
      isPrimaryNextE: true,
    });
  } else if (kf) {
    kf.prompts.forEach((p, pIdx) => {
      const op = getCombatOperator(p.operatorName);
      const nextComboStep = window.steps.find(
        (s) =>
          s.timeStart >= timeSec - 0.05 &&
          s.kind === "combo_skill" &&
          s.operatorName === p.operatorName
      );
      litComboPrompts.push({
        stepIndex: nextComboStep?.index ?? (prevStep?.index ?? 0),
        operatorName: p.operatorName,
        slotNumber: p.slot + 1,
        skillName: op?.skills.combo.name ?? "连携技",
        skillIcon: resolveStepSkillIcon(p.operatorName, "combo_skill"),
        element: op?.element ?? "Physical",
        triggerSource: p.reason,
        state: "ready",
        progress: clamp(p.remainSec / 4.0, 0.15, 1),
        isPrimaryNextE: pIdx === 0,
      });
    });
  }

  // Build HUD snapshot & enemy visual from keyframe + active buff spans
  const activeBuffs = ml.buffSpans.filter(
    (b) => timeMs >= b.startElapsedMs && timeMs <= b.endElapsedMs
  );
  const mechanisms: OperatorMechanismBadge[] = (kf?.medallions ?? []).map(
    (m) => ({
      operatorName: m.operatorName,
      element: m.element,
      label: m.label,
      valueText: m.valueText,
      icon: resolveMedallionIcon(m.operatorName, m.iconSlot),
      isPrimaryGauge: true,
      stacks: m.stacks,
      maxStacks: m.maxStacks,
      remainSec: m.remainSec,
      totalSec: m.totalSec,
    })
  );

  const hudBuffChips = activeBuffs.slice(0, 7).map((b) => {
    const ownerName =
      b.ownerSlot != null ? squad[b.ownerSlot]?.operatorName : undefined;
    const elem = b.element ?? "Physical";
    const totalSec = Math.max(0.5, (b.endElapsedMs - b.startElapsedMs) / 1000);
    const remainSec = Math.max(0, (b.endElapsedMs - timeMs) / 1000);
    return {
      id: `${b.key}-${b.startElapsedMs}`,
      label: `${b.label} ${b.valueLabel}`.trim(),
      icon: ownerName
        ? resolveMedallionIcon(ownerName, "ultimate")
        : "/images/status/icon_term_ba_vulnerable.png",
      accent:
        elem === "Physical" ? "#cbd5e1" : (ELEMENT_COLORS[elem] ?? "#ebe028"),
      remainSec,
      totalSec,
    };
  });

  const activeUltDurations: StepHudSnapshot["activeUltDurations"] = {};
  if (kf?.ultWindows && kf.ultWindows.length > 0) {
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
      if (b.ownerSlot == null) continue;
      if (b.category === "amp" || b.category === "field") {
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
  }

  const battleSkillOverride: StepHudSnapshot["battleSkillOverride"] = {};
  const battleReadyByOp: Record<string, boolean> = {};
  let jueP2: StepHudSnapshot["jueP2"] | undefined;

  if (kf?.skillStates && kf.skillStates.length > 0) {
    for (const sk of kf.skillStates) {
      battleReadyByOp[sk.operatorName] = sk.battleReady;
      const opMeta = getCombatOperator(sk.operatorName);
      const baseBattleName = opMeta?.skills.battle.name;
      if (sk.battleLabel && baseBattleName && sk.battleLabel !== baseBattleName) {
        battleSkillOverride[sk.operatorName] = {
          label: sk.battleLabel,
          icon: resolveStepSkillIcon(
            sk.operatorName,
            "battle_skill",
            sk.battleLabel
          ),
          highlight: sk.battleReady,
        };
      }
      if (sk.p2Active) {
        jueP2 = {
          active: true,
          clusterHits: Math.min(2, sk.p2ProgressHits),
          p2Ready: sk.p2Ready,
          windowRemainSec: Math.max(0, sk.p2RemainSec - dtFromKfSec),
          windowTotalSec: Math.max(1, sk.p2TotalSec),
        };
      }
    }
  }

  const en = kf?.enemy;
  const inflictElement =
    en?.inflictElem && en.inflictElem !== "Physical" ? en.inflictElem : null;
  const vulnLabels = activeBuffs
    .filter((b) => b.category === "vuln" || b.category === "fragile")
    .map((b) => `${b.label}${b.valueLabel ? ` ${b.valueLabel}` : ""}`);

  const enemyVisual: StepEnemySnapshot = en
    ? {
        inflictElement,
        inflictStacks: en.inflictStacks,
        armorBreakStacks: en.armorBreakStacks,
        isStaggered: en.staggerRemainSec > 0.01,
        isFrozen: en.frozenRemainSec > 0.01,
        isBurning: en.burningRemainSec > 0.01,
        isConduct: en.conductRemainSec > 0.01,
        isOmniConduct: Boolean(en.conductIsOmni),
        conductLevel: en.conductLevel,
        isCorrupt: en.corruptRemainSec > 0.01,
        corruptResShred:
          en.corruptRemainSec > 0.01
            ? Math.round((en.corruptShred ?? 0.12) * 100)
            : 0,
        fractureBonus:
          en.fractureRemainSec > 0.01 ? (en.fractureVuln ?? 0.24) : 0,
        hasJsspsiInkPool: en.damagePoolRemainSec > 0.01,
        jsspsiInkPoolText:
          en.damagePoolRemainSec > 0.01
            ? `笔意记录 ${Math.round(en.damagePoolAmount)}`
            : "",
        hasTangWaterField: Boolean(en.hasWaterField),
        hasJueMatrix: Boolean(en.hasArcaneMatrix ?? jueP2?.active),
        hasJuePrison: activeBuffs.some((b) => b.key.includes("prison") || b.label.includes("囹圄")),
        hasEndminCrystal: Boolean(en.hasOriginiumCrystal),
        hasBoundaBomb: activeBuffs.some((b) => b.label.includes("炸弹")),
        hasMiminoUnit: Boolean(
          kf?.medallions.some(
            (m) => resolveOperatorId(m.operatorName) === OPERATOR_ID.mimino
          )
        ),
        mingheYinleiStacks:
          kf?.medallions.find(
            (m) => resolveOperatorId(m.operatorName) === OPERATOR_ID.argent_flow
          )?.stacks ?? 0,
        hasRossiClaw: activeBuffs.some((b) => b.key.includes("rossi") || b.label.includes("爪印")),
        vulnLabels,
      }
    : EMPTY_ENEMY_VISUAL;

  const livePoisePct = en ? clamp(en.poiseRatio * 100, 0, 100) : 100;

  return {
    timeSec,
    combatTimeSec,
    progressPct,
    activeStep,
    prevStep,
    nextStep,
    operation,
    activeBeat,
    activeBeatLocalProgress,
    litComboPrompts,
    recentKeys: trimmedKeys,
    hitPulse,
    isHeavyImpactMoment,
    consumedStacksFlash: null,
    stepProgress,
    stepRemainingSec,
    liveSp,
    liveUltPctByOp,
    liveCumulativeDamage,
    liveStepDamage: activeStep?.totalDamage ?? 0,
    liveBeatDamage,
    liveDps,
    liveHpRemainingPct,
    liveHpCutPct,
    livePoisePct,
    liveHud: {
      mechanisms,
      hudBuffChips,
      jueP2,
      activeUltDurations,
      battleSkillOverride,
      battleReadyByOp,
    },
    liveMainControlOp: solution.mainControlOperator || mainControlOp,
    ultHoldProgress,
    enemyVisual,
  };
}
