import type {
  BuffCoverageSpan,
  ComboTriggerKind,
  CueInstructionReport,
  CueSectionReport,
  PlayerOperationKind,
} from "./api.gen";

const CAUSAL_WAIT_MIN_COMBAT_MS = 450;
const SP_REGEN_WAIT_MIN_COMBAT_MS = 1800;

const REACTIVE_COMBO_TRIGGERS: ReadonlySet<ComboTriggerKind> = new Set([
  "reactive_enemy_charge",
  "reactive_ally_hit",
  "reactive_enemy_attack",
  "reactive_ally_low_hp",
]);

const FINAL_STRIKE_COMBO_TRIGGERS: ReadonlySet<ComboTriggerKind> = new Set([
  "final_strike",
  "final_strike_clean_target",
  "final_strike_frozen_target",
  "final_strike_pulse_inflict",
  "final_strike_pulse_inflict_or_conduct",
  "final_strike_phys_vuln_or_fracture",
  "final_strike_deplete_crystal",
  "final_strike_thunder_body",
]);

export function isReactiveComboTrigger(trigger: ComboTriggerKind): boolean {
  return REACTIVE_COMBO_TRIGGERS.has(trigger);
}

export function isFinalStrikeComboTrigger(trigger: ComboTriggerKind): boolean {
  return FINAL_STRIKE_COMBO_TRIGGERS.has(trigger);
}

export function isIsomorphicChargeLoop(section: CueSectionReport): boolean {
  return (
    section.kind === "charge_loop" &&
    section.repeatCount > 1 &&
    !section.hasTailVariation &&
    section.rounds.length === section.repeatCount &&
    section.templateProgramIndices.length > 0
  );
}

export function shouldShowCueWaitPill(cue: CueInstructionReport): boolean {
  if (cue.action === "hold" || cue.blockedReason || !cue.waitBefore) {
    return false;
  }
  const { reason, waitCombatMs, waitElapsedMs } = cue.waitBefore;
  switch (reason.kind) {
    case "sp_regen":
      return waitCombatMs >= SP_REGEN_WAIT_MIN_COMBAT_MS;
    case "actor_animation_lock":
    case "global_input_lock":
      return waitCombatMs >= 1100 || waitElapsedMs >= 1500;
    case "combo_trigger":
    case "skill_cooldown":
    case "stance_lockout":
    case "final_strike_unlock":
    case "field_window":
    case "target_stacks":
    case "tactical_energy":
    case "inflight_energy":
    case "inflight_damage_drain":
    case "enemy_reaction_window":
    case "explicit_hold":
      return waitCombatMs >= CAUSAL_WAIT_MIN_COMBAT_MS;
  }
}

export function getCuePlayerOps(
  cue: CueInstructionReport,
): readonly PlayerOperationKind[] {
  return cue.playerOps ?? [];
}

export type StanceCapsuleOperation =
  | Extract<PlayerOperationKind, { kind: "enhanced_basic_stance" }>
  | (Extract<PlayerOperationKind, { kind: "channeled_cast" }> & {
      grantsTransientLink: true;
    });

export function isStanceCapsuleOp(
  op?: PlayerOperationKind | null,
): op is StanceCapsuleOperation {
  if (!op) return false;
  if (op.kind === "enhanced_basic_stance") return true;
  if (op.kind === "channeled_cast") return op.grantsTransientLink;
  return false;
}

const NON_OFFENSIVE_BUFF_STATS = new Set<BuffCoverageSpan["stat"]>([
  "dmg_reduction",
  "defense_pct",
  "heal_output",
  "damage_pool",
  "field",
  "link",
]);

function isOffensiveTeamSkillBuff(span: BuffCoverageSpan): boolean {
  if (span.scope === "self") return false;
  if (span.category === "pool" || span.category === "field") return false;
  if (NON_OFFENSIVE_BUFF_STATS.has(span.stat)) return false;
  if (
    span.buffKey.startsWith("wpn_") ||
    span.buffKey.startsWith("suit_") ||
    span.buffKey === "link"
  ) {
    return false;
  }
  return span.endCombatMs > span.startCombatMs + 500;
}

function findCueGrantedSkillBuffSpans(
  cue: Pick<CueInstructionReport, "slot" | "pressCombatMs" | "releaseCombatMs" | "blockedReason">,
  buffSpans: readonly BuffCoverageSpan[] | undefined,
): BuffCoverageSpan[] {
  if (cue.blockedReason || !buffSpans?.length) return [];
  const winStart = cue.pressCombatMs - 60;
  const winEnd = Math.max(cue.releaseCombatMs + 300, cue.pressCombatMs + 900);
  return buffSpans.filter(
    (sp) =>
      sp.ownerSlot === cue.slot &&
      isOffensiveTeamSkillBuff(sp) &&
      sp.startCombatMs >= winStart &&
      sp.startCombatMs <= winEnd,
  );
}

function buffCategoryPriority(cat: BuffCoverageSpan["category"]): number {
  if (cat === "amp") return 4;
  if (cat === "vuln") return 3;
  if (cat === "shred") return 2;
  return 1;
}

