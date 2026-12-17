import {
  COMBAT_CATALOG,
  ELEMENT_LABELS,
  formatSpBars,
  resolveStepSkillIcon,
  type CombatElement,
  type StartMode,
} from "./catalog";
import type {
  RotationRoundSummary,
  SingleModeSimulationResult,
} from "./evaluate";
import type { OperatorCombatLoadout } from "./panel";
import {
  SP_NATURAL_REGEN_PER_SEC,
  type RotationAxis,
  type SimulatedTimelineStep,
  type StepHudSnapshot,
} from "./runtime";

export const PLAYBACK_SPEED_OPTIONS = [0.5, 1, 1.5, 2] as const;
export type PlaybackSpeed = (typeof PLAYBACK_SPEED_OPTIONS)[number];

export interface PlaybackWindow {
  startSec: number;
  endSec: number;
  durationSec: number;
  steps: readonly SimulatedTimelineStep[];
  rounds: readonly RotationRoundSummary[];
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
  /** 1-based attack segment index (1..N) for attack_chain beats */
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
  /** 0..1 progress (ring pulse when ready, activation burst when firing) */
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
  slotNumber: number;
  timeSec: number;
  isLatest: boolean;
}

export interface ParsedEnemyVisualState {
  inflictElement: CombatElement | null;
  inflictStacks: number;
  armorBreakStacks: number;
  isStaggered: boolean;
  hasTangWaterField: boolean;
  hasJueMatrix: boolean;
  hasJsspsiInkPool: boolean;
  isFrozen: boolean;
  isBurning: boolean;
  isConduct: boolean;
  isCorrupt: boolean;
  anomalyTags: string[];
  fieldAndDebuffTags: string[];
}

export interface PlaybackFrameSnapshot {
  timeSec: number;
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
  /** 0..1 long-press hold progress during Ultimate initiation, or 0 otherwise */
  ultHoldProgress: number;
  liveEnemyBadges: readonly string[];
  enemyVisual: ParsedEnemyVisualState;
}

function clamp(v: number, lo: number, hi: number): number {
  return Math.max(lo, Math.min(hi, v));
}

function easeOutCubic(x: number): number {
  const t = clamp(x, 0, 1);
  return 1 - (1 - t) * (1 - t) * (1 - t);
}

interface RawAttackSegment {
  scale: number;
  subHits: number;
  poise: number;
  atb: number;
}

function extractOperatorAttackSegments(
  operatorName: string,
  attackLevel = 12
): RawAttackSegment[] {
  const op = COMBAT_CATALOG.operators[operatorName];
  const lvIdx = clamp(Math.round(attackLevel) - 1, 0, 11);
  if (!op) {
    return [
      { scale: 0.45, subHits: 1, poise: 0, atb: 0 },
      { scale: 0.55, subHits: 1, poise: 0, atb: 0 },
      { scale: 0.65, subHits: 1, poise: 0, atb: 0 },
      { scale: 1.15, subHits: 1, poise: 18, atb: 19 },
    ];
  }
  const segs: RawAttackSegment[] = [];
  for (const sub of op.skills.attack.subSkills) {
    if (sub.id.includes("plunging") || sub.id.includes("power")) continue;
    if (!sub.id.startsWith("attack")) continue;
    const lv = sub.levels[lvIdx] ?? sub.levels[sub.levels.length - 1] ?? {};
    const disp = lv.display_atk_scale ?? lv.atk_scale ?? 0.5;
    const single = lv.atk_scale ?? disp;
    const subHits =
      single > 0.01 && disp > single * 1.45
        ? clamp(Math.round(disp / single), 2, 6)
        : 1;
    segs.push({
      scale: disp,
      subHits,
      poise: lv.poise ?? lv.attack_poise ?? 0,
      atb: lv.atb ?? 0,
    });
  }
  if (segs.length === 0) {
    return [
      { scale: 0.45, subHits: 1, poise: 0, atb: 0 },
      { scale: 0.55, subHits: 1, poise: 0, atb: 0 },
      { scale: 0.65, subHits: 1, poise: 0, atb: 0 },
      { scale: 1.15, subHits: 1, poise: 18, atb: 19 },
    ];
  }
  const last = segs[segs.length - 1];
  if (last.poise <= 0) last.poise = 17;
  if (last.atb <= 0) last.atb = 18;
  return segs;
}

export function resolveStepActionElement(
  step: SimulatedTimelineStep
): CombatElement {
  if (step.primaryBreakdown) {
    return step.primaryBreakdown.element;
  }
  if (step.reactionBreakdown) {
    return step.reactionBreakdown.element;
  }
  const op = COMBAT_CATALOG.operators[step.operatorName];
  if (!op) return "Physical";
  if (
    (step.kind === "attack_chain" || step.kind === "plunging_attack") &&
    op.skills.attack.desc.includes("物理伤害") &&
    !step.actionLabel.includes("魔剑")
  ) {
    return "Physical";
  }
  return op.element;
}

