import {
  COMBAT_CATALOG,
  ELEMENT_LABELS,
  type CombatCatalogOperator,
  type CombatElement,
  type EnemyTargetConfig,
  type RotationStepSpec,
} from "./catalog";
import {
  resolveMainControlOp,
  resolvePrimaryCarryLoadout,
  type CombatMicroTechConfig,
} from "./loadout";
import {
  compileOperatorSkillSpec,
  type CompiledSkillCoeffs,
  type OperatorCombatLoadout,
  type OperatorPanelStats,
} from "./panel";
import {
  activeEffects,
  addPoiseDamage,
  addSp,
  addUltEnergy,
  advanceTime,
  applyArtsInfliction,
  applyPhysicalAnomaly,
  applyWeaponAndSuitProcsOnCast,
  checkComboTriggerReady,
  collectEnemyBadges,
  computeDamageBreakdown,
  describeMissingComboCondition,
  distributeTeamSpUltCharge,
  settleExpiredJsspsiInk,
  SP_NATURAL_REGEN_PER_SEC,
  triggerChangxiSuitIfEquipped,
  triggerForcedAnomaly,
  tryTriggerJueClusterStrike,
  upsertTimedEffect,
  type DamageMultiplierBreakdown,
  type RotationPhase,
  type SimRuntime,
  type SimulatedTimelineStep,
  type StepRuntimeDiagnostics,
} from "./runtime";

const TEAM_ULT_BUFFER_OPERATORS = new Set([
  "祀",
  "诀",
  "赛希",
  "洁尔佩塔",
  "安塔尔",
  "梨诺",
  "米米诺",
]);

interface StepExecContext {
  rt: SimRuntime;
  diag: StepRuntimeDiagnostics;
  spec: RotationStepSpec;
  opName: string;
  op: CombatCatalogOperator;
  loadout: OperatorCombatLoadout;
  panel: OperatorPanelStats;
  skills: CompiledSkillCoeffs;
  squad: readonly OperatorCombatLoadout[];
  panels: Record<string, OperatorPanelStats>;
  target: EnemyTargetConfig;
  microTechs: CombatMicroTechConfig;
  enemyBreakAtb: number;
  inChargeAxis: boolean;
  isPrimaryCarryOp: boolean;
  squadHasSweetpie: boolean;
  preferredMainControlOp?: string;
}

interface StepOutcome {
  actionLabel: string;
  triggerSource: string;
  microTechTag?: string;
  orbHint?: string;
  warning?: string;
  spDeltaNote: string;
  primaryBreakdown: DamageMultiplierBreakdown | null;
  reactionBreakdown: DamageMultiplierBreakdown | null;
  creditedFollowUpOperator?: string;
  creditedFollowUpDamage: number;
}

function snapshotUltPct(
  rt: SimRuntime,
  squad: readonly OperatorCombatLoadout[]
): Record<string, number> {
  const ultPctAfter: Record<string, number> = {};
  for (const s of squad) {
    const nm = s.operatorName;
    const cap = Math.max(1, rt.ultMax[nm] ?? 100);
    const cur = rt.ultEnergy[nm] ?? 0;
    ultPctAfter[nm] = Math.min(100, Math.floor((cur / cap + 1e-9) * 1000) / 10);
  }
  return ultPctAfter;
}

function execMicroOrStanceStep(ctx: StepExecContext): StepOutcome {
  const {
    rt,
    diag,
    spec,
    opName,
    op,
    loadout,
    panel,
    skills,
    squad,
    panels,
    target,
    enemyBreakAtb,
    inChargeAxis,
    squadHasSweetpie,
  } = ctx;

  let actionLabel = "";
  let triggerSource = "主动施放";
  let microTechTag: string | undefined;
  let orbHint: string | undefined;
  let warning: string | undefined;
  let spDeltaNote = "0";
  let primaryBreakdown: DamageMultiplierBreakdown | null = null;
  let reactionBreakdown: DamageMultiplierBreakdown | null = null;
  let creditedFollowUpOperator: string | undefined;
  let creditedFollowUpDamage = 0;

  if (spec.kind === "liino_toggle") {
    rt.microTechTriggers += 1;
    const rawCost = 25;
    if (rt.sp < rawCost) {
      advanceTime(rt, (rawCost - rt.sp) / SP_NATURAL_REGEN_PER_SEC);
    }
    const wasHighSong = rt.liinoHighSongUntil > rt.t;
    rt.liinoHighSongUntil = 0;
    rt.sp = Math.max(0, rt.sp - rawCost);
    rt.spConsumed += rawCost;
    rt.liinoSingingUntil = rt.t + 60;
    rt.liinoToggleCdUntil = rt.t + 3.2;

    actionLabel = wasHighSong
      ? "姿态中止关高歌 → 重开闪耀焦点 (0+25技力)"
      : "穿插开关闪耀焦点 (0技力中止 + 25技力重开)";
    triggerSource = "后台零帧穿插";
    microTechTag = wasHighSong
      ? "提前关高歌解锁充能"
      : "开关梨诺战技刷充能";

    rt.teamAtkBuffs = upsertTimedEffect(rt.teamAtkBuffs, {
      id: "team:liino_atk",
      label: "演唱姿态攻刃",
      value: skills.liino_atk_up,
      expiresAt: rt.t + 60,
    });
    triggerChangxiSuitIfEquipped(rt, panel);
    applyWeaponAndSuitProcsOnCast(rt, panel, "battle");

    primaryBreakdown = computeDamageBreakdown(rt, panel, loadout, target, {
      hitLabel: `${opName} ${actionLabel}`,
      element: "Pulse",
      skillMult: skills.battle_mult,
      skillKind: "battle",
    });

    distributeTeamSpUltCharge(rt, rawCost, squad, panels, true, inChargeAxis);
    advanceTime(rt, 0.25);
    addPoiseDamage(rt, skills.liino_toggle_poise, panel, squadHasSweetpie);
    spDeltaNote = "-25 穿插充能";
    orbHint = "-25充能";
  } else if (spec.kind === "stance_cancel") {
    rt.microTechTriggers += 1;
    if (opName === "梨诺") {
      const wasHigh = rt.liinoHighSongUntil > rt.t;
      rt.liinoSingingUntil = 0;
      rt.liinoHighSongUntil = 0;
      rt.liinoToggleCdUntil = rt.t + 2.0;
      actionLabel = wasHigh
        ? "姿态中止（提前结束高歌姿态解锁充能）"
        : "姿态中止（0技力关闭演唱姿态）";
      triggerSource = "后台姿态切换";
      microTechTag = "0技力姿态中止";
      advanceTime(rt, 0.2);
      spDeltaNote = "0 (不耗技力)";
    } else if (opName === "祀") {
      if (rt.jsspsiInkUntil <= rt.t && rt.jsspsiInkRecordedPool <= 0) {
        diag.missingDerivedReason =
          "场上无激活的「笔意」记录池，收笔未结算额外记录真伤";
      }
      const recorded = rt.jsspsiInkRecordedPool;
      rt.jsspsiInkRecordedPool = 0;
      rt.jsspsiInkUntil = 0;
      rt.jsspsiSoulActive = false;
      rt.jsspsiStage = "normal";
      actionLabel = "收笔（0技力使墨魂归位提前引爆笔意真伤）";
      triggerSource = "爆发收尾提前结算";
      microTechTag = "收笔0技力提前引爆笔意";
      const eqMult =
        recorded > 0 ? recorded / Math.max(1, panel.panelAtk) : 2.5;
      primaryBreakdown = {
        hitLabel: "祀 收笔提前引爆笔意（13%记录固定真伤）",
        element: "Cryst",
        isReaction: false,
        panelAtk: Math.round(panel.panelAtk),
        runtimeAtk: Math.round(panel.panelAtk),
        atkFormulaNote: "笔意记录区间内目标承受总伤 × 13% 固定真伤直接结算",
        skillMultiplier: Math.round(eqMult * 100) / 100,
        levelCoeff: 1,
        artsIntensityMult: 1,
        critMult: 1,
        dmgBonusMult: 1,
        dmgBonusSources: ["固定真伤（无视防御与抗性）"],
        ampMult: 1,
        ampSources: [],
        vulnMult: 1,
        vulnSources: [],
        staggerMult: 1,
        defMult: 1,
        resMult: 1,
        baseRes: target.res.Cryst,
        effectiveRes: 0,
        resSources: ["固定真伤无视抗性"],
        expectedDamage: Math.max(recorded, panel.panelAtk * 1.5),
      };
      advanceTime(rt, 0.45);
      addPoiseDamage(rt, 5, panel, squadHasSweetpie);
      spDeltaNote = "0 (不耗技力)";
      orbHint = "笔意引爆";
    } else if (opName === "米米诺") {
      if (rt.miminoUnitUntil <= rt.t) {
        diag.missingDerivedReason = "场上无黏附的守备单元可供提前引爆";
      }
      const rawCost = 50;
      if (rt.sp < rawCost) {
        advanceTime(rt, (rawCost - rt.sp) / SP_NATURAL_REGEN_PER_SEC);
      }
      rt.sp = Math.max(0, rt.sp - rawCost);
      rt.spConsumed += rawCost;
      rt.miminoUnitUntil = 0;
      actionLabel = "区域肃清（50技力提前引爆守备单元+破防）";
      triggerSource = "手动提前引爆";
      microTechTag = "区域肃清提前引爆";
      rt.teamAmpBuffs = upsertTimedEffect(rt.teamAmpBuffs, {
        id: "amp:mimino_phy",
        label: "临时守备区物理增幅",
        element: "Physical",
        value: skills.mimino_cancel_amp,
        expiresAt: rt.t + 15,
      });
      triggerChangxiSuitIfEquipped(rt, panel);
      reactionBreakdown = applyPhysicalAnomaly(
        rt,
        panel,
        loadout,
        target,
        "stack"
      );
      primaryBreakdown = computeDamageBreakdown(rt, panel, loadout, target, {
        hitLabel: "米米诺 区域肃清提前引爆",
        element: "Physical",
        skillMult: skills.mimino_cancel_mult,
        skillKind: "battle",
      });
      distributeTeamSpUltCharge(rt, rawCost, squad, panels, true, inChargeAxis);
      advanceTime(rt, 0.65);
      addPoiseDamage(rt, skills.mimino_cancel_poise, panel, squadHasSweetpie);
      spDeltaNote = "-50 肃清引爆";
      orbHint = "肃清引爆";
    } else {
      actionLabel = `${opName} 姿态收尾`;
      advanceTime(rt, 0.3);
    }
  } else if (spec.kind === "plunging_attack") {
    const atkElem: CombatElement = skills.attack_phys ? "Physical" : op.element;
    if (rt.tangGraphicUntil > rt.t) {
      rt.microTechTriggers += 1;
      rt.tangGraphicUntil = 0;
      rt.tangNaturalWavePending = false;
      actionLabel = "下落攻击（提前引爆汤汤古老图形巨浪）";
      triggerSource = "古老图形内穿插下落";
      microTechTag = "汤汤下落提前爆浪 (+1层寒冷附着)";

      primaryBreakdown = computeDamageBreakdown(rt, panel, loadout, target, {
        hitLabel: `${opName} 下落攻击`,
        element: atkElem,
        skillMult: skills.plunge_mult,
        skillKind: "attack",
      });

      const tangLoadout = squad.find((s) => s.operatorName === "汤汤");
      const tangPanel = panels["汤汤"];
      if (tangLoadout && tangPanel) {
        const tangSkills = compileOperatorSkillSpec(tangLoadout, tangPanel);
        const vCnt = rt.tangVortex;
        rt.tangVortex = 0;

        const tornadoEnhance = (tangLoadout.potential ?? 0) >= 5 ? 2.4 : 1.6;
        const tornadoMult =
          (1 + vCnt) * tangSkills.tang_tornado_mult * tornadoEnhance;
        if (vCnt >= 1) {
          rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
            id: "vuln:tangtang",
            label: "呼风唤浪多龙卷法脆",
            element: "Spell",
            value: vCnt >= 2 ? tangSkills.tang_vuln_2 : tangSkills.tang_vuln_1,
            expiresAt: rt.t + 15,
          });
          if (
            tangPanel.weaponSkillId === "sk_wpn_pistol_0011" &&
            tangPanel.weaponSkillBb.spell_damage_taken_up
          ) {
            rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
              id: "vuln:luocao_spell",
              label: "落草荡寇法易伤",
              element: "Spell",
              value: tangPanel.weaponSkillBb.spell_damage_taken_up,
              expiresAt: rt.t + (tangPanel.weaponSkillBb.duration2 ?? 20),
            });
          }
        }
        reactionBreakdown = applyArtsInfliction(
          rt,
          tangPanel,
          tangLoadout,
          target,
          "Cryst"
        );
        const tangWaveBrk = computeDamageBreakdown(
          rt,
          tangPanel,
          tangLoadout,
          target,
          {
            hitLabel: `汤汤 提前引爆巨浪(700%) + 呼风唤浪(${1 + vCnt}道水龙卷)`,
            element: "Cryst",
            skillMult: tangSkills.tang_plunge_wave_mult + tornadoMult,
            skillKind: "ult",
          }
        );
        creditedFollowUpOperator = "汤汤";
        creditedFollowUpDamage += tangWaveBrk.expectedDamage;
        addPoiseDamage(
          rt,
          tangSkills.tang_plunge_poise,
          tangPanel,
          squadHasSweetpie
        );
        orbHint = "爆浪+1冰";
      }
    } else {
      if (squad.some((s) => s.operatorName === "汤汤")) {
        diag.missingDerivedReason =
          "场上无汤汤「古老图形」演化窗口，下落攻击未引爆 700% 巨浪与寒冷附着";
      }
      actionLabel = "下落攻击";
      triggerSource = "空中下落";
      primaryBreakdown = computeDamageBreakdown(rt, panel, loadout, target, {
        hitLabel: `${opName} 下落攻击`,
        element: atkElem,
        skillMult: skills.plunge_mult,
        skillKind: "attack",
      });
    }
    advanceTime(rt, 0.85);
    spDeltaNote = "0 (下落引爆)";
  } else if (spec.kind === "ultimate_p2") {
    rt.microTechTriggers += 1;
    const isWisd = panel.activeStance !== "阵诀 意";
    if (!rt.jueP2Ready && opName === "诀") {
      warning = "破晦阵尚未触发满 2 次集束打击";
      diag.missingDerivedReason = `破晦阵仅触发 ${rt.jueClusterHits}/2 次重击集束打击，实战尚未解锁二段终结`;
    }
    rt.jueP2Ready = false;
    rt.jueArrayUntil = 0;

    const mult = isWisd ? skills.jue_p2_wisd_mult : skills.jue_p2_will_mult;
    actionLabel = isWisd
      ? "破晦诀明（阵诀 智 1440% 二段终结爆发）"
      : "破晦诀明（阵诀 意 二段终结刷脆弱）";
    triggerSource = "2次集束打击解锁";
    microTechTag = "二段破晦诀明结算";

    if (!isWisd) {
      const vul = Math.min(0.128, panel.will * 0.0002);
      rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
        id: "vuln:jue_ult_cryst",
        label: "破晦诀明寒冷脆弱",
        element: "Cryst",
        value: vul,
        expiresAt: rt.t + 10,
      });
      rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
        id: "vuln:jue_ult_nat",
        label: "破晦诀明自然脆弱",
        element: "Natural",
        value: vul,
        expiresAt: rt.t + 10,
      });
    }
    primaryBreakdown = computeDamageBreakdown(rt, panel, loadout, target, {
      hitLabel: `${opName} ${actionLabel}`,
      element: "Natural",
      skillMult: mult,
      skillKind: "ult",
    });
    advanceTime(rt, 0.95);
    addPoiseDamage(rt, skills.jue_p2_poise, panel, squadHasSweetpie);
    spDeltaNote = "0 (二段免能量)";
  } else if (spec.kind === "field_pickup") {
    rt.microTechTriggers += 1;
    let pickedWeapons = 0;
    let pickedFood = 0;
    let spGain = 0;

    if (rt.sweetpieWeaponsOnField > 0) {
      pickedWeapons = rt.sweetpieWeaponsOnField;
      rt.sweetpieWeaponsHeld = Math.min(
        3,
        rt.sweetpieWeaponsHeld + pickedWeapons
      );
      rt.sweetpieHotNature = Math.min(3, rt.sweetpieHotNature + pickedWeapons);
      rt.sweetpieWeaponsOnField = 0;
      rt.teamDmgBuffs = upsertTimedEffect(rt.teamDmgBuffs, {
        id: "team:sweetpie_talent_spell",
        label: `无底武器库法伤(${rt.sweetpieHotNature}层)`,
        element: "Spell",
        value: 0.015 * rt.sweetpieHotNature,
        expiresAt: rt.t + 15,
      });
      rt.teamDmgBuffs = upsertTimedEffect(rt.teamDmgBuffs, {
        id: "team:sweetpie_talent_nat",
        label: `无底武器库自然伤(${rt.sweetpieHotNature}层)`,
        element: "Natural",
        value: 0.015 * rt.sweetpieHotNature,
        expiresAt: rt.t + 15,
      });
    }
    if (rt.sweetpieFoodOnField > 0) {
      pickedFood = rt.sweetpieFoodOnField;
      rt.sweetpieFoodOnField = 0;
      spGain += pickedFood * 10;
    }

    const sweetPanel = panels["小刻"] ?? panel;
    if (spGain > 0) addSp(rt, spGain, sweetPanel);
    actionLabel =
      pickedWeapons > 0 && pickedFood > 0
        ? `顺路拾回 ${pickedWeapons} 把武器 + ${pickedFood} 份点心蜜饼`
        : pickedFood > 0
          ? `顺路拾取 ${pickedFood} 份野餐点心/蜜饼`
          : `顺路触碰回收 ${Math.max(1, pickedWeapons)} 把掉落武器`;
    triggerSource = "走位零帧拾取";
    microTechTag = "顺路拾武/蜜饼回转";
    advanceTime(rt, 0.2);
    spDeltaNote = spGain > 0 ? `+${spGain} 蜜饼点心` : "叠热切天性+无底库";
  } else {
    // finisher
    actionLabel = "失衡处决";
    triggerSource = rt.staggerUntil > rt.t ? "敌方失衡触发" : "强制处决";
    if (!rt.finisherAvailable && rt.staggerUntil <= rt.t) {
      warning = "当前时间点敌人尚未进入失衡状态";
    }
    rt.finisherAvailable = false;
    const atkElem: CombatElement = skills.attack_phys ? "Physical" : op.element;
    primaryBreakdown = computeDamageBreakdown(rt, panel, loadout, target, {
      hitLabel: `${opName} 失衡处决`,
      element: atkElem,
      skillMult: skills.finisher_mult,
      skillKind: "attack",
    });

    const cluster = tryTriggerJueClusterStrike(rt, squad, panels, target);
    if (cluster) {
      creditedFollowUpOperator = "诀";
      creditedFollowUpDamage += cluster.damage;
      actionLabel += cluster.unlockedP2
        ? "（联动破晦阵集束2/2 → 解锁破晦诀明）"
        : "（联动破晦阵集束1/2）";
    }

    advanceTime(rt, 1.2);
    addSp(rt, enemyBreakAtb, panel);
    spDeltaNote = `+${enemyBreakAtb} 处决回技力`;
    orbHint = `+${enemyBreakAtb}技力`;
    rt.recentEvents.add("lastcombo");
  }

  return {
    actionLabel,
    triggerSource,
    microTechTag,
    orbHint,
    warning,
    spDeltaNote,
    primaryBreakdown,
    reactionBreakdown,
    creditedFollowUpOperator,
    creditedFollowUpDamage,
  };
}

