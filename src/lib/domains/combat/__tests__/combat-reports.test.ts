import { describe, expect, it } from "vitest";
import { ensureAtlasCatalog } from "#lib/domains/atlas";
import type { BuffCoverageSpan, ComboTriggerKind, CueWaitReport } from "#lib/domains/combat/api.gen";
import { resolveSquadLoadout } from "#lib/domains/combat/loadout";
import {
  computeCueBuffCoverage,
  getCuePlayerOps,
  isStanceCapsuleOp,
  resolveBuffRemainingCombatMs,
  shouldShowCueWaitPill,
} from "#lib/domains/combat/report-metrics";
import { OPERATOR_ID, OPERATOR_META } from "#lib/domains/operators/operators.gen";
import {
  ALREADY_IN_STANCE_LABELS,
  formatCueActionLabel,
  formatCueHint,
  NEEDS_PRIOR_STATE_LABELS,
} from "#lib/i18n/combat-action-keys";
import {
  formatAuditIssue,
  formatDamageDelta,
  formatMoveBlockReason,
} from "#lib/i18n/combat-audit";
import {
  formatBadgeLabel,
  formatBuffKey,
  formatFieldKey,
  formatFollowUpWindowLabel,
} from "#lib/i18n/combat-buff-keys";
import { formatHitKey } from "#lib/i18n/combat-hit-keys";
import { formatChargeStatus } from "#lib/i18n/combat-reports";
import {
  formatChargeUltSummary,
  formatCompactOpNote,
  formatCueWaitDetail,
  formatCueWaitPill,
  formatDefenseEvent,
  formatHealthShield,
  formatInspectorHandsOnGuide,
  formatInspectorPreLinkage,
  formatOrbEffectiveNote,
  formatOrbTopTag,
  formatSecondarySummary,
  formatSpDeltaNote,
  formatStanceCapsuleWing,
  formatTailSpanCard,
  formatUltBuffDurationNote,
  resolveStepSkillOverview,
} from "#lib/i18n/combat-timeline";
import { EMPTY_CELL } from "#lib/utils/format";
import { buildTheorycraftMarkdown } from "../../../../routes/combat/sheets/markdown-export";
import { makeCueReport, makeSyntheticSolution, stateForPreset } from "./test-helpers";