export function buildStepOperationGuide(
  step: SimulatedTimelineStep,
  squad: readonly OperatorCombatLoadout[],
  mainControlOp: string
): StepOperationGuide {
  const slotIdx = squad.findIndex((s) => s.operatorName === step.operatorName);
  const slotNumber = slotIdx >= 0 ? slotIdx + 1 : 1;
  const loadout = slotIdx >= 0 ? squad[slotIdx] : squad[0];
  const op = COMBAT_CATALOG.operators[step.operatorName];
  const weaponType = op?.weaponType ?? 1;
  const actionElement = resolveStepActionElement(step);
  const isOnFieldMain = step.operatorName === mainControlOp;
  const stepDur = Math.max(0.05, step.timeEnd - step.timeStart);

  if (step.kind === "attack_chain") {
    if (step.actionLabel.includes("小嘀嗒强化连射")) {
      return {
        slotNumber,
        isOnFieldMain,
        weaponType,
        actionElement,
        attackSegmentCount: 4,
        beats: [0, 1, 2, 3].map((idx) => ({
          index: idx,
          segmentNumber: idx + 1,
          subHitCount: 2,
          label: `连射${idx + 1}`,
          keyToken: idx === 0 ? "连射" : "A",
          startFrac: idx * 0.25,
          endFrac: (idx + 1) * 0.25,
          impactFrac: idx * 0.25 + 0.11,
          motion: "light_slash" as const,
          isHeavyFinal: false,
          damageWeight: 0.25,
        })),
      };
    }

    if (step.actionLabel.includes("冷冻终结重击")) {
      return {
        slotNumber,
        isOnFieldMain,
        weaponType,
        actionElement,
        attackSegmentCount: 2,
        beats: [
          {
            index: 0,
            segmentNumber: 1,
            subHitCount: 2,
            label: "收尾连射",
            keyToken: "A",
            startFrac: 0,
            endFrac: 0.42,
            impactFrac: 0.2,
            motion: "light_slash",
            isHeavyFinal: false,
            damageWeight: 0.18,
          },
          {
            index: 1,
            segmentNumber: 2,
            subHitCount: 1,
            label: "终结重击",
            keyToken: "终结重",
            startFrac: 0.42,
            endFrac: 1.0,
            impactFrac: 0.56,
            motion: "heavy_strike",
            isHeavyFinal: true,
            damageWeight: 0.82,
            poiseHit: 22,
            spBurstGain: Math.max(0, step.spAfter - step.spBefore),
          },
        ],
      };
    }

    const isInstantHeavy = step.actionLabel.includes("科技连击");
    if (isInstantHeavy) {
      return {
        slotNumber,
        isOnFieldMain,
        weaponType,
        actionElement,
        attackSegmentCount: 1,
        beats: [
          {
            index: 0,
            segmentNumber: 1,
            subHitCount: 1,
            label: "瞬发重击",
            keyToken: "重",
            startFrac: 0,
            endFrac: 1,
            impactFrac: 0.26,
            motion: "heavy_strike",
            isHeavyFinal: true,
            damageWeight: 1,
            poiseHit: 18,
            spBurstGain: Math.max(0, step.spAfter - step.spBefore),
          },
        ],
      };
    }

    const isZhuangUlt3Hit = step.actionLabel.includes("天理合真");
    const isLaevatUlt4Hit = step.actionLabel.includes("魔剑");
    let segs = extractOperatorAttackSegments(
      step.operatorName,
      loadout?.skillLevels[0] ?? 12
    );
    if (isZhuangUlt3Hit) {
      segs = [
        { scale: 1.5, subHits: 1, poise: 0, atb: 0 },
        { scale: 2.1, subHits: 2, poise: 0, atb: 0 },
        { scale: 3.0, subHits: 1, poise: 18, atb: 20 },
      ];
    } else if (isLaevatUlt4Hit) {
      segs = [
        { scale: 1.46, subHits: 1, poise: 0, atb: 0 },
        { scale: 1.82, subHits: 1, poise: 0, atb: 0 },
        { scale: 2.6, subHits: 2, poise: 0, atb: 0 },
        { scale: 4.56, subHits: 1, poise: 24, atb: 22 },
      ];
    }

    const segCount = segs.length;
    const totalScale = Math.max(
      0.1,
      segs.reduce((acc, s) => acc + s.scale, 0)
    );
    const lightCount = Math.max(1, segCount - 1);
    // Natural, unhurried Endfield normal-attack pacing across 0.00..0.72, windup 0.72..0.80, heavy climax 0.80..1.00
    const lightTotalSpan = 0.72;
    const weights = segs
      .slice(0, lightCount)
      .map((s) => (s.subHits > 1 ? 1.16 : 1.0));
    const weightSum = weights.reduce((a, b) => a + b, 0);
    const beats: PlaybackSubBeat[] = [];

    let cursor = 0;
    for (let i = 0; i < lightCount; i++) {
      const s = segs[i];
      const span = (weights[i] / weightSum) * lightTotalSpan;
      const startFrac = cursor;
      const endFrac = cursor + span;
      cursor = endFrac;
      beats.push({
        index: i,
        segmentNumber: i + 1,
        subHitCount: s.subHits,
        label: `普攻${i + 1}段`,
        keyToken: "A",
        startFrac,
        endFrac,
        impactFrac: startFrac + span * 0.44,
        motion: "light_slash",
        isHeavyFinal: false,
        damageWeight: s.scale / totalScale,
      });
    }

    const finalSeg = segs[segCount - 1];
    beats.push({
      index: lightCount,
      segmentNumber: segCount,
      subHitCount: 1,
      label: "重击蓄力",
      keyToken: "",
      startFrac: lightTotalSpan,
      endFrac: 0.8,
      impactFrac: 0.79,
      motion: "heavy_windup",
      isHeavyFinal: false,
      damageWeight: 0,
    });
    beats.push({
      index: lightCount + 1,
      segmentNumber: segCount,
      subHitCount: finalSeg.subHits,
      label: `第${segCount}段 重击`,
      keyToken: "重",
      startFrac: 0.8,
      endFrac: 1.0,
      impactFrac: 0.82,
      motion: "heavy_strike",
      isHeavyFinal: true,
      damageWeight: finalSeg.scale / totalScale,
      poiseHit: finalSeg.poise,
      spBurstGain: finalSeg.atb,
    });

    return {
      slotNumber,
      isOnFieldMain,
      weaponType,
      actionElement,
      attackSegmentCount: segCount,
      beats,
    };
  }

  if (step.kind === "plunging_attack") {
    const triggersTangWave = step.creditedFollowUpOperator === "汤汤";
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
          label: "起跳",
          keyToken: "跳",
          startFrac: 0,
          endFrac: 0.42,
          impactFrac: 0.2,
          motion: "jump_rise",
          isHeavyFinal: false,
          damageWeight: 0,
        },
        {
          index: 1,
          subHitCount: 1,
          label: triggersTangWave ? "下落爆浪" : "下落",
          keyToken: "下落",
          startFrac: 0.42,
          endFrac: 1.0,
          impactFrac: 0.5,
          motion: "plunge_slam",
          isHeavyFinal: true,
          damageWeight: 1,
          poiseHit: triggersTangWave ? 20 : 10,
        },
      ],
    };
  }

  if (step.kind === "battle_skill") {
    const forcedWait = step.diag?.forcedSpWaitSec ?? 0;
    const waitFrac =
      forcedWait > 0.05 && forcedWait < stepDur
        ? clamp(forcedWait / stepDur, 0.12, 0.75)
        : 0;
    const beats: PlaybackSubBeat[] = [];
    if (waitFrac > 0) {
      beats.push({
        index: 0,
        subHitCount: 1,
        label: "等技力",
        keyToken: "走位",
        startFrac: 0,
        endFrac: waitFrac,
        impactFrac: waitFrac * 0.5,
        motion: "footwork_wait",
        isHeavyFinal: false,
        damageWeight: 0,
      });
    }
    beats.push({
      index: beats.length,
      subHitCount: 1,
      label: "战技",
      keyToken: String(slotNumber),
      startFrac: waitFrac,
      endFrac: 1.0,
      impactFrac: waitFrac + (1 - waitFrac) * 0.32,
      motion: "skill_cast",
      isHeavyFinal: false,
      damageWeight: 1,
    });

    return {
      slotNumber,
      isOnFieldMain,
      weaponType,
      actionElement,
      attackSegmentCount: 0,
      beats,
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
          endFrac: 0.3,
          impactFrac: 0.29,
          motion: "ult_hold",
          isHeavyFinal: false,
          damageWeight: 0,
        },
        {
          index: 1,
          subHitCount: 1,
          label: "终结技",
          keyToken: "",
          startFrac: 0.3,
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

  if (step.kind === "stance_cancel" || step.kind === "liino_toggle") {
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
          label: step.operatorName === "祀" ? "收笔" : "开关",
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

  if (step.kind === "field_pickup") {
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
          label: "拾取",
          keyToken: "拾取",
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

  const isInkWait =
    step.orbHint === "笔意结算" || step.actionLabel.includes("笔意");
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
        label: isInkWait ? "等笔意炸" : `攒至${formatSpBars(step.spAfter)}`,
        keyToken: "走位",
        startFrac: 0,
        endFrac: 1,
        impactFrac: isInkWait ? 0.92 : 0.5,
        motion: "footwork_wait",
        isHeavyFinal: isInkWait && step.totalDamage > 0,
        damageWeight: step.totalDamage > 0 ? 1 : 0,
      },
    ],
  };
}