function execAttackChainStep(ctx: StepExecContext): StepOutcome {
  const {
    rt,
    opName,
    op,
    loadout,
    panel,
    skills,
    squad,
    panels,
    target,
    squadHasSweetpie,
  } = ctx;

  const inLaevatUlt = opName === "莱万汀" && rt.laevatUltUntil > rt.t;
  const inZhuangUlt = opName === "庄方宜" && rt.zhuangUltUntil > rt.t;
  const isYvonneQuickHeavy = opName === "伊冯" && rt.yvonneInstantHeavy;
  if (isYvonneQuickHeavy) {
    rt.yvonneInstantHeavy = false;
  }
  const duration = isYvonneQuickHeavy ? 0.9 : inLaevatUlt ? 1.85 : 2.1;
  let actionLabel = isYvonneQuickHeavy
    ? "科技连击（冻结后瞬发强化重击 +50%）"
    : inLaevatUlt
      ? "魔剑强化普攻连段 + 重击"
      : inZhuangUlt
        ? "天理合真强化普攻 + 重击"
        : `${op.skills.attack.name}（主控普攻+重击）`;

  let totalMult = skills.attack_mult;
  let poise = skills.attack_poise;
  let atbGain = skills.attack_atb;
  let orbHint: string | undefined;
  let reactionBreakdown: DamageMultiplierBreakdown | null = null;
  let creditedFollowUpOperator: string | undefined;
  let creditedFollowUpDamage = 0;

  if (inLaevatUlt) {
    const p5Mult = (loadout.potential ?? 0) >= 5 ? 1.2 : 1.0;
    totalMult = (1.46 + 1.82 + 2.6 + 4.56) * p5Mult;
    poise = 24;
    atbGain = 22;
    orbHint = "魔剑+1火";
    reactionBreakdown = applyArtsInfliction(
      rt,
      panel,
      loadout,
      target,
      "Fire"
    );
  } else if (inZhuangUlt) {
    totalMult = 1.5 + 2.1 + 3.0;
    poise = 18;
    atbGain = 20;
  } else if (isYvonneQuickHeavy) {
    totalMult = Math.max(2.2, totalMult * 0.75);
  }

  const atkElem: CombatElement =
    inLaevatUlt || !skills.attack_phys ? op.element : "Physical";

  const primaryBreakdown = computeDamageBreakdown(rt, panel, loadout, target, {
    hitLabel: actionLabel,
    element: atkElem,
    skillMult: totalMult || 3.2,
    skillKind: "attack",
    ...(isYvonneQuickHeavy
      ? { extraDmgBonus: 0.5, extraDmgBonusLabel: "科技连击重击" }
      : {}),
  });

  if (rt.lastriteInfusionUntil > rt.t) {
    rt.lastriteInfusionUntil = 0;
    const lrLoadout = squad.find((s) => s.operatorName === "别礼");
    const lrPanel = panels["别礼"];
    if (lrLoadout && lrPanel) {
      const lrSkills = compileOperatorSkillSpec(lrLoadout, lrPanel);
      if ((lrLoadout.potential ?? 0) >= 1) {
        poise += 5;
      }
      if (
        lrPanel.weaponSkillId === "sk_wpn_claym_0013" &&
        lrPanel.weaponSkillBb.cryst_dmg_up
      ) {
        rt.selfDmgBuffs = upsertTimedEffect(rt.selfDmgBuffs, {
          id: "别礼:helafenge_b",
          owner: "别礼",
          label: "赫拉芬格战技寒伤",
          element: "Cryst",
          value: lrPanel.weaponSkillBb.cryst_dmg_up,
          expiresAt: rt.t + (lrPanel.weaponSkillBb.duration ?? 15),
        });
      }
      const lrRxn = applyArtsInfliction(
        rt,
        lrPanel,
        lrLoadout,
        target,
        "Cryst"
      );
      if (!reactionBreakdown) reactionBreakdown = lrRxn;
      const phantomBrk = computeDamageBreakdown(
        rt,
        lrPanel,
        lrLoadout,
        target,
        {
          hitLabel: "别礼 低温灌注幻影追击",
          element: "Cryst",
          skillMult:
            lrSkills.battle_mult +
            ((lrLoadout.potential ?? 0) >= 1 ? 0.2 : 0),
          skillKind: "battle",
        }
      );
      creditedFollowUpOperator = "别礼";
      creditedFollowUpDamage += phantomBrk.expectedDamage;
      actionLabel += " + 别礼幻影追击(+1层寒)";
      orbHint =
        rt.inflictElem === "Cryst" ? `${rt.inflictStacks}层冰` : "幻影+1冰";
    }
  }

  if (rt.xaihiCrystalCharges > 0) {
    rt.xaihiCrystalCharges -= 1;
    const xhLoadout = squad.find((s) => s.operatorName === "赛希");
    const xhAmp = xhLoadout
      ? compileOperatorSkillSpec(xhLoadout, panels["赛希"]).xaihi_amp
      : 0.15;
    rt.teamAmpBuffs = upsertTimedEffect(rt.teamAmpBuffs, {
      id: "amp:seraph_spell",
      label: "支援晶体法术增幅",
      element: "Spell",
      value: xhAmp,
      expiresAt: rt.t + 20,
    });
    if (rt.xaihiCrystalCharges === 0) {
      rt.recentEvents.add("xaihi_crystal_empty");
      if (!orbHint) orbHint = "晶体2/2";
    } else if (!orbHint) {
      orbHint = "晶体1/2";
    }
  }

  if (
    squad.some((s) => s.operatorName === "莱万汀") &&
    rt.inflictElem === "Fire" &&
    rt.inflictStacks > 0
  ) {
    rt.lastConsumedStacks = rt.inflictStacks;
    rt.laevatMolten = Math.min(4, rt.laevatMolten + rt.inflictStacks);
    if (rt.laevatMolten >= 4) {
      rt.laevatIgnoreFireUntil = rt.t + 20;
    }
    rt.inflictElem = null;
    rt.inflictStacks = 0;
    rt.recentEvents.add("consume");
    rt.recentEvents.add("fire_consumed");
    actionLabel += `（灼心吸火→熔火${rt.laevatMolten}/4）`;
    orbHint = `熔火${rt.laevatMolten}/4`;
  }

  const cluster = tryTriggerJueClusterStrike(rt, squad, panels, target);
  if (cluster) {
    if (!creditedFollowUpOperator) {
      creditedFollowUpOperator = "诀";
    }
    creditedFollowUpDamage += cluster.damage;
    actionLabel += cluster.unlockedP2
      ? " + 破晦阵集束(2/2解锁二段)"
      : " + 破晦阵集束(1/2)";
    if (!orbHint) {
      orbHint = cluster.unlockedP2 ? "集束2/2" : "集束1/2";
    }
  }

  advanceTime(rt, duration);
  addSp(rt, atbGain, panel);
  addPoiseDamage(rt, poise, panel, squadHasSweetpie);
  rt.recentEvents.add("lastcombo");
  if (
    !orbHint &&
    squad.some(
      (s) =>
        s.operatorName &&
        Boolean(checkComboTriggerReady(rt, s.operatorName, panels))
    )
  ) {
    orbHint = "触发连携";
  }
  if (isYvonneQuickHeavy && !orbHint) {
    orbHint = "速冻触发";
  }

  return {
    actionLabel,
    triggerSource: "实战主控驻场",
    orbHint,
    spDeltaNote: `+${atbGain} 重击`,
    primaryBreakdown,
    reactionBreakdown,
    creditedFollowUpOperator,
    creditedFollowUpDamage,
  };
}

