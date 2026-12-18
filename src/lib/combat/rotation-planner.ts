import {
  COMBAT_CATALOG,
  type CombatElement,
  type RotationStepSpec,
  type StartMode,
  type TimelineActionKind,
} from "./catalog";
import {
  resolveMainControlOp,
  resolvePrimaryCarryLoadout,
  type CombatMicroTechConfig,
  type CombatPlannerState,
} from "./loadout";
import type { OperatorCombatLoadout, OperatorPanelStats } from "./panel";
import {
  activeEffects,
  checkComboTriggerReady,
  cloneSimRuntime,
  initRuntime,
  SP_NATURAL_REGEN_PER_SEC,
  type RotationPhase,
  type SimRuntime,
  type SimulatedTimelineStep,
} from "./runtime";
import { executeStepOnRuntime } from "./step-executor";

export type TeamReactionContract =
  | "cryst_stack"
  | "cryst_freeze"
  | "fire_molten"
  | "pulse_conduct"
  | "jue_wisd_corrupt"
  | "natural_burst"
  | "physical_break"
  | "general";

/**
 * 0 = 极限上限 (full micro-techs, filler heavies, tight 0.05s transitions)
 * 1 = 实战稳健 (no filler heavies, dodge timing buffer, no background toggle spam)
 * 2 = 省心规整 (1-milestone regular charge rounds, SP cushion, no charge-phase jump-plunge)
 * 3 = 轮椅防乱轴 (zero tight micro-cancels, full partner Ult alignment & generous SP/dodge cushion)
 */
export type PlannerSimplicityLevel = 0 | 1 | 2 | 3;

export function effectiveMicroForSimplicity(
  base: CombatMicroTechConfig,
  level: PlannerSimplicityLevel
): CombatMicroTechConfig {
  if (level <= 0) return base;
  if (level === 1) {
    return {
      ...base,
      liinoToggleCharge: false,
      sweetpieFieldPickup: false,
      jsspsiInkSoulDetonate: false,
    };
  }
  if (level === 2) {
    return {
      ...base,
      liinoToggleCharge: false,
      sweetpieFieldPickup: false,
      jsspsiInkSoulDetonate: false,
      earlyBombAndDerivedTech: false,
    };
  }
  return {
    ...base,
    liinoToggleCharge: false,
    sweetpieFieldPickup: false,
    jsspsiInkSoulDetonate: false,
    earlyBombAndDerivedTech: false,
    tangPlungeDetonate: false,
  };
}

export interface PlannedStepMeta {
  spec: RotationStepSpec;
  phase: RotationPhase;
  roundKey: string;
  roundLabel: string;
  simStep?: SimulatedTimelineStep;
}

export function detectTeamContract(
  squad: readonly OperatorCombatLoadout[],
  primaryCarryName: string,
  panels: Record<string, OperatorPanelStats>
): TeamReactionContract {
  const names = new Set(squad.map((s) => s.operatorName));
  if (primaryCarryName === "诀" && panels["诀"]?.activeStance !== "阵诀 意") {
    return "jue_wisd_corrupt";
  }
  if (primaryCarryName === "别礼" || (names.has("别礼") && !names.has("伊冯"))) {
    return "cryst_stack";
  }
  if (primaryCarryName === "伊冯" || names.has("伊冯")) {
    return "cryst_freeze";
  }
  if (primaryCarryName === "莱万汀" || names.has("莱万汀")) {
    return "fire_molten";
  }
  if (primaryCarryName === "庄方宜" || names.has("庄方宜")) {
    return "pulse_conduct";
  }
  if (primaryCarryName === "提弗洛斯") {
    return "natural_burst";
  }
  const primaryOp = COMBAT_CATALOG.operators[primaryCarryName];
  if (primaryOp?.element === "Physical") {
    return "physical_break";
  }
  return "general";
}

export function comboOrderPriority(
  opName: string,
  panels: Record<string, OperatorPanelStats>
): number {
  if (opName === "汤汤") return 102;
  if (opName === "诀" && panels["诀"]?.activeStance === "阵诀 意") return 100;
  if (opName === "小刻") return 94;
  if (opName === "弧光") return 93;
  if (opName === "陈千语" || opName === "明河") return 92;
  if (opName === "赛希") return 91;
  if (opName === "梨诺") return 90;
  if (opName === "管理员") return 89;
  if (opName === "米米诺") return 88;
  if (opName === "黎风") return 87;
  if (opName === "卡缪") return 86;
  if (opName === "骏卫") return 85;
  if (opName === "祀") return 84;
  if (opName === "提弗洛斯") return 82;
  if (opName === "诀") return 80;
  if (opName === "莱万汀") return 78;
  if (opName === "伊冯") return 76;
  if (opName === "艾维文娜") return 75;
  if (opName === "佩丽卡") return 74;
  if (opName === "庄方宜") return 65;
  if (opName === "别礼") return 62;
  if (opName === "大潘" || opName === "弭弗" || opName === "洛茜") return 60;
  return 70;
}

interface PlannerContext {
  state: CombatPlannerState;
  panels: Record<string, OperatorPanelStats>;
  micro: CombatMicroTechConfig;
  simplicityLevel: PlannerSimplicityLevel;
  rt: SimRuntime;
  enemyBreakAtb: number;
  activeSquad: OperatorCombatLoadout[];
  primaryCarry: OperatorCombatLoadout;
  configuredDriverName: string;
  contract: TeamReactionContract;
  dpsLoadouts: OperatorCombatLoadout[];
  supportLoadouts: OperatorCombatLoadout[];
  jsspsiBattleElem: Exclude<CombatElement, "Physical">;

  hasLiino: boolean;
  hasJue: boolean;
  isJueWill: boolean;
  hasJsspsi: boolean;
  hasSweetpie: boolean;
  hasCamille: boolean;
  hasBounda: boolean;
  hasTang: boolean;
  hasLastRite: boolean;
  hasLaevat: boolean;
  hasZhuang: boolean;
  hasPerlica: boolean;
  hasArclight: boolean;
  hasYvonne: boolean;

  planned: PlannedStepMeta[];
  stepSeq: number;
  burstCycleArmed: boolean;
  primaryUltFiredInBurst: boolean;
  jsspsiInkSetupInBurst: boolean;
  completedBursts: number;
  alignWaitSince: number | null;
  currentChargeRound: number;
  completedChargeRounds: number;
  roundMilestonePending: boolean;
  stepsInCurrentRound: number;
  roundStartTime: number;
  targetChargeRounds: number;
  singleCycleAuto: boolean;
  maxTimeLimit: number;
}

function getCurrentDriver(ctx: PlannerContext): string {
  const { rt } = ctx;
  if (ctx.hasLaevat && rt.laevatUltUntil > rt.t) return "莱万汀";
  if (ctx.hasZhuang && rt.zhuangUltUntil > rt.t) return "庄方宜";
  if (ctx.hasYvonne && (rt.yvonneUltUntil > rt.t || rt.yvonneInstantHeavy)) {
    return "伊冯";
  }
  return ctx.configuredDriverName;
}

function isUltReady(ctx: PlannerContext, opName: string): boolean {
  const { rt } = ctx;
  return (
    (rt.ultEnergy[opName] ?? 0) >= (rt.ultMax[opName] ?? 100) - 1e-6 &&
    (rt.ultCdReadyAt[opName] ?? 0) <= rt.t
  );
}

function pushAndExec(
  ctx: PlannerContext,
  operatorName: string,
  kind: TimelineActionKind,
  phase: RotationPhase,
  waitSeconds?: number
): void {
  const { rt } = ctx;
  const isBurstPhase = phase === "setup" || phase === "burst";
  const roundKey = isBurstPhase ? "burst" : `charge-${ctx.currentChargeRound}`;
  const roundLabel = isBurstPhase
    ? "爆发轴"
    : `充能第 ${ctx.currentChargeRound} 轮`;
  const spec: RotationStepSpec = {
    id: `auto-${++ctx.stepSeq}`,
    operatorName,
    kind,
    phase,
    roundKey,
    roundLabel,
    ...(waitSeconds != null ? { waitSeconds } : {}),
  };
  const prevSwords = rt.zhuangSwords;
  const prevMolten = rt.laevatMolten;
  const prevPrisonActive = rt.juePrisonUntil > rt.t;
  const prevCum =
    ctx.planned.length > 0
      ? (ctx.planned[ctx.planned.length - 1].simStep?.cumulativeDamage ?? 0)
      : 0;
  const simStep = executeStepOnRuntime(
    rt,
    spec,
    phase,
    ctx.activeSquad,
    ctx.panels,
    ctx.state.target,
    ctx.micro,
    ctx.enemyBreakAtb,
    ctx.planned.length,
    prevCum,
    ctx.configuredDriverName,
    roundKey,
    roundLabel
  );
  ctx.planned.push({ spec, phase, roundKey, roundLabel, simStep });

  if (!isBurstPhase) {
    ctx.stepsInCurrentRound += 1;
    if (ctx.contract === "cryst_stack") {
      if (operatorName === "别礼" && kind === "combo_skill") {
        ctx.roundMilestonePending = true;
      }
    } else if (ctx.contract === "fire_molten") {
      if (
        operatorName === "莱万汀" &&
        kind === "battle_skill" &&
        prevMolten >= 4 &&
        rt.laevatMolten === 0
      ) {
        ctx.roundMilestonePending = true;
      }
    } else if (ctx.contract === "pulse_conduct") {
      if (
        operatorName === "庄方宜" &&
        kind === "battle_skill" &&
        rt.zhuangSwords > prevSwords
      ) {
        const combosCooling =
          (!ctx.hasPerlica || (rt.comboReadyAt["佩丽卡"] ?? 0) > rt.t + 2) &&
          (rt.comboReadyAt["庄方宜"] ?? 0) > rt.t + 2;
        if (
          (ctx.currentChargeRound === 1 &&
            rt.zhuangSwords >= 4 &&
            combosCooling) ||
          rt.zhuangSwords >= 9
        ) {
          ctx.roundMilestonePending = true;
        }
      }
    } else if (ctx.contract === "cryst_freeze") {
      if (operatorName === "伊冯" && kind === "combo_skill") {
        ctx.roundMilestonePending = true;
      }
    } else if (ctx.contract === "jue_wisd_corrupt") {
      if (
        operatorName === "诀" &&
        kind === "battle_skill" &&
        ((prevPrisonActive && rt.juePrisonUntil === 0 && ctx.stepsInCurrentRound >= 4) ||
          (ctx.stepsInCurrentRound >= 7 && rt.t - ctx.roundStartTime >= 7.5))
      ) {
        ctx.roundMilestonePending = true;
      }
    } else if (
      ctx.stepsInCurrentRound >= 6 &&
      rt.t - ctx.roundStartTime >= 7.5 &&
      ((operatorName === "提弗洛斯" && kind === "battle_skill") ||
        (operatorName === "诀" && kind === "battle_skill") ||
        (operatorName === "小刻" && kind === "battle_skill") ||
        (operatorName === "骏卫" && kind === "combo_skill") ||
        (operatorName === "管理员" && kind === "battle_skill") ||
        ctx.stepsInCurrentRound >= 9)
    ) {
      ctx.roundMilestonePending = true;
    }
  }
}

