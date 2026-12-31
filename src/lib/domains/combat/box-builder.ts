import { getCombatCatalog, isCombatCatalogLoaded } from "./catalog";
import { createSlotUserInput } from "./loadout";
import { getCombatPresets, isCombatPresetsLoaded, type SquadPresetGroup } from "./presets";
import { buildCombatSolveRequest } from "./state";
import type {
  CombatPlannedGoalMap,
  CombatPlannerState,
  CombatRosterEntry,
  CombatSolveRequest,
  CombatWeaponEntry,
  RosterStage,
  SlotUserInput,
  WeaponPoolMode,
} from "./types";
import { OPERATOR_META, type OperatorId } from "#lib/domains/operators/operators.gen";
import { mapTuple4 } from "#lib/utils/math";

export interface BoxRosterSummaryEntry {
  readonly owned: boolean;
  readonly elite?: number;
  readonly level?: number;
  readonly potential?: number;
}

export interface SlotSubstituteCandidate {
  readonly operatorId: OperatorId;
  readonly score: number;
  readonly reasons: readonly string[];
}

export type BoxSquadCandidateSource =
  | "preset_4_4"
  | "preset_3_4_sub"
  | "synergy_auto";

export interface BoxSquadCandidate {
  readonly key: string;
  readonly operatorIds: readonly [OperatorId, OperatorId, OperatorId, OperatorId];
  readonly source: BoxSquadCandidateSource;
  readonly label: string;
  readonly group?: SquadPresetGroup;
  readonly substitutedOperatorId?: OperatorId;
  readonly basePresetId?: string;
}

function squadSetKey(ids: readonly OperatorId[]): string {
  return [...ids].sort().join("|");
}

function investmentScore(entry?: BoxRosterSummaryEntry): number {
  if (!entry?.owned) return 0;
  return (entry.elite ?? 0) * 1.5 + (entry.level ?? 1) / 30 + (entry.potential ?? 0) * 0.35;
}

function collectSkillTags(opId: OperatorId): Set<string> {
  const tags = new Set<string>();
  if (!isCombatCatalogLoaded()) return tags;
  const op = getCombatCatalog().operators[opId];
  if (!op) return tags;
  for (const sk of [op.skills.attack, op.skills.battle, op.skills.combo, op.skills.ultimate]) {
    for (const t of sk.tags) tags.add(t);
  }
  return tags;
}

export function getOwnedCombatOperators(
  roster: Readonly<Partial<Record<OperatorId, BoxRosterSummaryEntry>>>,
): OperatorId[] {
  if (!isCombatCatalogLoaded()) return [];
  const ops = getCombatCatalog().operators;
  return (Object.keys(ops) as OperatorId[])
    .filter((id) => Boolean(roster[id]?.owned))
    .sort((a, b) => {
      const ra = ops[a]?.rarity ?? 0;
      const rb = ops[b]?.rarity ?? 0;
      if (ra !== rb) return rb - ra;
      const invDiff = investmentScore(roster[b]) - investmentScore(roster[a]);
      if (Math.abs(invDiff) > 0.05) return invDiff;
      return OPERATOR_META[a].name.localeCompare(OPERATOR_META[b].name, "zh-Hans-CN");
    });
}

/**
 * Generates top owned substitute candidates for replacing `squad[slotIndex]`,
 * scored purely from catalog attributes, skill tags, and preset co-occurrence.
 */
