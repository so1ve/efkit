import { describe, expect, it } from "vitest";
import { resolveSquadLoadout } from "#lib/domains/combat/loadout";
import { OPERATOR_ID, OPERATOR_META } from "#lib/domains/operators/operators.gen";
import { formatCueHint } from "#lib/i18n/combat-keys";
import {
  formatAuditIssue,
  formatChargeStatus,
  formatChargeUltSummary,
  formatCompactOpNote,
  formatCueWaitDetail,
  formatCueWaitPill,
  formatDamageDelta,
  formatInspectorHandsOnGuide,
  formatOrbEffectiveNote,
  formatOrbTopTag,
  formatSpDeltaNote,
  formatStanceCapsuleWing,
  formatTailSpanCard,
  isStanceCapsuleOp,
  shouldShowCueWaitPill,
} from "#lib/i18n/combat-reports";
import { makeCueReport, makeSyntheticSolution, stateForPreset } from "./test-helpers";

describe("combat report labels", () => {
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
      bottom: "+2.0s吞火亮E",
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
    expect(formatCueWaitPill(drainCue.waitBefore!)).toMatchObject({
      top: "等命中",
      bottom: "+0.5s吃满收笔",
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
      bottom: "+2.6s回技",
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
      top: "等回能",
      bottom: "+0.5s在途回能",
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

  it("formats stance capsules, ground pickup, plunge, switch_controller, charge ults, and tail span cleanly", () => {
    const pickupCue = makeCueReport({
      programIndex: 1,
      slot: 2,
      operatorId: OPERATOR_ID.kay,
      action: "pickup",
      isOffField: false,
      playerOp: { kind: "controller_ground_pickup", controllerSlot: 0, footworkMs: 1100 },
    });
    expect(formatOrbTopTag(pickupCue)).toEqual({ text: "主控走位", tone: "footwork" });
    expect(formatOrbEffectiveNote(pickupCue)).toBe("拾取 +1.1s");

    const switchCue = makeCueReport({
      programIndex: 2,
      slot: 1,
      operatorId: OPERATOR_ID.zhuang_fangyi,
      action: "switch_controller",
      isOffField: false,
      playerOp: { kind: "manual_controller_switch", fromSlot: 0, toSlot: 1 },
    });
    expect(formatOrbTopTag(switchCue)).toEqual({ text: "切主控", tone: "switch" });
    expect(formatOrbEffectiveNote(switchCue)).toBe("接管驻场普攻");

    const plungeCue = makeCueReport({
      programIndex: 3,
      slot: 0,
      operatorId: OPERATOR_ID.yvonne,
      action: "plunge",
      isOffField: false,
    });
    expect(formatOrbTopTag(plungeCue)).toEqual({ text: "主控跳劈", tone: "plunge" });

    // Generic combo "on_prompt" is replaced by 4-5 char trigger short label
    const comboCue = makeCueReport({
      programIndex: 4,
      slot: 1,
      operatorId: OPERATOR_ID.xaihi,
      action: "combo",
      cueHintKey: "on_prompt",
      linkage: { kind: "combo_from_trigger", trigger: "final_strike_deplete_crystal", triggerEventSeq: 2 },
    });
    expect(formatOrbEffectiveNote(comboCue)).toBe("耗晶亮E");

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
      note: "浮空点射2/5发",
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
      playerOp: partialAerial,
    });
    expect(formatOrbEffectiveNote(partialAerialCue)).toBe("浮空点射2/5发");
    expect(
      formatInspectorHandsOnGuide(partialAerialCue, [
        OPERATOR_ID.typhoeus,
        OPERATOR_ID.kay,
        OPERATOR_ID.arcane,
        OPERATOR_ID.liino,
      ]),
    ).toContain("浮空点射2/5发");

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
      note: "浮空5射(尾重)",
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
      playerOp: fullHeavyAerial,
    });
    expect(formatOrbEffectiveNote(fullHeavyCue)).toBe("浮空5射(尾重)");

    // Charge-accelerating support ultimate
    const chargeSummary = formatChargeUltSummary({
      role: "sp_battery",
      spRecovered: 80,
      spConvertTeamEnergy: 5.2,
      comboCdReducedMs: 0,
    });
    expect(chargeSummary.topBadge).toBe("+回技");
    expect(chargeSummary.note).toBe("回0.8格促充能");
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
      bottom: "+1.0s满8启示",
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
      top: "等启示",
      bottom: "+1.0s满8启示",
      isCausal: true,
    });

    const cases: Array<{
      stanceKey: string;
      waitMs: number;
      targetOperatorId: string;
      expectedBottom: string;
      expectedReason: string;
    }> = [
      {
        stanceKey: "camille_ult_hunt",
        waitMs: 600,
        targetOperatorId: OPERATOR_ID.camille,
        expectedBottom: "+0.6s等追猎",
        expectedReason: "等待终结技开启追猎窗口",
      },
      {
        stanceKey: "si_ink_pool",
        waitMs: 1200,
        targetOperatorId: OPERATOR_ID.si,
        expectedBottom: "+1.2s笔意未结",
        expectedReason: `等待 ${OPERATOR_META[OPERATOR_ID.si].name} 笔意录伤池结算结束`,
      },
      {
        stanceKey: "ult_p2",
        waitMs: 800,
        targetOperatorId: OPERATOR_ID.arcane,
        expectedBottom: "+0.8s等二段",
        expectedReason: "等待重击集束解锁二段终结技",
      },
      {
        stanceKey: "arcane_ult_p2",
        waitMs: 800,
        targetOperatorId: OPERATOR_ID.arcane,
        expectedBottom: "+0.8s等二段",
        expectedReason: "等待重击集束解锁二段终结技",
      },
      {
        stanceKey: "yvonne_ult",
        waitMs: 2400,
        targetOperatorId: OPERATOR_ID.yvonne,
        expectedBottom: "+2.4s连射期",
        expectedReason: `等待 ${OPERATOR_META[OPERATOR_ID.yvonne].name} 冷冻射手连射状态结束`,
      },
      {
        stanceKey: "other_future_key",
        waitMs: 1500,
        targetOperatorId: OPERATOR_ID.laevatain,
        expectedBottom: "+1.5s等状态",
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
});