function execBattleSkillStep(ctx: StepExecContext): StepOutcome {
  const {
    rt,
    opName,
    op,
    loadout,
    panel,
    skills,
    squad,
    panels,
    target,
    microTechs,
    inChargeAxis,
    isPrimaryCarryOp,
    squadHasSweetpie,
    preferredMainControlOp,
  } = ctx;

  // Derived sub-cast #1: 卡缪 0技力「追猎」
  if (
    opName === "卡缪" &&
    rt.camilleHuntReadyUntil > rt.t &&
    microTechs.earlyBombAndDerivedTech
  ) {
    rt.camilleHuntReadyUntil = 0;
    rt.microTechTriggers += 1;
    rt.comboTriggers += 1;
    const p3Mult = (loadout.potential ?? 0) >= 3 ? 1.3 : 1.0;
    const mult = skills.camille_hunt_mult * p3Mult;
    const spGain = skills.camille_hunt_atb;
    const actionLabel = `追猎（终结派生 0技力连携穿梭 + 回${spGain}技力）`;

    rt.lifengComboBuff = true;
    rt.camilleBloodStacks = Math.min(5, rt.camilleBloodStacks + 2);
    const bloodPerStack = (loadout.potential ?? 0) >= 5 ? 0.1 : 0.04;
    rt.selfDmgBuffs = upsertTimedEffect(rt.selfDmgBuffs, {
      id: "卡缪:blood_fire",
      owner: "卡缪",
      label: `血涌苏生(${rt.camilleBloodStacks}层)`,
      element: "Fire",
      value: bloodPerStack * rt.camilleBloodStacks,
      expiresAt: rt.t + 40,
    });
    rt.teamDmgBuffs = upsertTimedEffect(rt.teamDmgBuffs, {
      id: "team:camille_blood",
      label: "血涌苏生队友火伤",
      element: "Fire",
      value: 0.01 * rt.camilleBloodStacks,
      expiresAt: rt.t + 40,
    });

    applyWeaponAndSuitProcsOnCast(rt, panel, "combo");
    const primaryBreakdown = computeDamageBreakdown(rt, panel, loadout, target, {
      hitLabel: `${opName} ${actionLabel}`,
      element: "Fire",
      skillMult: mult,
      skillKind: "combo",
    });
    addUltEnergy(
      rt,
      opName,
      skills.camille_hunt_usp,
      panel,
      inChargeAxis,
      isPrimaryCarryOp,
      "combo"
    );
    advanceTime(rt, 0.65);
    addSp(rt, spGain, panel);
    addPoiseDamage(rt, skills.camille_hunt_poise, panel, squadHasSweetpie);
    rt.recentEvents.add("other_combo");

    return {
      actionLabel,
      triggerSource: "猩红坠雨派生替换",
      microTechTag: `0技力派生追猎 (回${spGain}技力)`,
      orbHint: `+${Math.round(spGain)}技力`,
      spDeltaNote: `+${spGain} 追猎免技力`,
      primaryBreakdown,
      reactionBreakdown: null,
      creditedFollowUpDamage: 0,
    };
  }

  // Derived sub-cast #2: 祀 15技力「起墨」
  if (
    opName === "祀" &&
    rt.jsspsiStage === "qimo" &&
    rt.jsspsiInkUntil > rt.t &&
    microTechs.jsspsiInkSoulDetonate
  ) {
    rt.microTechTriggers += 1;
    const rawCost = 15;
    if (rt.sp < rawCost) {
      advanceTime(rt, (rawCost - rt.sp) / SP_NATURAL_REGEN_PER_SEC);
    }
    rt.sp = Math.max(0, rt.sp - rawCost);
    rt.spConsumed += rawCost;
    rt.jsspsiSoulActive = true;
    rt.jsspsiStage = "shoubi";

    applyWeaponAndSuitProcsOnCast(rt, panel, "battle");
    distributeTeamSpUltCharge(rt, rawCost, squad, panels, true, inChargeAxis);
    advanceTime(rt, 0.45);

    return {
      actionLabel: "起墨（15技力拉出墨魂传导伤害与异常）",
      triggerSource: "河山共影二段派生",
      microTechTag: "起墨15技力拉出墨魂",
      orbHint: "-15起墨",
      spDeltaNote: "-15 起墨拉魂",
      primaryBreakdown: null,
      reactionBreakdown: null,
      creditedFollowUpDamage: 0,
    };
  }

  // Standard Battle Skill
  let duration = 1.1;
  let rawCost = skills.battle_sp_cost;
  if (opName === "梨诺") rawCost = 25;
  if (opName === "弭弗" && rt.mifuStage > 1) rawCost = 50;
  if (opName === "庄方宜" && rt.zhuangUltUntil > rt.t && rt.zhuangFreeBattleReady) {
    rawCost = 0;
    rt.zhuangFreeBattleReady = false;
  }

  let warning: string | undefined;
  if (rt.sp < rawCost) {
    const deficit = rawCost - rt.sp;
    const waitT = Math.min(4.0, deficit / SP_NATURAL_REGEN_PER_SEC);
    if (waitT >= 0.8 && deficit >= 10) {
      ctx.diag.forcedSpWaitSec = Math.round(waitT * 100) / 100;
      ctx.diag.spDeficit = Math.round(deficit);
    }
    advanceTime(rt, waitT);
    if (rt.sp < rawCost - 0.5) {
      warning = `技力不足（需 ${rawCost}，当前 ${Math.round(rt.sp)}）`;
    }
  }

  rt.sp = Math.max(0, rt.sp - rawCost);
  rt.spConsumed += rawCost;
  let refundSp = 0;
  let recoverSp = 0;
  let extraSelfUsp = 0;
  let mult = skills.battle_mult;
  let hitElem: CombatElement = skills.battle_phys ? "Physical" : op.element;
  let actionLabel = op.skills.battle.name;
  let microTechTag: string | undefined;
  let orbHint: string | undefined;
  let reactionBreakdown: DamageMultiplierBreakdown | null = null;
  let creditedFollowUpOperator: string | undefined;
  let creditedFollowUpDamage = 0;

  if (
    panel.activeSuit?.id === "suit_usp01" &&
    !rt.disasterSuitUsed[opName] &&
    rawCost >= 50
  ) {
    rt.disasterSuitUsed[opName] = true;
    refundSp += 50;
  }
  if (
    rt.liinoRefundReadyUntil > rt.t &&
    rawCost >= 25 &&
    (op.element === "Pulse" || op.element === "Natural") &&
    opName !== "梨诺"
  ) {
    rt.liinoRefundReadyUntil = 0;
    refundSp += 10;
  }

  applyWeaponAndSuitProcsOnCast(rt, panel, "battle");

  if (opName === "小刻") {
    if (rt.sweetpieWeaponsOnField > 0) {
      rt.sweetpieHotNature = Math.min(
        3,
        rt.sweetpieHotNature + rt.sweetpieWeaponsOnField
      );
      rt.sweetpieWeaponsOnField = 0;
    }
    rt.sweetpieWeaponsHeld = 3;
    const wCnt = Math.min(3, rt.sweetpieHotNature);
    mult = skills.sweetpie_base_mult + skills.sweetpie_per_weapon_mult * wCnt;
    actionLabel =
      wCnt >= 3
        ? `“很重地打”（满3层热切天性 600% + 强制燃烧）`
        : `“很重地打”（消耗 ${wCnt} 层热切天性）`;
    if (wCnt > 0) {
      const hasP1 = (loadout.potential ?? 0) >= 1;
      const dur = hasP1 ? 25 : 15;
      const val = (hasP1 ? 0.035 : 0.015) * wCnt;
      rt.teamDmgBuffs = upsertTimedEffect(rt.teamDmgBuffs, {
        id: "team:sweetpie_talent_spell",
        label: `无底武器库法伤(${wCnt}层)`,
        element: "Spell",
        value: val,
        expiresAt: rt.t + dur,
      });
      rt.teamDmgBuffs = upsertTimedEffect(rt.teamDmgBuffs, {
        id: "team:sweetpie_talent_nat",
        label: `无底武器库自然伤(${wCnt}层)`,
        element: "Natural",
        value: val,
        expiresAt: rt.t + dur,
      });
    }
    orbHint = wCnt >= 3 ? "3武燃烧" : `${wCnt}层热切`;
    rt.sweetpieHotNature = 0;
    hitElem = "Natural";
    reactionBreakdown = applyArtsInfliction(
      rt,
      panel,
      loadout,
      target,
      "Natural"
    );
    if (wCnt >= 3) {
      microTechTag = "3武回收强制燃烧点亮动火套";
      rt.microTechTriggers += 1;
      const burnBrk = triggerForcedAnomaly(
        rt,
        panel,
        loadout,
        target,
        "burning",
        skills.sweetpie_burn_dur
      );
      if (!reactionBreakdown) reactionBreakdown = burnBrk;
    }
  } else if (opName === "莱万汀") {
    const inUlt = rt.laevatUltUntil > rt.t;
    if (inUlt) {
      rt.laevatUltUntil += duration;
    }
    if (rt.laevatMolten >= 4) {
      rt.laevatIgnoreFireUntil = rt.t + 20;
      const p1Scale = (loadout.potential ?? 0) >= 1 ? 1.2 : 1.0;
      if (!inUlt && (loadout.potential ?? 0) >= 1) {
        refundSp += 20;
      }
      const basePart = inUlt
        ? skills.laevat_ult_base_mult
        : skills.laevat_base_mult;
      const extraPart =
        (inUlt ? skills.laevat_ult_molten_mult : skills.laevat_molten_mult) *
        p1Scale;
      mult = basePart + extraPart;
      actionLabel = inUlt
        ? "黄昏强化焚灭（4层熔火核爆）"
        : "焚灭（4层熔火引爆+燃烧+回100能量）";
      orbHint = "4层熔火";
      rt.laevatMolten = 0;
      if (!inUlt) extraSelfUsp += skills.laevat_molten_usp;
      reactionBreakdown = triggerForcedAnomaly(
        rt,
        panel,
        loadout,
        target,
        "burning",
        skills.laevat_burn_dur
      );
    } else {
      rt.laevatMolten = Math.min(4, rt.laevatMolten + 1);
      if (rt.laevatMolten >= 4) rt.laevatIgnoreFireUntil = rt.t + 20;
      mult = inUlt ? skills.laevat_ult_base_mult : skills.laevat_base_mult;
      actionLabel = `焚灭（叠熔火 ${rt.laevatMolten}/4）`;
      orbHint = `熔火${rt.laevatMolten}/4`;
    }
  } else if (opName === "提弗洛斯") {
    duration = 2.4;
    actionLabel = "风矢穿林（浮空5连射+强化自然爆发）";
    mult = skills.typhoea_battle_mult;
    recoverSp += skills.typhoea_battle_atb;
    let consumedNat = false;
    extraSelfUsp += skills.typhoea_base_usp;
    if (rt.inflictElem === "Natural" && rt.inflictStacks > 0) {
      const consumed = Math.min(4, rt.inflictStacks);
      rt.inflictStacks -= consumed;
      if (rt.inflictStacks <= 0) rt.inflictElem = null;
      rt.typhoeaRev = Math.min(8, rt.typhoeaRev + consumed);
      extraSelfUsp += consumed * skills.typhoea_per_stack_usp;
      consumedNat = true;
    }
    const bursts = Math.min(3, Math.max(1, rt.typhoeaArrows + 1));
    rt.typhoeaArrows = Math.max(0, rt.typhoeaArrows - (bursts - 1));
    for (let b = 0; b < bursts; b++) {
      const brk = triggerForcedAnomaly(
        rt,
        panel,
        loadout,
        target,
        "natural_burst",
        10,
        consumedNat ? skills.typhoea_burst_rate : 1.0
      );
      if (!reactionBreakdown) reactionBreakdown = brk;
    }
    const cluster = tryTriggerJueClusterStrike(rt, squad, panels, target);
    if (cluster) {
      creditedFollowUpOperator = "诀";
      creditedFollowUpDamage += cluster.damage;
      actionLabel += cluster.unlockedP2
        ? " + 破晦阵集束(2/2解锁二段)"
        : " + 破晦阵集束(1/2)";
    }
    rt.recentEvents.add("lastcombo");
  } else if (opName === "诀") {
    const isWisd = panel.activeStance !== "阵诀 意";
    mult = isWisd ? skills.jue_wisd_battle_mult : skills.jue_will_battle_mult;
    if (
      isWisd &&
      rt.juePrisonUntil > rt.t &&
      microTechs.juePrisonPullAndDetonate
    ) {
      rt.microTechTriggers += 1;
      rt.juePrisonUntil = 0;
      refundSp += skills.jue_sp_return_wisd;
      mult += skills.jue_prison_det_mult;
      rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
        id: "vuln:jue_nc",
        label: "诀(阵诀 智)引爆双脆弱",
        element: "All",
        value: skills.jue_vuln_base,
        expiresAt: rt.t + 6,
      });
      actionLabel = "摧玉网格（阵诀 智 提前引爆囹圄 +500%激光/返30技力）";
      microTechTag = "提前引爆囹圄 (返30技力)";
    } else if (!isWisd && microTechs.juePrisonPullAndDetonate) {
      actionLabel = "摧玉网格（阵诀 意 牵引拉球聚怪+挂自然附着）";
      microTechTag = "阵诀 意拉球聚怪";
    }
    reactionBreakdown = applyArtsInfliction(
      rt,
      panel,
      loadout,
      target,
      "Natural"
    );
  } else if (opName === "庄方宜") {
    const inUlt = rt.zhuangUltUntil > rt.t;
    const hadConduct = rt.conductUntil > rt.t;
    const isFirstBattle = !rt.zhuangFirstBattleCastDone && rawCost > 0;
    if (rawCost > 0) {
      rt.zhuangFirstBattleCastDone = true;
    }
    const p1ExtraSword = isFirstBattle && (loadout.potential ?? 0) >= 1 ? 1 : 0;
    const baseGen =
      rawCost === 0
        ? 3
        : hadConduct
          ? Math.min(3, rt.conductLevel + 1)
          : rt.zhuangSwords < 3
            ? 1
            : 0;
    const gen = baseGen + p1ExtraSword;
    if (!inUlt && rawCost > 0 && gen === 0 && rt.zhuangSwords < 9) {
      ctx.diag.suboptimalReactionReason = `已达 ${rt.zhuangSwords} 柄青霆剑且无导电状态，施放惊霆诀产剑数为 0（空耗 ${rawCost} 技力）`;
    }
    if (hadConduct && rawCost > 0) {
      rt.conductUntil = 0;
      rt.recentEvents.add("consume");
      rt.recentEvents.add("conduct_consumed");
      if (skills.zhuang_sp_return > 0) {
        refundSp += skills.zhuang_sp_return;
      }
    }
    rt.zhuangSwords = Math.min(9, rt.zhuangSwords + gen);
    orbHint = `${rt.zhuangSwords}柄剑`;
    rt.teamAmpBuffs = upsertTimedEffect(rt.teamAmpBuffs, {
      id: "self_zhuang_amp",
      owner: "庄方宜",
      label: `天地造化电磁增幅(${rt.zhuangSwords}剑)`,
      element: "Pulse",
      value: 0.18 + 0.02 * rt.zhuangSwords,
      expiresAt: rt.t + 5,
    });
    const conductBonus = inUlt
      ? skills.zhuang_ult_conduct_bonus
      : skills.zhuang_conduct_bonus;
    const conductMult = hadConduct
      ? 1 + conductBonus * Math.max(1, rt.conductLevel)
      : 1.0;
    const perHit =
      (inUlt ? skills.zhuang_ult_per_hit : skills.zhuang_per_hit) * conductMult;
    mult =
      perHit * Math.max(1, rt.zhuangSwords - 1) +
      perHit * skills.zhuang_final_rate;
    actionLabel =
      rawCost === 0
        ? `天理惊霆诀（0技力免费生3剑 → ${rt.zhuangSwords}剑齐发）`
        : inUlt
          ? `天理惊霆诀（${rt.zhuangSwords}剑齐发）`
          : `惊霆诀（+${gen}剑 → ${rt.zhuangSwords}柄青霆剑）`;
    if (rawCost === 0) {
      microTechTag = "天理0技力免费3剑";
      rt.microTechTriggers += 1;
    }
    if (!inUlt) {
      extraSelfUsp += Math.min(
        54,
        rt.zhuangSwords * skills.zhuang_usp_per_sword
      );
    } else {
      reactionBreakdown = applyArtsInfliction(
        rt,
        panel,
        loadout,
        target,
        "Pulse"
      );
    }
  } else if (opName === "艾维文娜") {
    const lances = Math.max(1, rt.avywenLances);
    mult =
      skills.avywen_base_mult +
      lances * skills.avywen_per_lance_mult +
      (rt.avywenStrongLance ? skills.avywen_strong_lance_mult : 0);
    actionLabel = `雷枪 截回（召回 ${lances} 雷枪${
      rt.avywenStrongLance ? "+强雷枪" : ""
    }）`;
    if (rt.avywenStrongLance) {
      reactionBreakdown = applyArtsInfliction(
        rt,
        panel,
        loadout,
        target,
        "Pulse"
      );
    }
    rt.avywenLances = 0;
    rt.avywenStrongLance = false;
  } else if (opName === "伊冯") {
    if (
      (rt.inflictElem === "Cryst" || rt.inflictElem === "Natural") &&
      rt.inflictStacks > 0
    ) {
      const layers = rt.inflictStacks;
      if (layers < 3) {
        ctx.diag.suboptimalReactionReason = `仅 ${layers} 层附着提前施放冰冰弹冻结，少拿 ${(3 - layers) * 30} 点以上终结能量与层数倍率`;
      }
      rt.lastConsumedStacks = layers;
      const wasCryst = rt.inflictElem === "Cryst";
      rt.inflictElem = null;
      rt.inflictStacks = 0;
      rt.recentEvents.add("consume");
      if (wasCryst) rt.recentEvents.add("cryst_consumed");
      rt.yvonneInstantHeavy = true;
      mult =
        skills.yvonne_consume_base_mult + layers * skills.yvonne_per_layer_mult;
      extraSelfUsp +=
        skills.yvonne_usp_base + layers * skills.yvonne_usp_per_layer;
      actionLabel = `冰冰弹 β型（消${layers}层附着强制冻结 + 解锁科技连击瞬重击）`;
      orbHint = `消${layers}冰冻结`;
      reactionBreakdown = triggerForcedAnomaly(
        rt,
        panel,
        loadout,
        target,
        "frozen",
        6
      );
    } else {
      reactionBreakdown = applyArtsInfliction(
        rt,
        panel,
        loadout,
        target,
        "Cryst"
      );
    }
  } else if (opName === "汤汤") {
    const vCnt = rt.tangVortex;
    rt.tangVortex = 0;
    const p3Scale = (loadout.potential ?? 0) >= 3 ? 1.1 : 1.0;
    mult =
      (skills.tang_water_mult + (1 + vCnt) * skills.tang_tornado_mult) *
      p3Scale;
    if (vCnt > 0) {
      refundSp +=
        vCnt >= 2
          ? skills.tang_sp_return_2 + ((loadout.potential ?? 0) >= 1 ? 10 : 0)
          : skills.tang_sp_return_1;
      rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
        id: "vuln:tangtang",
        label: "汤汤水龙卷法脆",
        element: "Spell",
        value: vCnt >= 2 ? skills.tang_vuln_2 : skills.tang_vuln_1,
        expiresAt: rt.t + 15,
      });
      triggerChangxiSuitIfEquipped(rt, panel);
      actionLabel = `踏潮卷浪！（卷 ${vCnt} 涡流返 ${refundSp} 技力+法脆）`;
    }
    reactionBreakdown = applyArtsInfliction(
      rt,
      panel,
      loadout,
      target,
      "Cryst"
    );
    orbHint =
      rt.inflictElem === "Cryst"
        ? `${rt.inflictStacks}层冰`
        : vCnt > 0
          ? `返${refundSp}技`
          : "+1层冰";
  } else if (opName === "艾尔黛拉") {
    if (rt.corruptUntil > rt.t) {
      rt.corruptUntil = 0;
      rt.recentEvents.add("consume");
      rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
        id: "vuln:ardelia_all",
        label: "多利双脆弱",
        element: "All",
        value: skills.ardelia_vuln,
        expiresAt: rt.t + 30,
      });
      triggerChangxiSuitIfEquipped(rt, panel);
      actionLabel = "奔腾的多利（消腐蚀挂物理/法术双脆弱）";
    }
  } else if (opName === "洁尔佩塔") {
    reactionBreakdown = applyArtsInfliction(
      rt,
      panel,
      loadout,
      target,
      "Natural"
    );
  } else if (opName === "安塔尔") {
    rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
      id: "vuln:antal_pf",
      label: "聚焦脆弱",
      element: "All",
      value: skills.antal_vuln,
      expiresAt: rt.t + 60,
    });
    triggerChangxiSuitIfEquipped(rt, panel);
  } else if (opName === "赛希") {
    mult = 0;
    duration = 0.7;
    rt.xaihiCrystalCharges = 2;
    actionLabel = "分布式拒绝服务（环绕主控2次重击晶体 → 满血转法术增幅）";
    rt.teamAmpBuffs = upsertTimedEffect(rt.teamAmpBuffs, {
      id: "amp:seraph_spell",
      label: "支援晶体法术增幅",
      element: "Spell",
      value: skills.xaihi_amp,
      expiresAt: rt.t + 25,
    });
    triggerChangxiSuitIfEquipped(rt, panel);
  } else if (opName === "梨诺") {
    rt.liinoSingingUntil = rt.t + 60;
    rt.teamAtkBuffs = upsertTimedEffect(rt.teamAtkBuffs, {
      id: "team:liino_atk",
      label: "演唱姿态攻刃",
      value: skills.liino_atk_up,
      expiresAt: rt.t + 60,
    });
    triggerChangxiSuitIfEquipped(rt, panel);
  } else if (opName === "祀") {
    rt.jsspsiInkUntil = rt.t + skills.jsspsi_ink_dur;
    rt.jsspsiInkRate = skills.jsspsi_ink_rate;
    rt.jsspsiInkRecordedPool = 0;
    rt.jsspsiStage = "qimo";
    rt.jsspsiSoulActive = false;
    rt.immobilizeUntil = Math.max(rt.immobilizeUntil, rt.t + 1.5);
    rt.recentEvents.add("cc_control");
    const slot1Elem =
      COMBAT_CATALOG.operators[squad[0]?.operatorName]?.element === "Fire"
        ? "Fire"
        : "Cryst";
    actionLabel = `河山共影（挂笔意${Math.round(rt.jsspsiInkRate * 100)}%记录+定身+${ELEMENT_LABELS[slot1Elem]}附着）`;
    reactionBreakdown = applyArtsInfliction(
      rt,
      panel,
      loadout,
      target,
      slot1Elem
    );
    orbHint =
      rt.inflictElem && rt.inflictStacks > 0
        ? `${rt.inflictStacks}层${ELEMENT_LABELS[rt.inflictElem].slice(0, 1)}`
        : `笔意+${ELEMENT_LABELS[slot1Elem].slice(0, 1)}`;
  } else if (opName === "萤石") {
    rt.boundaSlowUntil = rt.t + 6;
    if (microTechs.earlyBombAndDerivedTech) {
      rt.boundaBombUntil = rt.t + skills.bounda_bomb_dur;
      mult = 0.4;
      actionLabel = "小惊喜（黏附自制炸弹+缓速，待大招提前引爆+30%）";
      microTechTag = "挂黏附炸弹待大招引爆";
    } else {
      mult = skills.bounda_bomb_mult;
      reactionBreakdown = applyArtsInfliction(
        rt,
        panel,
        loadout,
        target,
        "Natural"
      );
    }
  } else if (opName === "别礼") {
    const mainCtrl = resolveMainControlOp(squad, preferredMainControlOp);
    duration = mainCtrl === "别礼" ? 0.35 : 0.75;
    mult = 0;
    refundSp += skills.lastrite_sp_return;
    extraSelfUsp += skills.lastrite_usp;
    rt.lastriteInfusionUntil = rt.t + skills.lastrite_infuse_dur;
    actionLabel = `塞什卡的秘传（低温灌注主控武器+返${Math.round(skills.lastrite_sp_return)}技力，下次重击幻影挂寒）`;
    orbHint = "低温灌注";
    if (mainCtrl === "别礼") {
      microTechTag = "主控不中断普攻穿插灌注";
      rt.microTechTriggers += 1;
    }
  } else if (opName === "阿列什") {
    hitElem = "Physical";
    if (rt.inflictElem === "Cryst" && rt.inflictStacks > 0) {
      const l = rt.inflictStacks;
      rt.lastConsumedStacks = l;
      rt.inflictElem = null;
      rt.inflictStacks = 0;
      rt.recentEvents.add("consume");
      rt.recentEvents.add("cryst_consumed");
      recoverSp += [0, 15, 25, 35, 45][Math.min(4, l)];
      reactionBreakdown = triggerForcedAnomaly(
        rt,
        panel,
        loadout,
        target,
        "frozen",
        6
      );
    }
  } else if (opName === "弧光") {
    if (rt.conductUntil > rt.t) {
      if (
        squad.some((s) => s.operatorName === "庄方宜") &&
        rt.zhuangSwords < 9 &&
        rt.zhuangUltUntil <= rt.t
      ) {
        ctx.diag.suboptimalReactionReason = `弧光战技提前吃掉导电，导致庄方宜（当前 ${rt.zhuangSwords}/9 剑）失去借导电叠剑机会`;
      }
      rt.conductUntil = 0;
      rt.recentEvents.add("consume");
      rt.recentEvents.add("conduct_consumed");
      mult = skills.arclight_consume_mult;
      hitElem = "Pulse";
      recoverSp += skills.arclight_consume_atb;
    } else {
      hitElem = "Physical";
    }
  } else if (opName === "狼卫") {
    if (rt.burningUntil > rt.t || rt.conductUntil > rt.t) {
      if (
        (loadout.role === "support" || loadout.role === "battery") &&
        squad.some(
          (s) => s.operatorName === "莱万汀" || s.operatorName === "庄方宜"
        )
      ) {
        ctx.diag.suboptimalReactionReason =
          "狼卫辅助位开战技吞掉了场上的燃烧/导电异常，破坏主 C 连携与叠层循环";
      }
      rt.burningUntil = 0;
      rt.conductUntil = 0;
      rt.recentEvents.add("consume");
      mult = skills.wulfgard_consume_mult;
      actionLabel = "灼热弹痕（消异常追加高倍射击）";
    } else {
      reactionBreakdown = applyArtsInfliction(
        rt,
        panel,
        loadout,
        target,
        "Fire"
      );
    }
  } else if (opName === "骏卫") {
    if (skills.pograni_sp_return > 0) {
      refundSp += skills.pograni_sp_return;
    }
    const layers = Math.max(1, rt.armorBreakStacks);
    recoverSp += [0, 5, 15, 25, 35][Math.min(4, layers)];
    orbHint = `${layers}破防碎甲`;
    reactionBreakdown = applyPhysicalAnomaly(
      rt,
      panel,
      loadout,
      target,
      "fracture"
    );
  } else if (opName === "管理员") {
    if (rt.endminCrystal) {
      mult += 4.0;
      if ((loadout.potential ?? 0) >= 1) {
        refundSp += 50;
      }
      actionLabel = "构成序列（猛击+引爆源石结晶 +400%）";
      orbHint = "爆结晶猛击";
    }
    reactionBreakdown = applyPhysicalAnomaly(
      rt,
      panel,
      loadout,
      target,
      "crush"
    );
  } else if (opName === "黎风") {
    if (rt.armorBreakStacks === 0) {
      rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
        id: "vuln:lifeng",
        label: "荡浊身物脆",
        element: "Physical",
        value: skills.lifeng_vuln,
        expiresAt: rt.t + 12,
      });
    }
    reactionBreakdown = applyPhysicalAnomaly(
      rt,
      panel,
      loadout,
      target,
      "stack",
      true
    );
  } else if (opName === "弭弗") {
    if (rt.mifuStage === 1) {
      mult = 1.5;
      refundSp += 50;
      actionLabel = "清波 断云（拉取聚怪+返50技力）";
      rt.mifuStage = 2;
    } else if (rt.mifuStage === 2) {
      mult = 2.0;
      const canOpenSky = rt.armorBreakStacks >= 3;
      actionLabel = "清波 追形（50技力猛击破防）";
      reactionBreakdown = applyPhysicalAnomaly(
        rt,
        panel,
        loadout,
        target,
        "crush"
      );
      rt.mifuStage = canOpenSky ? 3 : 1;
    } else {
      const hasVulnOrStagger =
        rt.staggerUntil > rt.t ||
        rt.fractureUntil > rt.t ||
        activeEffects(rt.enemyVulnDebuffs, rt.t).some(
          (b) => b.element === "Physical" || b.element === "All"
        );
      mult = 6.0 * (hasVulnOrStagger ? 1.2 : 1.0);
      actionLabel = hasVulnOrStagger
        ? "清波 开天（冷面无情 720% 猛击终式）"
        : "清波 开天（600% 猛击终式）";
      microTechTag = "清波三艺终式开天";
      rt.microTechTriggers += 1;
      rt.mifuStage = 1;
    }
  } else if (opName === "明河") {
    if (rt.mingheEnhanced) {
      mult = skills.minghe_enhanced_mult;
      hitElem = "Pulse";
      actionLabel = "奔霆（强化冲刺导电+破防）";
      rt.mingheEnhanced = false;
      if (rt.inflictElem === "Pulse") {
        rt.inflictElem = null;
        rt.inflictStacks = 0;
        rt.recentEvents.add("consume");
        rt.armorBreakStacks = Math.min(4, rt.armorBreakStacks + 1);
      }
      reactionBreakdown = triggerForcedAnomaly(
        rt,
        panel,
        loadout,
        target,
        "conduct",
        10
      );
    } else {
      hitElem = "Physical";
      reactionBreakdown = applyPhysicalAnomaly(
        rt,
        panel,
        loadout,
        target,
        "stack"
      );
    }
  } else if (opName === "洛茜") {
    const hasBrk = rt.armorBreakStacks > 0;
    mult =
      skills.rossi_base_mult + (hasBrk ? skills.rossi_break_bonus_mult : 0);
    extraSelfUsp += skills.rossi_base_usp + (hasBrk ? skills.rossi_break_usp : 0);
    reactionBreakdown = applyPhysicalAnomaly(
      rt,
      panel,
      loadout,
      target,
      "stack"
    );
  } else if (opName === "米米诺") {
    refundSp += 50;
    rt.miminoUnitUntil = rt.t + 15;
    actionLabel = "区域标记（黏附守备单元+返50技力，待连携强化引爆）";
  } else {
    const tags = op.skills.battle.tags;
    if (tags.includes("return")) {
      refundSp += skills.generic_sp_return;
    }
    if (
      tags.includes("airborne") ||
      tags.includes("knockdown") ||
      tags.includes("noguard")
    ) {
      reactionBreakdown = applyPhysicalAnomaly(
        rt,
        panel,
        loadout,
        target,
        "stack",
        tags.includes("airborne") || tags.includes("knockdown")
      );
    } else if (tags.includes("fireinflict")) {
      reactionBreakdown = applyArtsInfliction(
        rt,
        panel,
        loadout,
        target,
        "Fire"
      );
      if (opName === "卡缪") {
        rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
          id: "vuln:camille_fire",
          label: "衔火血翼火脆",
          element: "Fire",
          value: skills.camille_vuln,
          expiresAt: rt.t + 45,
        });
        triggerChangxiSuitIfEquipped(rt, panel);
      }
    } else if (tags.includes("pulseinflict")) {
      reactionBreakdown = applyArtsInfliction(
        rt,
        panel,
        loadout,
        target,
        "Pulse"
      );
    } else if (tags.includes("crystinflict")) {
      reactionBreakdown = applyArtsInfliction(
        rt,
        panel,
        loadout,
        target,
        "Cryst"
      );
    } else if (tags.includes("naturalinflict")) {
      reactionBreakdown = applyArtsInfliction(
        rt,
        panel,
        loadout,
        target,
        "Natural"
      );
    }
  }

  let primaryBreakdown: DamageMultiplierBreakdown | null = null;
  if (mult > 0) {
    primaryBreakdown = computeDamageBreakdown(rt, panel, loadout, target, {
      hitLabel: `${opName} ${actionLabel}`,
      element: hitElem,
      skillMult: mult,
      skillKind: "battle",
      consumeComboBuff: true,
    });
  }

  const netSpForCharge = Math.max(0, rawCost - refundSp);
  distributeTeamSpUltCharge(
    rt,
    netSpForCharge,
    squad,
    panels,
    true,
    inChargeAxis
  );
  if (extraSelfUsp > 0) {
    addUltEnergy(
      rt,
      opName,
      extraSelfUsp,
      panel,
      inChargeAxis,
      isPrimaryCarryOp,
      "battle"
    );
  }

  advanceTime(rt, duration);
  if (refundSp > 0) {
    if (rt.sp + refundSp > 300) {
      rt.stepSpOverflow += rt.sp + refundSp - 300;
    }
    rt.sp = Math.min(300, rt.sp + refundSp);
  }
  if (recoverSp > 0) addSp(rt, recoverSp, panel);
  addPoiseDamage(rt, skills.battle_poise, panel, squadHasSweetpie);

  const spDeltaNote =
    refundSp + recoverSp > 0
      ? `-${rawCost} / 返+${refundSp + recoverSp}`
      : rawCost === 0
        ? "0 (免技力)"
        : `-${rawCost}`;

  return {
    actionLabel,
    triggerSource: "主动施放",
    microTechTag,
    orbHint,
    warning,
    spDeltaNote,
    primaryBreakdown,
    reactionBreakdown,
    creditedFollowUpOperator,
    creditedFollowUpDamage,
  };
}

