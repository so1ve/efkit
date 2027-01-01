import { describe, expect, it } from "vitest";
import type { BuffCoverageSpan } from "#lib/domains/combat/api.gen";
import { resolveSquadLoadout } from "#lib/domains/combat/loadout";
import { analyzeSquadSynergy } from "#lib/domains/combat/synergy/analyze";
import { extractSquadSynergyFacts } from "#lib/domains/combat/synergy/extract";
import { scoreSquadSynergy, SYNERGY_SCORE_MODEL } from "#lib/domains/combat/synergy/score";
import type { SquadSynergyFacts } from "#lib/domains/combat/synergy/types";
import {
  makeCueReport,
  makeSyntheticSolution,
  stateForPreset,
} from "./test-helpers";

function makeBaseFacts(overrides: Partial<SquadSynergyFacts> = {}): SquadSynergyFacts {
  return {
    edges: [],
    unmetTriggers: [],
    buffCoverage: [],
    operatorLoops: [],
    activeNonIdleSlots: 4,
    totalSlots: 4,
    eligibleComboSlots: 4,
    triggeredEligibleSlots: 4,
    activeUnmetCount: 0,
    distinctCrossPairs: 4,
    crossTeamComboCasts: 10,
    totalComboCasts: 12,
    uptimeWeightedBuffs: 5.5,
    contributingSlotCount: 4,
    reactionAndTrueShare: 0.18,
    errorIssueCount: 0,
    battleInflictElems: ["Cryst"],
    battleInflictElemCount: 1,
    activeSpRecovery: 220,
    spConsumed: 700,
    spOverflow: 0,
    castsPer10s: 5.2,
    slotsWithUlt: 4,
    totalUlts: 4,
    chargeDeficits: 0,
    chargeTights: 0,
    deficitChargeRows: [],
    slot0OperatorId: null,
    nonInfoIssues: [],
    ...overrides,
  };
}

describe("reported synergy windows and sources", () => {
  it("intersects buff intervals with combat time before merging", () => {
    const squad = resolveSquadLoadout(stateForPreset("cryst_si_last_rite").squad);
    const solution = makeSyntheticSolution(squad, { combatMs: 10_000 });
    const span = (start: number, end: number, key = "team_amp"): BuffCoverageSpan => ({
      key, buffKey: key, category: "amp", scope: "team", stat: "amp", value: 0.2,
      target: "all_allies", elemFilter: { exact: "Cryst" }, element: "Cryst",
      damageWindowEnd: "expiry", ownerSlot: null, startElapsedMs: start, endElapsedMs: end,
      startCombatMs: start, endCombatMs: end,
    });
    solution.multiLane.buffSpans = [
      span(-500, 1000), span(8200, 11000), span(9000, 30000), span(12000, 40000, "late"),
      span(10000, 10500, "boundary"), span(2500, 2500, "empty"),
    ];
    const { buffCoverage } = extractSquadSynergyFacts(squad, solution);
    expect(buffCoverage).toHaveLength(1);
    expect(buffCoverage[0].uptimePct).toBeCloseTo(28);
  });

  it("uses the consumed combo source during takeover without relying on a HUD prompt", () => {
    const squad = resolveSquadLoadout(stateForPreset("pulse_zhuang_fangyi_conduct").squad);
    const solution = makeSyntheticSolution(squad, {
      mainControlSlot: 1, mainControlOperatorId: squad[1].operatorId,
      cues: [makeCueReport({
        slot: 1, operatorId: squad[1].operatorId, programIndex: 0, action: "combo", comboSourceSlot: 0,
      })],
    });
    solution.slotCapabilities[1].comboTriggerKey = "final_strike";
    solution.slotCapabilities[1].isFinalStrikeCombo = true;
    expect(extractSquadSynergyFacts(squad, solution).edges).toMatchObject([{
      fromSlot: 0, fromOperatorId: squad[0].operatorId, toSlot: 1, isSelfTrigger: false, sourceAction: "重击",
    }]);
  });
});