function shouldHoldComboForMarginalGain(
  ctx: PlannerContext,
  opName: string
): boolean {
  const { rt } = ctx;
  if (
    opName === "洛茜" &&
    rt.rossiCombo2Until > rt.t + 1.8 &&
    rt.inflictStacks > 0 &&
    rt.inflictStacks < 4
  ) {
    const allyCanAddInflictCombo = ctx.activeSquad.some((s) => {
      const ally = s.operatorName;
      if (ally === "洛茜") return false;
      if (!checkComboTriggerReady(rt, ally, ctx.panels)) return false;
      return (
        ally === "狼卫" ||
        (ally === "诀" && ctx.isJueWill) ||
        ally === "萤石" ||
        ally === "安塔尔" ||
        ally === "赛希"
      );
    });
    if (allyCanAddInflictCombo) return true;
  }
  if (
    opName === "别礼" &&
    !ctx.burstCycleArmed &&
    rt.inflictElem === "Cryst" &&
    rt.inflictStacks === 3
  ) {
    if (rt.lastriteInfusionUntil > rt.t) return true;
    if (ctx.micro.tangPlungeDetonate && rt.tangGraphicUntil > rt.t) return true;
    if (rt.sp >= 85) {
      const canTangCast = ctx.hasTang;
      const canLastRiteInfuse = rt.lastriteInfusionUntil <= rt.t;
      const canJsspsiCast =
        ctx.hasJsspsi &&
        ctx.jsspsiBattleElem === "Cryst" &&
        rt.jsspsiInkUntil <= rt.t;
      const canOtherCrystCast = ctx.activeSquad.some(
        (s) =>
          !["别礼", "汤汤", "祀"].includes(s.operatorName) &&
          COMBAT_CATALOG.operators[s.operatorName]?.skills.battle.tags.includes(
            "crystinflict"
          )
      );
      if (
        canTangCast ||
        canLastRiteInfuse ||
        canJsspsiCast ||
        canOtherCrystCast
      ) {
        return true;
      }
    }
  }
  return false;
}

function tryScheduleMicroPriorityStep(
  ctx: PlannerContext,
  driver: string
): boolean {
  const { rt, micro } = ctx;

  // 0a. 汤汤 古老图形已展开 -> 穿插下落攻击提前引爆巨浪 + 水龙卷 + 1层寒冷附着
  const holdPlungeForJueCryoStack =
    ctx.burstCycleArmed &&
    ctx.contract === "cryst_stack" &&
    ctx.hasJue &&
    ctx.isJueWill &&
    rt.tangGraphicUntil > rt.t + 1.45 &&
    (isUltReady(ctx, "诀") ||
      Boolean(checkComboTriggerReady(rt, "诀", ctx.panels)));
  if (
    micro.tangPlungeDetonate &&
    rt.tangGraphicUntil > rt.t &&
    !holdPlungeForJueCryoStack &&
    (ctx.simplicityLevel < 2 || ctx.burstCycleArmed)
  ) {
    pushAndExec(
      ctx,
      driver,
      "plunging_attack",
      ctx.burstCycleArmed ? "burst" : "charge"
    );
    return true;
  }

  // 0b. 诀 破晦阵已触发满 2 次集束打击 -> 零耗能施放二段「破晦诀明」
  if (ctx.hasJue && micro.juePrisonPullAndDetonate && rt.jueP2Ready) {
    pushAndExec(ctx, "诀", "ultimate_p2", "burst");
    return true;
  }

  // 0c. 卡缪 终结技派生 0 技力「追猎」就绪 -> 立刻施放
  if (
    ctx.hasCamille &&
    micro.earlyBombAndDerivedTech &&
    rt.camilleHuntReadyUntil > rt.t
  ) {
    pushAndExec(
      ctx,
      "卡缪",
      "battle_skill",
      ctx.burstCycleArmed ? "burst" : "charge"
    );
    return true;
  }

  // 0d. 祀 河山共影后穿插 15 技力「起墨」拉出墨魂
  if (
    ctx.hasJsspsi &&
    micro.jsspsiInkSoulDetonate &&
    rt.jsspsiStage === "qimo" &&
    rt.jsspsiInkUntil > rt.t &&
    rt.sp >= 15
  ) {
    pushAndExec(
      ctx,
      "祀",
      "battle_skill",
      ctx.burstCycleArmed ? "setup" : "charge"
    );
    return true;
  }

  // 0e. 弭弗 清波三艺终式「开天」已解锁 -> 趁物理脆弱/失衡立即打完 0.5 格猛击终式
  if (
    ctx.activeSquad.some((s) => s.operatorName === "弭弗") &&
    rt.mifuStage === 3 &&
    rt.mifuStageUntil > rt.t &&
    rt.sp >= 50
  ) {
    pushAndExec(
      ctx,
      "弭弗",
      "battle_skill",
      ctx.burstCycleArmed ? "burst" : "charge"
    );
    return true;
  }

  // 0f. 洛茜 燎影时刻二段窗口即将结束 -> 保底衔接二段连携
  if (
    ctx.activeSquad.some((s) => s.operatorName === "洛茜") &&
    rt.rossiCombo2Until > rt.t &&
    rt.rossiCombo2Until - rt.t <= 1.6
  ) {
    pushAndExec(
      ctx,
      "洛茜",
      "combo_skill",
      ctx.burstCycleArmed ? "burst" : "charge"
    );
    return true;
  }

  // 0g. 噗切娜 立盾派生 0 技力头槌反击（不跨属性污染主C已叠附着时免费打出）
  if (
    ctx.activeSquad.some((s) => s.operatorName === "噗切娜") &&
    rt.purrcheCounterUntil > rt.t &&
    (!rt.inflictElem || rt.inflictElem === "Natural" || rt.inflictStacks < 2)
  ) {
    pushAndExec(
      ctx,
      "噗切娜",
      "battle_skill",
      ctx.burstCycleArmed ? "setup" : "charge"
    );
    return true;
  }

  return false;
}

function tryScheduleReadyComboStep(ctx: PlannerContext): boolean {
  const readyCombos = ctx.activeSquad
    .filter(
      (slot) =>
        checkComboTriggerReady(ctx.rt, slot.operatorName, ctx.panels) &&
        !shouldHoldComboForMarginalGain(ctx, slot.operatorName)
    )
    .sort(
      (a, b) =>
        comboOrderPriority(b.operatorName, ctx.panels) -
        comboOrderPriority(a.operatorName, ctx.panels)
    );
  if (readyCombos.length === 0) return false;
  const ph: RotationPhase = ctx.burstCycleArmed ? "setup" : "charge";
  pushAndExec(ctx, readyCombos[0].operatorName, "combo_skill", ph);
  return true;
}

/**
 * Evaluates transition from Charge Axis to Burst Axis or advances the Charge Round boundary.
 * Returns true if a wait step was scheduled (requiring a new outer loop iteration).
 */