function execComboSkillStep(ctx: StepExecContext): StepOutcome {
  const {
    rt,
    opName,
    op,
    loadout,
    panel,
    skills,
    panels,
    target,
    microTechs,
    inChargeAxis,
    isPrimaryCarryOp,
    squadHasSweetpie,
  } = ctx;

  const trig = checkComboTriggerReady(rt, opName, panels);
  let triggerSource = "主动施放";
  let warning: string | undefined;
  if (trig) {
    triggerSource = trig;
  } else {
    triggerSource = "手动强制插入";
    if ((rt.comboReadyAt[opName] ?? 0) > rt.t + 0.05) {
      const rem = Math.round((rt.comboReadyAt[opName] - rt.t) * 10) / 10;
      warning = `连携冷却剩余 ${rem.toFixed(1)}s`;
      ctx.diag.comboCdRemainingSec = rem;
    } else {
      warning = "当前未满足连携触发条件";
      ctx.diag.missingComboReason = describeMissingComboCondition(
        rt,
        opName,
        panels
      );
    }
  }

  let baseCd = skills.combo_base_cd;
  if (opName === "诀" && panel.activeStance !== "阵诀 意") {
    baseCd = Math.max(6, baseCd - 6);
  }
  const effCd = Math.max(1.5, baseCd * (1 - panel.comboCdReduction));
  rt.comboReadyAt[opName] = rt.t + effCd;
  rt.comboTriggers += 1;

  applyWeaponAndSuitProcsOnCast(rt, panel, "combo");

  let mult = skills.combo_mult;
  let hitElem: CombatElement = skills.combo_phys ? "Physical" : op.element;
  let uspGain = skills.combo_usp;
  let spGain = skills.combo_atb;
  let actionLabel = op.skills.combo.name;
  let microTechTag: string | undefined;
  let orbHint: string | undefined;
  let reactionBreakdown: DamageMultiplierBreakdown | null = null;

  if (opName === "小刻") {
    rt.sweetpieWeaponsHeld = Math.max(0, rt.sweetpieWeaponsHeld - 1);
    rt.sweetpieWeaponsOnField = Math.min(3, rt.sweetpieWeaponsOnField + 1);
    if (!microTechs.sweetpieFieldPickup) {
      rt.sweetpieHotNature = Math.min(3, rt.sweetpieHotNature + 1);
      rt.sweetpieWeaponsHeld = Math.max(1, rt.sweetpieWeaponsHeld);
      rt.sweetpieWeaponsOnField = 0;
    }
    actionLabel = `“很快地砸”（投出武器 + 回12技力 + 强制自然爆发）`;
    reactionBreakdown = triggerForcedAnomaly(
      rt,
      panel,
      loadout,
      target,
      "natural_burst"
    );
  } else if (opName === "提弗洛斯") {
    const arrowsGain = Math.max(1, Math.floor(rt.typhoeaRev / 2));
    rt.typhoeaArrows = Math.min(4, rt.typhoeaArrows + arrowsGain);
    rt.typhoeaRev = 0;
    actionLabel = `野棘丛生（转 ${arrowsGain} 猎矢+箭阵提升自然爆发）`;
  } else if (opName === "诀") {
    const isWill = panel.activeStance === "阵诀 意";
    hitElem = "Natural";
    rt.juePrisonUntil =
      rt.t + (isWill ? skills.jue_dur_will : skills.jue_dur_wisd);
    const vulVal = isWill
      ? skills.jue_vuln_base +
        Math.min(
          skills.jue_vuln_will_cap,
          panel.will * skills.jue_vuln_per_will
        )
      : skills.jue_vuln_base;
    rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
      id: "vuln:jue_nc_cryst",
      label: `诀(${panel.activeStance})寒冷脆弱`,
      element: "Cryst",
      value: vulVal,
      expiresAt: rt.t + 8,
    });
    rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
      id: "vuln:jue_nc_nat",
      label: `诀(${panel.activeStance})自然脆弱`,
      element: "Natural",
      value: vulVal,
      expiresAt: rt.t + 8,
    });
    triggerChangxiSuitIfEquipped(rt, panel);

    if (isWill) {
      mult = skills.jue_touch_mult + skills.jue_boom_mult;
      const elemToApply = (rt.inflictElem ??
        rt.lastAppliedSpellElem ??
        "Natural") as Exclude<CombatElement, "Physical">;
      actionLabel = `应龙四式（阵诀 意 拉球聚怪 + 复制${ELEMENT_LABELS[elemToApply]}附着 + 寒/自脆弱）`;
      if (microTechs.juePrisonPullAndDetonate) {
        microTechTag = "阵诀 意拉球+复制同色附着";
        rt.microTechTriggers += 1;
      }
      reactionBreakdown = applyArtsInfliction(
        rt,
        panel,
        loadout,
        target,
        elemToApply
      );
      orbHint =
        rt.inflictElem && rt.inflictStacks > 0
          ? `${rt.inflictStacks}层${ELEMENT_LABELS[rt.inflictElem].slice(0, 1)}`
          : `复制${ELEMENT_LABELS[elemToApply].slice(0, 1)}`;
    } else {
      mult = microTechs.juePrisonPullAndDetonate
        ? skills.jue_touch_mult
        : skills.jue_touch_mult + skills.jue_boom_mult;
      actionLabel = microTechs.juePrisonPullAndDetonate
        ? "应龙四式（阵诀 智 设4分身挂囹圄，待战技提前引爆）"
        : "应龙四式（阵诀 智 囹圄自然爆炸）";
    }
  } else if (opName === "梨诺") {
    rt.liinoRefundReadyUntil = rt.t + 30;
    actionLabel = "悦心音调（+20终结能量 + 下次电/自战技返10技力）";
  } else if (opName === "祀") {
    const baseLayers = Math.max(1, Math.min(4, rt.lastConsumedStacks));
    const effLayers = Math.min(
      5,
      baseLayers + ((loadout.potential ?? 0) >= 5 ? 1 : 0)
    );
    mult =
      skills.jsspsi_combo_base_mult +
      skills.jsspsi_combo_per_layer_mult * effLayers;
    if (skills.jsspsi_p2_base_atk > 0) {
      rt.selfAtkBuffs = upsertTimedEffect(rt.selfAtkBuffs, {
        id: "祀:p2_atk",
        owner: "祀",
        label: "成竹(2潜)攻刃",
        value:
          skills.jsspsi_p2_base_atk +
          skills.jsspsi_p2_per_layer_atk * effLayers,
        expiresAt: rt.t + (skills.jsspsi_p2_dur || 10),
      });
    }
    actionLabel = `成竹在胸（墨龙 ${Math.round(mult * 100)}% 倍率）`;
    orbHint = `${Math.round(mult * 100)}%墨龙`;
  } else if (opName === "米米诺") {
    if (rt.miminoUnitUntil > rt.t && microTechs.earlyBombAndDerivedTech) {
      rt.miminoUnitUntil = 0;
      rt.microTechTriggers += 1;
      mult += skills.mimino_combo_det_mult;
      rt.teamAmpBuffs = upsertTimedEffect(rt.teamAmpBuffs, {
        id: "amp:mimino_phy",
        label: "武装守备区物理增幅",
        element: "Physical",
        value: skills.mimino_combo_amp,
        expiresAt: rt.t + 15,
      });
      triggerChangxiSuitIfEquipped(rt, panel);
      reactionBreakdown = applyPhysicalAnomaly(
        rt,
        panel,
        loadout,
        target,
        "stack"
      );
      actionLabel = "逐次集中射击（强化击落引爆守备单元+破防+10%物增幅）";
      microTechTag = "连携强化引爆守备单元";
    }
  } else if (opName === "弭弗") {
    rt.mifuStage = 2;
    rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
      id: "vuln:mifu_phy",
      label: "拳出无悔物脆",
      element: "Physical",
      value: skills.mifu_vuln,
      expiresAt: rt.t + 10,
    });
    actionLabel = "拳出无悔（挂物脆 + 战技直跳追形）";
  } else if (opName === "卡缪") {
    const p3Scale = (loadout.potential ?? 0) >= 3 ? 1.3 : 1.0;
    mult *= p3Scale;
    orbHint = `+${Math.round(spGain)}技力`;
    if (
      activeEffects(rt.enemyVulnDebuffs, rt.t).some(
        (b) => b.id === "vuln:camille_fire"
      )
    ) {
      mult += 1.0 * p3Scale;
      rt.lifengComboBuff = true;
      rt.camilleBloodStacks = Math.min(5, rt.camilleBloodStacks + 2);
      const bloodPerStack = (loadout.potential ?? 0) >= 5 ? 0.1 : 0.04;
      rt.selfDmgBuffs = upsertTimedEffect(rt.selfDmgBuffs, {
        id: "卡缪:blood_fire",
        owner: "卡缪",
        label: `血涌苏生(${rt.camilleBloodStacks}层)`,
        element: "Fire",
        value: bloodPerStack * rt.camilleBloodStacks,
        expiresAt: rt.t + 40,
      });
    }
  } else if (opName === "莱万汀") {
    if (rt.laevatUltUntil > rt.t) {
      rt.laevatUltUntil += 0.55;
    }
    rt.laevatMolten = Math.min(4, rt.laevatMolten + 1);
    if (rt.laevatMolten >= 4) rt.laevatIgnoreFireUntil = rt.t + 20;
    actionLabel = `沸腾（熔火 ${rt.laevatMolten}/4）`;
  } else if (opName === "管理员") {
    rt.endminCrystal = true;
    actionLabel = "锁闭序列（附着源石结晶）";
  } else if (opName === "洁尔佩塔") {
    hitElem = "Natural";
    reactionBreakdown = applyPhysicalAnomaly(
      rt,
      panel,
      loadout,
      target,
      "stack",
      true
    );
  } else if (opName === "佩丽卡") {
    reactionBreakdown = triggerForcedAnomaly(
      rt,
      panel,
      loadout,
      target,
      "conduct",
      skills.perlica_conduct_dur
    );
    orbHint = `导电Lv.${rt.conductLevel}`;
  } else if (opName === "艾尔黛拉") {
    reactionBreakdown = triggerForcedAnomaly(
      rt,
      panel,
      loadout,
      target,
      "corrupt",
      7
    );
  } else if (opName === "艾维文娜") {
    rt.avywenLances = Math.min(6, rt.avywenLances + 3);
  } else if (opName === "庄方宜") {
    if (rt.zhuangUltUntil > rt.t) {
      mult = skills.zhuang_ult_combo_mult;
    }
    if (rt.inflictElem === "Pulse" && rt.inflictStacks > 0) {
      uspGain += rt.inflictStacks * skills.zhuang_usp_per_pulse;
      rt.inflictElem = null;
      rt.inflictStacks = 0;
      rt.recentEvents.add("consume");
    }
    reactionBreakdown = triggerForcedAnomaly(
      rt,
      panel,
      loadout,
      target,
      "conduct",
      10
    );
    orbHint = `导电Lv.${rt.conductLevel}`;
  } else if (opName === "汤汤") {
    rt.tangVortex = Math.min(2, rt.tangVortex + 1);
    actionLabel = `河水，助我！（生成涡流 ${rt.tangVortex}/2）`;
    orbHint = `涡流${rt.tangVortex}/2`;
  } else if (opName === "伊冯") {
    reactionBreakdown = triggerForcedAnomaly(
      rt,
      panel,
      loadout,
      target,
      "frozen",
      6
    );
  } else if (opName === "赛希") {
    hitElem = "Cryst";
    if (rt.inflictElem === "Cryst" || rt.frozenUntil > rt.t) {
      rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
        id: "vuln:xaihi_cryst",
        label: "启动进程寒冷易伤",
        element: "Cryst",
        value: 0.1,
        expiresAt: rt.t + 5,
      });
    }
    actionLabel = "压力测试（投出耗尽晶体 + 施加寒冷附着 + 寒伤加深）";
    reactionBreakdown = applyArtsInfliction(
      rt,
      panel,
      loadout,
      target,
      "Cryst"
    );
  } else if (opName === "别礼") {
    if (
      trig &&
      ctx.inChargeAxis &&
      rt.inflictElem === "Cryst" &&
      rt.inflictStacks === 3 &&
      ctx.squad.filter(
        (s) =>
          s.operatorName === "祀" ||
          s.operatorName === "汤汤" ||
          s.operatorName === "诀"
      ).length >= 2
    ) {
      ctx.diag.suboptimalReactionReason =
        "充能期仅 3 层寒冷触发噬冬，比 4 层满冰少 15 终结能量、240% 倍率与 100% 墨龙倍率";
    }
    const layers = Math.max(3, rt.inflictStacks || 3);
    rt.lastConsumedStacks = layers;
    rt.inflictElem = null;
    rt.inflictStacks = 0;
    rt.recentEvents.add("consume");
    rt.recentEvents.add("cryst_consumed");
    rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
      id: "vuln:lastrite_hypo",
      label: `低温症寒冷脆弱(${layers}层)`,
      element: "Cryst",
      value: 0.04 * layers,
      expiresAt: rt.t + 15,
    });
    mult =
      skills.lastrite_combo_base_mult +
      skills.lastrite_combo_per_layer_mult * layers;
    uspGain =
      skills.lastrite_combo_usp_base +
      Math.max(0, layers - 2) * skills.lastrite_combo_usp_per_layer;
    actionLabel = `噬冬（斩碎${layers}层寒冷附着 + 回${Math.round(uspGain)}能量 + ${layers * 4}%寒脆）`;
    orbHint = `${layers}层冰`;
  } else if (opName === "弧光") {
    actionLabel = "鸣雷（导电触发瞬斩 + 回10技力）";
    orbHint = "+10技力";
  } else if (opName === "大潘") {
    reactionBreakdown = applyPhysicalAnomaly(
      rt,
      panel,
      loadout,
      target,
      "crush"
    );
  } else if (opName === "骏卫") {
    if (rt.pograniOaths > 0) {
      rt.pograniOaths -= 1;
      mult += rt.pograniOaths === 0 ? 4.5 : 1.0;
      spGain += rt.pograniOaths === 0 ? 40 : 10;
    }
    orbHint = `+${spGain}技力`;
  } else if (opName === "黎风") {
    rt.lifengComboBuff = true;
  } else if (opName === "洛茜") {
    const layers = Math.max(1, rt.inflictStacks);
    rt.lastConsumedStacks = layers;
    rt.inflictElem = null;
    rt.inflictStacks = 0;
    rt.recentEvents.add("consume");
    mult = 4.5 + 0.6 * layers;
    uspGain = 20;
    rt.armorBreakStacks = Math.min(4, rt.armorBreakStacks + 1);
    rt.selfCritRateBuffs = upsertTimedEffect(rt.selfCritRateBuffs, {
      id: "洛茜:crit",
      owner: "洛茜",
      label: "燎影暴击",
      value: 0.25,
      expiresAt: rt.t + 15,
    });
  } else if (opName === "明河") {
    hitElem = "Pulse";
    rt.mingheEnhanced = true;
    reactionBreakdown = applyArtsInfliction(
      rt,
      panel,
      loadout,
      target,
      "Pulse"
    );
  } else if (opName === "埃特拉") {
    if (rt.frozenUntil > rt.t) {
      mult += skills.estella_frozen_bonus_mult;
    }
    rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
      id: "vuln:whiten",
      label: "失真物脆",
      element: "Physical",
      value: skills.estella_vuln,
      expiresAt: rt.t + 6,
    });
    reactionBreakdown = applyPhysicalAnomaly(
      rt,
      panel,
      loadout,
      target,
      "stack"
    );
  } else if (opName === "陈千语") {
    reactionBreakdown = applyPhysicalAnomaly(
      rt,
      panel,
      loadout,
      target,
      "stack",
      true
    );
  } else if (opName === "狼卫") {
    actionLabel = "爆裂手雷 β型（后台0技力补灼热附着）";
    reactionBreakdown = applyArtsInfliction(
      rt,
      panel,
      loadout,
      target,
      "Fire"
    );
    orbHint =
      rt.inflictElem === "Fire" && rt.inflictStacks > 0
        ? `${rt.inflictStacks}层灼`
        : "挂火";
  } else if (opName === "萤石") {
    const elemToApply = rt.inflictElem === "Cryst" ? "Cryst" : "Natural";
    reactionBreakdown = applyArtsInfliction(
      rt,
      panel,
      loadout,
      target,
      elemToApply
    );
  } else if (opName === "安塔尔") {
    reactionBreakdown = applyArtsInfliction(
      rt,
      panel,
      loadout,
      target,
      "Pulse"
    );
  }

  let primaryBreakdown: DamageMultiplierBreakdown | null = null;
  if (mult > 0) {
    primaryBreakdown = computeDamageBreakdown(rt, panel, loadout, target, {
      hitLabel: `${opName} ${actionLabel}`,
      element: hitElem,
      skillMult: mult,
      skillKind: "combo",
    });
  }

  addUltEnergy(
    rt,
    opName,
    uspGain,
    panel,
    inChargeAxis,
    isPrimaryCarryOp,
    "combo"
  );
  advanceTime(rt, 0.55);
  if (spGain > 0) addSp(rt, spGain, panel);
  addPoiseDamage(rt, skills.combo_poise, panel, squadHasSweetpie);
  rt.recentEvents.add("other_combo");

  return {
    actionLabel,
    triggerSource,
    microTechTag,
    orbHint,
    warning,
    spDeltaNote: spGain > 0 ? `+${spGain} 连携回技力` : "0 (免技力)",
    primaryBreakdown,
    reactionBreakdown,
    creditedFollowUpDamage: 0,
  };
}