function collectRecentKeyTokens(
  steps: readonly SimulatedTimelineStep[],
  uptoLocalIdx: number,
  squad: readonly OperatorCombatLoadout[],
  mainControlOp: string,
  timeSec: number,
  maxTokens = 16
): RecentKeyToken[] {
  const tokens: RecentKeyToken[] = [];
  const startScan = Math.max(0, uptoLocalIdx - 12);

  for (let i = startScan; i <= uptoLocalIdx; i++) {
    const st = steps[i];
    if (!st || timeSec + 1e-5 < st.timeStart) break;
    const guide = buildStepOperationGuide(st, squad, mainControlOp);
    const dur = Math.max(0.05, st.timeEnd - st.timeStart);

    for (const beat of guide.beats) {
      if (!beat.keyToken) continue;
      const beatTime = st.timeStart + beat.startFrac * dur;
      if (timeSec + 1e-5 < beatTime) break;

      let category: KeyTokenCategory = "skill";
      if (st.kind === "combo_skill") category = "combo";
      else if (st.kind === "ultimate_skill" || st.kind === "ultimate_p2") {
        category = "ult";
      } else if (st.kind === "attack_chain") {
        category = beat.isHeavyFinal ? "heavy" : "attack";
      } else if (st.kind === "plunging_attack") {
        category = beat.isHeavyFinal ? "heavy" : "move";
      } else if (st.kind === "wait_sp" || st.kind === "field_pickup") {
        category = "wait";
      }

      tokens.push({
        id: `${st.index}-${beat.index}`,
        key: beat.keyToken,
        category,
        operatorName: st.operatorName,
        slotNumber: guide.slotNumber,
        timeSec: beatTime,
        isLatest: false,
      });
    }
  }

  const sliced = tokens.slice(-maxTokens);
  if (sliced.length > 0) {
    sliced[sliced.length - 1] = {
      ...sliced[sliced.length - 1],
      isLatest: true,
    };
  }
  return sliced;
}