function tryTransitionToBurstOrNextRound(
  ctx: PlannerContext,
  driver: string
): boolean {
  const { rt } = ctx;
  const carryReadyNow = isUltReady(ctx, ctx.primaryCarry.operatorName);
  const nextCompletedRounds =
    ctx.completedChargeRounds + (ctx.roundMilestonePending ? 1 : 0);
  const roundsSatisfiedNow =
    ctx.targetChargeRounds <= 0 || nextCompletedRounds >= ctx.targetChargeRounds;
  const zhuangSwordsSatisfiedNow =
    !(
      ctx.contract === "pulse_conduct" &&
      ctx.primaryCarry.operatorName === "庄方宜" &&
      (ctx.hasPerlica || ctx.hasArclight) &&
      ctx.targetChargeRounds === 0
    ) ||
    rt.zhuangSwords >= 9 ||
    rt.t >= 38;
  const crystRoundClean =
    ctx.contract !== "cryst_stack" ||
    ctx.roundMilestonePending ||
    rt.inflictElem !== "Cryst" ||
    rt.t >= 48;

  if (
    carryReadyNow &&
    roundsSatisfiedNow &&
    zhuangSwordsSatisfiedNow &&
    crystRoundClean &&
    !ctx.burstCycleArmed
  ) {
    const partnerMinPct =
      ctx.simplicityLevel >= 3
        ? 0.62
        : ctx.simplicityLevel >= 2
          ? 0.72
          : 0.78;
    const maxAlignWaitSec =
      ctx.simplicityLevel >= 3
        ? 6.2
        : ctx.simplicityLevel >= 2
          ? 4.8
          : 3.6;
    const crystBurstSetupWillTopOff =
      ctx.simplicityLevel < 2 &&
      ctx.contract === "cryst_stack" &&
      ctx.hasTang &&
      ctx.activeSquad.every((s) => {
        if (
          s.operatorName === ctx.primaryCarry.operatorName ||
          s.ultRule !== "align_burst"
        ) {
          return true;
        }
        const pct =
          (rt.ultEnergy[s.operatorName] ?? 0) /
          (rt.ultMax[s.operatorName] ?? 100);
        return pct >= 0.82;
      });
    const nearlyReadyPartner = crystBurstSetupWillTopOff
      ? undefined
      : ctx.activeSquad.find((s) => {
          if (s.operatorName === ctx.primaryCarry.operatorName) return false;
          if (s.ultRule !== "align_burst") return false;
          const pct =
            (rt.ultEnergy[s.operatorName] ?? 0) /
            (rt.ultMax[s.operatorName] ?? 100);
          return pct >= partnerMinPct && pct < 1.0;
        });
    if (nearlyReadyPartner && ctx.alignWaitSince == null) {
      ctx.alignWaitSince = rt.t;
    }
    const shouldWaitBriefly =
      nearlyReadyPartner &&
      ctx.alignWaitSince != null &&
      rt.t - ctx.alignWaitSince < maxAlignWaitSec;

    if (!shouldWaitBriefly) {
      const dodgePad =
        ctx.simplicityLevel === 0
          ? 0.05
          : ctx.simplicityLevel === 1
            ? 0.4
            : ctx.simplicityLevel === 2
              ? 0.65
              : 0.9;
      if (
        ctx.contract === "cryst_stack" &&
        ctx.hasTang &&
        !rt.inflictElem &&
        rt.t + 6 < ctx.maxTimeLimit
      ) {
        const spWait = Math.max(
          0,
          (100 - rt.sp) / SP_NATURAL_REGEN_PER_SEC
        );
        const rawTangRem =
          rt.tangVortex === 0
            ? Math.max(0, (rt.comboReadyAt["汤汤"] ?? 0) - rt.t - 1.05)
            : 0;
        const tangCdWait = rawTangRem <= 3.5 ? rawTangRem : 0;
        const preBurstWait = Math.max(spWait, tangCdWait);
        if (preBurstWait > 0.2) {
          pushAndExec(ctx, driver, "wait_sp", "ready", preBurstWait + dodgePad);
          return true;
        }
      }

      ctx.roundMilestonePending = false;
      if (
        ctx.planned.length > 0 &&
        ctx.planned[ctx.planned.length - 1].phase === "charge"
      ) {
        ctx.planned[ctx.planned.length - 1].phase = "ready";
      }
      ctx.burstCycleArmed = true;
      ctx.primaryUltFiredInBurst = false;
      ctx.jsspsiInkSetupInBurst = false;
    }
  }

  if (!ctx.burstCycleArmed && ctx.roundMilestonePending && !carryReadyNow) {
    const roundPad =
      ctx.simplicityLevel === 0
        ? 0.12
        : ctx.simplicityLevel === 1
          ? 0.42
          : ctx.simplicityLevel === 2
            ? 0.65
            : 0.9;
    if (ctx.contract === "cryst_stack") {
      const lastriteCdRem = ctx.hasLastRite
        ? Math.max(0, (rt.comboReadyAt["别礼"] ?? 0) - rt.t - 2.5)
        : 0;
      const tangCdRem = ctx.hasTang
        ? Math.max(0, (rt.comboReadyAt["汤汤"] ?? 0) - rt.t - 2.5)
        : 0;
      const baseRoundSp =
        ctx.hasJsspsi &&
        ctx.jsspsiBattleElem === "Cryst" &&
        rt.jsspsiInkUntil <= rt.t + 1.5
          ? 175
          : 100;
      const targetNextRoundSp = Math.min(
        245,
        baseRoundSp + ctx.simplicityLevel * 18
      );
      const spRem = Math.max(
        0,
        (targetNextRoundSp - rt.sp) / SP_NATURAL_REGEN_PER_SEC
      );
      const waitNextRound = Math.max(lastriteCdRem, tangCdRem, spRem);
      if (
        waitNextRound > 0.25 &&
        rt.t + waitNextRound < ctx.maxTimeLimit - 4
      ) {
        pushAndExec(ctx, driver, "wait_sp", "charge", waitNextRound + roundPad);
        return true;
      }
    }

    ctx.roundMilestonePending = false;
    ctx.completedChargeRounds += 1;
    ctx.currentChargeRound += 1;
    ctx.stepsInCurrentRound = 0;
    ctx.roundStartTime = rt.t;
  }

  return false;
}

function trySchedulePreBattleWeaveStep(
  ctx: PlannerContext,
  driver: string
): boolean {
  const { rt, micro } = ctx;
  const activePhase: RotationPhase = ctx.burstCycleArmed ? "setup" : "charge";

  // 2b. 小刻 顺路零帧拾取掉落武器/蜜饼点心
  if (
    ctx.hasSweetpie &&
    micro.sweetpieFieldPickup &&
    (rt.sweetpieFoodOnField > 0 ||
      (rt.sweetpieWeaponsOnField >= 2 && rt.sweetpieHotNature < 3) ||
      (rt.sweetpieWeaponsHeld === 0 && rt.sweetpieWeaponsOnField > 0))
  ) {
    pushAndExec(ctx, "小刻", "field_pickup", activePhase);
    return true;
  }

  // 2c. 诀 阵诀 智 囹圄已挂上 -> 施放战技提前引爆囹圄（破晦阵叠集束期间优先打完2重击以对齐重力场窗口）
  const inJueClusterWindow =
    rt.jueArrayUntil > rt.t && rt.jueClusterHits < 2;
  if (
    ctx.simplicityLevel < 3 &&
    ctx.hasJue &&
    !ctx.isJueWill &&
    micro.juePrisonPullAndDetonate &&
    !inJueClusterWindow &&
    rt.juePrisonUntil > rt.t + 0.02
  ) {
    if (rt.sp >= 100) {
      pushAndExec(ctx, "诀", "battle_skill", activePhase);
      return true;
    }
    const spWait = (100 - rt.sp) / SP_NATURAL_REGEN_PER_SEC;
    if (
      ctx.contract === "jue_wisd_corrupt" &&
      rt.sp >= 45 &&
      spWait + 0.08 <= rt.juePrisonUntil - rt.t
    ) {
      pushAndExec(ctx, driver, "wait_sp", activePhase, spWait + 0.04);
      return true;
    }
  }

  // 2c2. 智诀主C 异色垫标后若技力不足双连战技（腐蚀+引爆囹圄），先穿插1次主控重击攒技并触发佩丽卡闪链
  if (
    ctx.contract === "jue_wisd_corrupt" &&
    !ctx.burstCycleArmed &&
    rt.juePrisonUntil <= rt.t &&
    rt.inflictElem != null &&
    rt.inflictElem !== "Natural" &&
    (rt.sp < 145 ||
      (ctx.hasPerlica &&
        (rt.comboReadyAt["佩丽卡"] ?? 0) <= rt.t &&
        rt.conductUntil <= rt.t + 1.5 &&
        rt.sp < 165))
  ) {
    pushAndExec(ctx, driver, "attack_chain", activePhase);
    return true;
  }

  // 2d. Tactical Heavy-Strike Weaves
  if (ctx.hasYvonne && rt.yvonneUltUntil > rt.t) {
    const isFinalShot =
      rt.yvonneUltStage >= 3 || rt.yvonneUltUntil - rt.t <= 2.3;
    if (
      isFinalShot &&
      rt.frozenUntil <= rt.t &&
      (rt.inflictElem === "Cryst" || rt.inflictElem === "Natural") &&
      rt.inflictStacks >= 1 &&
      rt.sp >= 100
    ) {
      pushAndExec(ctx, "伊冯", "battle_skill", "burst");
      return true;
    }
    pushAndExec(ctx, "伊冯", "attack_chain", "burst");
    return true;
  }
  if (rt.lastriteInfusionUntil > rt.t) {
    pushAndExec(ctx, driver, "attack_chain", activePhase);
    return true;
  }
  if (
    ctx.hasYvonne &&
    (rt.yvonneInstantHeavy ||
      (rt.frozenUntil > rt.t && (rt.comboReadyAt["伊冯"] ?? 0) <= rt.t))
  ) {
    pushAndExec(ctx, driver, "attack_chain", activePhase);
    return true;
  }
  if (
    ctx.contract === "fire_molten" &&
    ctx.hasLaevat &&
    rt.inflictElem === "Fire" &&
    (rt.inflictStacks >= 2 ||
      (rt.laevatMolten === 3 && rt.inflictStacks >= 1)) &&
    rt.laevatMolten < 4
  ) {
    pushAndExec(ctx, driver, "attack_chain", activePhase);
    return true;
  }
  if (
    ctx.contract === "pulse_conduct" &&
    ctx.hasZhuang &&
    rt.conductUntil <= rt.t &&
    ((rt.inflictElem === "Pulse" &&
      rt.inflictStacks >= 1 &&
      (rt.comboReadyAt["庄方宜"] ?? 0) <= rt.t) ||
      (ctx.hasPerlica &&
        (rt.comboReadyAt["佩丽卡"] ?? 0) <= rt.t &&
        (rt.comboReadyAt["庄方宜"] ?? 0) > rt.t + 1.5))
  ) {
    pushAndExec(ctx, driver, "attack_chain", activePhase);
    return true;
  }
  if (
    ctx.contract === "pulse_conduct" &&
    ctx.hasZhuang &&
    ctx.hasPerlica &&
    !ctx.burstCycleArmed &&
    rt.zhuangSwords >= 6 &&
    rt.zhuangSwords < 9 &&
    rt.conductUntil > rt.t &&
    rt.conductLevel === 1 &&
    (rt.comboReadyAt["佩丽卡"] ?? 0) <= rt.t
  ) {
    pushAndExec(ctx, driver, "attack_chain", "charge");
    return true;
  }
  if (rt.xaihiCrystalCharges > 0) {
    pushAndExec(ctx, driver, "attack_chain", activePhase);
    return true;
  }
  if (
    ctx.contract === "physical_break" &&
    ctx.activeSquad.some((s) => s.operatorName === "黎风") &&
    (rt.comboReadyAt["黎风"] ?? 0) <= rt.t &&
    (rt.fractureUntil > rt.t ||
      activeEffects(rt.enemyVulnDebuffs, rt.t).some(
        (b) => b.element === "Physical" || b.element === "All"
      ))
  ) {
    pushAndExec(ctx, driver, "attack_chain", activePhase);
    return true;
  }

  // 2e. 梨诺 穿插开关战技精准补能
  if (
    ctx.hasLiino &&
    micro.liinoToggleCharge &&
    !ctx.burstCycleArmed &&
    rt.sp >= 25 &&
    rt.liinoToggleCdUntil <= rt.t &&
    rt.t > 4.0
  ) {
    const mainCap = rt.ultMax[ctx.primaryCarry.operatorName] ?? 100;
    const mainCur = rt.ultEnergy[ctx.primaryCarry.operatorName] ?? 0;
    const mainPanel = ctx.panels[ctx.primaryCarry.operatorName];
    const oneToggleGain = 1.625 * (mainPanel?.ultChargeEff ?? 1);
    if (
      mainCur < mainCap &&
      mainCap - mainCur <= oneToggleGain * 2.5 &&
      ctx.primaryCarry.operatorName !== "别礼"
    ) {
      pushAndExec(ctx, "梨诺", "liino_toggle", "ready");
      return true;
    }
  }

  return false;
}

