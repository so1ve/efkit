import type {
  CueInstructionReport,
  ScenarioMode,
  TierSolutionReport,
} from "./api.gen";
import { isMicroToggleForm } from "./forms";
import {
  getCuePlayerOps,
  isFinalStrikeComboTrigger,
  isIsomorphicChargeLoop,
} from "./report-metrics";

export interface PlaybookControllerPlan {
  readonly mainOperatorId: string;
  readonly usesHeavyTrigger: boolean;
  readonly needsSpRegen: boolean;
  readonly takeoverOperatorIds: readonly string[];
  readonly mainHasEnhancedStance: boolean;
  readonly hasPickup: boolean;
}

export interface PlaybookSpGroupPlan {
  readonly phase: "opener" | "charge_round" | "charge" | "timed" | "burst";
  readonly operatorCounts: readonly {
    readonly operatorId: string;
    readonly count: number;
  }[];
}

export interface PlaybookSpPlan {
  readonly noSpend: boolean;
  readonly groups: readonly PlaybookSpGroupPlan[];
  readonly skippedOperatorIds: readonly string[];
}

export interface PlaybookComboPriorityOrder {
  readonly operatorIds: readonly string[];
  readonly constrained: boolean;
  readonly hasConflict: boolean;
}

export type PlaybookComboTimingNote =
  | { readonly kind: "precise_window"; readonly cue: CueInstructionReport }
  | { readonly kind: "after_final_strike"; readonly cue: CueInstructionReport; readonly strikes: number }
  | { readonly kind: "at_stacks"; readonly cue: CueInstructionReport; readonly stackKind: "break" | "inflict"; readonly count: number }
  | { readonly kind: "inside_field"; readonly cue: CueInstructionReport }
  | { readonly kind: "after_hold"; readonly cue: CueInstructionReport };

export interface PlaybookComboDerivedChain {
  readonly operatorId: string;
  readonly parent: CueInstructionReport;
  readonly child: CueInstructionReport;
}

export interface PlaybookComboPlan {
  readonly order: PlaybookComboPriorityOrder | null;
  readonly timingNotes: readonly PlaybookComboTimingNote[];
  readonly delayedCues: readonly CueInstructionReport[];
  readonly derivedChains: readonly PlaybookComboDerivedChain[];
}

export interface PlaybookBurstStep {
  readonly cue: CueInstructionReport;
  readonly isStanceWindowBattle: boolean;
}

export interface PlaybookBurstPlan {
  readonly steps: readonly PlaybookBurstStep[];
  readonly tailControllerOperatorId: string | null;
}

export interface CombatPlaybookPlan {
  readonly controller: PlaybookControllerPlan;
  readonly sp: PlaybookSpPlan | null;
  readonly combo: PlaybookComboPlan | null;
  readonly burst: PlaybookBurstPlan | null;
}

function isStanceWindowBattle(cue: CueInstructionReport): boolean {
  if (cue.action !== "battle") return false;
  return (
    cue.activeStanceOwnerSlot === cue.slot ||
    cue.actionKey.endsWith("_battle_ult") ||
    cue.actionKey.endsWith("_battle_free")
  );
}

