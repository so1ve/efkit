import { ACTION_KIND_SHORT_LABELS } from "#lib/i18n/combat-core";
import type { OperatorId } from "#lib/domains/operators/operators.gen";
import { getSkillImageUrl } from "#lib/utils/assets/urls";
import { clamp } from "#lib/utils/math";
import type { InstructionActionKind } from "../api.gen";
import { getCombatOperator, resolveCueSkillIcon } from "../catalog";
import type { CombatElement, OperatorCombatLoadout, SimulatedTimelineStep } from "../types";
import type {
  PlaybackChainStage,
  PlaybackHudKeyframe,
  PlaybackWindow,
} from "./window";

export type BeatMotionKind =
  | "light_slash" | "heavy_windup" | "heavy_strike" | "jump_rise"
  | "plunge_slam" | "skill_cast" | "qte_dash" | "ult_hold"
  | "ult_burst" | "micro_cancel" | "controller_swap" | "footwork_wait";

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
  operatorId: OperatorId;
  isOnFieldMain: boolean;
  weaponType: number;
  actionElement: CombatElement;
  attackSegmentCount: number;
  beats: readonly PlaybackSubBeat[];
}

export interface LitComboPrompt {
  stepIndex: number | null;
  slot: number;
  operatorId: OperatorId;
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
  operatorId: OperatorId;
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
  mainControlOperatorId: OperatorId,
): StepOperationGuide {
  const slotIdx = squad.findIndex((s) => s.operatorId === step.operatorId);
  const slotNumber = slotIdx >= 0 ? slotIdx + 1 : step.slot + 1;
  const op = getCombatOperator(step.operatorId);
  const base = {
    slotNumber,
    operatorId: step.operatorId,
    isOnFieldMain: step.operatorId === mainControlOperatorId,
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
      if (step.formId === "ult_p2") {
        return { ...base, beats: [makeBeat({ label: "二段", keyToken: String(slotNumber), impactFrac: 0.35, motion: "ult_burst", isHeavyFinal: true, poiseHit: 20 })] };
      }
      return {
        ...base,
        beats: [
          makeBeat({ subHitCount: 0, label: "长按蓄力", keyToken: `长按${slotNumber}`, endFrac: 0.26, impactFrac: 0.25, motion: "ult_hold", damageWeight: 0 }),
          makeBeat({ index: 1, label: "终结技", keyToken: "", startFrac: 0.26, impactFrac: 0.42, motion: "ult_burst", isHeavyFinal: true, poiseHit: 22 }),
        ],
      };
    case "switch_controller":
      return {
        ...base,
        isOnFieldMain: true,
        beats: [
          makeBeat({
            subHitCount: 0,
            label: "切主控",
            keyToken: `切${slotNumber}`,
            impactFrac: 0.4,
            motion: "controller_swap",
            damageWeight: 0,
          }),
        ],
      };
    case "hold":
    case "pickup": {
      const actorId = step.controllerOperatorId ?? mainControlOperatorId;
      const actorSlotIdx = squad.findIndex((s) => s.operatorId === actorId);
      const actorOp = getCombatOperator(actorId);
      return {
        ...base,
        slotNumber: actorSlotIdx >= 0 ? actorSlotIdx + 1 : base.slotNumber,
        operatorId: actorId,
        isOnFieldMain: true,
        weaponType: actorOp?.weaponType ?? base.weaponType,
        beats: [
          makeBeat({
            subHitCount: 0,
            label: step.action === "pickup" ? "拾取" : ACTION_KIND_SHORT_LABELS.hold,
            keyToken: step.action === "pickup" ? "拾取" : "等待",
            impactFrac: 0.5,
            motion: "footwork_wait",
            damageWeight: 0,
          }),
        ],
      };
    }
    case "battle": {
      const isCancel = Boolean(step.formId && DERIVED_CANCEL_FORMS.has(step.formId));
      return { ...base, beats: [makeBeat({ label: isCancel ? "派生" : "战技", keyToken: String(slotNumber), motion: isCancel ? "micro_cancel" : "skill_cast" })] };
    }
  }
}