function runBurstAxisStep(
  ctx: PlannerContext,
  driver: string
): "stepped" | "break" | "fallthrough" {
  const { rt, micro } = ctx;

  // 4a. Ensure 祀 笔意 is active before dumping Ultimates
  if (
    ctx.hasJsspsi &&
    !ctx.primaryUltFiredInBurst &&
    !ctx.jsspsiInkSetupInBurst &&
    rt.jsspsiInkUntil <= rt.t &&
    rt.sp >= 100 &&
    (ctx.contract !== "fire_molten" || ctx.jsspsiBattleElem === "Fire") &&
    (ctx.contract !== "cryst_stack" || ctx.jsspsiBattleElem === "Cryst")
  ) {
    ctx.jsspsiInkSetupInBurst = true;
    pushAndExec(ctx, "祀", "battle_skill", "setup");
    return "stepped";
  }

  // 4a2. 冰队爆发轴起手垫冰与尾能补齐
  const needBurstUltTopOff = (nm: string) =>
    !isUltReady(ctx, nm) && (rt.ultCdReadyAt[nm] ?? 0) <= rt.t;
  if (
    ctx.contract === "cryst_stack" &&
    !ctx.primaryUltFiredInBurst &&
    ctx.hasTang &&
    (!rt.inflictElem ||
      needBurstUltTopOff("汤汤") ||
      (ctx.hasJsspsi && needBurstUltTopOff("祀")))
  ) {
    let lastBurstTangBattleIdx = -1;
    for (let i = ctx.planned.length - 1; i >= 0; i--) {
      if (ctx.planned[i].roundKey !== "burst") break;
      if (
        ctx.planned[i].spec.operatorName === "汤汤" &&
        ctx.planned[i].spec.kind === "battle_skill"
      ) {
        lastBurstTangBattleIdx = i;
        break;
      }
    }
    if (lastBurstTangBattleIdx < 0) {
      const spWait = Math.max(
        0,
        (100 - rt.sp) / SP_NATURAL_REGEN_PER_SEC
      );
      const rawTangRem =
        rt.tangVortex === 0
          ? Math.max(0, (rt.comboReadyAt["汤汤"] ?? 0) - rt.t - 1.05)
          : 0;
      const tangComboWait = rawTangRem <= 3.5 ? rawTangRem : 0;
      const needWait = Math.max(spWait, tangComboWait);
      if (needWait > 0.15) {
        pushAndExec(ctx, driver, "wait_sp", "setup", needWait + 0.05);
        return "stepped";
      }
      pushAndExec(ctx, "汤汤", "battle_skill", "setup");
      return "stepped";
    }
  }

  // 4b. Fire Support / Buffer Ultimates in optimal multiplier & duration order
  if (
    ctx.contract === "cryst_stack" &&
    ctx.hasJsspsi &&
    ctx.supportLoadouts.some((s) => s.operatorName === "祀") &&
    isUltReady(ctx, "祀")
  ) {
    pushAndExec(ctx, "祀", "ultimate_skill", "setup");
    return "stepped";
  }
  if (
    ctx.contract === "cryst_stack" &&
    ctx.hasTang &&
    ctx.primaryCarry.operatorName !== "汤汤" &&
    isUltReady(ctx, "汤汤")
  ) {
    pushAndExec(ctx, "汤汤", "ultimate_skill", "setup");
    return "stepped";
  }

  const orderedSupports = [...ctx.supportLoadouts]
    .filter(
      (s) =>
        !(
          ctx.contract === "jue_wisd_corrupt" &&
          !ctx.primaryUltFiredInBurst &&
          s.operatorName === "洁尔佩塔"
        )
    )
    .sort((a, b) => {
      const prio = (nm: string) =>
        nm === "祀"
          ? 98
          : nm === "诀"
            ? 96
            : nm === "洁尔佩塔" || nm === "赛希" || nm === "梨诺"
              ? 90
              : 85;
      return prio(b.operatorName) - prio(a.operatorName);
    });
  const readySupportUlt = orderedSupports.find((s) =>
    isUltReady(ctx, s.operatorName)
  );
  if (readySupportUlt) {
    pushAndExec(ctx, readySupportUlt.operatorName, "ultimate_skill", "setup");
    return "stepped";
  }

  // 4c. 汤汤 sub_dps/support Ult setup before carry Ult
  if (
    ctx.hasTang &&
    ctx.primaryCarry.operatorName !== "汤汤" &&
    isUltReady(ctx, "汤汤")
  ) {
    pushAndExec(ctx, "汤汤", "ultimate_skill", "setup");
    return "stepped";
  }

  // 4d. Pre-burst Battle Skill setups
  if (
    ctx.contract === "jue_wisd_corrupt" &&
    !ctx.primaryUltFiredInBurst &&
    isUltReady(ctx, "诀")
  ) {
    const jueWearsDonghuo =
      ctx.panels["诀"]?.activeSuit?.id === "suit_fire_natr01";
    const donghuoReadyForBurst =
      !jueWearsDonghuo ||
      activeEffects(rt.selfDmgBuffs, rt.t).some(
        (b) => b.id === "诀:donghuo_nat" && b.expiresAt > rt.t + 6.2
      );
    const needBurstCorrupt =
      rt.corruptUntil <= rt.t + 6.5 || !donghuoReadyForBurst;
    if (needBurstCorrupt) {
      if (
        rt.inflictElem != null &&
        rt.inflictElem !== "Natural" &&
        rt.sp >= 100
      ) {
        pushAndExec(ctx, "诀", "battle_skill", "setup");
        return "stepped";
      }
      if (!rt.inflictElem && rt.sp >= 175) {
        const offStarter = ctx.activeSquad.find((s) => {
          if (s.operatorName === "诀" || s.operatorName === "梨诺") return false;
          if (s.operatorName === "祀") return rt.jsspsiInkUntil <= rt.t;
          if (s.operatorName === "汤汤") return true;
          const tags = COMBAT_CATALOG.operators[s.operatorName]?.skills.battle.tags ?? [];
          return (
            tags.includes("pulseinflict") ||
            tags.includes("crystinflict") ||
            tags.includes("fireinflict")
          );
        });
        const alreadyPrimedInBurst =
          offStarter &&
          ctx.planned.some(
            (p) =>
              p.roundKey === "burst" &&
              p.spec.operatorName === offStarter.operatorName &&
              p.spec.kind === "battle_skill"
          );
        if (offStarter && !alreadyPrimedInBurst) {
          pushAndExec(ctx, offStarter.operatorName, "battle_skill", "setup");
          return "stepped";
        }
      }
    }
  }
  if (
    ctx.primaryCarry.operatorName === "伊冯" &&
    isUltReady(ctx, "伊冯") &&
    !rt.inflictElem &&
    rt.frozenUntil <= rt.t &&
    rt.sp >= 180
  ) {
    const crystStarter = ctx.hasTang ? "汤汤" : "伊冯";
    pushAndExec(ctx, crystStarter, "battle_skill", "setup");
    return "stepped";
  }
  if (
    ctx.activeSquad.some((s) => s.operatorName === "明河") &&
    rt.mingheEnhancedUntil > rt.t &&
    rt.sp >= 100
  ) {
    pushAndExec(ctx, "明河", "battle_skill", "setup");
    return "stepped";
  }
  if (
    ctx.primaryCarry.operatorName === "别礼" &&
    isUltReady(ctx, "别礼") &&
    rt.inflictElem === "Cryst" &&
    rt.inflictStacks === 2 &&
    (rt.comboReadyAt["别礼"] ?? 0) <= rt.t &&
    rt.sp >= 100 &&
    ctx.hasTang
  ) {
    pushAndExec(ctx, "汤汤", "battle_skill", "setup");
    return "stepped";
  }
  if (ctx.hasSweetpie && rt.sweetpieHotNature >= 3 && rt.sp >= 100) {
    pushAndExec(ctx, "小刻", "battle_skill", "setup");
    return "stepped";
  }
  if (
    ctx.hasBounda &&
    micro.earlyBombAndDerivedTech &&
    rt.boundaBombUntil <= rt.t &&
    isUltReady(ctx, "萤石") &&
    rt.sp >= 100
  ) {
    pushAndExec(ctx, "萤石", "battle_skill", "setup");
    return "stepped";
  }
  if (
    ctx.activeSquad.some((s) => s.operatorName === "艾尔黛拉") &&
    rt.corruptUntil > rt.t &&
    rt.sp >= 100 &&
    !activeEffects(rt.enemyVulnDebuffs, rt.t).some((b) =>
      b.id.includes("ardelia")
    )
  ) {
    pushAndExec(ctx, "艾尔黛拉", "battle_skill", "setup");
    return "stepped";
  }

  // 4e. Fire Sub-DPS Ultimates then Primary Carry Ultimate
  const readyDpsUlt = [
    ...ctx.dpsLoadouts.filter(
      (s) => s.operatorName !== ctx.primaryCarry.operatorName
    ),
    ctx.primaryCarry,
  ].find((s) => isUltReady(ctx, s.operatorName));
  if (readyDpsUlt) {
    if (readyDpsUlt.operatorName === ctx.primaryCarry.operatorName) {
      ctx.primaryUltFiredInBurst = true;
    }
    pushAndExec(ctx, readyDpsUlt.operatorName, "ultimate_skill", "burst");
    return "stepped";
  }

  // 4f. Post-Ult Follow-Ups inside Burst Window
  if (
    ctx.hasZhuang &&
    rt.zhuangUltUntil > rt.t &&
    (rt.zhuangFreeBattleReady || rt.sp >= 100)
  ) {
    const zhuangBurstCasts = ctx.planned.filter(
      (p) =>
        p.phase === "burst" &&
        p.spec.operatorName === "庄方宜" &&
        p.spec.kind === "battle_skill"
    ).length;
    if (rt.zhuangFreeBattleReady || zhuangBurstCasts < 2) {
      pushAndExec(ctx, "庄方宜", "battle_skill", "burst");
      return "stepped";
    }
  }
  if (ctx.hasYvonne && rt.yvonneUltUntil > rt.t) {
    const isFinalShot =
      rt.yvonneUltStage >= 3 || rt.yvonneUltUntil - rt.t <= 2.3;
    if (
      isFinalShot &&
      rt.frozenUntil <= rt.t &&
      (rt.inflictElem === "Cryst" || rt.inflictElem === "Natural") &&
      rt.inflictStacks >= 1 &&
      rt.sp >= 100
    ) {
      pushAndExec(ctx, "伊冯", "battle_skill", "burst");
      return "stepped";
    }
    pushAndExec(ctx, "伊冯", "attack_chain", "burst");
    return "stepped";
  }
  if (ctx.hasLaevat && rt.laevatUltUntil > rt.t + 0.25) {
    const laevatBurstSteps = ctx.planned.filter(
      (p) => p.phase === "burst" && p.spec.operatorName === "莱万汀"
    ).length;
    if (laevatBurstSteps < 12) {
      const remUlt = rt.laevatUltUntil - rt.t;
      if (
        rt.sp >= 100 &&
        (rt.laevatMolten >= 4 || (remUlt <= 2.5 && rt.laevatMolten >= 2))
      ) {
        pushAndExec(ctx, "莱万汀", "battle_skill", "burst");
      } else {
        pushAndExec(ctx, "莱万汀", "attack_chain", "burst");
      }
      return "stepped";
    }
  }
  if (
    ctx.activeSquad.some((s) => s.operatorName === "明河") &&
    rt.mingheEnhancedUntil > rt.t &&
    rt.sp >= 100
  ) {
    pushAndExec(ctx, "明河", "battle_skill", "burst");
    return "stepped";
  }
  if (
    ctx.activeSquad.some((s) => s.operatorName === "弭弗") &&
    rt.mifuStage === 2 &&
    rt.mifuStageUntil > rt.t &&
    rt.sp >= 50 &&
    (rt.armorBreakStacks >= 3 || rt.mifuStageUntil - rt.t <= 3.0)
  ) {
    pushAndExec(ctx, "弭弗", "battle_skill", "burst");
    return "stepped";
  }
  if (
    ctx.primaryCarry.operatorName === "提弗洛斯" &&
    ctx.primaryUltFiredInBurst &&
    rt.typhoeaArrows >= 2 &&
    rt.sp >= 100
  ) {
    const typhoeaBurstCasts = ctx.planned.filter(
      (p) =>
        p.phase === "burst" &&
        p.spec.operatorName === "提弗洛斯" &&
        p.spec.kind === "battle_skill"
    ).length;
    if (typhoeaBurstCasts < 2) {
      pushAndExec(ctx, "提弗洛斯", "battle_skill", "burst");
      return "stepped";
    }
  }
  if (
    ctx.hasJue &&
    micro.juePrisonPullAndDetonate &&
    rt.jueArrayUntil > rt.t &&
    rt.jueClusterHits < 2
  ) {
    pushAndExec(ctx, driver, "attack_chain", "burst");
    return "stepped";
  }

  // 4g. Micro-Tech Burst Finale Cleanup
  if (
    ctx.hasJsspsi &&
    micro.jsspsiInkSoulDetonate &&
    rt.jsspsiSoulActive &&
    rt.jsspsiInkRecordedPool > 0
  ) {
    pushAndExec(ctx, "祀", "stance_cancel", "burst");
    return "stepped";
  }
  if (
    ctx.hasLiino &&
    micro.liinoToggleCharge &&
    rt.liinoHighSongUntil > rt.t + 2.5 &&
    rt.sp >= 25
  ) {
    pushAndExec(ctx, "梨诺", "liino_toggle", "burst");
    return "stepped";
  }

  ctx.burstCycleArmed = false;
  ctx.primaryUltFiredInBurst = false;
  ctx.jsspsiInkSetupInBurst = false;
  ctx.alignWaitSince = null;
  ctx.completedBursts += 1;
  return ctx.singleCycleAuto ? "break" : "fallthrough";
}