function collectLitComboPrompts(
  steps: readonly SimulatedTimelineStep[],
  localIdx: number,
  activeStep: SimulatedTimelineStep,
  activeGuide: StepOperationGuide,
  stepProgress: number,
  squad: readonly OperatorCombatLoadout[]
): LitComboPrompt[] {
  const prompts: LitComboPrompt[] = [];
  const seenOps = new Set<string>();

  const pushPrompt = (
    st: SimulatedTimelineStep,
    state: "ready" | "firing",
    progress: number,
    isPrimaryNextE: boolean
  ) => {
    if (seenOps.has(st.operatorName)) return;
    seenOps.add(st.operatorName);
    const sIdx = squad.findIndex((s) => s.operatorName === st.operatorName);
    const op = COMBAT_CATALOG.operators[st.operatorName];
    const isRossiP2 =
      st.operatorName === "洛茜" &&
      (st.actionLabel.includes("二段") || st.triggerSource.includes("二段"));
    prompts.push({
      stepIndex: st.index,
      operatorName: st.operatorName,
      slotNumber: sIdx >= 0 ? sIdx + 1 : 1,
      skillName: isRossiP2
        ? "燎影时刻 二段"
        : (op?.skills.combo.name ?? st.actionLabel),
      skillIcon: resolveStepSkillIcon(
        st.operatorName,
        "combo_skill",
        st.actionLabel
      ),
      element: op?.element ?? "Physical",
      triggerSource: st.triggerSource,
      state,
      progress,
      isPrimaryNextE,
    });
  };

  if (activeStep.kind === "combo_skill") {
    const immediateNext = steps[localIdx + 1];
    const hasSameOpStage2FollowUp =
      immediateNext?.kind === "combo_skill" &&
      immediateNext.operatorName === activeStep.operatorName &&
      (immediateNext.actionLabel.includes("二段") ||
        immediateNext.triggerSource.includes("二段"));

    // Unified QTE circle ripples & consumes cleanly on E press (0..0.42 of cast); if 洛茜 二段 follows immediately, transition cleanly to Stage 2 ready at 0.30!
    if (
      stepProgress <= (hasSameOpStage2FollowUp ? 0.3 : 0.42)
    ) {
      pushPrompt(
        activeStep,
        "firing",
        clamp(stepProgress / (hasSameOpStage2FollowUp ? 0.3 : 0.42), 0, 1),
        true
      );
    }
    // Downstream chained combos: co-triggered combos stay lit from t=0; reaction-triggered combos (e.g. 祀 墨龙 after 别礼 consumes Cryst, or 洛茜 二段 after 一段) light up right as the hit lands!
    let firstDownstream = true;
    for (let j = localIdx + 1; j < steps.length; j++) {
      const nxt = steps[j];
      if (nxt.kind !== "combo_skill") break;
      const isStage2SameOp =
        nxt.operatorName === activeStep.operatorName &&
        (nxt.actionLabel.includes("二段") || nxt.triggerSource.includes("二段"));
      const waitsForCurrentConsume =
        isStage2SameOp ||
        nxt.triggerSource.includes("消耗") ||
        nxt.triggerSource.includes("友方连携");
      const gateFrac = isStage2SameOp ? 0.3 : 0.26;
      if (waitsForCurrentConsume && stepProgress < gateFrac) {
        break;
      }
      if (!firstDownstream && waitsForCurrentConsume) {
        break;
      }
      const appear = waitsForCurrentConsume
        ? clamp((stepProgress - gateFrac) / 0.22, 0, 1)
        : 1;
      pushPrompt(
        nxt,
        "ready",
        appear,
        firstDownstream && stepProgress > gateFrac - 0.02
      );
      firstDownstream = false;
    }
    return prompts;
  }

  // Non-combo step: as soon as its hit/Final Strike lands, upcoming triggered combos LIGHT UP ON SCREEN!
  const lastBeat = activeGuide.beats[activeGuide.beats.length - 1];
  const triggerMoment = lastBeat?.impactFrac ?? 0.3;
  if (stepProgress >= triggerMoment - 0.04) {
    let first = true;
    for (let j = localIdx + 1; j < steps.length; j++) {
      const nxt = steps[j];
      if (nxt.kind !== "combo_skill") break;
      // If a downstream combo specifically requires another combo's hit/consume (e.g. 墨龙 after 噬冬),
      // light up the immediate triggered combo(s) now and chain the reaction combo when the first fires
      if (
        !first &&
        (nxt.triggerSource.includes("消耗") ||
          nxt.triggerSource.includes("友方连携"))
      ) {
        break;
      }
      const appearProgress = clamp(
        (stepProgress - (triggerMoment - 0.04)) /
          Math.max(0.08, 1 - triggerMoment),
        0,
        1
      );
      pushPrompt(nxt, "ready", appearProgress, first);
      first = false;
    }
  }

  return prompts;
}