export function buildChainOperationGuide(chain: PlaybackChainStage): {
  operation: StepOperationGuide;
  beat: PlaybackSubBeat;
} {
  const opMeta = getCombatOperator(chain.operatorId);
  const stageNum = Math.max(1, chain.stageIndex);
  const label = chain.isFinisher
    ? "失衡处决"
    : chain.isAerial
      ? (chain.isFinalStrike ? `空射${stageNum}发 重击` : `空射${stageNum}发`)
      : chain.isFinalStrike
        ? `第${stageNum}段 重击`
        : chain.isEnhancedForm
          ? `强普${stageNum}段`
          : `普攻${stageNum}段`;
  const keyToken = chain.isFinisher
    ? "处"
    : chain.isAerial
      ? (chain.isFinalStrike ? "空重" : "空")
      : chain.isFinalStrike
        ? "重"
        : "A";
  const isHeavy = chain.isFinalStrike || chain.isFinisher;
  const beat = makeBeat({
    segmentNumber: stageNum,
    label,
    keyToken,
    impactFrac: 0.55,
    motion: isHeavy ? "heavy_strike" : "light_slash",
    isHeavyFinal: isHeavy,
  });
  return {
    operation: {
      slotNumber: chain.slot + 1,
      operatorId: chain.operatorId,
      isOnFieldMain: true,
      weaponType: opMeta?.weaponType ?? 1,
      actionElement: chain.isEnhancedForm || chain.isAerial ? (opMeta?.element ?? "Physical") : "Physical",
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
  formId?: string,
): { key: string; category: KeyTokenCategory; actionTag: string } {
  switch (action) {
    case "combo": return { key: "E", category: "combo", actionTag: "连携" };
    case "ultimate": return formId === "ult_p2"
      ? { key: String(slotNumber), category: "ult", actionTag: "二段" }
      : { key: `长按${slotNumber}`, category: "ult", actionTag: "终结" };
    case "plunge": return { key: "下落", category: "heavy", actionTag: "下落" };
    case "hold": return { key: "等", category: "wait", actionTag: actionLabel };
    case "pickup": return { key: "拾取", category: "move", actionTag: "拾取" };
    case "switch_controller": return { key: `切${slotNumber}`, category: "move", actionTag: "切主控" };
    case "battle": return { key: String(slotNumber), category: "skill", actionTag: "战技" };
  }
}

export function buildRecentKeyTokens(
  window: PlaybackWindow,
  timeMs: number,
  maxCount = 14,
): RecentKeyToken[] {
  const tokens: RecentKeyToken[] = [];
  for (const c of window.chains) {
    if (c.startElapsedMs > timeMs) break;
    if (timeMs - c.startElapsedMs > 9000) continue;
    const isHeavy = c.isFinalStrike || c.isFinisher;
    const key = c.isFinisher ? "处" : c.isAerial ? (c.isFinalStrike ? "空重" : "空") : c.isFinalStrike ? "重" : "A";
    const actionTag = c.isFinisher
      ? "处决"
      : c.isAerial
        ? (c.isFinalStrike ? "空射重击" : `空${Math.max(1, c.stageIndex)}`)
        : c.isFinalStrike
          ? "重击"
          : `A${Math.max(1, c.stageIndex)}`;
    tokens.push({
      key,
      category: isHeavy ? "heavy" : "attack",
      operatorId: c.operatorId,
      actionTag,
      slotNumber: c.slot + 1,
      timeSec: c.startElapsedMs / 1000,
      isLatest: false,
    });
  }
  const timeSec = timeMs / 1000;
  for (const step of window.steps) {
    if (step.timeStart > timeSec) break;
    if (step.blockedReason || timeSec - step.timeStart > 12) continue;
    const sNum = step.slot + 1;
    tokens.push({
      ...resolveCueKeyToken(step.action, sNum, step.actionLabel, step.formId),
      operatorId: step.operatorId,
      slotNumber: sNum,
      timeSec: step.timeStart,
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
  stepProgress: number,
  kf: PlaybackHudKeyframe | null,
  window: PlaybackWindow,
  squad: readonly OperatorCombatLoadout[],
  timeSec: number,
  combatSecSinceFrame: number,
): LitComboPrompt[] {
  if (activeStep?.action === "combo" && !activeStep.blockedReason) {
    const op = getCombatOperator(activeStep.operatorId);
    const sIdx = squad.findIndex((s) => s.operatorId === activeStep.operatorId);
    const slot = sIdx >= 0 ? sIdx : activeStep.slot;
    return [{
      stepIndex: activeStep.index,
      slot,
      operatorId: activeStep.operatorId,
      slotNumber: slot + 1,
      skillName: op?.skills.combo.name ?? activeStep.actionLabel,
      skillIcon: skillUrl(resolveCueSkillIcon(activeStep.operatorId, "combo", activeStep.formId, activeStep.iconKind, activeStep.visualTag)),
      element: op?.element ?? "Physical",
      triggerSource: activeStep.cueBadge,
      state: "firing",
      progress: stepProgress,
      isPrimaryNextE: true,
    }];
  }
  if (!kf) return [];
  return kf.prompts.filter((p) => p.remainSec > combatSecSinceFrame).map((p, pIdx) => {
    const op = getCombatOperator(p.operatorId);
    const nextCombo = window.steps.find(
      (s) => !s.blockedReason && s.timeStart >= timeSec - 0.05 && s.action === "combo" && s.operatorId === p.operatorId,
    );
    return {
      stepIndex: nextCombo?.index ?? null,
      slot: p.slot,
      operatorId: p.operatorId,
      slotNumber: p.slot + 1,
      skillName: op?.skills.combo.name ?? "连携技",
      skillIcon: skillUrl(resolveCueSkillIcon(p.operatorId, "combo")),
      element: op?.element ?? "Physical",
      triggerSource: p.reason,
      state: "ready",
      progress: clamp((p.remainSec - combatSecSinceFrame) / 4.0, 0.15, 1),
      isPrimaryNextE: pIdx === 0,
    };
  });
}