function scoreBattleByLookahead(
  ctx: PlannerContext,
  slot: OperatorCombatLoadout
): number | null {
  const { rt } = ctx;
  const nm = slot.operatorName;
  const simClone = cloneSimRuntime(rt);
  const preReadyCombos = new Set<string>();
  for (const s of ctx.activeSquad) {
    if (checkComboTriggerReady(rt, s.operatorName, ctx.panels)) {
      preReadyCombos.add(s.operatorName);
    }
  }
  const preActiveVulns = activeEffects(rt.enemyVulnDebuffs, rt.t).length;
  const preActiveAmps = activeEffects(rt.teamAmpBuffs, rt.t).length;
  const preActiveShreds = activeEffects(rt.enemyResShreds, rt.t).length;

  const trialStep = executeStepOnRuntime(
    simClone,
    { id: "lookahead", operatorName: nm, kind: "battle_skill" },
    "charge",
    ctx.activeSquad,
    ctx.panels,
    ctx.state.target,
    ctx.micro,
    ctx.enemyBreakAtb,
    ctx.planned.length,
    0,
    ctx.configuredDriverName,
    `charge-${ctx.currentChargeRound}`,
    `充能第 ${ctx.currentChargeRound} 轮`
  );

  // Never cross-element wipe a 2+ stack carrier element during charge unless triggering carry anomaly intentionally
  if (simClone.stepCrossElemWiped && simClone.stepCrossElemWiped.prevStacks >= 2) {
    return null;
  }

  let newlyUnlockedCombos = 0;
  for (const s of ctx.activeSquad) {
    if (
      !preReadyCombos.has(s.operatorName) &&
      checkComboTriggerReady(simClone, s.operatorName, ctx.panels)
    ) {
      newlyUnlockedCombos += 1;
    }
  }

  let value = 68;
  value += newlyUnlockedCombos * 15;

  if (
    simClone.inflictElem &&
    (!rt.inflictElem ||
      (simClone.inflictElem === rt.inflictElem &&
        simClone.inflictStacks > rt.inflictStacks))
  ) {
    value += 10;
  }
  if (simClone.armorBreakStacks > rt.armorBreakStacks) {
    value += 10;
  }
  if (
    (simClone.corruptUntil > simClone.t && rt.corruptUntil <= rt.t) ||
    (simClone.conductUntil > simClone.t && rt.conductUntil <= rt.t) ||
    (simClone.burningUntil > simClone.t && rt.burningUntil <= rt.t) ||
    (simClone.frozenUntil > simClone.t && rt.frozenUntil <= rt.t) ||
    (simClone.fractureUntil > simClone.t && rt.fractureUntil <= rt.t)
  ) {
    value += 13;
  }

  const postActiveVulns = activeEffects(
    simClone.enemyVulnDebuffs,
    simClone.t
  ).length;
  const postActiveAmps = activeEffects(simClone.teamAmpBuffs, simClone.t).length;
  const postActiveShreds = activeEffects(
    simClone.enemyResShreds,
    simClone.t
  ).length;
  if (
    postActiveVulns > preActiveVulns ||
    postActiveAmps > preActiveAmps ||
    postActiveShreds > preActiveShreds ||
    (simClone.jsspsiInkUntil > simClone.t && rt.jsspsiInkUntil <= rt.t) ||
    (simClone.miminoUnitUntil > simClone.t && rt.miminoUnitUntil <= rt.t) ||
    (simClone.boundaBombUntil > simClone.t && rt.boundaBombUntil <= rt.t) ||
    (simClone.xaihiCrystalCharges > 0 && rt.xaihiCrystalCharges === 0)
  ) {
    value += 11;
  }

  // SP refund efficiency (e.g. skills that refund 20~50 SP or cost 50 SP)
  const netSpUsed = Math.max(0, rt.sp - simClone.sp);
  if (netSpUsed < 95) {
    value += (100 - netSpUsed) * 0.14;
  }

  // Direct + reaction damage scaling
  const refAtk = Math.max(
    2500,
    ctx.panels[ctx.primaryCarry.operatorName]?.panelAtk ?? 5000
  );
  value += Math.min(14, trialStep.totalDamage / (refAtk * 2.2));

  if (nm === ctx.primaryCarry.operatorName) value += 4;
  else if (slot.role === "sub_dps") value += 2;

  return Math.min(93, Math.round(value * 10) / 10);
}
function scoreChargeBattleCandidate(
  ctx: PlannerContext,
  slot: OperatorCombatLoadout
): number | null {
  const { rt } = ctx;
  const nm = slot.operatorName;
  if (nm === "梨诺") return null;
  const mifuActiveStage =
    nm === "弭弗" && rt.mifuStage > 1 && rt.mifuStageUntil > rt.t
      ? rt.mifuStage
      : 1;
  const neededSp =
    nm === "弭弗" && mifuActiveStage > 1
      ? 50
      : nm === "米米诺" && rt.miminoUnitUntil > rt.t
        ? 50
        : 100;
  if (rt.sp < neededSp) return null;
  if (nm === "米米诺" && rt.miminoUnitUntil > rt.t) return null;

  const opMeta = COMBAT_CATALOG.operators[nm];
  if (!opMeta) return null;

  // Anti-pollution rules
  if (nm === "诀" && ctx.isJueWill) {
    if (ctx.contract !== "natural_burst" && ctx.contract !== "general") {
      return null;
    }
    const needNatureKickstart =
      ctx.contract === "natural_burst" && !rt.inflictElem;
    if (!needNatureKickstart && slot.battleRule === "conserve" && rt.sp < 260) {
      return null;
    }
  } else if (slot.battleRule === "conserve" && rt.sp < 240) {
    return null;
  }

  const curRoundKey = `charge-${ctx.currentChargeRound}`;
  if (nm === "祀" && rt.jsspsiInkUntil > rt.t) {
    return null;
  }
  if (
    nm === "祀" &&
    ((ctx.contract === "cryst_stack" && ctx.jsspsiBattleElem !== "Cryst") ||
      (ctx.contract === "fire_molten" &&
        ctx.jsspsiBattleElem !== "Fire" &&
        rt.inflictElem === "Fire"))
  ) {
    return null;
  }

  if (ctx.contract === "cryst_stack" && rt.inflictElem === "Cryst") {
    const appliesNonCryst =
      nm === "祀"
        ? ctx.jsspsiBattleElem !== "Cryst"
        : opMeta.skills.battle.tags.includes("fireinflict") ||
          opMeta.skills.battle.tags.includes("pulseinflict") ||
          opMeta.skills.battle.tags.includes("naturalinflict") ||
          nm === "诀";
    if (appliesNonCryst) return null;
  }

  if (
    ctx.contract === "cryst_freeze" &&
    rt.frozenUntil > rt.t &&
    (opMeta.skills.battle.tags.includes("noguard") ||
      opMeta.skills.battle.tags.includes("crush") ||
      opMeta.skills.battle.tags.includes("fracture"))
  ) {
    return null;
  }

  if (
    nm === "小刻" &&
    slot.battleRule === "max_stack" &&
    rt.sweetpieHotNature + rt.sweetpieWeaponsOnField < 3
  ) {
    return null;
  }
  if (
    nm === "莱万汀" &&
    slot.battleRule === "max_stack" &&
    rt.laevatMolten < 4 &&
    rt.sp < 255
  ) {
    return null;
  }
  if (
    nm === "狼卫" &&
    (ctx.contract === "fire_molten" ||
      slot.role === "support" ||
      slot.role === "battery") &&
    (rt.burningUntil > rt.t || rt.conductUntil > rt.t)
  ) {
    return null;
  }

  let score = -1;

  if (ctx.contract === "cryst_stack") {
    const hasTangVuln = activeEffects(rt.enemyVulnDebuffs, rt.t).some(
      (b) => b.id === "vuln:tangtang"
    );
    const lastriteBattleInRound = ctx.planned.filter(
      (p) =>
        p.roundKey === curRoundKey &&
        p.spec.operatorName === "别礼" &&
        p.spec.kind === "battle_skill"
    ).length;
    if (
      nm === "汤汤" &&
      rt.inflictElem === "Cryst" &&
      rt.inflictStacks === 3
    ) {
      score = 98;
    } else if (nm === "祀" && rt.jsspsiInkUntil <= rt.t) {
      score = 97;
    } else if (
      nm === "别礼" &&
      rt.lastriteInfusionUntil <= rt.t &&
      (lastriteBattleInRound === 0 ||
        (ctx.simplicityLevel < 2 &&
          rt.inflictElem === "Cryst" &&
          rt.inflictStacks === 2 &&
          rt.tangVortex === 0 &&
          rt.jsspsiInkUntil > rt.t + 1.5)) &&
      !(
        ctx.simplicityLevel >= 3 &&
        ctx.hasTang &&
        ctx.hasJsspsi &&
        ctx.jsspsiBattleElem === "Cryst" &&
        (rt.ultEnergy["别礼"] ?? 0) +
          55 * (ctx.panels["别礼"]?.ultChargeEff ?? 1) >=
          (rt.ultMax["别礼"] ?? 240)
      ) &&
      (!rt.inflictElem ||
        (rt.inflictElem === "Cryst" && rt.inflictStacks <= 2)) &&
      (rt.ultEnergy["别礼"] ?? 0) < (rt.ultMax["别礼"] ?? 240)
    ) {
      score = 95;
    } else if (
      nm === "汤汤" &&
      (rt.tangVortex >= 1 ||
        !rt.inflictElem ||
        (rt.inflictElem === "Cryst" && rt.inflictStacks < 4) ||
        !hasTangVuln)
    ) {
      score = 94;
    } else if (
      nm === "赛希" &&
      rt.xaihiCrystalCharges === 0 &&
      !activeEffects(rt.teamAmpBuffs, rt.t).some(
        (b) => b.id === "amp:seraph_spell"
      )
    ) {
      score = 88;
    } else if (
      ctx.simplicityLevel < 2 &&
      nm === "别礼" &&
      rt.lastriteInfusionUntil <= rt.t &&
      (!ctx.hasTang || rt.sp >= 190) &&
      ((rt.ultEnergy["别礼"] ?? 0) < (rt.ultMax["别礼"] ?? 240) ||
        (rt.inflictElem === "Cryst" && rt.inflictStacks < 4))
    ) {
      score = 84;
    }
  } else if (ctx.contract === "cryst_freeze") {
    if (
      nm === "伊冯" &&
      (rt.inflictElem === "Cryst" || rt.inflictElem === "Natural") &&
      rt.inflictStacks >= 2
    ) {
      score = 96;
    } else if (nm === "祀" && rt.jsspsiInkUntil <= rt.t + 2.5) {
      score = 92;
    } else if (
      nm === "赛希" &&
      rt.xaihiCrystalCharges === 0 &&
      !activeEffects(rt.teamAmpBuffs, rt.t).some(
        (b) => b.id === "amp:seraph_spell"
      )
    ) {
      score = 90;
    } else if (
      nm === "汤汤" &&
      (rt.tangVortex >= 1 ||
        !rt.inflictElem ||
        (rt.inflictElem === "Cryst" && rt.inflictStacks < 3))
    ) {
      score = 89;
    } else if (
      nm === "阿列什" &&
      rt.inflictElem === "Cryst" &&
      !ctx.hasYvonne
    ) {
      score = 84;
    } else if (
      nm === "伊冯" &&
      rt.inflictElem === "Cryst" &&
      rt.inflictStacks >= 1 &&
      rt.sp >= 180
    ) {
      score = 83;
    } else if (nm === "伊冯" && !rt.inflictElem && rt.sp >= 210) {
      score = 75;
    }
  } else if (ctx.contract === "fire_molten") {
    if (nm === "莱万汀" && rt.laevatMolten >= 4) score = 98;
    else if (
      nm === "小刻" &&
      rt.sweetpieHotNature + rt.sweetpieWeaponsOnField >= 3
    ) {
      score = 95;
    } else if (
      nm === "祀" &&
      ctx.jsspsiBattleElem === "Fire" &&
      rt.jsspsiInkUntil <= rt.t + 2.5
    ) {
      score = 93;
    } else if (
      nm === "卡缪" &&
      (!rt.inflictElem ||
        !activeEffects(rt.enemyVulnDebuffs, rt.t).some(
          (b) => b.id === "vuln:camille_fire"
        ))
    ) {
      score = 90;
    } else if (
      nm === "狼卫" &&
      rt.burningUntil <= rt.t &&
      rt.conductUntil <= rt.t &&
      (!rt.inflictElem ||
        (rt.inflictElem === "Fire" &&
          rt.inflictStacks < 2 &&
          rt.sp >= 190 &&
          slot.battleRule !== "conserve"))
    ) {
      score = !rt.inflictElem
        ? slot.battleRule === "conserve" && ctx.hasCamille
          ? 78
          : 89
        : 84;
    } else if (
      nm === "卡缪" &&
      rt.inflictElem === "Fire" &&
      rt.inflictStacks < 2
    ) {
      score = 86;
    } else if (
      nm === "艾尔黛拉" &&
      rt.corruptUntil > rt.t &&
      !activeEffects(rt.enemyVulnDebuffs, rt.t).some((b) =>
        b.id.includes("ardelia")
      )
    ) {
      score = 88;
    } else if (
      nm === "莱万汀" &&
      rt.laevatMolten === 3 &&
      !rt.inflictElem &&
      rt.sp >= 255
    ) {
      score = 85;
    }
  } else if (ctx.contract === "pulse_conduct") {
    const zhuangPot =
      ctx.activeSquad.find((s) => s.operatorName === "庄方宜")?.potential ?? 0;
    if (
      nm === "庄方宜" &&
      rt.conductUntil > rt.t &&
      (rt.zhuangSwords < 9 ||
        (rt.ultEnergy["庄方宜"] ?? 0) < (rt.ultMax["庄方宜"] ?? 240))
    ) {
      const waitPerlicaLv2 =
        ctx.hasPerlica &&
        rt.zhuangSwords >= 6 &&
        rt.zhuangSwords < 9 &&
        rt.conductLevel === 1 &&
        (rt.comboReadyAt["佩丽卡"] ?? 0) <= rt.t + 0.5;
      score = waitPerlicaLv2 ? -1 : 96;
    } else if (
      nm === "庄方宜" &&
      zhuangPot === 0 &&
      rt.zhuangSwords === 0 &&
      rt.conductUntil <= rt.t &&
      !rt.inflictElem
    ) {
      score = 94;
    } else if (
      nm === "庄方宜" &&
      rt.conductUntil <= rt.t &&
      rt.zhuangSwords >= 3 &&
      rt.zhuangSwords < 9
    ) {
      return null;
    } else if (
      nm === "弧光" &&
      rt.conductUntil > rt.t &&
      (!ctx.hasZhuang || (rt.zhuangSwords >= 9 && isUltReady(ctx, "庄方宜")))
    ) {
      score = 92;
    } else if (nm === "弧光" && ctx.hasZhuang && rt.conductUntil <= rt.t) {
      return null;
    } else if (nm === "明河" && rt.mingheEnhancedUntil > rt.t) {
      score = rt.inflictElem === "Pulse" ? 95 : 91;
    } else if (nm === "艾维文娜" && rt.avywenLances >= 3) {
      score = 89;
    } else if (
      (nm === "佩丽卡" || opMeta.skills.battle.tags.includes("pulseinflict")) &&
      rt.conductUntil <= rt.t &&
      (rt.inflictElem !== "Pulse" ||
        ((rt.comboReadyAt["庄方宜"] ?? 0) > rt.t + 3 && rt.sp >= 160))
    ) {
      score = 90;
    } else if (
      nm === "庄方宜" &&
      rt.zhuangSwords >= 9 &&
      !isUltReady(ctx, "庄方宜") &&
      rt.sp >= 160
    ) {
      score = 84;
    }
  } else if (ctx.contract === "jue_wisd_corrupt") {
    const jueWearsDonghuo =
      ctx.panels["诀"]?.activeSuit?.id === "suit_fire_natr01";
    const donghuoActive =
      !jueWearsDonghuo ||
      activeEffects(rt.selfDmgBuffs, rt.t).some(
        (b) => b.id === "诀:donghuo_nat" && b.expiresAt > rt.t + 1.8
      );
    const needCorruptRefresh =
      rt.corruptUntil <= rt.t + 3.5 || !donghuoActive;
    const hasOffElemStack =
      rt.inflictElem != null &&
      rt.inflictElem !== "Natural" &&
      rt.inflictStacks > 0;
    const isOffElemStarter =
      nm !== "诀" &&
      nm !== "梨诺" &&
      (nm === "祀" ||
        nm === "汤汤" ||
        opMeta.skills.battle.tags.includes("pulseinflict") ||
        opMeta.skills.battle.tags.includes("crystinflict") ||
        opMeta.skills.battle.tags.includes("fireinflict"));
    const squadHasOffElemStarter = ctx.activeSquad.some((s) => {
      const snm = s.operatorName;
      if (snm === "诀" || snm === "梨诺") return false;
      if (snm === "祀") return rt.jsspsiInkUntil <= rt.t;
      if (snm === "汤汤") return true;
      const stags = COMBAT_CATALOG.operators[snm]?.skills.battle.tags ?? [];
      return (
        stags.includes("pulseinflict") ||
        stags.includes("crystinflict") ||
        stags.includes("fireinflict")
      );
    });

    if (
      nm === "诀" &&
      rt.juePrisonUntil > rt.t &&
      ctx.micro.juePrisonPullAndDetonate
    ) {
      score = 99;
    } else if (nm === "诀" && hasOffElemStack) {
      score = 98;
    } else if (hasOffElemStack && isOffElemStarter) {
      return null;
    } else if (nm === "祀" && rt.jsspsiInkUntil <= rt.t) {
      score = 96;
    } else if (
      nm === "汤汤" &&
      rt.tangVortex >= 1 &&
      (needCorruptRefresh || rt.tangVortex >= 2 || rt.inflictElem === "Natural")
    ) {
      score = 95;
    } else if (
      isOffElemStarter &&
      needCorruptRefresh &&
      (!rt.inflictElem || rt.inflictElem === "Natural")
    ) {
      score = !rt.inflictElem ? 94 : 93;
    } else if (
      nm === "洁尔佩塔" &&
      ctx.panels["洁尔佩塔"]?.activeSuit?.id === "suit_usp01" &&
      !rt.disasterSuitUsed["洁尔佩塔"] &&
      !hasOffElemStack
    ) {
      score = 91;
    } else if (
      nm === "诀" &&
      (rt.comboReadyAt["诀"] ?? 0) <= rt.t + 1.5 &&
      (!needCorruptRefresh || !squadHasOffElemStarter || rt.sp >= 180)
    ) {
      score = 92;
    } else if (
      nm === "诀" &&
      (!needCorruptRefresh || !squadHasOffElemStarter || rt.sp >= 165)
    ) {
      score = 86;
    } else if (rt.sp >= 230 && nm !== "洁尔佩塔") {
      score = 76;
    } else {
      return null;
    }
  } else if (ctx.contract === "physical_break") {
    if (nm === "明河" && rt.mingheEnhancedUntil > rt.t) {
      score = rt.inflictElem === "Pulse" ? 96 : 93;
    } else if (nm === "弭弗" && mifuActiveStage === 3) {
      score = 99;
    } else if (nm === "弭弗" && mifuActiveStage === 2) {
      if (rt.armorBreakStacks >= 3) {
        score = 97;
      } else if (rt.mifuStageUntil - rt.t <= 2.8 && rt.armorBreakStacks >= 1) {
        score = 85;
      } else {
        return null;
      }
    } else if (nm === "米米诺" && rt.miminoUnitUntil <= rt.t) score = 91;
    else if (
      nm === "黎风" &&
      (rt.armorBreakStacks === 0 ||
        !activeEffects(rt.enemyVulnDebuffs, rt.t).some(
          (b) => b.id === "vuln:lifeng"
        ))
    ) {
      score = 92;
    } else if (
      nm === "骏卫" &&
      rt.armorBreakStacks >= 3 &&
      rt.fractureUntil <= rt.t + 2
    ) {
      score = 93;
    } else if (
      nm === "洛茜" &&
      rt.armorBreakStacks >= 1 &&
      rt.rossiClawMarkUntil <= rt.t + 3
    ) {
      score = 93;
    } else if (nm === "陈千语" && rt.armorBreakStacks < 3) {
      score = 86;
    } else if (nm === "明河" && rt.armorBreakStacks < 3) {
      score = 86;
    } else if (nm === "黎风" && rt.armorBreakStacks < 3) {
      score = 84;
    } else if (
      nm === "管理员" &&
      (rt.armorBreakStacks >= 3 || rt.mingheYinleiStacks >= 2) &&
      (!isUltReady(ctx, "管理员") || !rt.endminCrystal)
    ) {
      score = rt.mingheYinleiStacks >= 2 ? 95 : 88;
    } else if (nm === "骏卫" && rt.armorBreakStacks >= 2) {
      score = 82;
    } else if (nm === "洛茜") {
      score = 83;
    }
  }

  if (score < 0) {
    if (nm === "明河" && rt.mingheEnhancedUntil > rt.t) {
      score = rt.inflictElem === "Pulse" ? 95 : 91;
    } else if (nm === "弭弗" && mifuActiveStage === 3) {
      score = 99;
    } else if (nm === "弭弗" && mifuActiveStage === 2) {
      if (rt.armorBreakStacks >= 3) score = 97;
      else if (rt.mifuStageUntil - rt.t <= 2.8 && rt.armorBreakStacks >= 1) {
        score = 85;
      } else return null;
    } else if (
      nm === "洛茜" &&
      rt.armorBreakStacks >= 1 &&
      rt.rossiClawMarkUntil <= rt.t + 3
    ) {
      score = 92;
    } else if (
      nm === "小刻" &&
      rt.sweetpieHotNature + rt.sweetpieWeaponsOnField >= 3
    ) {
      score = 95;
    } else if (
      nm === "诀" &&
      !ctx.isJueWill &&
      (!rt.inflictElem || rt.juePrisonUntil > rt.t)
    ) {
      score = 91;
    } else if (
      nm === "洁尔佩塔" &&
      (!rt.inflictElem ||
        (ctx.contract === "natural_burst" &&
          rt.inflictElem === "Natural" &&
          rt.inflictStacks < 2))
    ) {
      score = 88;
    } else if (
      nm === "提弗洛斯" &&
      (rt.inflictElem === "Natural" || rt.typhoeaArrows > 0)
    ) {
      score = rt.inflictElem === "Natural" ? 90 : 81;
    } else if (
      nm === "萤石" &&
      rt.boundaBombUntil <= rt.t &&
      ctx.contract === "natural_burst"
    ) {
      score = 83;
    } else if (nm === "祀" && rt.jsspsiInkUntil <= rt.t + 2.5) {
      score = 86;
    } else if (
      nm === "安塔尔" &&
      !activeEffects(rt.enemyVulnDebuffs, rt.t).some(
        (b) => b.id === "vuln:antal_pulse"
      )
    ) {
      score = 84;
    } else if (
      nm === "诀" &&
      ctx.isJueWill &&
      ctx.contract === "natural_burst" &&
      !rt.inflictElem
    ) {
      score = 87;
    } else {
      return scoreBattleByLookahead(ctx, slot);
    }
  }

  return score;
}