function execUltimateSkillStep(ctx: StepExecContext): StepOutcome {
  const {
    rt,
    opName,
    op,
    loadout,
    panel,
    skills,
    squad,
    target,
    microTechs,
    squadHasSweetpie,
  } = ctx;

  let duration = 1.4;
  let warning: string | undefined;
  const ultCost = rt.ultMax[opName] ?? skills.ult_base_cost;
  const curUlt = rt.ultEnergy[opName] ?? 0;
  if ((rt.ultCdReadyAt[opName] ?? 0) > rt.t + 0.1) {
    const remCd = Math.round((rt.ultCdReadyAt[opName] - rt.t) * 10) / 10;
    ctx.diag.ultCdRemainingSec = remCd;
    warning = `终结技冷却剩余 ${remCd.toFixed(1)}s`;
  }
  if (curUlt < ultCost - 0.5) {
    warning = `终结能量未满（${Math.round(curUlt)} / ${ultCost}）`;
    ctx.diag.ultPctBeforeCast =
      Math.round((curUlt / Math.max(1, ultCost)) * 1000) / 10;
    ctx.diag.ultEnergyDeficit = Math.round((ultCost - curUlt) * 10) / 10;
  }
  if (ctx.isPrimaryCarryOp) {
    const readyBuffers = squad
      .map((s) => s.operatorName)
      .filter(
        (ally) =>
          ally &&
          ally !== opName &&
          TEAM_ULT_BUFFER_OPERATORS.has(ally) &&
          (rt.ultEnergy[ally] ?? 0) >= (rt.ultMax[ally] ?? 100) - 0.5 &&
          (rt.ultCdReadyAt[ally] ?? 0) <= rt.t + 0.05
      );
    if (readyBuffers.length > 0) {
      ctx.diag.unfiredReadyBufferUlts = readyBuffers;
    }
  }
  if (opName === "庄方宜" && rt.zhuangSwords < 9) {
    ctx.diag.suboptimalReactionReason = `仅攒 ${rt.zhuangSwords}/9 柄青霆剑即开启万钧风雷，亏损剑数倍率与电磁增幅`;
  }
  rt.ultEnergy[opName] = 0;
  rt.ultCdReadyAt[opName] = rt.t + skills.ult_cd;
  applyWeaponAndSuitProcsOnCast(rt, panel, "ult");

  let mult = skills.ult_mult;
  let hitElem: CombatElement = skills.ult_phys ? "Physical" : op.element;
  let spGain = skills.ult_atb;
  let extraCritDmg = 0;
  let actionLabel = op.skills.ultimate.name;
  let microTechTag: string | undefined;
  let orbHint: string | undefined;
  let reactionBreakdown: DamageMultiplierBreakdown | null = null;

  if (opName === "小刻") {
    if (microTechs.sweetpieFieldPickup) {
      rt.sweetpieFoodOnField += 2;
    } else {
      spGain += skills.sweetpie_food_atb;
    }
    hitElem = "Natural";
    reactionBreakdown = applyArtsInfliction(
      rt,
      panel,
      loadout,
      target,
      "Natural"
    );
  } else if (opName === "提弗洛斯") {
    rt.typhoeaArrows = Math.min(
      4,
      rt.typhoeaArrows + skills.typhoea_arrows_given
    );
    actionLabel = "冰山呼告（终结+获2猎矢+5轮强化箭雨）";
  } else if (opName === "莱万汀") {
    rt.laevatUltUntil = rt.t + skills.laevat_ult_dur;
    actionLabel = "黄昏（召唤烈焰魔剑形态）";
  } else if (opName === "管理员") {
    if (rt.endminCrystal) {
      rt.endminCrystal = false;
      rt.recentEvents.add("consume");
      mult += skills.endmin_crystal_break_mult;
      if ((loadout.potential ?? 0) >= 3) {
        rt.ultEnergy["管理员"] = Math.min(
          rt.ultMax["管理员"] ?? 80,
          (rt.ultEnergy["管理员"] ?? 0) + 15
        );
      }
      actionLabel = "轰击序列（引爆源石结晶 1400% 核爆）";
      microTechTag = "终结技引爆源石结晶";
      orbHint = "1400%结晶";
      rt.microTechTriggers += 1;
    }
  } else if (opName === "洁尔佩塔") {
    const vul =
      skills.aglina_vuln_base +
      rt.armorBreakStacks * skills.aglina_vuln_per_break;
    rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
      id: "vuln:aglina_ult",
      label: "重力场法术脆弱",
      element: "Spell",
      value: vul,
      expiresAt: rt.t + 8,
    });
    triggerChangxiSuitIfEquipped(rt, panel);
    reactionBreakdown = applyArtsInfliction(
      rt,
      panel,
      loadout,
      target,
      "Natural"
    );
  } else if (opName === "诀") {
    const isWisd = panel.activeStance !== "阵诀 意";
    rt.jueArrayUntil = rt.t + skills.jue_array_dur;
    rt.jueClusterHits = 0;
    rt.jueP2Ready = false;
    if (isWisd) {
      rt.teamAmpBuffs = upsertTimedEffect(rt.teamAmpBuffs, {
        id: "self_jue_amp",
        owner: "诀",
        label: "阵诀 智法术增幅",
        element: "Spell",
        value: 0.24,
        expiresAt: rt.t + 15,
      });
      reactionBreakdown = triggerForcedAnomaly(
        rt,
        panel,
        loadout,
        target,
        "corrupt",
        skills.jue_corrupt_dur
      );
      actionLabel = "破晦（设破晦阵+强制25s腐蚀+24%法术增幅，待2重击开二段）";
    } else {
      const vul = Math.min(0.128, panel.will * 0.0002);
      rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
        id: "vuln:jue_ult_cryst",
        label: "阵诀 意破晦寒脆",
        element: "Cryst",
        value: vul,
        expiresAt: rt.t + 10,
      });
      rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
        id: "vuln:jue_ult_nat",
        label: "阵诀 意破晦自脆",
        element: "Natural",
        value: vul,
        expiresAt: rt.t + 10,
      });
      triggerChangxiSuitIfEquipped(rt, panel);
      const copyElem = (rt.inflictElem ?? rt.lastAppliedSpellElem) as
        | Exclude<CombatElement, "Physical">
        | null;
      if (copyElem) {
        reactionBreakdown = applyArtsInfliction(
          rt,
          panel,
          loadout,
          target,
          copyElem
        );
      }
      actionLabel = copyElem
        ? `破晦（阵诀 意 设破晦阵+复制${ELEMENT_LABELS[copyElem]}附着+双脆弱）`
        : "破晦（阵诀 意 设破晦阵+寒/自脆弱）";
    }
    if (!microTechs.juePrisonPullAndDetonate) {
      mult += skills.jue_cluster_mult * 2;
      rt.jueArrayUntil = 0;
    }
  } else if (opName === "汤汤") {
    mult = skills.tang_field_mult;
    rt.immobilizeUntil = Math.max(rt.immobilizeUntil, rt.t + 3.0);
    rt.recentEvents.add("cc_control");
    if (microTechs.tangPlungeDetonate) {
      rt.tangGraphicUntil = rt.t + skills.tang_graphic_dur;
      rt.tangNaturalWavePending = true;
      actionLabel = "大当家盯着呢！（展开古老图形+定身，待主控下落提前爆浪）";
    } else {
      mult += skills.tang_natural_wave_mult;
      actionLabel = "大当家盯着呢！（古老图形自然演化 400% 巨浪）";
    }
  } else if (opName === "萤石") {
    if (rt.boundaBombUntil > rt.t) {
      rt.boundaBombUntil = 0;
      rt.microTechTriggers += 1;
      mult += skills.bounda_bomb_mult * (1 + skills.bounda_boom_bonus);
      actionLabel = "巅峰闹剧（4段射击 + 提前引爆自制炸弹 +30% 爆炸增伤）";
      microTechTag = "大招提前引爆黏附炸弹 (+30%)";
      reactionBreakdown = applyArtsInfliction(
        rt,
        panel,
        loadout,
        target,
        "Natural"
      );
    }
    if (
      (rt.inflictElem === "Cryst" || rt.inflictElem === "Natural") &&
      rt.inflictStacks >= 2
    ) {
      const extraBrk = applyArtsInfliction(
        rt,
        panel,
        loadout,
        target,
        rt.inflictElem
      );
      if (!reactionBreakdown) reactionBreakdown = extraBrk;
    }
  } else if (opName === "卡缪") {
    rt.camilleHuntReadyUntil = rt.t + skills.camille_hunt_dur;
    actionLabel = "猩红坠雨（+40技力 + 解锁0技力追猎连携）";
    reactionBreakdown = applyArtsInfliction(
      rt,
      panel,
      loadout,
      target,
      "Fire"
    );
  } else if (opName === "弭弗") {
    rt.mifuStage = 2;
    reactionBreakdown = applyPhysicalAnomaly(
      rt,
      panel,
      loadout,
      target,
      "stack",
      true
    );
  } else if (opName === "赛希") {
    const ampVal = Math.min(
      skills.xaihi_amp_cap,
      skills.xaihi_amp_base + panel.wisd * skills.xaihi_amp_per_wisd
    );
    rt.teamAmpBuffs = upsertTimedEffect(rt.teamAmpBuffs, {
      id: "amp:seraph_ult",
      label: "栈溢出寒/自增幅",
      element: "All",
      value: ampVal,
      expiresAt: rt.t + 12,
    });
    triggerChangxiSuitIfEquipped(rt, panel);
  } else if (opName === "梨诺") {
    const ampVal = Math.min(0.32, 0.12 + panel.will * skills.liino_amp_per_will);
    rt.liinoHighSongUntil = rt.t + skills.liino_high_song_dur;
    rt.teamAtkBuffs = upsertTimedEffect(rt.teamAtkBuffs, {
      id: "team:liino_atk",
      label: "高歌姿态攻刃",
      value: skills.liino_ult_atk_up,
      expiresAt: rt.t + 15,
    });
    rt.teamAmpBuffs = upsertTimedEffect(rt.teamAmpBuffs, {
      id: "amp:liino_ult",
      label: "高歌电/自增幅",
      element: "All",
      value: ampVal,
      expiresAt: rt.t + 15,
    });
    triggerChangxiSuitIfEquipped(rt, panel);
    reactionBreakdown = triggerForcedAnomaly(
      rt,
      panel,
      loadout,
      target,
      "conduct",
      10
    );
  } else if (opName === "安塔尔") {
    rt.teamAmpBuffs = upsertTimedEffect(rt.teamAmpBuffs, {
      id: "amp:antal_ult",
      label: "超频电/火增幅",
      element: "All",
      value: skills.antal_amp,
      expiresAt: rt.t + 12,
    });
    triggerChangxiSuitIfEquipped(rt, panel);
  } else if (opName === "祀") {
    const ampVal = skills.jsspsi_amp;
    rt.teamAmpBuffs = upsertTimedEffect(rt.teamAmpBuffs, {
      id: "amp:jsspsi_cryst",
      label: "墨龙寒冷增幅",
      element: "Cryst",
      value: ampVal,
      expiresAt: rt.t + 12,
    });
    rt.teamAmpBuffs = upsertTimedEffect(rt.teamAmpBuffs, {
      id: "amp:jsspsi_fire",
      label: "墨龙灼热增幅",
      element: "Fire",
      value: ampVal,
      expiresAt: rt.t + 12,
    });
    triggerChangxiSuitIfEquipped(rt, panel);
    const slot1Name = squad[0]?.operatorName;
    if (slot1Name && (rt.comboReadyAt[slot1Name] ?? 0) > rt.t) {
      rt.comboReadyAt[slot1Name] = Math.max(
        rt.t,
        rt.comboReadyAt[slot1Name] - 20
      );
      actionLabel = `谁都不许扫兴（+36%寒火增幅 + 刷新01号位${slot1Name}连携CD）`;
    } else if (slot1Name) {
      actionLabel = `谁都不许扫兴（+36%寒火增幅 / 01号位${slot1Name}连携已就绪）`;
    }
  } else if (opName === "别礼") {
    addUltEnergy(
      rt,
      "别礼",
      skills.lastrite_ult_refund_usp,
      panel,
      false,
      false,
      "refund"
    );
    actionLabel = "临终别礼（三段冰镰斩击 + 低温脆性1.5倍寒脆放大）";
    orbHint = "寒脆×1.5";
  } else if (opName === "庄方宜") {
    rt.zhuangUltUntil = rt.t + skills.zhuang_ult_dur;
    rt.zhuangFreeBattleReady = true;
    actionLabel = "万钧风雷（进入天理合真 + 解锁0技力免费3剑战技）";
    orbHint = `${rt.zhuangSwords}剑天理`;
  } else if (opName === "弧光") {
    applyArtsInfliction(rt, panel, loadout, target, "Pulse");
    if (rt.inflictElem === "Pulse") {
      rt.inflictElem = null;
      rt.inflictStacks = 0;
      rt.recentEvents.add("consume");
    }
    reactionBreakdown = triggerForcedAnomaly(
      rt,
      panel,
      loadout,
      target,
      "conduct",
      10
    );
    actionLabel = "轰雷掣电（冲刺挂电+引爆电弧强制导电）";
    orbHint = `导电Lv.${rt.conductLevel}`;
  } else if (opName === "艾维文娜") {
    rt.avywenStrongLance = true;
    rt.enemyResShreds = upsertTimedEffect(rt.enemyResShreds, {
      id: "res:avywen_pulse",
      label: "强雷枪减电抗",
      element: "Pulse",
      value: 20,
      expiresAt: rt.t + 8,
    });
  } else if (opName === "伊冯") {
    duration = 2.6;
    const hasFrz = rt.frozenUntil > rt.t;
    if (hasFrz) {
      rt.frozenUntil = 0;
      rt.recentEvents.add("consume");
    }
    mult =
      skills.yvonne_base_ult_mult +
      (hasFrz ? skills.yvonne_frozen_bonus_mult : 0);
    extraCritDmg = 0.4;
    actionLabel = hasFrz ? "冷冻射手（碎冰终结爆发）" : "冷冻射手";
    rt.recentEvents.add("lastcombo");
  } else if (opName === "黎风") {
    if (rt.lifengComboBuff) {
      mult += skills.lifeng_combo_bonus_mult;
    }
    reactionBreakdown = applyPhysicalAnomaly(
      rt,
      panel,
      loadout,
      target,
      "stack",
      true
    );
  } else if (opName === "骏卫") {
    rt.pograniOaths = 5;
    spGain += 20;
  } else if (opName === "洛茜") {
    extraCritDmg = skills.rossi_ult_crit_dmg;
    reactionBreakdown = applyArtsInfliction(
      rt,
      panel,
      loadout,
      target,
      "Fire"
    );
  } else if (opName === "秋栗") {
    spGain = skills.akekuri_ult_atb;
  } else if (opName === "米米诺") {
    const vul = Math.min(
      skills.mimino_vuln_cap,
      skills.mimino_vuln_base + panel.will * skills.mimino_vuln_per_will
    );
    rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
      id: "vuln:mimino_ult",
      label: "转管铳物脆",
      element: "Physical",
      value: vul,
      expiresAt: rt.t + 12,
    });
    triggerChangxiSuitIfEquipped(rt, panel);
    reactionBreakdown = applyPhysicalAnomaly(
      rt,
      panel,
      loadout,
      target,
      "stack",
      true
    );
  } else if (opName === "狼卫") {
    actionLabel = "狼之怒（强制施加燃烧）";
    orbHint = "强制燃烧";
    reactionBreakdown = triggerForcedAnomaly(
      rt,
      panel,
      loadout,
      target,
      "burning",
      5
    );
  }

  let primaryBreakdown: DamageMultiplierBreakdown | null = null;
  if (mult > 0) {
    primaryBreakdown = computeDamageBreakdown(rt, panel, loadout, target, {
      hitLabel: `${opName} ${actionLabel}`,
      element: hitElem,
      skillMult: mult,
      skillKind: "ult",
      extraCritDmg,
      consumeComboBuff: true,
    });
  }

  advanceTime(rt, duration);
  if (spGain > 0) addSp(rt, spGain, panel);
  addPoiseDamage(rt, skills.ult_poise, panel, squadHasSweetpie);

  return {
    actionLabel,
    triggerSource: "主动施放",
    microTechTag,
    orbHint,
    warning,
    spDeltaNote: spGain > 0 ? `+${spGain} 终结回技力` : `耗 ${ultCost} 能量`,
    primaryBreakdown,
    reactionBreakdown,
    creditedFollowUpDamage: 0,
  };
}