function deriveControllerPlan(
  solution: TierSolutionReport,
  scenario: ScenarioMode,
  executed: readonly CueInstructionReport[],
): PlaybookControllerPlan {
  const mainOperatorId =
    solution.mainControlOperatorId || solution.resolvedRoles[0]?.operatorId || "";
  const roleBySlot = new Map(solution.resolvedRoles.map((r) => [r.slot, r]));

  const usesHeavyTrigger = executed.some((cue) => {
    if (cue.action === "combo") {
      const trig =
        cue.linkage?.kind === "combo_from_trigger"
          ? cue.linkage.trigger
          : roleBySlot.get(cue.slot)?.comboTrigger;
      if (trig && isFinalStrikeComboTrigger(trig)) return true;
    }
    const reason = cue.waitBefore?.reason;
    if (!reason) return false;
    if (reason.kind === "final_strike_unlock") return true;
    return reason.kind === "combo_trigger" && (cue.waitBefore?.finalStrikes ?? 0) > 0;
  });

  const takeoverOperatorIds: string[] = [];
  let mainHasEnhancedStance = false;
  for (const cue of executed) {
    const stance = getCuePlayerOps(cue).find((op) => op.kind === "enhanced_basic_stance");
    if (cue.slot === solution.mainControlSlot) {
      if (stance) mainHasEnhancedStance = true;
      continue;
    }
    const switchesToSlot =
      cue.action === "switch_controller" ||
      (stance && (stance.takesForcedControl || cue.controllerSlotAfter === cue.slot));
    if (switchesToSlot && cue.operatorId && !takeoverOperatorIds.includes(cue.operatorId)) {
      takeoverOperatorIds.push(cue.operatorId);
    }
  }

  const needsSpRegen =
    scenario !== "hot_burst" ||
    executed.some((c) => c.waitBefore?.reason.kind === "sp_regen");

  return {
    mainOperatorId,
    usesHeavyTrigger,
    needsSpRegen,
    takeoverOperatorIds,
    mainHasEnhancedStance,
    hasPickup: executed.some((c) => c.action === "pickup"),
  };
}

function summarizeSpGroup(
  phase: PlaybookSpGroupPlan["phase"],
  casts: readonly CueInstructionReport[],
): PlaybookSpGroupPlan | null {
  const counts = new Map<string, number>();
  for (const cue of casts) {
    counts.set(cue.operatorId, (counts.get(cue.operatorId) ?? 0) + 1);
  }
  const operatorCounts = [...counts]
    .sort((a, b) => b[1] - a[1])
    .map(([operatorId, count]) => ({ operatorId, count }));
  return operatorCounts.length > 0 ? { phase, operatorCounts } : null;
}

function deriveSpPlan(
  solution: TierSolutionReport,
  scenario: ScenarioMode,
  executed: readonly CueInstructionReport[],
): PlaybookSpPlan | null {
  if (solution.resolvedRoles.length <= 1) return null;
  const paid = executed.filter((c) => c.spCost > 0.05);
  if (!paid.length) {
    return { noSpend: true, groups: [], skippedOperatorIds: [] };
  }

  const groups: PlaybookSpGroupPlan[] = [];
  const openerGroup = summarizeSpGroup(
    "opener",
    paid.filter((c) => c.section === "opener"),
  );
  if (openerGroup) groups.push(openerGroup);

  const charge = solution.sections.find(isIsomorphicChargeLoop);
  const inCharge = paid.filter(
    (c) => c.section === "charge_loop" || c.section === "charge_tail",
  );
  const isCleanCollapsedCharge =
    Boolean(charge) &&
    inCharge.every((c) =>
      charge!.roundProgramIndices.some((r) => r.includes(c.programIndex)),
    ) &&
    !solution.cues.some((c) => c.section === "charge_loop" && c.blockedReason);

  const chargeGroup = isCleanCollapsedCharge
    ? summarizeSpGroup(
        "charge_round",
        inCharge.filter((c) => charge!.templateProgramIndices.includes(c.programIndex)),
      )
    : summarizeSpGroup(scenario === "timed" ? "timed" : "charge", inCharge);
  if (chargeGroup) groups.push(chargeGroup);

  const burstGroup = summarizeSpGroup(
    "burst",
    paid.filter((c) => c.section === "burst_payoff"),
  );
  if (burstGroup) groups.push(burstGroup);

  const skippedOperatorIds = solution.resolvedRoles
    .filter(
      (r) =>
        !executed.some(
          (c) => c.slot === r.slot && (c.action === "battle" || c.spCost > 0.05),
        ),
    )
    .map((r) => r.operatorId);

  return { noSpend: false, groups, skippedOperatorIds };
}