function pickChargeBattleSkillOp(ctx: PlannerContext): string | null {
  const { rt } = ctx;
  const mifuReady50 =
    ctx.activeSquad.some((s) => s.operatorName === "弭弗") &&
    rt.mifuStage > 1 &&
    rt.mifuStageUntil > rt.t &&
    rt.sp >= 50;
  if (rt.sp < 100 && !mifuReady50) return null;

  let chosenBattleOp: string | null = null;
  let bestScore = -1;
  for (const slot of ctx.activeSquad) {
    const score = scoreChargeBattleCandidate(ctx, slot);
    if (score != null && score > bestScore) {
      bestScore = score;
      chosenBattleOp = slot.operatorName;
    }
  }

  if (
    chosenBattleOp &&
    (bestScore >= 72 || (bestScore >= 50 && rt.sp >= 210))
  ) {
    return chosenBattleOp;
  }
  return null;
}

function scheduleChargeOrWaitStep(
  ctx: PlannerContext,
  driver: string
): "stepped" | "break" {
  const { rt, micro } = ctx;

  // 5. ASAP Ultimates
  const asapUlt = ctx.activeSquad.find(
    (s) => s.ultRule === "asap" && isUltReady(ctx, s.operatorName)
  );
  if (asapUlt) {
    pushAndExec(ctx, asapUlt.operatorName, "ultimate_skill", "charge");
    return "stepped";
  }

  // 6a. 梨诺 开启演唱姿态 & 充能期富余技力穿插开关刷充能
  if (
    ctx.hasLiino &&
    rt.liinoSingingUntil <= rt.t &&
    rt.liinoHighSongUntil <= rt.t &&
    rt.sp >= 25
  ) {
    pushAndExec(ctx, "梨诺", "battle_skill", "charge");
    return "stepped";
  }
  if (
    ctx.hasLiino &&
    micro.liinoToggleCharge &&
    rt.liinoToggleCdUntil <= rt.t &&
    rt.sp >= 175 &&
    !ctx.hasLastRite
  ) {
    pushAndExec(ctx, "梨诺", "liino_toggle", "charge");
    return "stepped";
  }

  // 6b. Reaction-contract-driven Battle Skill selection
  const chosenBattleOp = pickChargeBattleSkillOp(ctx);
  if (chosenBattleOp) {
    pushAndExec(ctx, chosenBattleOp, "battle_skill", "charge");
    return "stepped";
  }

  // 6c. End-of-horizon cleanup for fixed time window mode
  if (
    ctx.hasJsspsi &&
    micro.jsspsiInkSoulDetonate &&
    rt.jsspsiSoulActive &&
    rt.jsspsiInkRecordedPool > 0 &&
    rt.t + 2.6 >= ctx.maxTimeLimit
  ) {
    pushAndExec(ctx, "祀", "stance_cancel", "burst");
    return "stepped";
  }

  if (
    ctx.contract === "cryst_stack" &&
    !ctx.burstCycleArmed &&
    ctx.hasLastRite &&
    ctx.hasTang &&
    rt.inflictElem === "Cryst" &&
    rt.inflictStacks === 3 &&
    (rt.comboReadyAt["别礼"] ?? 0) <= rt.t &&
    rt.lastriteInfusionUntil <= rt.t &&
    rt.sp >= 80 &&
    rt.sp < 100
  ) {
    pushAndExec(
      ctx,
      driver,
      "wait_sp",
      "charge",
      Math.max(0.4, (100 - rt.sp) / SP_NATURAL_REGEN_PER_SEC + 0.05)
    );
    return "stepped";
  }

  // 7. Active Heavy-Strike SP Weaving (build SP faster via main-control attack_chain instead of passive dead-waiting)
  const prevPlanned = ctx.planned[ctx.planned.length - 1];
  const prevWasHeavyOrWait =
    prevPlanned?.spec.kind === "attack_chain" ||
    prevPlanned?.spec.kind === "wait_sp";
  const heavySpCeiling =
    ctx.simplicityLevel === 0
      ? 85
      : ctx.simplicityLevel === 1
        ? 78
        : ctx.simplicityLevel === 2
          ? 65
          : 48;
  if (
    ctx.contract !== "cryst_stack" &&
    !prevWasHeavyOrWait &&
    rt.sp < heavySpCeiling
  ) {
    pushAndExec(ctx, driver, "attack_chain", "charge");
    return "stepped";
  }

  const waitPad =
    ctx.simplicityLevel === 0
      ? 0.08
      : ctx.simplicityLevel === 1
        ? 0.35
        : ctx.simplicityLevel === 2
          ? 0.55
          : 0.8;
  const spDeficitWait =
    rt.sp < 100 ? (100 - rt.sp) / SP_NATURAL_REGEN_PER_SEC + waitPad : 0;
  let cdWait = 0;
  if (rt.sp >= 100) {
    const upcomingCds: number[] = [];
    for (const s of ctx.activeSquad) {
      const rem = (rt.comboReadyAt[s.operatorName] ?? 0) - rt.t;
      if (rem > 0.15 && rem <= 9.5) upcomingCds.push(rem);
    }
    if (ctx.hasJsspsi && rt.jsspsiInkUntil > rt.t) {
      const inkRem = rt.jsspsiInkUntil - rt.t;
      if (inkRem <= 12) upcomingCds.push(inkRem);
    }
    cdWait =
      upcomingCds.length > 0 ? Math.min(...upcomingCds) + waitPad : 1.6;
  }
  const waitDur = Math.max(
    0.5,
    Math.min(12.0, Math.max(spDeficitWait, cdWait))
  );
  if (rt.t + 0.6 < ctx.maxTimeLimit) {
    pushAndExec(
      ctx,
      driver,
      "wait_sp",
      "charge",
      Math.min(waitDur, Math.max(0.5, ctx.maxTimeLimit - rt.t))
    );
    return "stepped";
  }

  return "break";
}