describe("declarative squad synergy scoring model", () => {
  it("calibrates 8 squad archetypes with monotonic scores and exact integrity factors", () => {
    // 1. Mature 4-member full-participation squad
    const mature = scoreSquadSynergy(makeBaseFacts(), SYNERGY_SCORE_MODEL);
    expect(mature.baseScore).toBeGreaterThanOrEqual(85);
    expect(mature.compatibilityScore).toBe(mature.baseScore);
    expect(mature.integrityFactor).toBe(1);
    expect(mature.penalties).toEqual([]);
    expect(mature.penaltyNote).toBeUndefined();
    expect(mature.verdictTone).toBe("ok");

    // 2. Minor tight charge (no integrity penalty, small charge dimension dip)
    const tightCharge = scoreSquadSynergy(makeBaseFacts({ chargeTights: 1 }));
    expect(tightCharge.penalties).toEqual([]);
    expect(mature.compatibilityScore).toBeGreaterThanOrEqual(tightCharge.compatibilityScore);

    // 3. Single broken combo chain (1 unmet trigger)
    const oneUnmet = scoreSquadSynergy(
      makeBaseFacts({ activeUnmetCount: 1, triggeredEligibleSlots: 3, distinctCrossPairs: 3 }),
    );
    expect(oneUnmet.penalties.some((p) => p.label === "连携断链")).toBe(true);
    expect(mature.compatibilityScore).toBeGreaterThan(oneUnmet.compatibilityScore);

    // 4. Severe broken combo chain (2 unmet triggers)
    const twoUnmet = scoreSquadSynergy(
      makeBaseFacts({ activeUnmetCount: 2, triggeredEligibleSlots: 2, distinctCrossPairs: 1 }),
    );
    expect(oneUnmet.compatibilityScore).toBeGreaterThan(twoUnmet.compatibilityScore);

    // 5. Severe charge deficit (1 and 2 slots failing ult cycle)
    const oneDeficit = scoreSquadSynergy(makeBaseFacts({ chargeDeficits: 1 }));
    const twoDeficits = scoreSquadSynergy(
      makeBaseFacts({ chargeDeficits: 2, slotsWithUlt: 2, totalUlts: 2 }),
    );
    expect(oneDeficit.penalties.some((p) => p.label === "充能缺口")).toBe(true);
    expect(tightCharge.compatibilityScore).toBeGreaterThan(oneDeficit.compatibilityScore);
    expect(oneDeficit.compatibilityScore).toBeGreaterThan(twoDeficits.compatibilityScore);

    // 6. One AFK/idle slot (0.75x structural integrity factor)
    const oneIdle = scoreSquadSynergy(
      makeBaseFacts({
        activeNonIdleSlots: 3,
        contributingSlotCount: 3,
        slotsWithUlt: 3,
        triggeredEligibleSlots: 3,
      }),
    );
    expect(oneIdle.penalties.some((p) => Math.abs(p.factor - 0.75) < 1e-6)).toBe(true);
    expect(mature.compatibilityScore).toBeGreaterThan(oneIdle.compatibilityScore);

    // 7. Two AFK/idle slots (0.50x factor) & stacked blocking errors
    const twoIdle = scoreSquadSynergy(
      makeBaseFacts({
        activeNonIdleSlots: 2,
        contributingSlotCount: 2,
        slotsWithUlt: 2,
        triggeredEligibleSlots: 2,
      }),
    );
    const brokenErrors = scoreSquadSynergy(
      makeBaseFacts({
        activeNonIdleSlots: 3,
        errorIssueCount: 2,
        activeUnmetCount: 1,
      }),
    );
    expect(twoIdle.penalties.some((p) => Math.abs(p.factor - 0.5) < 1e-6)).toBe(true);
    expect(oneIdle.compatibilityScore).toBeGreaterThan(twoIdle.compatibilityScore);
    expect(oneIdle.compatibilityScore).toBeGreaterThan(brokenErrors.compatibilityScore);
    expect(brokenErrors.penalties.some((p) => p.label === "阻塞错误")).toBe(true);

    // 8. 4★ mismatched multi-element squad (3 competing inflict elements + unmet triggers + poor economy)
    const mismatched4Star = scoreSquadSynergy(
      makeBaseFacts({
        activeNonIdleSlots: 3,
        triggeredEligibleSlots: 1,
        activeUnmetCount: 2,
        distinctCrossPairs: 1,
        crossTeamComboCasts: 2,
        totalComboCasts: 2,
        uptimeWeightedBuffs: 0.8,
        contributingSlotCount: 2,
        reactionAndTrueShare: 0.02,
        battleInflictElems: ["Fire", "Cryst", "Pulse"],
        battleInflictElemCount: 3,
        activeSpRecovery: 20,
        spConsumed: 500,
        spOverflow: 150,
        castsPer10s: 2.0,
        slotsWithUlt: 2,
        totalUlts: 2,
        chargeDeficits: 2,
      }),
    );
    expect(mismatched4Star.verdictTone).toBe("danger");
    expect(mismatched4Star.compatibilityScore).toBeLessThan(40);
    expect(mismatched4Star.penaltyNote).toContain("结构折扣");
    expect(mismatched4Star.dimensionScores).toHaveLength(4);
    for (const dim of mismatched4Star.dimensionScores) {
      expect(dim.score).toBeGreaterThanOrEqual(0);
      expect(dim.score).toBeLessThanOrEqual(dim.max);
    }
  });

  it("extracts team/enemy buff spans, excludes self/idle buffs, and attributes cross-slot trigger edges", () => {
    const st = stateForPreset("cryst_si_last_rite");
    const squad = resolveSquadLoadout(st.squad, null);
    const [op0, op1, op2, op3] = squad;

    const solution = makeSyntheticSolution(squad, {
      cues: [
        makeCueReport({
          programIndex: 0,
          slot: 0,
          operatorId: op0.operatorId,
          action: "battle",
          pressElapsedMs: 1000,
          releaseElapsedMs: 1900,
        }),
        makeCueReport({
          programIndex: 1,
          slot: 1,
          operatorId: op1.operatorId,
          action: "combo",
          pressElapsedMs: 2100,
          releaseElapsedMs: 2900,
        }),
        makeCueReport({
          programIndex: 2,
          slot: 2,
          operatorId: op2.operatorId,
          action: "combo",
          pressElapsedMs: 3600,
          releaseElapsedMs: 4400,
        }),
      ],
      byOperator: [
        { slot: 0, operatorId: op0.operatorId, element: "Cryst", directDamage: 280_000, reactionDamage: 40_000, trueDamage: 0, totalDamage: 320_000, sharePct: 53.3, attackChains: 5, battleCasts: 3, comboCasts: 1, ultCasts: 1 },
        { slot: 1, operatorId: op1.operatorId, element: "Cryst", directDamage: 140_000, reactionDamage: 60_000, trueDamage: 0, totalDamage: 200_000, sharePct: 33.3, attackChains: 0, battleCasts: 2, comboCasts: 2, ultCasts: 1 },
        { slot: 2, operatorId: op2.operatorId, element: "Cryst", directDamage: 80_000, reactionDamage: 0, trueDamage: 0, totalDamage: 80_000, sharePct: 13.4, attackChains: 0, battleCasts: 1, comboCasts: 1, ultCasts: 1 },
        // Slot 3 completely idle (0 battle / 0 combo / 0 ult)
        { slot: 3, operatorId: op3.operatorId, element: "Cryst", directDamage: 0, reactionDamage: 0, trueDamage: 0, totalDamage: 0, sharePct: 0, attackChains: 0, battleCasts: 0, comboCasts: 0, ultCasts: 0 },
      ],
      multiLane: {
        totalElapsedMs: 20_000,
        totalCombatMs: 18_000,
        controllerChains: [],
        actorSpans: [],
        cinematicSpans: [],
        hits: [
          {
            elapsedMs: 1800,
            combatMs: 1800,
            slot: 0,
            operatorId: op0.operatorId,
            programIndex: 0,
            hitKey: "battle",
            element: "Cryst",
            damage: 30_000,
            isAnchorHit: true,
            isFinalStrike: false,
            isReaction: false,
            isFixedTrueDmg: false,
            activeCoverages: [],
            missedCoverages: [],
          },
          {
            elapsedMs: 3300,
            combatMs: 3300,
            slot: 1,
            operatorId: op1.operatorId,
            programIndex: 1,
            hitKey: "combo",
            element: "Cryst",
            damage: 25_000,
            isAnchorHit: false,
            isFinalStrike: false,
            isReaction: true,
            isFixedTrueDmg: false,
            activeCoverages: [],
            missedCoverages: [],
          },
        ],
        buffSpans: [
          {
            key: "team_amp",
            buffKey: "si_ult_cryst_amp",
            elemFilter: { exact: "Cryst" },
            target: "all_allies",
            damageWindowEnd: "expiry",
            category: "amp",
            scope: "team",
            stat: "amp",
            ownerSlot: 1,
            element: "Cryst",
            value: 0.24,
            startElapsedMs: 2000,
            endElapsedMs: 14_000,
            startCombatMs: 2000,
            endCombatMs: 14_000,
          },
          {
            key: "enemy_vuln",
            buffKey: "last_rite_cryst_vuln",
            elemFilter: { exact: "Cryst" },
            target: "enemy",
            damageWindowEnd: "expiry",
            category: "vuln",
            scope: "enemy",
            stat: "vuln",
            ownerSlot: 2,
            element: "Cryst",
            value: 0.18,
            startElapsedMs: 3500,
            endElapsedMs: 12_500,
            startCombatMs: 3500,
            endCombatMs: 12_500,
          },
          // Self buff must be filtered out of team synergy coverage
          {
            key: "self_only",
            buffKey: "rossi_combo2_crit",
            elemFilter: { exact: "Cryst" },
            target: "self_only",
            damageWindowEnd: "expiry",
            category: "buff",
            scope: "self",
            stat: "crit_rate",
            ownerSlot: 0,
            element: "Cryst",
            value: 0.15,
            startElapsedMs: 0,
            endElapsedMs: 18_000,
            startCombatMs: 0,
            endCombatMs: 18_000,
          },
          // Buff owned by an idle slot must be filtered out
          {
            key: "idle_owner_buff",
            buffKey: "arcane_wisd_ult_amp",
            elemFilter: { exact: "Cryst" },
            target: "all_allies",
            damageWindowEnd: "expiry",
            category: "amp",
            scope: "team",
            stat: "amp",
            ownerSlot: 3,
            element: "Cryst",
            value: 0.1,
            startElapsedMs: 0,
            endElapsedMs: 18_000,
            startCombatMs: 0,
            endCombatMs: 18_000,
          },
        ],
        comboPromptSpans: [
          {
            slot: 1,
            triggerKey: "cryst_inflict_or_spell_burst",
            sourceSlot: 0,
            sourceProgramIndex: 0,
            causalFactKey: "arts_inflict_applied",
            controllerSlot: 0,
            openedElapsedMs: 1900,
            openedCombatMs: 1900,
            readyCombatMs: 1900,
            expiresCombatMs: 5900,
          },
          {
            slot: 2,
            triggerKey: "target_frozen",
            sourceSlot: 1,
            sourceProgramIndex: 1,
            causalFactKey: "reaction_triggered",
            controllerSlot: 0,
            openedElapsedMs: 3400,
            openedCombatMs: 3400,
            readyCombatMs: 3400,
            expiresCombatMs: 7400,
          },
        ],
        controllerSpans: [],
        stanceSpans: [],
      },
    });

    const facts = extractSquadSynergyFacts(squad, solution);
    expect(facts.activeNonIdleSlots).toBe(3);
    expect(facts.buffCoverage.map((b) => b.label)).toEqual(["流华寒冷增幅", "噬冬寒冷脆弱"]);
    expect(facts.edges).toHaveLength(2);
    expect(facts.edges.some((e) => e.fromSlot === 0 && e.toSlot === 1 && !e.isSelfTrigger)).toBe(true);
    expect(facts.edges.some((e) => e.fromSlot === 1 && e.toSlot === 2 && !e.isSelfTrigger)).toBe(true);
    expect(facts.unmetTriggers.some((u) => u.slot === 3 && u.kind === "idle_slot")).toBe(true);

    const report = analyzeSquadSynergy(squad, solution);
    expect(report.dimensionScores).toHaveLength(4);
    expect(report.penalties.some((p) => p.label === "挂机占格")).toBe(true);
    expect(report.diagnostics.length).toBeGreaterThan(0);
  });

  it("classifies reactive combo triggers structurally from SlotCapabilityReport", () => {
    const st = stateForPreset("cryst_si_last_rite");
    const squad = resolveSquadLoadout(st.squad, null);
    const solution = makeSyntheticSolution(squad, {
      slotCapabilities: squad.map((s, slot) => ({
        slot,
        operatorId: s.operatorId,
        comboTriggerKey: slot === 2 ? "reactive_ally_hit" : "final_strike",
        isReactiveCombo: slot === 2,
        isFinalStrikeCombo: slot !== 2,
      })),
      byOperator: squad.map((s, slot) => ({
        slot,
        operatorId: s.operatorId,
        element: "Cryst",
        directDamage: 100_000,
        reactionDamage: 0,
        trueDamage: 0,
        totalDamage: 100_000,
        sharePct: 25,
        attackChains: slot === 0 ? 4 : 0,
        battleCasts: 2,
        comboCasts: slot === 2 ? 0 : 1,
        ultCasts: 1,
      })),
    });

    const facts = extractSquadSynergyFacts(squad, solution);
    expect(facts.eligibleComboSlots).toBe(3);
    expect(facts.operatorLoops[2].comboStatus).toBe("reactive_hit");
    expect(facts.unmetTriggers.some((u) => u.slot === 2 && u.kind === "reactive_hit")).toBe(true);

    // When enemy attacks open actual combo windows for the reactive slot, report unused_prompt instead of zero-trigger copy
    solution.multiLane.comboPromptSpans = [
      {
        slot: 2,
        triggerKey: "reactive_ally_hit",
        controllerSlot: 0,
        openedElapsedMs: 3000,
        openedCombatMs: 3000,
        readyCombatMs: 3000,
        expiresCombatMs: 7000,
      },
    ];
    const withPrompts = extractSquadSynergyFacts(squad, solution);
    expect(withPrompts.eligibleComboSlots).toBe(4);
    expect(withPrompts.operatorLoops[2].comboStatus).toBe("unmet");
    const slot2Unmet = withPrompts.unmetTriggers.find((u) => u.slot === 2);
    expect(slot2Unmet?.kind).toBe("unused_prompt");
    expect(slot2Unmet?.reason).toContain("曾亮起 1 次连携窗口");
  });
});