export function generateSlotSubstituteCandidates(
  squad: readonly OperatorId[],
  slotIndex: number,
  roster: Readonly<Partial<Record<OperatorId, BoxRosterSummaryEntry>>>,
  limit = 6,
): SlotSubstituteCandidate[] {
  if (!isCombatCatalogLoaded() || slotIndex < 0 || slotIndex >= squad.length) return [];
  const catalog = getCombatCatalog();
  const targetId = squad[slotIndex];
  const targetOp = catalog.operators[targetId];
  const squadSet = new Set(squad);
  const teammates = squad.filter((_, idx) => idx !== slotIndex);
  const teammateSet = new Set(teammates);
  const teammateElements = new Set(
    teammates
      .map((id) => catalog.operators[id]?.element)
      .filter((el): el is NonNullable<typeof el> => Boolean(el)),
  );
  const targetTags = targetOp ? collectSkillTags(targetId) : new Set<string>();
  const presets = isCombatPresetsLoaded() ? getCombatPresets() : [];

  const coPresetScoreByOp = new Map<OperatorId, number>();
  const exactPresetMatch = new Set<OperatorId>();
  for (const preset of presets) {
    const memberIds = preset.members.map((m) => m.operatorId);
    const sharedWithTeam = memberIds.filter((id) => teammateSet.has(id)).length;
    if (sharedWithTeam === 0) continue;
    for (const id of memberIds) {
      if (squadSet.has(id)) continue;
      if (sharedWithTeam >= 3) {
        exactPresetMatch.add(id);
      }
      const prev = coPresetScoreByOp.get(id) ?? 0;
      const gain = sharedWithTeam >= 3 ? 34 : sharedWithTeam === 2 ? 16 : 6;
      if (gain > prev) coPresetScoreByOp.set(id, gain);
    }
  }

  const ownedIds = getOwnedCombatOperators(roster).filter((id) => !squadSet.has(id));
  const scored: SlotSubstituteCandidate[] = [];

  for (const candId of ownedIds) {
    const candOp = catalog.operators[candId];
    if (!candOp) continue;
    const entry = roster[candId];
    let score = 0;
    const reasons: string[] = [];

    const coScore = coPresetScoreByOp.get(candId) ?? 0;
    if (coScore > 0) {
      score += coScore;
      if (exactPresetMatch.has(candId)) {
        reasons.push("预设原配");
      } else if (coScore >= 16) {
        reasons.push("同体系常搭");
      }
    }

    if (targetOp && candOp.element === targetOp.element) {
      score += 24;
      reasons.push("同属性");
    } else if (teammateElements.has(candOp.element)) {
      score += 12;
      reasons.push("契合队内属性");
    }

    if (targetOp && candOp.profession === targetOp.profession) {
      score += 14;
      reasons.push("同职业");
    }

    if (targetTags.size > 0) {
      const candTags = collectSkillTags(candId);
      let sharedTags = 0;
      for (const tag of candTags) {
        if (targetTags.has(tag)) sharedTags += 1;
      }
      if (sharedTags > 0) {
        score += Math.min(15, sharedTags * 5);
        if (reasons.length < 2) reasons.push("机制相近");
      }
    }

    score += candOp.rarity * 2.2 + Math.min(8, investmentScore(entry));
    if (entry && (entry.level ?? 0) >= 70 && reasons.length < 3) {
      reasons.push(`Lv.${entry.level}`);
    }

    scored.push({
      operatorId: candId,
      score,
      reasons: reasons.slice(0, 3),
    });
  }

  return scored
    .sort((a, b) => {
      if (b.score !== a.score) return b.score - a.score;
      return OPERATOR_META[a.operatorId].name.localeCompare(
        OPERATOR_META[b.operatorId].name,
        "zh-Hans-CN",
      );
    })
    .slice(0, Math.max(1, limit));
}

/**
 * Stage A deterministic candidate generator for the Box Auto-Team Builder.
 * Prioritizes 4/4 owned presets, then 3/4 owned presets completed with an owned substitute,
 * then falls back to element/profession-coherent combinations from the user's owned box.
 */