const CN_TO_ELEMENT: Record<string, CombatElement> = {
  物理: "Physical",
  灼热: "Fire",
  电磁: "Pulse",
  寒冷: "Cryst",
  自然: "Natural",
};

export function parseEnemyVisualState(
  badges: readonly string[]
): ParsedEnemyVisualState {
  let inflictElement: CombatElement | null = null;
  let inflictStacks = 0;
  let armorBreakStacks = 0;
  let isStaggered = false;
  let hasTangWaterField = false;
  let hasJueMatrix = false;
  let hasJsspsiInkPool = false;
  let isFrozen = false;
  let isBurning = false;
  let isConduct = false;
  let isCorrupt = false;
  const anomalyTags: string[] = [];
  const fieldAndDebuffTags: string[] = [];

  for (const b of badges) {
    if (b.startsWith("失衡易伤")) {
      isStaggered = true;
      continue;
    }
    const breakMatch = /^破防\s*(\d+)层/.exec(b);
    if (breakMatch) {
      armorBreakStacks = Number(breakMatch[1]);
      continue;
    }
    const infMatch = /^(寒冷|灼热|电磁|自然)附着\s*(\d+)层/.exec(b);
    if (infMatch) {
      inflictElement = CN_TO_ELEMENT[infMatch[1]] ?? null;
      inflictStacks = Number(infMatch[2]);
      continue;
    }
    if (b === "冻结") {
      isFrozen = true;
      anomalyTags.push(b);
      continue;
    }
    if (b === "燃烧") {
      isBurning = true;
      anomalyTags.push(b);
      continue;
    }
    if (b.startsWith("导电") || b.startsWith("全伤导电")) {
      isConduct = true;
      anomalyTags.push(b);
      continue;
    }
    if (b.startsWith("腐蚀")) {
      isCorrupt = true;
      anomalyTags.push(b);
      continue;
    }
    if (b.startsWith("碎甲")) {
      anomalyTags.push(b);
      continue;
    }
    if (b.startsWith("古老图形")) hasTangWaterField = true;
    if (b.startsWith("破晦阵") || b.startsWith("囹圄")) hasJueMatrix = true;
    if (b.startsWith("笔意真伤池")) hasJsspsiInkPool = true;
    fieldAndDebuffTags.push(b);
  }

  return {
    inflictElement,
    inflictStacks,
    armorBreakStacks,
    isStaggered,
    hasTangWaterField,
    hasJueMatrix,
    hasJsspsiInkPool,
    isFrozen,
    isBurning,
    isConduct,
    isCorrupt,
    anomalyTags,
    fieldAndDebuffTags,
  };
}

const EMPTY_HUD_SNAPSHOT: StepHudSnapshot = {
  poisePct: 0,
  mechanisms: [],
  activeUltDurations: {},
  battleSkillOverride: {},
  hudBuffChips: [],
};