export function planAutoRotation(
  state: CombatPlannerState,
  panels: Record<string, OperatorPanelStats>,
  mode: StartMode,
  overrideMicroTechs?: CombatMicroTechConfig,
  simplicityLevel: PlannerSimplicityLevel = 0
): PlannedStepMeta[] {
  const baseMicro = overrideMicroTechs ?? state.microTechs;
  const micro = effectiveMicroForSimplicity(baseMicro, simplicityLevel);
  const rt = initRuntime(state, panels, mode);
  const enemy =
    COMBAT_CATALOG.enemies.find((e) => e.id === state.target.enemyId) ??
    COMBAT_CATALOG.enemies[0];
  const activeSquad = state.squad.filter(
    (s) => s.operatorName && COMBAT_CATALOG.operators[s.operatorName]
  );
  if (activeSquad.length === 0) return [];

  const primaryCarry = resolvePrimaryCarryLoadout(activeSquad);
  const configuredDriverName = resolveMainControlOp(
    activeSquad,
    state.mainControlOp
  );
  const contract = detectTeamContract(
    activeSquad,
    primaryCarry.operatorName,
    panels
  );
  const slot1Op = COMBAT_CATALOG.operators[activeSquad[0]?.operatorName];
  const hasJue = activeSquad.some((s) => s.operatorName === "诀");
  const singleCycleAuto = state.horizonSeconds <= 0;

  const ctx: PlannerContext = {
    state,
    panels,
    micro,
    simplicityLevel,
    rt,
    enemyBreakAtb: enemy.breakAtb || 100,
    activeSquad,
    primaryCarry,
    configuredDriverName,
    contract,
    dpsLoadouts: activeSquad.filter(
      (s) => s.role === "main_dps" || s.role === "sub_dps"
    ),
    supportLoadouts: activeSquad.filter(
      (s) => s.role === "support" || s.role === "battery"
    ),
    jsspsiBattleElem: slot1Op?.element === "Fire" ? "Fire" : "Cryst",

    hasLiino: activeSquad.some((s) => s.operatorName === "梨诺"),
    hasJue,
    isJueWill: hasJue && panels["诀"]?.activeStance === "阵诀 意",
    hasJsspsi: activeSquad.some((s) => s.operatorName === "祀"),
    hasSweetpie: activeSquad.some((s) => s.operatorName === "小刻"),
    hasCamille: activeSquad.some((s) => s.operatorName === "卡缪"),
    hasBounda: activeSquad.some((s) => s.operatorName === "萤石"),
    hasTang: activeSquad.some((s) => s.operatorName === "汤汤"),
    hasLastRite: activeSquad.some((s) => s.operatorName === "别礼"),
    hasLaevat: activeSquad.some((s) => s.operatorName === "莱万汀"),
    hasZhuang: activeSquad.some((s) => s.operatorName === "庄方宜"),
    hasPerlica: activeSquad.some((s) => s.operatorName === "佩丽卡"),
    hasArclight: activeSquad.some((s) => s.operatorName === "弧光"),
    hasYvonne: activeSquad.some((s) => s.operatorName === "伊冯"),

    planned: [],
    stepSeq: 0,
    burstCycleArmed: mode === "hot",
    primaryUltFiredInBurst: false,
    jsspsiInkSetupInBurst: false,
    completedBursts: 0,
    alignWaitSince: null,
    currentChargeRound: 1,
    completedChargeRounds: 0,
    roundMilestonePending: false,
    stepsInCurrentRound: 0,
    roundStartTime: 0,
    targetChargeRounds: mode === "hot" ? 0 : (state.chargeRounds ?? 0),
    singleCycleAuto,
    maxTimeLimit: singleCycleAuto ? 88 : state.horizonSeconds,
  };

  while (ctx.rt.t < ctx.maxTimeLimit && ctx.planned.length < 80) {
    if (ctx.singleCycleAuto && ctx.completedBursts >= 1 && !ctx.burstCycleArmed) {
      break;
    }
    const driver = getCurrentDriver(ctx);

    if (tryScheduleMicroPriorityStep(ctx, driver)) continue;
    if (tryScheduleReadyComboStep(ctx)) continue;
    if (tryTransitionToBurstOrNextRound(ctx, driver)) continue;
    if (trySchedulePreBattleWeaveStep(ctx, driver)) continue;

    if (ctx.burstCycleArmed) {
      const burstRes = runBurstAxisStep(ctx, driver);
      if (burstRes === "stepped") continue;
      if (burstRes === "break") break;
    }

    if (scheduleChargeOrWaitStep(ctx, driver) === "break") {
      break;
    }
  }

  return ctx.planned;
}