export function executeStepOnRuntime(
  rt: SimRuntime,
  spec: RotationStepSpec,
  phase: RotationPhase,
  squad: readonly OperatorCombatLoadout[],
  panels: Record<string, OperatorPanelStats>,
  target: EnemyTargetConfig,
  microTechs: CombatMicroTechConfig,
  enemyBreakAtb: number,
  stepIndex: number,
  prevCumulative: number,
  preferredMainControlOp?: string,
  roundKey = phase === "setup" || phase === "burst" ? "burst" : "charge-1",
  roundLabel = phase === "setup" || phase === "burst" ? "爆发轴" : "充能第 1 轮"
): SimulatedTimelineStep {
  const inChargeAxis = phase !== "setup" && phase !== "burst";
  const loadout =
    squad.find((s) => s.operatorName === spec.operatorName) ?? squad[0];
  const opName = loadout.operatorName;
  const op = COMBAT_CATALOG.operators[opName];
  const panel = panels[opName];
  const squadHasSweetpie = squad.some((s) => s.operatorName === "小刻");
  const primaryCarryElem =
    COMBAT_CATALOG.operators[resolvePrimaryCarryLoadout(squad).operatorName]
      ?.element;
  const isPrimaryCarryOp =
    opName === resolvePrimaryCarryLoadout(squad).operatorName;
  const timeStart = rt.t;
  const spBefore = rt.sp;
  rt.stepSpOverflow = 0;
  rt.stepCrossElemWiped = null;
  const diag: StepRuntimeDiagnostics = {};

  // Settle Tangtang natural 4s wave expiration if not early-detonated by plunging attack
  let preFollowUpOp: string | undefined;
  let preFollowUpDmg = 0;
  if (
    rt.tangNaturalWavePending &&
    rt.tangGraphicUntil > 0 &&
    rt.t >= rt.tangGraphicUntil &&
    spec.kind !== "plunging_attack"
  ) {
    rt.tangNaturalWavePending = false;
    rt.tangGraphicUntil = 0;
    const tangLoadout = squad.find((s) => s.operatorName === "汤汤");
    const tangPanel = panels["汤汤"];
    if (tangLoadout && tangPanel) {
      const tangSkills = compileOperatorSkillSpec(tangLoadout, tangPanel);
      const naturalWave = computeDamageBreakdown(
        rt,
        tangPanel,
        tangLoadout,
        target,
        {
          hitLabel: "汤汤 古老图形自然演化巨浪 (400%)",
          element: "Cryst",
          skillMult: tangSkills.tang_natural_wave_mult,
          skillKind: "ult",
        }
      );
      preFollowUpOp = "汤汤";
      preFollowUpDmg += naturalWave.expectedDamage;
    }
  }

  // Settle 祀 笔意 natural 20s expiration fixed true damage if already expired
  if (spec.kind !== "stance_cancel") {
    const expiredInk = settleExpiredJsspsiInk(rt, false);
    if (expiredInk > 0) {
      if (!preFollowUpOp || preFollowUpOp === "祀") {
        preFollowUpOp = "祀";
        preFollowUpDmg += expiredInk;
      } else {
        rt.jsspsiSettledTrueDamage += expiredInk;
      }
    }
  }

  if (!op || !panel || spec.kind === "wait_sp") {
    const waitDur = Math.max(0.4, spec.waitSeconds ?? 1.5);
    const hadInkBeforeWait = rt.jsspsiInkUntil > rt.t;
    advanceTime(rt, waitDur);
    rt.recentEvents.clear();
    const expiredDuringWait = settleExpiredJsspsiInk(rt, false);
    if (expiredDuringWait > 0) {
      if (!preFollowUpOp || preFollowUpOp === "祀") {
        preFollowUpOp = "祀";
        preFollowUpDmg += expiredDuringWait;
      } else {
        rt.jsspsiSettledTrueDamage += expiredDuringWait;
      }
    }
    const waitGain = Math.round(rt.sp - spBefore);
    const inkRemAfterWait =
      rt.jsspsiInkUntil > rt.t
        ? Math.max(0.4, Math.ceil((rt.jsspsiInkUntil - rt.t + 0.02) * 10) / 10)
        : undefined;
    return {
      index: stepIndex,
      specId: spec.id,
      timeStart,
      timeEnd: rt.t,
      axis: inChargeAxis ? "charge" : "burst",
      phase,
      roundKey,
      roundLabel,
      orbHint:
        hadInkBeforeWait && rt.jsspsiInkUntil === 0
          ? "笔意结算"
          : `+${waitGain}技力`,
      operatorName: opName,
      kind: "wait_sp",
      actionLabel:
        hadInkBeforeWait && rt.jsspsiInkUntil === 0
          ? `走位回技 + 笔意到期爆发 (${waitDur.toFixed(1)}s)`
          : `走位回技 (${waitDur.toFixed(1)}s)`,
      triggerSource: "实战走位回转",
      spBefore: Math.round(spBefore),
      spAfter: Math.round(rt.sp),
      spDeltaNote: `+${waitGain} 自然回转`,
      ...(inkRemAfterWait != null ? { inkRemainingSec: inkRemAfterWait } : {}),
      ultPctAfter: snapshotUltPct(rt, squad),
      enemyBadges: collectEnemyBadges(rt),
      directDamage: preFollowUpDmg,
      reactionDamage: 0,
      totalDamage: preFollowUpDmg,
      cumulativeDamage: prevCumulative + preFollowUpDmg,
      ...(preFollowUpOp && preFollowUpDmg > 0
        ? {
            creditedFollowUpOperator: preFollowUpOp,
            creditedFollowUpDamage: preFollowUpDmg,
          }
        : {}),
      primaryBreakdown: null,
      reactionBreakdown: null,
    };
  }

  // Clear transient combo events only on primary non-derived on-field actions
  const isDerivedSubBattle =
    spec.kind === "battle_skill" &&
    ((opName === "卡缪" &&
      rt.camilleHuntReadyUntil > rt.t &&
      microTechs.earlyBombAndDerivedTech) ||
      (opName === "祀" &&
        rt.jsspsiStage === "qimo" &&
        rt.jsspsiInkUntil > rt.t &&
        microTechs.jsspsiInkSoulDetonate));
  if (
    spec.kind === "attack_chain" ||
    (spec.kind === "battle_skill" && !isDerivedSubBattle)
  ) {
    rt.recentEvents.clear();
  }

  const skills = compileOperatorSkillSpec(loadout, panel);
  const ctx: StepExecContext = {
    rt,
    diag,
    spec,
    opName,
    op,
    loadout,
    panel,
    skills,
    squad,
    panels,
    target,
    microTechs,
    enemyBreakAtb,
    inChargeAxis,
    isPrimaryCarryOp,
    squadHasSweetpie,
    preferredMainControlOp,
  };

  let outcome: StepOutcome;
  if (spec.kind === "attack_chain") {
    outcome = execAttackChainStep(ctx);
  } else if (spec.kind === "battle_skill") {
    outcome = execBattleSkillStep(ctx);
  } else if (spec.kind === "combo_skill") {
    outcome = execComboSkillStep(ctx);
  } else if (spec.kind === "ultimate_skill") {
    outcome = execUltimateSkillStep(ctx);
  } else {
    outcome = execMicroOrStanceStep(ctx);
  }

  let creditedFollowUpOperator = outcome.creditedFollowUpOperator ?? preFollowUpOp;
  let creditedFollowUpDamage = outcome.creditedFollowUpDamage;
  if (preFollowUpDmg > 0) {
    if (
      !outcome.creditedFollowUpOperator ||
      outcome.creditedFollowUpOperator === preFollowUpOp
    ) {
      creditedFollowUpOperator = preFollowUpOp;
      creditedFollowUpDamage += preFollowUpDmg;
    } else if (preFollowUpOp === "祀") {
      rt.jsspsiSettledTrueDamage += preFollowUpDmg;
    } else {
      creditedFollowUpDamage += preFollowUpDmg;
    }
  }

  const directDamage =
    (outcome.primaryBreakdown?.expectedDamage ?? 0) + creditedFollowUpDamage;
  const reactionDamage = outcome.reactionBreakdown?.expectedDamage ?? 0;
  const totalDamage = directDamage + reactionDamage;
  const cumulativeDamage = prevCumulative + totalDamage;

  if (rt.stepSpOverflow >= 12) {
    diag.spOverflow = Math.round(rt.stepSpOverflow);
  }
  const wiped = rt.stepCrossElemWiped as SimRuntime["stepCrossElemWiped"];
  if (
    wiped &&
    wiped.prevStacks >= 2 &&
    primaryCarryElem &&
    wiped.prevElem === primaryCarryElem &&
    spec.kind !== "ultimate_skill"
  ) {
    diag.suboptimalReactionReason ??= `异色${ELEMENT_LABELS[wiped.newElem]}附着意外清空了已叠的 ${wiped.prevStacks} 层${ELEMENT_LABELS[wiped.prevElem]}附着`;
  }
  const hasDiag = Object.keys(diag).length > 0;
  const inkRemainingSec =
    rt.jsspsiInkUntil > rt.t
      ? Math.max(0.4, Math.ceil((rt.jsspsiInkUntil - rt.t + 0.02) * 10) / 10)
      : undefined;

  return {
    index: stepIndex,
    specId: spec.id,
    timeStart,
    timeEnd: rt.t,
    axis: inChargeAxis ? "charge" : "burst",
    phase,
    roundKey,
    roundLabel,
    ...(outcome.orbHint ? { orbHint: outcome.orbHint } : {}),
    operatorName: opName,
    ...(creditedFollowUpOperator && creditedFollowUpDamage > 0
      ? { creditedFollowUpOperator, creditedFollowUpDamage }
      : {}),
    kind: spec.kind,
    actionLabel: outcome.actionLabel,
    triggerSource: outcome.triggerSource,
    ...(outcome.microTechTag ? { microTechTag: outcome.microTechTag } : {}),
    spBefore: Math.round(spBefore),
    spAfter: Math.round(rt.sp),
    spDeltaNote: outcome.spDeltaNote,
    ...(inkRemainingSec != null ? { inkRemainingSec } : {}),
    ultPctAfter: snapshotUltPct(rt, squad),
    enemyBadges: collectEnemyBadges(rt),
    directDamage,
    reactionDamage,
    totalDamage,
    cumulativeDamage,
    ...(outcome.warning ? { warning: outcome.warning } : {}),
    ...(hasDiag ? { diag } : {}),
    primaryBreakdown: outcome.primaryBreakdown,
    reactionBreakdown: outcome.reactionBreakdown,
  };
}