function interpolateHudSnapshotAtTime(
  base: StepHudSnapshot | undefined,
  dtAfterBaseEndSec: number
): StepHudSnapshot {
  if (!base) return EMPTY_HUD_SNAPSHOT;
  if (Math.abs(dtAfterBaseEndSec) < 1e-4) return base;

  const mechanisms = base.mechanisms
    .map((m) => {
      if (m.remainSec == null) return m;
      const cap = m.totalSec ?? Infinity;
      const nextRem = Math.min(cap, m.remainSec - dtAfterBaseEndSec);
      return { ...m, remainSec: Math.max(0, nextRem) };
    })
    .filter((m) => m.remainSec == null || m.remainSec > 0.02);

  const activeUltDurations: StepHudSnapshot["activeUltDurations"] = {};
  for (const [opName, d] of Object.entries(base.activeUltDurations)) {
    const rem = Math.min(d.totalSec, d.remainSec - dtAfterBaseEndSec);
    if (rem > 0.04) {
      activeUltDurations[opName] = { ...d, remainSec: rem };
    }
  }

  let jueP2 = base.jueP2;
  if (jueP2?.active) {
    const rem = Math.min(
      jueP2.windowTotalSec,
      jueP2.windowRemainSec - dtAfterBaseEndSec
    );
    jueP2 =
      rem > 0.04
        ? { ...jueP2, windowRemainSec: rem }
        : undefined;
  }

  const hudBuffChips = base.hudBuffChips
    .map((c) => ({
      ...c,
      remainSec: Math.min(c.totalSec, Math.max(0, c.remainSec - dtAfterBaseEndSec)),
    }))
    .filter((c) => c.remainSec > 0.04);

  return {
    poisePct: base.poisePct,
    mechanisms,
    activeUltDurations,
    battleSkillOverride: base.battleSkillOverride,
    ...(jueP2 ? { jueP2 } : {}),
    hudBuffChips,
  };
}

export function resolvePlaybackWindow(
  simResult: SingleModeSimulationResult,
  axisFilter: "all" | RotationAxis
): PlaybackWindow {
  const steps =
    axisFilter === "all"
      ? simResult.steps
      : simResult.steps.filter((s) => s.axis === axisFilter);
  const rounds =
    axisFilter === "all"
      ? simResult.rounds
      : simResult.rounds.filter((r) => r.axis === axisFilter);

  if (steps.length === 0) {
    return {
      startSec: 0,
      endSec: 0,
      durationSec: 0,
      steps: [],
      rounds: [],
    };
  }

  const startSec = steps[0].timeStart;
  const endSec = Math.max(startSec + 0.05, steps[steps.length - 1].timeEnd);
  return {
    startSec,
    endSec,
    durationSec: Math.max(0.05, endSec - startSec),
    steps,
    rounds,
  };
}