export function generateBoxSquadCandidates(
  roster: Readonly<Partial<Record<OperatorId, BoxRosterSummaryEntry>>>,
  options?: {
    anchorOperatorId?: OperatorId | null;
    maxCandidates?: number;
  },
): BoxSquadCandidate[] {
  if (!isCombatCatalogLoaded()) return [];
  const maxCandidates = Math.max(1, options?.maxCandidates ?? 8);
  const anchorId = options?.anchorOperatorId ?? null;
  const ownedIds = getOwnedCombatOperators(roster);
  if (ownedIds.length < 4) return [];
  if (anchorId && !roster[anchorId]?.owned) return [];

  const catalog = getCombatCatalog();
  const presets = isCombatPresetsLoaded() ? getCombatPresets() : [];
  const seenKeys = new Set<string>();
  const out: BoxSquadCandidate[] = [];

  const pushCandidate = (cand: BoxSquadCandidate) => {
    if (out.length >= maxCandidates) return;
    if (seenKeys.has(cand.key)) return;
    seenKeys.add(cand.key);
    out.push(cand);
  };

  const avgInvestment = (ids: readonly OperatorId[]) =>
    ids.reduce((acc, id) => acc + investmentScore(roster[id]), 0) / ids.length;

  const presetRankScore = (
    p: (typeof presets)[number],
    ids: readonly OperatorId[],
  ): number =>
    (p.featured ? 30 : 0) +
    (p.origin === "meta" ? 18 : p.origin === "wheelchair" ? 15 : p.origin === "budget" ? 6 : 8) +
    avgInvestment(ids);

  // 1. 4/4 owned presets
  const completePresets = presets
    .map((preset) => {
      const ids = preset.members.map((m) => m.operatorId) as [
        OperatorId,
        OperatorId,
        OperatorId,
        OperatorId,
      ];
      return { preset, ids };
    })
    .filter(
      ({ ids }) =>
        ids.every((id) => Boolean(roster[id]?.owned)) &&
        (!anchorId || ids.includes(anchorId)),
    )
    .sort((a, b) => presetRankScore(b.preset, b.ids) - presetRankScore(a.preset, a.ids));

  for (const { preset, ids } of completePresets) {
    pushCandidate({
      key: squadSetKey(ids),
      operatorIds: ids,
      source: "preset_4_4",
      label: preset.name,
      group: preset.group,
      basePresetId: preset.id,
    });
  }

  // 2. 3/4 owned presets completed with best owned substitute (or anchor)
  if (out.length < maxCandidates) {
    const partialPresets = presets
      .map((preset) => {
        const ids = preset.members.map((m) => m.operatorId) as [
          OperatorId,
          OperatorId,
          OperatorId,
          OperatorId,
        ];
        const missingIdx = ids.findIndex((id) => !roster[id]?.owned);
        const ownedCount = ids.filter((id) => Boolean(roster[id]?.owned)).length;
        return { preset, ids, missingIdx, ownedCount };
      })
      .filter(({ missingIdx, ownedCount }) => ownedCount === 3 && missingIdx >= 0)
      .sort((a, b) => {
        const aHasAnchor = anchorId && a.ids.includes(anchorId) ? 1 : 0;
        const bHasAnchor = anchorId && b.ids.includes(anchorId) ? 1 : 0;
        if (aHasAnchor !== bHasAnchor) return bHasAnchor - aHasAnchor;
        return presetRankScore(b.preset, b.ids) - presetRankScore(a.preset, a.ids);
      });

    for (const { preset, ids, missingIdx } of partialPresets) {
      if (out.length >= maxCandidates) break;
      const containsAnchor = !anchorId || ids.includes(anchorId);
      let subId: OperatorId | null = null;
      if (!containsAnchor && anchorId) {
        const missingOp = catalog.operators[ids[missingIdx]];
        const anchorOp = catalog.operators[anchorId];
        const teamProfs = new Set(
          ids
            .filter((_, idx) => idx !== missingIdx)
            .map((id) => catalog.operators[id]?.profession),
        );
        const fitsMissingSlot =
          Boolean(missingOp && anchorOp) &&
          (anchorOp!.element === missingOp!.element ||
            anchorOp!.profession === missingOp!.profession ||
            !teamProfs.has(anchorOp!.profession));
        if (!ids.includes(anchorId) && fitsMissingSlot) {
          subId = anchorId;
        }
      } else {
        const subs = generateSlotSubstituteCandidates(ids, missingIdx, roster, 2);
        subId = subs[0]?.operatorId ?? null;
      }
      if (!subId) continue;
      const filled = ids.map((id, idx) => (idx === missingIdx ? subId! : id)) as [
        OperatorId,
        OperatorId,
        OperatorId,
        OperatorId,
      ];
      if (anchorId && !filled.includes(anchorId)) continue;
      pushCandidate({
        key: squadSetKey(filled),
        operatorIds: filled,
        source: "preset_3_4_sub",
        label: `${preset.shortName} (换入 ${OPERATOR_META[subId].name})`,
        group: preset.group,
        substitutedOperatorId: subId,
        basePresetId: preset.id,
      });
    }
  }

  // 3. Fallback: element/profession-coherent squads from owned box
  const minDesired = Math.min(4, maxCandidates);
  if (out.length < minDesired) {
    const byElement = new Map<string, OperatorId[]>();
    for (const id of ownedIds) {
      const el = catalog.operators[id]?.element;
      if (!el) continue;
      const list = byElement.get(el);
      if (list) list.push(id);
      else byElement.set(el, [id]);
    }

    const seedElements = anchorId
      ? [
          catalog.operators[anchorId]?.element,
          ...Array.from(byElement.keys()).filter(
            (el) => el !== catalog.operators[anchorId]?.element,
          ),
        ].filter((el): el is string => Boolean(el))
      : Array.from(byElement.entries())
          .sort((a, b) => b[1].length - a[1].length)
          .map(([el]) => el);

    for (const el of seedElements) {
      if (out.length >= maxCandidates) break;
      const picked: OperatorId[] = [];
      if (anchorId) picked.push(anchorId);
      const sameEl = (byElement.get(el) ?? []).filter((id) => !picked.includes(id));
      for (const id of sameEl) {
        if (picked.length >= 4) break;
        picked.push(id);
      }
      if (picked.length < 4) {
        // Fill remaining slots with highest-value owned operators, preferring distinct professions
        const usedProfs = new Set(
          picked.map((id) => catalog.operators[id]?.profession).filter((p) => p !== undefined),
        );
        const remaining = ownedIds
          .filter((id) => !picked.includes(id))
          .sort((a, b) => {
            const pa = usedProfs.has(catalog.operators[a]?.profession ?? -1) ? 0 : 1;
            const pb = usedProfs.has(catalog.operators[b]?.profession ?? -1) ? 0 : 1;
            if (pa !== pb) return pb - pa;
            return (
              (catalog.operators[b]?.rarity ?? 0) * 3 +
              investmentScore(roster[b]) -
              ((catalog.operators[a]?.rarity ?? 0) * 3 + investmentScore(roster[a]))
            );
          });
        for (const id of remaining) {
          if (picked.length >= 4) break;
          picked.push(id);
        }
      }
      if (picked.length === 4) {
        const tuple = picked as [OperatorId, OperatorId, OperatorId, OperatorId];
        pushCandidate({
          key: squadSetKey(tuple),
          operatorIds: tuple,
          source: "synergy_auto",
          label: anchorId
            ? `${OPERATOR_META[anchorId].name} 核心自组`
            : "BOX 智能自组",
        });
      }
    }
  }

  return out;
}