describe("combat report labels", () => {
  it("shows every operation once and handles empty playerOps cleanly", () => {
    const guard = { kind: "guard_counter_window", windowCombatMs: 1200, triggeredCounter: true } as const;
    const cue = makeCueReport({
      programIndex: 0, slot: 0, operatorId: OPERATOR_ID.purrchena, action: "battle",
      playerOps: [guard, { kind: "channeled_cast", durationCombatMs: 1200, grantsTransientLink: false }],
    });
    const guide = formatInspectorHandsOnGuide(cue, [cue.operatorId]);
    expect(guide.match(/触发弹反/g)).toHaveLength(1);
    expect(guide).toContain("持续引导");
    expect(getCuePlayerOps(cue)).toEqual(cue.playerOps);
    expect(getCuePlayerOps({ ...cue, playerOps: [] })).toEqual([]);
    expect(getCuePlayerOps({ ...cue, playerOps: undefined })).toEqual([]);
  });

  it("formats active defenses, squad health and secondary auras compactly", () => {
    const timing = { slot: 1, combatMs: 3000, elapsedMs: 3000 };
    expect(formatDefenseEvent({ ...timing, kind: "counter_triggered" })).toBe("弹反成功");
    expect(formatDefenseEvent({ ...timing, kind: "shield_applied", targetSlot: 0, amount: 543.8, durMs: 4000 })).toBe("1号位 护盾 +544");
    expect(formatDefenseEvent({ ...timing, kind: "healed", targetSlot: 2, amount: 72, wasFull: false })).toBe("3号位 治疗 +72");
    expect(formatHealthShield({ missingHp: 0, shield: 0 })).toBe("");
    expect(formatHealthShield({ missingHp: 53.1, shield: 200 })).toBe("缺血 54 / 护盾 200");
    expect(formatSecondarySummary({ count: 2, inflictions: ["Pulse"], conduct: 1, burning: 0, frozen: 0, corrupt: 0 }))
      .toBe("副目标 ×2 / 电磁附着 ×1 / 导电 ×1");
  });

  it("uses the actual SP change, including refunds", () => {
    expect(formatSpDeltaNote(200, 100)).toBe("-1格");
    expect(formatSpDeltaNote(200, 150)).toBe("-0.5格");
    expect(formatSpDeltaNote(100, 200)).toBe("+1格");
    expect(formatSpDeltaNote(100, 100, true)).toBe("受阻");
  });

  it("distinguishes new damage from an unchanged or absent baseline", () => {
    expect(formatDamageDelta(null, 100)).toBe("新增");
    expect(formatDamageDelta(null, 0)).toBe("—");
    expect(formatDamageDelta(0, 100)).toBe("+0.0%");
  });

  it("shows percentage points only for attainable efficiency margins", () => {
    const squad = resolveSquadLoadout(stateForPreset("cryst_si_last_rite").squad);
    const charge = makeSyntheticSolution(squad).chargeBySlot[0];
    expect(formatChargeStatus({ ...charge, marginPctPoints: 8.5 })).toContain("余 +8.5 百分点");
    expect(formatChargeStatus({ ...charge, status: "deficit", marginPctPoints: -12.3 }))
      .toContain("缺 12.3 百分点");
    expect(formatChargeStatus({ ...charge, status: "unreachable", requiredEff: 0 }))
      .toBe("无法靠充能补足");
    const issue = formatAuditIssue({ code: "charge_unreachable", severity: "error", operatorId: charge.operatorId });
    expect(issue.detail).toContain("固定回能不足");
    expect(issue.suggestion).toBeUndefined();
  });

  it("does not invent a press number for a timed-out hold", () => {
    const issue = formatAuditIssue({
      code: "action_blocked", severity: "error", actionKey: "hold",
      blockReason: { kind: "hold_timeout", hold_kind: "max_stacks" },
    });
    expect(issue.title).not.toContain("#0");
    expect(issue.detail).toContain("等待超时");
  });

  it("applies 450ms causal threshold vs 1800ms sp_regen threshold and formats dual-clock wait details", () => {
    const baseWait = {
      waitCombatMs: 1970,
      waitElapsedMs: 1970,
      controllerSlot: 0,
      basicStages: 4,
      finalStrikes: 1,
      enhancedAttacks: 0,
      aerialAttacks: 0,
      hadFinisher: false,
    };

    const fireComboCue = makeCueReport({
      programIndex: 3,
      slot: 1,
      operatorId: OPERATOR_ID.si,
      action: "combo",
      waitBefore: {
        ...baseWait,
        reason: { kind: "combo_trigger", trigger: "fire_inflict_consumed", sourceSlot: 2, sourceProgramIndex: 2 },
      },
    });
    expect(shouldShowCueWaitPill(fireComboCue)).toBe(true);
    expect(formatCueWaitPill(fireComboCue.waitBefore!)).toEqual({
      top: "重击×1",
      bottom: "+2.0s 等吞灼热",
      isCausal: true,
    });

    // Sub-2.4s explicit drain / cooldown / final-strike unlock waits are visible >= 450ms
    const drainCue = makeCueReport({
      programIndex: 4,
      slot: 1,
      operatorId: OPERATOR_ID.si,
      action: "battle",
      waitBefore: {
        ...baseWait,
        waitCombatMs: 480,
        waitElapsedMs: 480,
        basicStages: 0,
        finalStrikes: 0,
        reason: { kind: "inflight_damage_drain" },
      },
    });
    expect(shouldShowCueWaitPill(drainCue)).toBe(true);
    expect(formatCueWaitPill(drainCue.waitBefore!)).toEqual({
      top: "等命中再收笔",
      bottom: "+0.5s",
      isCausal: true,
    });

    // Pure sp_regen below 1800ms is hidden; >= 1800ms is shown with enhanced volley / heavy strike count
    const shortSpCue = makeCueReport({
      programIndex: 5,
      slot: 0,
      operatorId: OPERATOR_ID.yvonne,
      action: "battle",
      waitBefore: { ...baseWait, waitCombatMs: 1500, reason: { kind: "sp_regen" } },
    });
    expect(shouldShowCueWaitPill(shortSpCue)).toBe(false);

    const volleySpCue = makeCueReport({
      programIndex: 6,
      slot: 0,
      operatorId: OPERATOR_ID.yvonne,
      action: "battle",
      waitBefore: {
        ...baseWait,
        waitCombatMs: 2600,
        waitElapsedMs: 4000,
        basicStages: 0,
        finalStrikes: 0,
        enhancedAttacks: 13,
        reason: { kind: "sp_regen" },
      },
    });
    expect(shouldShowCueWaitPill(volleySpCue)).toBe(true);
    expect(formatCueWaitPill(volleySpCue.waitBefore!)).toEqual({
      top: "连射×13",
      bottom: "+2.6s 回技",
      isCausal: false,
    });

    const detail = formatCueWaitDetail(volleySpCue.waitBefore!, {
      targetOperatorId: OPERATOR_ID.yvonne,
      squadOperatorIds: [OPERATOR_ID.yvonne, OPERATOR_ID.tangtang, OPERATOR_ID.xaihi, OPERATOR_ID.arcane],
    });
    expect(detail.timingLine).toBe("停表 +2.60s / 实机 +4.00s");
    expect(detail.controllerLine).toContain(OPERATOR_META[OPERATOR_ID.yvonne].name);
    expect(detail.attackLine).toContain("强化攻击 13 次");

    // Routine short actor_animation_lock (<1100ms combat and <1500ms elapsed) is hidden,
    // while long animation/cinematic locks (>=1100ms combat or >=1500ms elapsed) are shown.
    const routineLock = makeCueReport({
      programIndex: 7,
      slot: 0,
      operatorId: OPERATOR_ID.typhoeus,
      action: "combo",
      waitBefore: { ...baseWait, waitCombatMs: 600, waitElapsedMs: 600, reason: { kind: "actor_animation_lock" } },
    });
    expect(shouldShowCueWaitPill(routineLock)).toBe(false);

    const camilleUltLock = makeCueReport({
      programIndex: 8,
      slot: 2,
      operatorId: OPERATOR_ID.camille,
      action: "battle",
      waitBefore: { ...baseWait, waitCombatMs: 840, waitElapsedMs: 2140, reason: { kind: "actor_animation_lock" } },
    });
    expect(shouldShowCueWaitPill(camilleUltLock)).toBe(true);

    // In-flight skill/SP-conversion Ultimate energy wait (distinct from tactical item energy)
    const inflightEnergyCue = makeCueReport({
      programIndex: 9,
      slot: 1,
      operatorId: OPERATOR_ID.perlica,
      action: "ultimate",
      waitBefore: {
        ...baseWait,
        waitCombatMs: 520,
        waitElapsedMs: 520,
        basicStages: 0,
        finalStrikes: 0,
        reason: { kind: "inflight_energy" },
      },
    });
    expect(shouldShowCueWaitPill(inflightEnergyCue)).toBe(true);
    expect(formatCueWaitPill(inflightEnergyCue.waitBefore!)).toEqual({
      top: "等在途回能",
      bottom: "+0.5s",
      isCausal: true,
    });
    const inflightDetail = formatCueWaitDetail(inflightEnergyCue.waitBefore!, {
      targetOperatorId: OPERATOR_ID.perlica,
      squadOperatorIds: [OPERATOR_ID.zhuang_fangyi, OPERATOR_ID.perlica, OPERATOR_ID.arcane, OPERATOR_ID.liino],
    });
    expect(inflightDetail.reasonLine).toBe(
      `等待在途技能命中或耗技转化补足 ${OPERATOR_META[OPERATOR_ID.perlica].name} 终结技能量`,
    );
  });

  it("uses squad elements and the upcoming action to explain waits", () => {
    const base = {
      waitCombatMs: 2600, waitElapsedMs: 2600, controllerSlot: 0,
      basicStages: 0, finalStrikes: 0, enhancedAttacks: 0, aerialAttacks: 0, hadFinisher: false,
    };
    const cold = OPERATOR_ID.last_rite;
    const fire = OPERATOR_ID.laevatain;
    const natural = OPERATOR_ID.kay;
    const cases: [ComboTriggerKind, string[], string][] = [
      ["cryst_or_fire_inflict_consumed", [cold], "等吞寒冷"],
      ["cryst_or_fire_inflict_consumed", [fire], "等吞灼热"],
      ["cryst_or_fire_inflict_consumed", [cold, fire], "等吞寒/火"],
      ["target_cryst_or_natural_two_stacks", [cold], "等2层寒冷"],
      ["target_cryst_or_natural_two_stacks", [natural], "等2层自然"],
      ["target_cryst_or_natural_two_stacks", [cold, natural], "等2层寒/自然"],
      ["natural_or_two_arts_inflict", [natural], "等挂自然"],
      ["natural_or_two_arts_inflict", [cold], "等2层附着"],
      ["target_burning_or_corrupt", [fire], "等燃烧"],
      ["target_burning_or_corrupt", [natural], "等腐蚀"],
      ["target_burning_or_corrupt", [natural, fire], "等燃烧或腐蚀"],
      ["target_cryst_three_stacks", [cold], "等3层寒冷"],
    ];
    for (const [trigger, squadOperatorIds, label] of cases) {
      const wait: CueWaitReport = { ...base, reason: { kind: "combo_trigger", trigger } };
      expect(formatCueWaitPill(wait, { squadOperatorIds })).toEqual({
        top: label,
        bottom: "+2.6s",
        isCausal: true,
      });
    }
    const targetCue = makeCueReport({
      programIndex: 2, slot: 1, operatorId: OPERATOR_ID.arcane, action: "ultimate", formId: "ult_p2",
    });
    const unlock: CueWaitReport = {
      ...base, finalStrikes: 2, reason: { kind: "final_strike_unlock", requiredStrikes: 2 },
    };
    expect(formatCueWaitPill(unlock, { targetCue })).toMatchObject({ top: "重击×2", bottom: "+2.6s 解锁二段" });
    expect(formatCueWaitPill(unlock).bottom).toBe("+2.6s 解锁技能");
    const recovery: CueWaitReport = { ...base, reason: { kind: "actor_animation_lock" } };
    const plunge = makeCueReport({ programIndex: 3, slot: 0, operatorId: cold, action: "plunge" });
    expect(formatCueWaitPill(recovery)).toEqual({ top: "等收招", bottom: "+2.6s", isCausal: true });
    expect(formatCueWaitPill(recovery, { targetCue: plunge })).toEqual({
      top: "等落位跳劈",
      bottom: "+2.6s",
      isCausal: true,
    });
    expect(formatCueWaitDetail(recovery, { targetCue: plunge, squadOperatorIds: [cold] }).reasonLine)
      .toContain(`驻场主控 ${OPERATOR_META[cold].name} 完成当前技能动作`);

    const basicSpWait: CueWaitReport = {
      ...base,
      waitCombatMs: 2480,
      waitElapsedMs: 2480,
      basicStages: 3,
      finalStrikes: 0,
      reason: { kind: "sp_regen" },
    };
    expect(formatCueWaitPill(basicSpWait)).toEqual({
      top: "等回技",
      bottom: "+2.5s",
      isCausal: false,
    });
    const prevSpCue = makeCueReport({
      programIndex: 4,
      slot: 1,
      operatorId: OPERATOR_ID.tangtang,
      action: "combo",
      spAfter: 80,
    });
    const nextSpCue = makeCueReport({
      programIndex: 5,
      slot: 2,
      operatorId: OPERATOR_ID.arcane,
      action: "battle",
      spBefore: 100,
      spCost: 100,
    });
    const spMap = new Map([
      [4, prevSpCue],
      [5, nextSpCue],
    ]);
    expect(formatCueWaitPill(basicSpWait, { targetCue: nextSpCue })).toEqual({
      top: "回至1格",
      bottom: "+2.5s",
      isCausal: false,
    });
    expect(
      formatCueWaitPill(
        { ...basicSpWait, waitCombatMs: 5700, finalStrikes: 2 },
        { targetCue: { ...nextSpCue, spBefore: 112 } },
      ),
    ).toEqual({
      top: "重击×2",
      bottom: "+5.7s 回至1格",
      isCausal: false,
    });
    expect(
      formatCueWaitPill(basicSpWait, { targetCue: { ...nextSpCue, spBefore: 180, spCost: 100 } }),
    ).toEqual({
      top: "回至1.8格",
      bottom: "+2.5s",
      isCausal: false,
    });
    expect(
      formatCueWaitDetail(basicSpWait, {
        targetCue: nextSpCue,
        cueByProgramIdx: spMap,
        squadOperatorIds: [cold],
      }).reasonLine,
    ).toBe("等待队伍技力自然恢复至 1格（0.8格 → 1格）");
    expect(
      formatCueWaitDetail(
        { ...basicSpWait, finalStrikes: 1 },
        {
          targetCue: { ...nextSpCue, spBefore: 110 },
          cueByProgramIdx: spMap,
          squadOperatorIds: [cold],
        },
      ).reasonLine,
    ).toBe("通过重击与自然恢复补足队伍技力至 1格（0.8格 → 1.1格）");

    const comboCdWait: CueWaitReport = {
      ...base,
      waitCombatMs: 800,
      waitElapsedMs: 800,
      basicStages: 1,
      finalStrikes: 0,
      reason: { kind: "skill_cooldown", skill: "combo" },
    };
    expect(formatCueWaitPill(comboCdWait)).toEqual({
      top: "等连携CD",
      bottom: "+0.8s",
      isCausal: true,
    });
  });

  it("resolves official skill descriptions, sub-form paragraphs, and non-skill action overviews", async () => {
    const atlas = await ensureAtlasCatalog();
    const tangtang = atlas.operators[OPERATOR_ID.tangtang];
    const arcane = atlas.operators[OPERATOR_ID.arcane];
    const si = atlas.operators[OPERATOR_ID.si];

    const ttUlt = resolveStepSkillOverview(
      tangtang,
      makeCueReport({ programIndex: 0, slot: 0, operatorId: OPERATOR_ID.tangtang, action: "ultimate", formId: "ult" }),
    );
    expect(ttUlt?.name).toBe("大当家盯着呢！");
    expect(ttUlt?.description).toContain("古老图形");
    expect(ttUlt?.description).toContain("下落攻击");

    const arcaneP2 = resolveStepSkillOverview(
      arcane,
      makeCueReport({
        programIndex: 1,
        slot: 1,
        operatorId: OPERATOR_ID.arcane,
        action: "ultimate",
        actionKey: "arcane_ult_p2",
        variantKey: "arcane_ult_p2",
        formId: "ult_p2",
      }),
    );
    expect(arcaneP2?.name).toContain("破晦诀明");
    expect(arcaneP2?.description).toContain("自然伤害");
    expect(arcaneP2?.description).not.toContain("最多发动2次");

    const siClose = resolveStepSkillOverview(
      si,
      makeCueReport({
        programIndex: 2,
        slot: 2,
        operatorId: OPERATOR_ID.si,
        action: "battle",
        actionKey: "si_ink_close",
        formId: "si_ink_close",
      }),
    );
    expect(siClose?.name).toContain("收笔");
    expect(siClose?.description).toContain("墨魂");

    const plungeOverview = resolveStepSkillOverview(
      tangtang,
      makeCueReport({
        programIndex: 3,
        slot: 0,
        operatorId: OPERATOR_ID.tangtang,
        action: "plunge",
        linkage: { kind: "field_interaction", fieldKey: "water_field", fieldOwnerSlot: 1, remainCombatMs: 2000 },
      }),
    );
    expect(plungeOverview?.name).toBe("下落攻击");
    expect(plungeOverview?.description).toContain("水阵");
  });

  it("keeps only execution instructions below orbs, including the duration of manual waits", () => {
    const base = { programIndex: 1, slot: 0, operatorId: OPERATOR_ID.si };
    for (const action of ["battle", "combo", "ultimate", "plunge"] as const) {
      expect(formatOrbEffectiveNote(makeCueReport({ ...base, action }))).toBe("");
    }
    const cue = makeCueReport({ ...base, action: "battle", actionKey: "si_ink_close", formId: "si_ink_close" });
    expect(formatOrbEffectiveNote(cue)).toBe("");
    expect(formatOrbEffectiveNote({ ...cue, action: "ultimate", formId: "ult_p2", actionKey: "arcane_ult_p2" })).toBe("");
    expect(formatOrbEffectiveNote({ ...cue, playerOps: [{
      kind: "final_strike_counter_window", requiredFinalStrikes: 2, windowCombatMs: 7000, windowKey: "ult_p2",
    }] })).toBe("需2重击解二段");
    expect(formatOrbEffectiveNote({ ...cue, playerOps: [{
      kind: "plunge_field_window", fieldKey: "water_field", windowCombatMs: 4000,
    }] })).toBe("铺水阵待跳劈");
    for (const triggeredCounter of [false, true]) {
      expect(formatOrbEffectiveNote({ ...cue, playerOps: [{
        kind: "guard_counter_window", triggeredCounter, windowCombatMs: 1200,
      }] })).toBe(triggeredCounter ? "成功弹反" : "立盾待受击");
    }
    const hold = makeCueReport({ ...base, action: "hold", actionKey: "hold_custom_duration", cueHintSec: 1.5 });
    expect(formatCueActionLabel(hold.operatorId, hold.action, hold.actionKey).actionLabel).toBe("持续平A");
    expect(formatOrbEffectiveNote(hold)).toBe("1.5s");
    expect(formatInspectorHandsOnGuide({ ...hold, controllerSlotAtPress: 1 }, [hold.operatorId, OPERATOR_ID.last_rite]))
      .toBe(`暂缓按技，${OPERATOR_META[OPERATOR_ID.last_rite].name}持续平A 1.5s`);
  });

  it("formats stance capsules, ground pickup, plunge, switch_controller, charge ults, and tail span cleanly", () => {
    const pickupCue = makeCueReport({
      programIndex: 1,
      slot: 2,
      operatorId: OPERATOR_ID.kay,
      action: "pickup",
      isOffField: false,
      playerOps: [{ kind: "controller_ground_pickup", controllerSlot: 0, footworkMs: 1100 }],
    });
    expect(formatOrbTopTag(pickupCue)).toEqual({ text: "主控走位", tone: "footwork" });
    expect(formatOrbEffectiveNote(pickupCue)).toBe("拾取 +1.1s");

    const switchCue = makeCueReport({
      programIndex: 2,
      slot: 1,
      operatorId: OPERATOR_ID.zhuang_fangyi,
      action: "switch_controller",
      isOffField: false,
      playerOps: [{ kind: "manual_controller_switch", fromSlot: 0, toSlot: 1 }],
    });
    expect(formatOrbTopTag(switchCue)).toEqual({ text: "切主控", tone: "switch" });
    expect(formatOrbEffectiveNote(switchCue)).toBe("接管主控");

    const plungeCue = makeCueReport({
      programIndex: 3,
      slot: 0,
      operatorId: OPERATOR_ID.yvonne,
      action: "plunge",
      isOffField: false,
    });
    expect(formatOrbTopTag(plungeCue)).toEqual({ text: "主控跳劈", tone: "plunge" });

    const comboCue = makeCueReport({
      programIndex: 4,
      slot: 1,
      operatorId: OPERATOR_ID.xaihi,
      action: "combo",
      cueHintKey: "on_prompt",
      linkage: { kind: "combo_from_trigger", trigger: "final_strike_deplete_crystal", triggerEventSeq: 2 },
    });
    expect(formatOrbEffectiveNote(comboCue)).toBe("");

    // Empty cueHintKey Ultimates resolve cleanly
    for (const opId of [
      OPERATOR_ID.laevatain,
      OPERATOR_ID.zhuang_fangyi,
      OPERATOR_ID.tangtang,
      OPERATOR_ID.arcane,
      OPERATOR_ID.pogranichnik,
    ]) {
      expect(formatCueHint("", undefined, { operatorId: opId, action: "ultimate" }).length).toBeGreaterThan(0);
    }

    // Stance capsule wing
    const stanceOp = {
      kind: "enhanced_basic_stance" as const,
      stanceKey: "yvonne_ult",
      durationCombatMs: 7000,
      actualDurationCombatMs: 7000,
      takesForcedControl: true,
      chainsCompleted: 1,
      enhancedStages: 31,
      hasAutoFinisher: true,
    };
    expect(isStanceCapsuleOp(stanceOp)).toBe(true);
    const wing = formatStanceCapsuleWing(stanceOp);
    expect(wing.badge).toBe("切主控 7.0s");
    expect(wing.directive).toBe("连射叠暴→尾刀");
    expect(wing.detailLines.join(" ")).toContain("31 次");

    expect(
      isStanceCapsuleOp({
        kind: "channeled_cast",
        durationCombatMs: 900,
        grantsTransientLink: true,
      }),
    ).toBe(true);
    expect(
      formatStanceCapsuleWing({
        kind: "channeled_cast",
        durationCombatMs: 900,
        grantsTransientLink: true,
      }),
    ).toMatchObject({
      badge: "引导 0.9s",
      directive: "引导抢按连击",
    });

    const regularChannelOp = {
      kind: "channeled_cast" as const,
      durationCombatMs: 1200,
      grantsTransientLink: false,
    };
    expect(isStanceCapsuleOp(regularChannelOp)).toBe(false);
    expect(formatCompactOpNote(regularChannelOp)).toEqual({
      note: "引导 1.2s",
      detailLines: [
        "持续引导施法 1.20s",
        "持续引导期间保持动作完整",
      ],
    });

    // Aerial volley windows render as compact 72px orbs with concise note + tooltip breakdown, never 158px stance capsules
    const zeroShotAerial = {
      kind: "aerial_volley_window" as const,
      windowKey: "typhoeus_aerial",
      shotsFired: 0,
      maxShots: 5,
      durationCombatMs: 1920,
      endedWithControllerHeavy: false,
    };
    expect(isStanceCapsuleOp(zeroShotAerial)).toBe(false);
    expect(formatCompactOpNote(zeroShotAerial)).toBeNull();

    const partialAerial = {
      kind: "aerial_volley_window" as const,
      windowKey: "typhoeus_aerial",
      shotsFired: 2,
      maxShots: 5,
      durationCombatMs: 800,
      endedWithControllerHeavy: false,
    };
    expect(isStanceCapsuleOp(partialAerial)).toBe(false);
    expect(formatCompactOpNote(partialAerial)).toEqual({
      note: "点射2发",
      detailLines: [
        "浮空连射窗口 0.80s",
        "实测发射 2/5 发猎矢",
      ],
    });
    const partialAerialCue = makeCueReport({
      programIndex: 5,
      slot: 0,
      operatorId: OPERATOR_ID.typhoeus,
      action: "battle",
      cueHintKey: "armed_five_shot",
      playerOps: [partialAerial],
    });
    expect(formatOrbEffectiveNote(partialAerialCue)).toBe("点射2发");
    expect(
      formatInspectorHandsOnGuide(partialAerialCue, [
        OPERATOR_ID.typhoeus,
        OPERATOR_ID.kay,
        OPERATOR_ID.arcane,
        OPERATOR_ID.liino,
      ]),
    ).toContain("点射2发");

    const fullHeavyAerial = {
      kind: "aerial_volley_window" as const,
      windowKey: "typhoeus_aerial",
      shotsFired: 5,
      maxShots: 5,
      durationCombatMs: 1920,
      endedWithControllerHeavy: true,
    };
    expect(isStanceCapsuleOp(fullHeavyAerial)).toBe(false);
    expect(formatCompactOpNote(fullHeavyAerial)).toEqual({
      note: "点射5发",
      detailLines: [
        "浮空连射窗口 1.92s",
        "实测发射 5/5 发猎矢（第5箭化为主控重击回技）",
      ],
    });
    const fullHeavyCue = makeCueReport({
      programIndex: 6,
      slot: 0,
      operatorId: OPERATOR_ID.typhoeus,
      action: "battle",
      cueHintKey: "armed_five_shot",
      playerOps: [fullHeavyAerial],
    });
    expect(formatOrbEffectiveNote(fullHeavyCue)).toBe("点射5发");

    // Charge-accelerating support ultimate
    const chargeSummary = formatChargeUltSummary({
      role: "sp_battery",
      spRecovered: 80,
      spConvertTeamEnergy: 5.2,
      comboCdReducedMs: 0,
    });
    expect(chargeSummary.topBadge).toBe("+回技");
    expect(chargeSummary.note).toBe("回0.8格技力");
    expect(chargeSummary.detail).toContain("回技 0.8格");
    expect(chargeSummary.detail).toContain("+5.2");

    // Tail execution card
    const tail = formatTailSpanCard({
      controllerSlot: 0,
      controllerOperatorId: OPERATOR_ID.yvonne,
      activeStanceKey: "yvonne_rapid",
      startElapsedMs: 43_660,
      endElapsedMs: 46_630,
      startCombatMs: 40_000,
      endCombatMs: 42_970,
      durationCombatMs: 2970,
      basicStages: 0,
      enhancedAttacks: 12,
      aerialAttacks: 0,
      finalStrikes: 1,
      hasAutoFinisher: true,
      tailDamage: 864_000,
    });
    expect(tail.badge).toBe("驻场收尾 +3.0s");
    expect(tail.summary).toContain("连射×12→终结重击");
  });

  it("maps stance_lockout keys to natural player labels without cryptic 姿态锁 jargon", () => {
    const baseLockWait = {
      waitCombatMs: 1000,
      waitElapsedMs: 1000,
      controllerSlot: 0,
      basicStages: 0,
      finalStrikes: 0,
      enhancedAttacks: 0,
      aerialAttacks: 0,
      hadFinisher: false,
    };

    const revWithAerial = {
      ...baseLockWait,
      aerialAttacks: 2,
      reason: { kind: "stance_lockout" as const, stanceKey: "typhoeus_revelation_8" },
    };
    expect(formatCueWaitPill(revWithAerial)).toEqual({
      top: "空射×2",
      bottom: "+1.0s 等8层启示",
      isCausal: true,
    });
    expect(
      formatCueWaitDetail(revWithAerial, {
        targetOperatorId: OPERATOR_ID.typhoeus,
        squadOperatorIds: [OPERATOR_ID.typhoeus, OPERATOR_ID.kay, OPERATOR_ID.arcane, OPERATOR_ID.liino],
      }).reasonLine,
    ).toBe(`等待吞噬自然附着攒满 8 点启示解锁 ${OPERATOR_META[OPERATOR_ID.typhoeus].name} 连携技`);

    const revIdle = {
      ...baseLockWait,
      reason: { kind: "stance_lockout" as const, stanceKey: "typhoeus_revelation_8" },
    };
    expect(formatCueWaitPill(revIdle)).toEqual({
      top: "等8层启示",
      bottom: "+1.0s",
      isCausal: true,
    });

    const cases: Array<{
      stanceKey: string;
      waitMs: number;
      targetOperatorId: string;
      expectedTop: string;
      expectedBottom: string;
      expectedReason: string;
    }> = [
      {
        stanceKey: "camille_ult_hunt",
        waitMs: 600,
        targetOperatorId: OPERATOR_ID.camille,
        expectedTop: "等追猎",
        expectedBottom: "+0.6s",
        expectedReason: "等待终结技开启追猎窗口",
      },
      {
        stanceKey: "si_ink_pool",
        waitMs: 1200,
        targetOperatorId: OPERATOR_ID.si,
        expectedTop: "笔意未结",
        expectedBottom: "+1.2s",
        expectedReason: `等待 ${OPERATOR_META[OPERATOR_ID.si].name} 笔意录伤池结算结束`,
      },
      {
        stanceKey: "ult_p2",
        waitMs: 800,
        targetOperatorId: OPERATOR_ID.arcane,
        expectedTop: "等二段",
        expectedBottom: "+0.8s",
        expectedReason: "等待重击集束解锁二段终结技",
      },
      {
        stanceKey: "arcane_ult_p2",
        waitMs: 800,
        targetOperatorId: OPERATOR_ID.arcane,
        expectedTop: "等二段",
        expectedBottom: "+0.8s",
        expectedReason: "等待重击集束解锁二段终结技",
      },
      {
        stanceKey: "yvonne_ult",
        waitMs: 2400,
        targetOperatorId: OPERATOR_ID.yvonne,
        expectedTop: "连射期",
        expectedBottom: "+2.4s",
        expectedReason: `等待 ${OPERATOR_META[OPERATOR_ID.yvonne].name} 冷冻射手连射状态结束`,
      },
      {
        stanceKey: "typhoeus_aerial",
        waitMs: 1200,
        targetOperatorId: OPERATOR_ID.typhoeus,
        expectedTop: "浮空期",
        expectedBottom: "+1.2s",
        expectedReason: `等待 ${OPERATOR_META[OPERATOR_ID.typhoeus].name} 浮空连射状态结束`,
      },
      {
        stanceKey: "forced_controller_lock",
        waitMs: 1500,
        targetOperatorId: OPERATOR_ID.zhuang_fangyi,
        expectedTop: "等接管结束",
        expectedBottom: "+1.5s",
        expectedReason: "等待当前干员强制驻场姿态结束后接管主控",
      },
      {
        stanceKey: "other_future_key",
        waitMs: 1500,
        targetOperatorId: OPERATOR_ID.laevatain,
        expectedTop: "等状态",
        expectedBottom: "+1.5s",
        expectedReason: "等待前置状态就绪后解锁技能",
      },
    ];

    for (const c of cases) {
      const wait = {
        ...baseLockWait,
        waitCombatMs: c.waitMs,
        waitElapsedMs: c.waitMs,
        reason: { kind: "stance_lockout" as const, stanceKey: c.stanceKey },
      };
      const pill = formatCueWaitPill(wait);
      expect(pill.top).toBe(c.expectedTop);
      expect(pill.bottom).toBe(c.expectedBottom);
      expect(pill.top).not.toContain("姿态锁");
      expect(pill.bottom).not.toContain("姿态锁");
      const detail = formatCueWaitDetail(wait, {
        targetOperatorId: c.targetOperatorId,
        squadOperatorIds: [c.targetOperatorId],
      });
      expect(detail.reasonLine).toBe(c.expectedReason);
      expect(detail.reasonLine).not.toContain("姿态锁");
    }
  });

  it("translates all solver buff, hit, and stance-block keys without leaking raw English keys", () => {
    expect(
      formatMoveBlockReason({ kind: "already_in_stance", key: "forced_controller_lock" }),
    ).toBe("强制驻场锁定，暂无法接管主控");
    expect(
      formatMoveBlockReason({ kind: "already_in_stance", key: "typhoeus_aerial" }),
    ).toBe("浮空连射状态持续中");
    expect(formatFieldKey("plunge_field")).toBe("古老图形水阵");

    const buffKeys = [
      "akekuri_recovery_atk",
      "alesh_rare_fish",
      "catcher_shelter",
      "da_pan_kill",
      "ember_hit_atk",
      "ember_shelter",
      "fluorite_evade",
      "kay_team_natural_dmg",
      "laevatain_shelter",
      "laevatain_ignore",
      "last_rite_guard",
      "last_rite_infusion",
      "liino_shelter",
      "mimino_shelter",
      "pogranichnik_ally_atk",
      "pogranichnik_ally_arts",
      "typhoeus_guard",
      "typhoeus_field",
      "yvonne_shooter_atk",
      "yvonne_shooter_crit",
      "yvonne_shooter_rate",
      "yvonne_max_crit",
      "zhuang_fangyi_ignore",
      "wpn_battle_hit_atk",
      "wpn_combo_cast_atk",
      "wpn_final_strike_atk",
    ];
    for (const k of buffKeys) {
      const label = formatBuffKey(k);
      expect(label, `buff key ${k}`).not.toMatch(/[a-zA-Z_]/);
    }

    const hitKeys = [
      "arcane_prison_laser",
      "avywenna_lance",
      "avywenna_strong_lance",
      "camille_bat_burst",
      "catcher_wave",
      "catcher_defense",
      "interrupt",
      "laevatain_pulse",
      "last_rite_spike",
      "lifeng_swing",
      "lifeng_thrust",
      "lifeng_link",
      "lifeng_knockdown",
      "lifeng_knockdown_bonus",
      "liino_song_attack",
      "liino_high_note",
      "liino_fireworks",
      "mimino_armed",
      "pogranichnik_slash",
      "pogranichnik_oath_final",
      "pogranichnik_oath_hit",
      "rossi_boil",
      "snowshine_blizzard",
      "tangtang_tornado",
      "typhoeus_field",
      "yvonne_ult_frozen",
    ];
    for (const k of hitKeys) {
      const label = formatHitKey(k);
      expect(label, `hit key ${k}`).not.toMatch(/[a-zA-Z_]/);
    }

    // Every AlreadyInStance, NeedsPriorState, StanceSwitchCooldown, and DerivedFollowUp window key
    // resolves cleanly without leaking raw English into formatBadgeLabel / formatCueWaitDetail / formatInspectorPreLinkage.
    const stanceAndCooldownKeys = [
      ...Object.keys(ALREADY_IN_STANCE_LABELS),
      ...Object.keys(NEEDS_PRIOR_STATE_LABELS),
      "stance",
      "switch_controller",
      "liino_cancel",
      "ult_p2",
    ];
    for (const k of stanceAndCooldownKeys) {
      expect(formatBadgeLabel(k), `badge label ${k}`).not.toMatch(/[a-zA-Z_]/);
      const wait = {
        waitCombatMs: 1000,
        waitElapsedMs: 1000,
        controllerSlot: 0,
        basicStages: 0,
        finalStrikes: 0,
        enhancedAttacks: 0,
        aerialAttacks: 0,
        hadFinisher: false,
        reason: { kind: "stance_lockout" as const, stanceKey: k },
      };
      const detail = formatCueWaitDetail(wait, {
        targetOperatorId: OPERATOR_ID.zhuang_fangyi,
        squadOperatorIds: [OPERATOR_ID.zhuang_fangyi],
      });
      expect(detail.reasonLine, `stance lockout detail ${k}`).not.toMatch(/[a-zA-Z_]/);
    }

    const followUpWindowKeys = [
      "arcane_detonate",
      "arcane_ult_p2",
      "ardelia_pickup",
      "argent_flow_benting",
      "argent_flow_yinlei",
      "battle",
      "camille_hunt",
      "kay_pickup",
      "liino_cancel",
      "mifu_s2",
      "mifu_s3",
      "mimino_cancel",
      "pickup",
      "purrchena_headbutt",
      "rossi_combo_p2",
      "si_ink_close",
      "si_ink_open",
      "ult_p2",
      "zhuang_fangyi_ult",
    ];
    for (const wk of followUpWindowKeys) {
      const lbl = formatFollowUpWindowLabel(wk, OPERATOR_ID.purrchena);
      expect(lbl, `follow-up window ${wk}`).not.toMatch(/[a-zA-Z_]/);
      if (wk === "battle") {
        expect(lbl).not.toBe("持续引导");
      }
      const cue = makeCueReport({
        programIndex: 1,
        slot: 0,
        operatorId: OPERATOR_ID.purrchena,
        action: "battle",
        formId: "purrchena_headbutt",
        linkage: {
          kind: "derived_follow_up",
          parentProgramIndex: 0,
          windowKey: wk,
          isPreciseTiming: false,
        },
      });
      const preText = formatInspectorPreLinkage(cue, {
        targetOperatorId: OPERATOR_ID.purrchena,
        squadOperatorIds: [OPERATOR_ID.purrchena],
      });
      expect(preText, `inspector pre-linkage ${wk}`).not.toMatch(/[a-zA-Z_]/);
    }
  });

  it("distinguishes off-field non-takeover stance openings (待切主控) from active on-field stances (驻场)", () => {
    const zhuangStanceOp = {
      kind: "enhanced_basic_stance" as const,
      stanceKey: "zhuang_fangyi_ult",
      durationCombatMs: 25_000,
      actualDurationCombatMs: 25_000,
      takesForcedControl: false,
      chainsCompleted: 2,
      enhancedStages: 6,
      hasAutoFinisher: false,
    };
    const offFieldWing = formatStanceCapsuleWing(zhuangStanceOp, false);
    expect(offFieldWing.badge).toBe("待切主控 25.0s");
    expect(offFieldWing.detailLines[1]).toContain("后台开启姿态");

    const onFieldWing = formatStanceCapsuleWing(zhuangStanceOp, true);
    expect(onFieldWing.badge).toBe("驻场 25.0s");

    const squadIds = [
      OPERATOR_ID.perlica,
      OPERATOR_ID.zhuang_fangyi,
      OPERATOR_ID.arclight,
      OPERATOR_ID.liino,
    ];
    const offFieldUltCue = makeCueReport({
      programIndex: 2,
      slot: 1,
      operatorId: OPERATOR_ID.zhuang_fangyi,
      action: "ultimate",
      isOffField: true,
      controllerSlotAtPress: 0,
      controllerSlotAfter: 0,
      playerOps: [zhuangStanceOp],
    });
    expect(formatInspectorHandsOnGuide(offFieldUltCue, squadIds)).toContain("[待切主控 25.0s]");
  });

  it("includes 固定返能 and 战术道具回能 columns in buildTheorycraftMarkdown", () => {
    const squad = resolveSquadLoadout(stateForPreset("cryst_si_last_rite").squad);
    const solution = makeSyntheticSolution(squad);
    solution.chargeBySlot[0] = {
      ...solution.chargeBySlot[0],
      flatEnergy: 48,
      tacticalItemEnergy: 30,
      tacticalItemUses: 1,
    };
    solution.chargeBySlot[1] = {
      ...solution.chargeBySlot[1],
      flatEnergy: 0,
      tacticalItemEnergy: 0,
      tacticalItemUses: 0,
    };
    const md = buildTheorycraftMarkdown({
      focusSlot: squad[0],
      squad,
      solution,
      tables: null,
    });
    expect(md).toContain("| 干员 | 定位 | 大招能量 | 战技回能 | 连携回能 | 耗技转化 | 固定返能 | 战术道具回能 | 所需充能 | 当前充能 | 状态 |");
    expect(md).toContain("| +18.0 | +30.0 |");
    expect(md).toContain(`| 0.0 | ${EMPTY_CELL} |`);
  });

  it("distinguishes xaihi_crystal from arcane_matrix on final_strike_counter_window notes and guides", () => {
    const xaihiBattle = makeCueReport({
      programIndex: 9,
      slot: 2,
      operatorId: OPERATOR_ID.xaihi,
      action: "battle",
      playerOps: [{
        kind: "final_strike_counter_window",
        windowKey: "xaihi_crystal",
        requiredFinalStrikes: 2,
        windowCombatMs: 15_000,
      }],
    });
    expect(formatOrbEffectiveNote(xaihiBattle)).toBe("需2重击亮连携");
    expect(
      formatInspectorHandsOnGuide(xaihiBattle, [OPERATOR_ID.yvonne, OPERATOR_ID.tangtang, OPERATOR_ID.xaihi, OPERATOR_ID.arcane]),
    ).toContain("消耗晶球触发连携");

    const arcaneUlt = makeCueReport({
      programIndex: 19,
      slot: 3,
      operatorId: OPERATOR_ID.arcane,
      action: "ultimate",
      playerOps: [{
        kind: "final_strike_counter_window",
        windowKey: "arcane_matrix",
        requiredFinalStrikes: 2,
        windowCombatMs: 20_000,
      }],
    });
    expect(formatOrbEffectiveNote(arcaneUlt)).toBe("需2重击解二段");
    expect(
      formatInspectorHandsOnGuide(arcaneUlt, [OPERATOR_ID.yvonne, OPERATOR_ID.tangtang, OPERATOR_ID.xaihi, OPERATOR_ID.arcane]),
    ).toContain("解锁二段终结技");

    const unknownWindow = makeCueReport({
      programIndex: 0,
      slot: 0,
      operatorId: OPERATOR_ID.yvonne,
      action: "battle",
      playerOps: [{
        kind: "final_strike_counter_window",
        windowKey: "future_counter",
        requiredFinalStrikes: 3,
        windowCombatMs: 10_000,
      }],
    });
    expect(formatOrbEffectiveNote(unknownWindow)).toBe("需3重击触发");
  });

  it("formats offensive ult buff duration and computes per-cast buff coverage and remaining time", () => {
    const spans: BuffCoverageSpan[] = [
      {
        key: "xaihi_cryst",
        buffKey: "xaihi_ult_cryst_amp",
        category: "amp",
        scope: "team",
        stat: "amp",
        ownerSlot: 2,
        element: "Cryst",
        elemFilter: { exact: "Cryst" },
        target: "all_allies",
        damageWindowEnd: null,
        value: 0.36,
        startElapsedMs: 44_460,
        endElapsedMs: 60_060,
        startCombatMs: 42_010,
        endCombatMs: 54_010,
      },
      {
        key: "xaihi_nat",
        buffKey: "xaihi_ult_nat_amp",
        category: "amp",
        scope: "team",
        stat: "amp",
        ownerSlot: 2,
        element: "Natural",
        elemFilter: { exact: "Natural" },
        target: "all_allies",
        damageWindowEnd: null,
        value: 0.36,
        startElapsedMs: 44_460,
        endElapsedMs: 60_060,
        startCombatMs: 42_010,
        endCombatMs: 54_010,
      },
      {
        key: "wpn_long",
        buffKey: "wpn_jade_vessel_vuln",
        category: "vuln",
        scope: "enemy",
        stat: "vuln",
        ownerSlot: 2,
        element: null,
        elemFilter: "all",
        target: "enemy",
        damageWindowEnd: null,
        value: 0.1,
        startElapsedMs: 44_460,
        endElapsedMs: 90_000,
        startCombatMs: 42_010,
        endCombatMs: 85_000,
      },
    ];
    const xaihiUlt = makeCueReport({
      programIndex: 18,
      pressNumber: 19,
      slot: 2,
      operatorId: OPERATOR_ID.xaihi,
      action: "ultimate",
      pressCombatMs: 41_810,
      releaseCombatMs: 42_450,
    });
    const yvonnePlunge = makeCueReport({
      programIndex: 21,
      pressNumber: 22,
      slot: 0,
      operatorId: OPERATOR_ID.yvonne,
      action: "plunge",
      pressCombatMs: 42_680,
      coveredBuffs: ["xaihi_ult_cryst_amp", "wpn_jade_vessel_vuln"],
    });
    const yvonneUlt = makeCueReport({
      programIndex: 22,
      pressNumber: 23,
      slot: 0,
      operatorId: OPERATOR_ID.yvonne,
      action: "ultimate",
      pressCombatMs: 43_500,
      coveredBuffs: ["xaihi_ult_cryst_amp", "wpn_jade_vessel_vuln"],
    });
    const arcaneP2 = makeCueReport({
      programIndex: 28,
      pressNumber: 29,
      slot: 3,
      operatorId: OPERATOR_ID.arcane,
      action: "ultimate",
      pressCombatMs: 53_230,
      coveredBuffs: ["xaihi_ult_nat_amp"],
    });

    expect(formatUltBuffDurationNote(xaihiUlt, spans)).toBe("增幅 12s");
    expect(formatUltBuffDurationNote({ ...xaihiUlt, action: "battle" }, spans)).toBe("");

    const cov = computeCueBuffCoverage(
      xaihiUlt,
      [xaihiUlt, yvonnePlunge, yvonneUlt, arcaneP2],
      spans,
    );
    expect(cov.groups).toHaveLength(1);
    expect(cov.groups[0]).toMatchObject({
      durationCombatMs: 12_000,
      firstPressNumber: 22,
      lastPressNumber: 29,
      coveredProgramIndices: [21, 22, 28],
    });
    expect([...cov.coveredProgramIndices]).toEqual([21, 22, 28]);

    expect(resolveBuffRemainingCombatMs("xaihi_ult_cryst_amp", yvonneUlt, spans)).toBe(10_510);
    expect(resolveBuffRemainingCombatMs("wpn_jade_vessel_vuln", yvonneUlt, spans)).toBeNull();
  });
});