export function resolveComboPriorityOrder(
  solution: TierSolutionReport,
  executed: readonly CueInstructionReport[],
): PlaybookComboPriorityOrder | null {
  const roleBySlot = new Map(solution.resolvedRoles.map((r) => [r.slot, r]));
  const hasConflict = solution.issues.some((i) => i.code === "combo_priority_conflict");

  if (solution.comboPrioritySlots && solution.comboPrioritySlots.length >= 2) {
    const operatorIds = solution.comboPrioritySlots
      .map((slot) => roleBySlot.get(slot)?.operatorId ?? "")
      .filter(Boolean);
    if (operatorIds.length >= 2) {
      return {
        operatorIds,
        constrained: Boolean(solution.comboPriorityConstrained),
        hasConflict,
      };
    }
  }

  // Fallback for synthetic reports without precomputed `comboPrioritySlots`
  if (solution.resolvedRoles.length < 2) return null;
  const slots = [...solution.resolvedRoles].map((r) => r.slot).sort((a, b) => a - b);
  const edges = new Map<number, Set<number>>();
  for (const s of slots) edges.set(s, new Set());
  let constrained = false;
  let inferredConflict = hasConflict;
  const reaches = (from: number, target: number): boolean => {
    const stack = [from];
    const seen = new Set<number>();
    while (stack.length > 0) {
      const cur = stack.pop()!;
      if (cur === target) return true;
      if (seen.has(cur)) continue;
      seen.add(cur);
      for (const next of edges.get(cur) ?? []) stack.push(next);
    }
    return false;
  };
  for (let i = 1; i < executed.length; i++) {
    const prev = executed[i - 1]!;
    const curr = executed[i]!;
    if (
      prev.action === "combo" &&
      curr.action === "combo" &&
      prev.slot !== curr.slot &&
      prev.linkage?.kind === "combo_from_trigger" &&
      curr.linkage?.kind === "combo_from_trigger" &&
      prev.linkage.triggerEventSeq > 0 &&
      prev.linkage.triggerEventSeq === curr.linkage.triggerEventSeq
    ) {
      constrained = true;
      if (reaches(curr.slot, prev.slot)) {
        inferredConflict = true;
      } else {
        edges.get(prev.slot)?.add(curr.slot);
      }
    }
  }
  const placed = new Set<number>();
  const orderedSlots: number[] = [];
  for (let step = 0; step < slots.length; step++) {
    const next = slots.find(
      (u) =>
        !placed.has(u) &&
        slots.every((p) => placed.has(p) || p === u || !edges.get(p)?.has(u)),
    );
    if (next == null) break;
    placed.add(next);
    orderedSlots.push(next);
  }
  const operatorIds = orderedSlots
    .map((slot) => roleBySlot.get(slot)?.operatorId ?? "")
    .filter(Boolean);
  if (operatorIds.length < 2) return null;
  return { operatorIds, constrained, hasConflict: inferredConflict };
}

