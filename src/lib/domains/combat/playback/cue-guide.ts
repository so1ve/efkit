import { getSkillImageUrl } from "#lib/utils/assets/urls";
import { clamp } from "#lib/utils/math";
import type { ChainStageSpan, HudKeyframe, InstructionActionKind, TierSolutionReport } from "../api.gen";
import { getCombatOperator, resolveCueSkillIcon } from "../catalog";
import type { CombatElement, OperatorCombatLoadout, SimulatedTimelineStep } from "../types";
import type { PlaybackWindow } from "./window";

export type BeatMotionKind =
  | "light_slash" | "heavy_windup" | "heavy_strike" | "jump_rise"
  | "plunge_slam" | "skill_cast" | "qte_dash" | "ult_hold"
  | "ult_burst" | "micro_cancel" | "footwork_wait";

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
  operatorId: string;
  operatorName: string;
  isOnFieldMain: boolean;
  weaponType: number;
  actionElement: CombatElement;
  attackSegmentCount: number;
  beats: readonly PlaybackSubBeat[];
}

export interface LitComboPrompt {
  stepIndex: number;
  slot: number;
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
  | "skill" | "ult" | "combo" | "attack" | "heavy" | "move" | "wait";

export interface RecentKeyToken {
  key: string;
  category: KeyTokenCategory;
  operatorName: string;
  actionTag?: string;
  slotNumber: number;
  timeSec: number;
  isLatest: boolean;
}

const DERIVED_CANCEL_FORMS = new Set([
  "liino_cancel",
  "mimino_cancel",
  "arcane_detonate",
  "si_ink_close",
]);

function skillUrl(logicalPath: string): string {
  return getSkillImageUrl(logicalPath) || logicalPath;
}

function makeBeat(
  partial: Partial<PlaybackSubBeat> & { label: string; keyToken: string; motion: BeatMotionKind },
): PlaybackSubBeat {
  return {
    index: 0,
    subHitCount: 1,
    startFrac: 0,
    endFrac: 1,
    impactFrac: 0.32,
    isHeavyFinal: false,
    damageWeight: 1,
    ...partial,
  };
}

export function buildStepOperationGuide(
  step: SimulatedTimelineStep,
  squad: readonly OperatorCombatLoadout[],
  mainControlOp: string,
): StepOperationGuide {
  const slotIdx = squad.findIndex(
    (s) => (step.operatorId && s.operatorId === step.operatorId) || s.operatorName === step.operatorName,
  );
  const slotNumber = slotIdx >= 0 ? slotIdx + 1 : step.slot + 1;
  const op = getCombatOperator(step.operatorId || step.operatorName);
  const base = {
    slotNumber,
    operatorId: step.operatorId,
    operatorName: step.operatorName,
    isOnFieldMain: step.operatorName === mainControlOp,
    weaponType: op?.weaponType ?? 1,
    actionElement: step.elemHint ?? op?.element ?? "Physical",
    attackSegmentCount: 0,
  };

  switch (step.action) {
    case "plunge":
      return {
        ...base,
        isOnFieldMain: true,
        beats: [
          makeBeat({ label: "起跳", keyToken: "跳", endFrac: 0.38, impactFrac: 0.2, motion: "jump_rise", damageWeight: 0 }),
          makeBeat({ index: 1, label: "下落爆浪", keyToken: "下落", startFrac: 0.38, impactFrac: 0.52, motion: "plunge_slam", isHeavyFinal: true, poiseHit: 20 }),
        ],
      };
    case "combo":
      return { ...base, beats: [makeBeat({ label: "连携", keyToken: "E", impactFrac: 0.3, motion: "qte_dash", isHeavyFinal: true, poiseHit: 10 })] };
    case "ultimate":
      return {
        ...base,
        beats: [
          makeBeat({ subHitCount: 0, label: "长按蓄力", keyToken: `长按${slotNumber}`, endFrac: 0.26, impactFrac: 0.25, motion: "ult_hold", damageWeight: 0 }),
          makeBeat({ index: 1, label: "终结技", keyToken: "", startFrac: 0.26, impactFrac: 0.42, motion: "ult_burst", isHeavyFinal: true, poiseHit: 22 }),
        ],
      };
    case "ultimate_p2":
      return { ...base, beats: [makeBeat({ label: "二段", keyToken: String(slotNumber), impactFrac: 0.35, motion: "ult_burst", isHeavyFinal: true, poiseHit: 20 })] };
    case "hold":
    case "pickup":
      return {
        ...base,
        isOnFieldMain: true,
        beats: [makeBeat({ label: step.action === "pickup" ? "拾取" : "停手等待", keyToken: step.action === "pickup" ? "拾取" : "等待", impactFrac: 0.5, motion: "footwork_wait", damageWeight: 0 })],
      };
    case "battle": {
      const isCancel = Boolean(step.formId && DERIVED_CANCEL_FORMS.has(step.formId));
      return { ...base, beats: [makeBeat({ label: isCancel ? "派生" : "战技", keyToken: String(slotNumber), motion: isCancel ? "micro_cancel" : "skill_cast" })] };
    }
  }
}

export function buildChainOperationGuide(chain: ChainStageSpan): {
  operation: StepOperationGuide;
  beat: PlaybackSubBeat;
} {
  const opMeta = getCombatOperator(chain.operatorName);
  const stageNum = Math.max(1, chain.stageIndex);
  const beat = makeBeat({
    segmentNumber: stageNum,
    label: chain.isFinalStrike ? `第${stageNum}段 重击` : `普攻${stageNum}段`,
    keyToken: chain.isFinalStrike ? "重" : "A",
    impactFrac: 0.55,
    motion: chain.isFinalStrike ? "heavy_strike" : "light_slash",
    isHeavyFinal: chain.isFinalStrike,
  });
  return {
    operation: {
      slotNumber: chain.slot + 1,
      operatorId: opMeta?.id ?? "",
      operatorName: chain.operatorName,
      isOnFieldMain: true,
      weaponType: opMeta?.weaponType ?? 1,
      actionElement: chain.isEnhancedForm ? (opMeta?.element ?? "Physical") : "Physical",
      attackSegmentCount: chain.totalStages,
      beats: [beat],
    },
    beat,
  };
}

function resolveCueKeyToken(
  action: InstructionActionKind,
  slotNumber: number,
  actionLabel: string,
): { key: string; category: KeyTokenCategory; actionTag: string } {
  switch (action) {
    case "combo": return { key: "E", category: "combo", actionTag: "连携" };
    case "ultimate": return { key: `长按${slotNumber}`, category: "ult", actionTag: "终结" };
    case "ultimate_p2": return { key: String(slotNumber), category: "ult", actionTag: "二段" };
    case "plunge": return { key: "下落", category: "heavy", actionTag: "下落" };
    case "hold": return { key: "等", category: "wait", actionTag: actionLabel };
    case "pickup": return { key: "拾取", category: "move", actionTag: "拾取" };
    case "battle": return { key: String(slotNumber), category: "skill", actionTag: "战技" };
  }
}

export function buildRecentKeyTokens(
  solution: TierSolutionReport,
  timeMs: number,
  maxCount = 14,
): RecentKeyToken[] {
  const tokens: RecentKeyToken[] = [];
  for (const c of solution.multiLane.controllerChains) {
    if (c.startElapsedMs > timeMs) break;
    if (timeMs - c.startElapsedMs > 9000) continue;
    tokens.push({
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
    tokens.push({
      ...resolveCueKeyToken(cue.action, sNum, cue.actionLabel),
      operatorName: cue.operatorName,
      slotNumber: sNum,
      timeSec: cue.pressElapsedMs / 1000,
      isLatest: false,
    });
  }
  tokens.sort((a, b) => a.timeSec - b.timeSec);
  const trimmed = tokens.slice(-maxCount);
  if (trimmed.length > 0) {
    trimmed[trimmed.length - 1] = { ...trimmed[trimmed.length - 1], isLatest: true };
  }
  return trimmed;
}

export function buildLitComboPrompts(
  activeStep: SimulatedTimelineStep | null,
  prevStep: SimulatedTimelineStep | null,
  stepProgress: number,
  kf: HudKeyframe | null,
  window: PlaybackWindow,
  squad: readonly OperatorCombatLoadout[],
  timeSec: number,
): LitComboPrompt[] {
  if (activeStep?.action === "combo") {
    const op = getCombatOperator(activeStep.operatorId || activeStep.operatorName);
    const sIdx = squad.findIndex((s) => s.operatorName === activeStep.operatorName);
    const slot = sIdx >= 0 ? sIdx : activeStep.slot;
    return [{
      stepIndex: activeStep.index,
      slot,
      operatorName: activeStep.operatorName,
      slotNumber: slot + 1,
      skillName: op?.skills.combo.name ?? activeStep.actionLabel,
      skillIcon: skillUrl(resolveCueSkillIcon(activeStep.operatorId || activeStep.operatorName, "combo", activeStep.formId, activeStep.iconKind, activeStep.visualTag)),
      element: op?.element ?? "Physical",
      triggerSource: activeStep.cueBadge,
      state: "firing",
      progress: stepProgress,
      isPrimaryNextE: true,
    }];
  }
  if (!kf) return [];
  return kf.prompts.map((p, pIdx) => {
    const op = getCombatOperator(p.operatorName);
    const nextCombo = window.steps.find(
      (s) => s.timeStart >= timeSec - 0.05 && s.action === "combo" && s.operatorName === p.operatorName,
    );
    return {
      stepIndex: nextCombo?.index ?? prevStep?.index ?? 0,
      slot: p.slot,
      operatorName: p.operatorName,
      slotNumber: p.slot + 1,
      skillName: op?.skills.combo.name ?? "连携技",
      skillIcon: skillUrl(resolveCueSkillIcon(p.operatorName, "combo")),
      element: op?.element ?? "Physical",
      triggerSource: p.reason,
      state: "ready",
      progress: clamp(p.remainSec / 4.0, 0.15, 1),
      isPrimaryNextE: pIdx === 0,
    };
  });
}