export interface BuildProbeSolveOptions {
  readonly baseState: CombatPlannerState;
  readonly squad: readonly [SlotUserInput, SlotUserInput, SlotUserInput, SlotUserInput];
  readonly rosterStage: RosterStage;
  readonly weaponPoolMode: WeaponPoolMode;
  readonly weaponCopyStrict: boolean;
  readonly combatRoster: Readonly<Partial<Record<OperatorId, CombatRosterEntry>>>;
  readonly combatWeapons: Readonly<Record<string, CombatWeaponEntry>>;
  readonly plannedGoals: CombatPlannedGoalMap;
  readonly preserveLocks?: boolean;
}

export function buildProbeSolveRequest(
  opts: BuildProbeSolveOptions,
): CombatSolveRequest {
  const probeState: CombatPlannerState = {
    ...opts.baseState,
    progressionSource: "roster",
    rosterStage: opts.rosterStage,
    gearScope: opts.preserveLocks ? opts.baseState.gearScope : "weapons_and_equips",
    weaponPoolMode: opts.weaponPoolMode,
    weaponCopyStrict: opts.weaponCopyStrict,
    activeTier: "standard",
    pinnedMainControl: opts.preserveLocks ? opts.baseState.pinnedMainControl : null,
    pinnedComboPriority: null,
    derivedPolicies: opts.preserveLocks ? opts.baseState.derivedPolicies : {},
    customProgram: null,
    squad: [opts.squad[0], opts.squad[1], opts.squad[2], opts.squad[3]],
  };
  return buildCombatSolveRequest(probeState, opts.combatRoster, {
    weapons: opts.combatWeapons,
    plannedGoals: opts.plannedGoals,
  });
}

export function buildProbeSquadFromIds(
  operatorIds: readonly [OperatorId, OperatorId, OperatorId, OperatorId],
  combatRoster: Readonly<Partial<Record<OperatorId, CombatRosterEntry>>>,
): [SlotUserInput, SlotUserInput, SlotUserInput, SlotUserInput] {
  return mapTuple4(operatorIds, (opId) =>
    createSlotUserInput(opId, {
      rosterEntry: combatRoster[opId],
    }),
  );
}