export function selectPrimaryUltBuffSpan(
  cue: Pick<
    CueInstructionReport,
    "action" | "slot" | "pressCombatMs" | "releaseCombatMs" | "blockedReason"
  >,
  buffSpans: readonly BuffCoverageSpan[] | undefined,
): BuffCoverageSpan | null {
  if (cue.blockedReason || cue.action !== "ultimate") return null;
  const granted = findCueGrantedSkillBuffSpans(cue, buffSpans);
  if (!granted.length) return null;
  return (
    [...granted].sort((a, b) => {
      const prio = buffCategoryPriority(b.category) - buffCategoryPriority(a.category);
      if (prio !== 0) return prio;
      return a.endCombatMs - a.startCombatMs - (b.endCombatMs - b.startCombatMs);
    })[0] ?? null
  );
}

export interface CueBuffCoverageGroup {
  readonly keys: readonly string[];
  readonly category: BuffCoverageSpan["category"];
  readonly startCombatMs: number;
  readonly endCombatMs: number;
  readonly durationCombatMs: number;
  readonly coveredProgramIndices: readonly number[];
  readonly firstPressNumber: number | null;
  readonly lastPressNumber: number | null;
}

export interface CueBuffCoverageSummary {
  readonly groups: readonly CueBuffCoverageGroup[];
  readonly coveredProgramIndices: ReadonlySet<number>;
}

export function computeCueBuffCoverage(
  cue: Pick<
    CueInstructionReport,
    "programIndex" | "slot" | "pressCombatMs" | "releaseCombatMs" | "blockedReason"
  >,
  cues: readonly CueInstructionReport[],
  buffSpans: readonly BuffCoverageSpan[] | undefined,
): CueBuffCoverageSummary {
  const granted = findCueGrantedSkillBuffSpans(cue, buffSpans);
  if (!granted.length) {
    return { groups: [], coveredProgramIndices: new Set<number>() };
  }

  const buckets = new Map<
    string,
    {
      keys: Set<string>;
      category: BuffCoverageSpan["category"];
      startCombatMs: number;
      endCombatMs: number;
    }
  >();

  for (const sp of granted) {
    const bucketKey = `${sp.category}|${Math.round(sp.startCombatMs / 150)}|${Math.round(sp.endCombatMs / 150)}`;
    const existing = buckets.get(bucketKey);
    if (existing) {
      existing.keys.add(sp.buffKey);
      existing.startCombatMs = Math.min(existing.startCombatMs, sp.startCombatMs);
      existing.endCombatMs = Math.max(existing.endCombatMs, sp.endCombatMs);
    } else {
      buckets.set(bucketKey, {
        keys: new Set([sp.buffKey]),
        category: sp.category,
        startCombatMs: sp.startCombatMs,
        endCombatMs: sp.endCombatMs,
      });
    }
  }

  const allCovered = new Set<number>();
  const groups: CueBuffCoverageGroup[] = [];

  for (const bucket of [...buckets.values()].sort(
    (a, b) => buffCategoryPriority(b.category) - buffCategoryPriority(a.category),
  )) {
    const coveredIndices: number[] = [];
    let firstPress: number | null = null;
    let lastPress: number | null = null;
    for (const other of cues) {
      if (other.programIndex === cue.programIndex || other.blockedReason) continue;
      if (
        other.pressCombatMs < bucket.startCombatMs - 200 ||
        other.pressCombatMs > bucket.endCombatMs + 250
      ) {
        continue;
      }
      if (!other.coveredBuffs.some((k) => bucket.keys.has(k))) continue;
      coveredIndices.push(other.programIndex);
      allCovered.add(other.programIndex);
      if (other.pressNumber != null) {
        if (firstPress == null) firstPress = other.pressNumber;
        lastPress = other.pressNumber;
      }
    }
    groups.push({
      keys: [...bucket.keys],
      category: bucket.category,
      startCombatMs: bucket.startCombatMs,
      endCombatMs: bucket.endCombatMs,
      durationCombatMs: Math.max(0, bucket.endCombatMs - bucket.startCombatMs),
      coveredProgramIndices: coveredIndices,
      firstPressNumber: firstPress,
      lastPressNumber: lastPress,
    });
  }

  return { groups, coveredProgramIndices: allCovered };
}

export function resolveBuffRemainingCombatMs(
  buffKey: string,
  cue: Pick<CueInstructionReport, "pressCombatMs">,
  buffSpans: readonly BuffCoverageSpan[] | undefined,
): number | null {
  if (!buffSpans?.length) return null;
  let bestRemain: number | null = null;
  for (const sp of buffSpans) {
    if (sp.buffKey !== buffKey) continue;
    if (sp.startCombatMs > cue.pressCombatMs + 350) continue;
    const remain = sp.endCombatMs - cue.pressCombatMs;
    if (remain < 100) continue;
    if (sp.endCombatMs - sp.startCombatMs > 30_500) continue;
    if (bestRemain == null || remain > bestRemain) bestRemain = remain;
  }
  return bestRemain;
}