export function interpolatePlaybackFrame(
  simResult: SingleModeSimulationResult,
  window: PlaybackWindow,
  squad: readonly OperatorCombatLoadout[],
  startMode: StartMode,
  mainControlOp: string,
  rawTimeSec: number
): PlaybackFrameSnapshot {
  if (window.steps.length === 0) {
    const emptyUlt: Record<string, number> = {};
    for (const s of squad) {
      emptyUlt[s.operatorName] = startMode === "hot" ? 100 : 0;
    }
    return {
      timeSec: 0,
      progressPct: 0,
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
      liveUltPctByOp: emptyUlt,
      liveCumulativeDamage: 0,
      liveStepDamage: 0,
      liveBeatDamage: 0,
      liveDps: 0,
      liveHpRemainingPct: 100,
      liveHpCutPct: 0,
      livePoisePct: 0,
      liveHud: EMPTY_HUD_SNAPSHOT,
      liveMainControlOp: mainControlOp,
      ultHoldProgress: 0,
      liveEnemyBadges: [],
      enemyVisual: parseEnemyVisualState([]),
    };
  }

  const timeSec = clamp(rawTimeSec, window.startSec, window.endSec);
  const progressPct = clamp(
    ((timeSec - window.startSec) / Math.max(0.05, window.durationSec)) * 100,
    0,
    100
  );

  let localIdx = 0;
  for (let i = 0; i < window.steps.length; i++) {
    if (window.steps[i].timeStart <= timeSec + 1e-5) {
      localIdx = i;
    } else {
      break;
    }
  }

  const activeStep = window.steps[localIdx];
  const nextStep =
    localIdx + 1 < window.steps.length ? window.steps[localIdx + 1] : null;
  const prevGlobalStep =
    activeStep.index > 0 ? simResult.steps[activeStep.index - 1] : null;

  const stepDur = Math.max(0.05, activeStep.timeEnd - activeStep.timeStart);
  const stepElapsed = clamp(timeSec - activeStep.timeStart, 0, stepDur);
  const stepProgress = clamp(stepElapsed / stepDur, 0, 1);
  const stepRemainingSec = Math.max(0, stepDur - stepElapsed);

  const preImpactHud = interpolateHudSnapshotAtTime(
    prevGlobalStep?.hudState,
    timeSec - activeStep.timeStart
  );
  const resolveHudMainOp = (hud: StepHudSnapshot): string =>
    hud.activeUltDurations["莱万汀"]
      ? "莱万汀"
      : hud.activeUltDurations["伊冯"]
        ? "伊冯"
        : hud.activeUltDurations["庄方宜"]
          ? "庄方宜"
          : mainControlOp;
  const preStepMainOp =
    activeStep.kind === "ultimate_skill" &&
    stepProgress >= 0.3 &&
    (activeStep.operatorName === "莱万汀" ||
      activeStep.operatorName === "伊冯" ||
      activeStep.operatorName === "庄方宜")
      ? activeStep.operatorName
      : resolveHudMainOp(preImpactHud);

  const operation = buildStepOperationGuide(activeStep, squad, preStepMainOp);

  let activeBeat = operation.beats[0] ?? null;
  for (const beat of operation.beats) {
    if (stepProgress >= beat.startFrac - 1e-6) {
      activeBeat = beat;
    }
  }
  const activeBeatLocalProgress = activeBeat
    ? clamp(
        (stepProgress - activeBeat.startFrac) /
          Math.max(0.02, activeBeat.endFrac - activeBeat.startFrac),
        0,
        1
      )
    : stepProgress;

  const recentKeys = collectRecentKeyTokens(
    window.steps,
    localIdx,
    squad,
    preStepMainOp,
    timeSec,
    16
  );

  const litComboPrompts = collectLitComboPrompts(
    window.steps,
    localIdx,
    activeStep,
    operation,
    stepProgress,
    squad
  );

  let hitPulse = 0;
  let isHeavyImpactMoment = false;
  for (const beat of operation.beats) {
    if (beat.damageWeight <= 0 && !beat.isHeavyFinal) continue;
    const distAfterImpact = stepProgress - beat.impactFrac;
    if (distAfterImpact >= -0.01 && distAfterImpact <= 0.18) {
      const p =
        distAfterImpact < 0
          ? 0.4
          : Math.max(
              0,
              1 - distAfterImpact / (beat.isHeavyFinal ? 0.18 : 0.12)
            );
      if (p > hitPulse) hitPulse = p;
      if (beat.isHeavyFinal && p > 0.22) {
        isHeavyImpactMoment = true;
      }
    }
  }

  // 1. Live SP (0..300)
  let liveSp = activeStep.spBefore;
  if (activeStep.kind === "attack_chain" && operation.beats.length > 1) {
    const heavyBeat = operation.beats[operation.beats.length - 1];
    const naturalRegenTotal = Math.min(
      Math.max(0, activeStep.spAfter - activeStep.spBefore),
      stepDur * SP_NATURAL_REGEN_PER_SEC
    );
    const heavyBurst = Math.max(
      0,
      activeStep.spAfter - activeStep.spBefore - naturalRegenTotal
    );
    const burstApplied =
      stepProgress >= heavyBeat.impactFrac
        ? heavyBurst *
          easeOutCubic(
            (stepProgress - heavyBeat.impactFrac) /
              Math.max(0.05, 1 - heavyBeat.impactFrac)
          )
        : 0;
    liveSp =
      activeStep.spBefore + naturalRegenTotal * stepProgress + burstApplied;
  } else if (activeStep.kind === "wait_sp") {
    liveSp =
      activeStep.spBefore +
      (activeStep.spAfter - activeStep.spBefore) * stepProgress;
  } else if (activeStep.kind === "battle_skill") {
    const forcedWait = activeStep.diag?.forcedSpWaitSec ?? 0;
    if (forcedWait > 0.05 && forcedWait < stepDur) {
      if (stepElapsed < forcedWait) {
        liveSp = clamp(
          activeStep.spBefore + SP_NATURAL_REGEN_PER_SEC * stepElapsed,
          0,
          300
        );
      } else {
        const postFrac = clamp(
          (stepElapsed - forcedWait) / Math.max(0.05, stepDur - forcedWait),
          0,
          1
        );
        const lowSp = Math.min(activeStep.spBefore, activeStep.spAfter);
        liveSp = lowSp + (activeStep.spAfter - lowSp) * postFrac;
      }
    } else if (activeStep.spAfter < activeStep.spBefore) {
      const dipSp = Math.max(0, activeStep.spBefore - 100);
      liveSp =
        stepProgress < 0.14
          ? activeStep.spBefore +
            (dipSp - activeStep.spBefore) * (stepProgress / 0.14)
          : dipSp +
            (activeStep.spAfter - dipSp) * ((stepProgress - 0.14) / 0.86);
    } else {
      liveSp =
        activeStep.spBefore +
        (activeStep.spAfter - activeStep.spBefore) * stepProgress;
    }
  } else {
    liveSp =
      activeStep.spBefore +
      (activeStep.spAfter - activeStep.spBefore) * stepProgress;
  }
  liveSp = clamp(liveSp, 0, 300);

  // 2. Live 4-operator Ultimate Energy %
  const defaultInitUlt = startMode === "hot" ? 100 : 0;
  const liveUltPctByOp: Record<string, number> = {};
  for (const slot of squad) {
    const nm = slot.operatorName;
    if (!nm) continue;
    const ultBefore = prevGlobalStep
      ? (prevGlobalStep.ultPctAfter[nm] ?? defaultInitUlt)
      : defaultInitUlt;
    const ultAfter = activeStep.ultPctAfter[nm] ?? 0;

    if (
      activeStep.kind === "ultimate_skill" &&
      activeStep.operatorName === nm
    ) {
      // Hold key 0.00..0.30 at 100%, then discharge cleanly at 0.30..0.44 on release!
      liveUltPctByOp[nm] =
        stepProgress < 0.3
          ? ultBefore
          : stepProgress < 0.44
            ? clamp(ultBefore * (1 - (stepProgress - 0.3) / 0.14), 0, 100)
            : clamp(ultAfter * ((stepProgress - 0.44) / 0.56), 0, 100);
    } else {
      liveUltPctByOp[nm] = clamp(
        ultBefore + (ultAfter - ultBefore) * stepProgress,
        0,
        100
      );
    }
  }

  // 3. Multi-Beat Stepped Damage Accumulation
  const prevCumDmg = prevGlobalStep ? prevGlobalStep.cumulativeDamage : 0;
  let accumulatedWeight = 0;
  let liveBeatDamage = 0;
  for (const beat of operation.beats) {
    if (beat.damageWeight <= 0) continue;
    if (stepProgress >= beat.endFrac) {
      accumulatedWeight += beat.damageWeight;
    } else if (stepProgress >= beat.impactFrac - 0.04) {
      const subSpan = Math.max(0.05, beat.endFrac - beat.impactFrac);
      const w = easeOutCubic((stepProgress - beat.impactFrac + 0.02) / subSpan);
      accumulatedWeight += beat.damageWeight * w;
      liveBeatDamage = activeStep.totalDamage * beat.damageWeight;
    }
  }
  if (liveBeatDamage <= 0 && activeBeat && activeBeat.damageWeight > 0) {
    liveBeatDamage = activeStep.totalDamage * activeBeat.damageWeight;
  }
  const liveStepDamage =
    activeStep.totalDamage * clamp(accumulatedWeight, 0, 1);
  const liveCumulativeDamage = prevCumDmg + liveStepDamage;

  const elapsedForDps = Math.max(0.25, timeSec - window.startSec);
  const windowStartDmg =
    window.steps[0].index > 0
      ? (simResult.steps[window.steps[0].index - 1]?.cumulativeDamage ?? 0)
      : 0;
  const liveDps =
    timeSec - window.startSec > 0.15
      ? Math.max(0, liveCumulativeDamage - windowStartDmg) / elapsedForDps
      : 0;

  const enemyMaxHp = Math.max(1, simResult.enemyMaxHp);
  const liveHpCutPct = (liveCumulativeDamage / enemyMaxHp) * 100;
  const liveHpRemainingPct = clamp(100 - liveHpCutPct, 0, 100);

  // 4. Live Enemy Status Transition, Poise Gauge & Stack Consume Shatter
  const mainImpactFrac =
    operation.beats[operation.beats.length - 1]?.impactFrac ?? 0.3;
  const impactLanded = stepProgress >= mainImpactFrac;
  const prevBadges = prevGlobalStep?.enemyBadges ?? [];
  const prevVisual = parseEnemyVisualState(prevBadges);
  const postVisual = parseEnemyVisualState(activeStep.enemyBadges);
  const liveEnemyBadges = impactLanded ? activeStep.enemyBadges : prevBadges;
  const enemyVisual = impactLanded ? postVisual : prevVisual;

  const liveHud = impactLanded
    ? interpolateHudSnapshotAtTime(
        activeStep.hudState,
        timeSec - activeStep.timeEnd
      )
    : preImpactHud;
  const liveMainControlOp = resolveHudMainOp(liveHud);

  const livePoisePct = enemyVisual.isStaggered ? 100 : liveHud.poisePct;
  const ultHoldProgress =
    activeStep.kind === "ultimate_skill" && stepProgress < 0.3
      ? clamp(stepProgress / 0.3, 0, 1)
      : 0;

  let consumedStacksFlash: PlaybackFrameSnapshot["consumedStacksFlash"] = null;
  if (impactLanded && stepProgress <= Math.min(0.96, mainImpactFrac + 0.45)) {
    if (
      prevVisual.inflictElement &&
      prevVisual.inflictStacks > 0 &&
      (postVisual.inflictStacks === 0 ||
        postVisual.inflictElement !== prevVisual.inflictElement)
    ) {
      consumedStacksFlash = {
        element: prevVisual.inflictElement,
        count: prevVisual.inflictStacks,
      };
    } else if (
      prevVisual.armorBreakStacks > 0 &&
      postVisual.armorBreakStacks < prevVisual.armorBreakStacks
    ) {
      consumedStacksFlash = {
        element: "Break",
        count: prevVisual.armorBreakStacks,
      };
    }
  }

  return {
    timeSec,
    progressPct,
    activeStep,
    prevStep: prevGlobalStep,
    nextStep,
    operation,
    activeBeat,
    activeBeatLocalProgress,
    litComboPrompts,
    recentKeys,
    hitPulse,
    isHeavyImpactMoment,
    consumedStacksFlash,
    stepProgress,
    stepRemainingSec,
    liveSp,
    liveUltPctByOp,
    liveCumulativeDamage,
    liveStepDamage,
    liveBeatDamage,
    liveDps,
    liveHpRemainingPct,
    liveHpCutPct,
    livePoisePct,
    liveHud,
    liveMainControlOp,
    ultHoldProgress,
    liveEnemyBadges,
    enemyVisual,
  };
}

export function describeElementStackTitle(elem: CombatElement | null): string {
  if (!elem) return "法术附着";
  return `${ELEMENT_LABELS[elem]}附着`;
}