function deriveComboPlan(
  solution: TierSolutionReport,
  executed: readonly CueInstructionReport[],
): PlaybookComboPlan | null {
  if (!executed.some((cue) => cue.action === "combo")) return null;

  const timingNotes: PlaybookComboTimingNote[] = [];
  const delayedCues: CueInstructionReport[] = [];
  for (const [index, cue] of executed.entries()) {
    if (cue.action !== "combo") continue;
    const inst = solution.program[cue.programIndex];
    const prev = executed[index - 1];
    const reason = cue.waitBefore?.reason;
    if (cue.linkage?.kind === "derived_follow_up" && cue.linkage.isPreciseTiming) {
      timingNotes.push({ kind: "precise_window", cue });
    } else if (inst?.cue === "after_final_strike") {
      timingNotes.push({ kind: "after_final_strike", cue, strikes: inst.cueValue || 1 });
    } else if (reason?.kind === "final_strike_unlock") {
      timingNotes.push({ kind: "after_final_strike", cue, strikes: reason.requiredStrikes });
    } else if (inst?.cue === "at_inflict_stacks" || inst?.cue === "at_break_stacks") {
      timingNotes.push({
        kind: "at_stacks",
        cue,
        stackKind: inst.cue === "at_break_stacks" ? "break" : "inflict",
        count: inst.cueValue,
      });
    } else if (inst?.cue === "inside_field") {
      timingNotes.push({ kind: "inside_field", cue });
    } else if (prev?.action === "hold" || reason?.kind === "explicit_hold") {
      timingNotes.push({ kind: "after_hold", cue });
    } else if (
      prev &&
      !(
        prev.linkage?.kind === "combo_from_trigger" &&
        cue.linkage?.kind === "combo_from_trigger" &&
        prev.linkage.triggerEventSeq === cue.linkage.triggerEventSeq
      ) &&
      solution.multiLane.comboPromptSpans.some(
        (p) =>
          p.slot === cue.slot &&
          p.openedElapsedMs < prev.pressElapsedMs &&
          p.readyCombatMs < p.expiresCombatMs &&
          (p.readyCombatMs === p.openedCombatMs || p.readyCombatMs < prev.pressCombatMs) &&
          p.expiresCombatMs >= cue.pressCombatMs,
      )
    ) {
      delayedCues.push(cue);
    }
  }

  const cueByProgramIdx = new Map(executed.map((c) => [c.programIndex, c]));
  const derivedChains: PlaybookComboDerivedChain[] = [];
  for (let i = 1; i < executed.length; i++) {
    const prev = executed[i - 1]!;
    const curr = executed[i]!;
    if (
      curr.spCost <= 0.05 &&
      curr.action !== "ultimate" &&
      curr.linkage?.kind === "derived_follow_up"
    ) {
      const parentIdx = curr.linkage.parentProgramIndex;
      const parent =
        parentIdx != null
          ? cueByProgramIdx.get(parentIdx)
          : prev.slot === curr.slot
            ? prev
            : undefined;
      if (
        parent &&
        parent.slot === curr.slot &&
        !isMicroToggleForm(curr.formId) &&
        !isMicroToggleForm(parent.formId) &&
        (parent.action === "combo" || curr.action === "combo")
      ) {
        derivedChains.push({ operatorId: curr.operatorId, parent, child: curr });
      }
    }
  }

  return {
    order: resolveComboPriorityOrder(solution, executed),
    timingNotes,
    delayedCues,
    derivedChains,
  };
}

function deriveBurstPlan(
  solution: TierSolutionReport,
  executed: readonly CueInstructionReport[],
): PlaybookBurstPlan | null {
  const burstCues = executed.filter((c) => c.section === "burst_payoff");
  if (burstCues.length === 0) return null;

  const steps = burstCues.map((cue) => ({
    cue,
    isStanceWindowBattle: isStanceWindowBattle(cue),
  }));

  const tailControllerOperatorId =
    solution.tailSpan &&
    solution.tailSpan.enhancedAttacks > 0 &&
    !burstCues.some(
      (cue) =>
        cue.slot === solution.tailSpan?.controllerSlot && isStanceWindowBattle(cue),
    )
      ? solution.tailSpan.controllerOperatorId || null
      : null;

  return { steps, tailControllerOperatorId };
}

export function deriveCombatPlaybookPlan(
  solution: TierSolutionReport,
  scenario: ScenarioMode,
): CombatPlaybookPlan | null {
  const executed = solution.cues.filter((c) => !c.blockedReason);
  if (executed.length === 0) return null;

  return {
    controller: deriveControllerPlan(solution, scenario, executed),
    sp: deriveSpPlan(solution, scenario, executed),
    combo: deriveComboPlan(solution, executed),
    burst: deriveBurstPlan(solution, executed),
  };
}
