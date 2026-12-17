import {
  COMBAT_CATALOG,
  RESISTANCE_GRADES,
  type CombatElement,
  type EnemyTargetConfig,
  type RotationStepSpec,
  type StartMode,
} from "./catalog";
import type { CombatMicroTechConfig, CombatPlannerState } from "./loadout";
import { computeOperatorPanelStats, type OperatorPanelStats } from "./panel";
import { planAutoRotation } from "./rotation-planner";
import {
  initRuntime,
  settleExpiredJsspsiInk,
  type RotationAxis,
  type RotationPhase,
  type RuntimeChargeSourceLedger,
  type SimRuntime,
  type SimulatedTimelineStep,
} from "./runtime";
import { executeStepOnRuntime } from "./step-executor";

export interface OperatorDamageContribution {
  operatorName: string;
  element: CombatElement;
  panelAtk: number;
  ultChargeEff: number;
  artsIntensity: number;
  attackAndFinisherDmg: number;
  battleSkillDmg: number;
  comboSkillDmg: number;
  ultSkillDmg: number;
  reactionDmg: number;
  totalDamage: number;
  sharePct: number;
  personalDps: number;
  casts: {
    attack: number;
    battle: number;
    combo: number;
    ult: number;
    reactions: number;
  };
}

export interface ResistanceTierEval {
  grade: string;
  label: string;
  resValue: number;
  totalDamage: number;
  dps: number;
  relativeToDPct: number;
  shredGainPct: number;
}

export interface AxisSegmentSummary {
  axis: RotationAxis;
  stepCount: number;
  startTime: number;
  endTime: number;
  durationSeconds: number;
  totalDamage: number;
  dps: number;
  damageSharePct: number;
}

export interface RotationRoundSummary {
  roundKey: string;
  roundLabel: string;
  axis: RotationAxis;
  stepCount: number;
  startTime: number;
  endTime: number;
  durationSeconds: number;
  totalDamage: number;
  milestoneNote?: string;
}

export interface OperatorChargeBreakdown {
  operatorName: string;
  ultCost: number;
  ignoresTeamSpConvert: boolean;
  netSpSpent: number;
  spConvertBase: number;
  battleExtraBase: number;
  comboBase: number;
  refundBase: number;
  totalBase: number;
  requiredChargeEff: number;
  /** Required charge efficiency if 1 fewer 100-SP battle skill (-6.5 base energy) occurs */
  minusOneBattleThreshold: number | null;
  /** Required charge efficiency if 1 fewer 10-USP combo skill (-10 base energy) occurs */
  minusOneComboThreshold: number | null;
}

export interface SingleModeSimulationResult {
  mode: StartMode;
  durationSeconds: number;
  totalDamage: number;
  dps: number;
  directDamageTotal: number;
  reactionDamageTotal: number;
  enemyMaxHp: number;
  hpCutPct: number;
  estimatedTtkSeconds: number;
  spConsumedTotal: number;
  spRecoveredTotal: number;
  comboTriggerCount: number;
  reactionTriggerCount: number;
  microTechCount: number;
  chargeAxis: AxisSegmentSummary;
  burstAxis: AxisSegmentSummary;
  rounds: RotationRoundSummary[];
  /** Timestamp where first Charge Axis transitions into Burst Axis (0 for Hot Start) */
  burstTransitionTime: number | null;
  ultReadyTimeByOp: Record<string, number | null>;
  ultOverflowPctByOp: Record<string, number>;
  /** Unscaled base Ultimate Energy earned during Charge Axis per operator */
  baseUspInChargeByOp: Record<string, number>;
  /** Exact Charge Efficiency Threshold (1.0 = 100%, 1.15 = 115%) required to fill Ultimate in the active Charge Axis */
  requiredChargeEffByOp: Record<string, number>;
  /** Per-source base Ultimate Energy breakdown & tolerance thresholds per operator */
  chargeBreakdownByOp: Record<string, OperatorChargeBreakdown>;
  steps: SimulatedTimelineStep[];
  byOperator: OperatorDamageContribution[];
}

export interface FullCombatEvaluation {
  primary: SingleModeSimulationResult;
  alternate: SingleModeSimulationResult;
  coldResult: SingleModeSimulationResult;
  hotResult: SingleModeSimulationResult;
  /** Standard auto-planned rotation result under current squad, gear, and startMode */
  standardResult: SingleModeSimulationResult;
  /** Baseline DPS with all micro-techs disabled */
  noMicroTechDps: number;
  microTechGainPct: number;
  panelByOp: Record<string, OperatorPanelStats>;
  autoTimeline: RotationStepSpec[];
  resistanceMatrix: ResistanceTierEval[];
}

function buildAxisSummary(
  axis: RotationAxis,
  segSteps: SimulatedTimelineStep[],
  cumDmg: number
): AxisSegmentSummary {
  if (segSteps.length === 0) {
    return {
      axis,
      stepCount: 0,
      startTime: 0,
      endTime: 0,
      durationSeconds: 0,
      totalDamage: 0,
      dps: 0,
      damageSharePct: 0,
    };
  }
  const startTime = segSteps[0].timeStart;
  const endTime = segSteps[segSteps.length - 1].timeEnd;
  let dur = 0;
  let dmg = 0;
  for (const s of segSteps) {
    dur += Math.max(0, s.timeEnd - s.timeStart);
    dmg += s.totalDamage;
  }
  const effDur = Math.max(0.5, Math.round(dur * 100) / 100);
  return {
    axis,
    stepCount: segSteps.length,
    startTime,
    endTime,
    durationSeconds: effDur,
    totalDamage: dmg,
    dps: dmg / effDur,
    damageSharePct: cumDmg > 0 ? (dmg / cumDmg) * 100 : 0,
  };
}

function buildRoundSummaries(
  steps: readonly SimulatedTimelineStep[]
): RotationRoundSummary[] {
  const rounds: RotationRoundSummary[] = [];
  for (const st of steps) {
    const last = rounds[rounds.length - 1];
    if (last && last.roundKey === st.roundKey) {
      last.stepCount += 1;
      last.endTime = st.timeEnd;
      last.durationSeconds = Math.max(
        0.3,
        Math.round((st.timeEnd - last.startTime) * 100) / 100
      );
      last.totalDamage += st.totalDamage;
      if (st.orbHint) {
        last.milestoneNote = st.orbHint;
      }
    } else {
      rounds.push({
        roundKey: st.roundKey,
        roundLabel: st.roundLabel,
        axis: st.axis,
        stepCount: 1,
        startTime: st.timeStart,
        endTime: st.timeEnd,
        durationSeconds: Math.max(
          0.3,
          Math.round((st.timeEnd - st.timeStart) * 100) / 100
        ),
        totalDamage: st.totalDamage,
        ...(st.orbHint ? { milestoneNote: st.orbHint } : {}),
      });
    }
  }
  return rounds;
}

function creditStepDamageToContributions(
  simStep: SimulatedTimelineStep,
  contribMap: Map<string, OperatorDamageContribution>
): void {
  const followDmg = simStep.creditedFollowUpDamage ?? 0;
  const followOp = simStep.creditedFollowUpOperator;
  const selfDirect = Math.max(0, simStep.directDamage - followDmg);

  if (followOp && followDmg > 0) {
    const fc = contribMap.get(followOp);
    if (fc) {
      if (followOp === "别礼" || followOp === "祀") {
        fc.battleSkillDmg += followDmg;
      } else {
        fc.ultSkillDmg += followDmg;
      }
      fc.totalDamage += followDmg;
    }
  }

  const c = contribMap.get(simStep.operatorName);
  if (!c) return;

  if (
    simStep.kind === "attack_chain" ||
    simStep.kind === "plunging_attack" ||
    simStep.kind === "finisher"
  ) {
    c.attackAndFinisherDmg += selfDirect;
    c.casts.attack += 1;
  } else if (
    simStep.kind === "battle_skill" ||
    simStep.kind === "liino_toggle" ||
    simStep.kind === "stance_cancel"
  ) {
    c.battleSkillDmg += selfDirect;
    if (
      selfDirect > 0 ||
      (simStep.kind === "battle_skill" && simStep.operatorName === "别礼") ||
      (simStep.kind === "battle_skill" && simStep.operatorName === "赛希")
    ) {
      c.casts.battle += 1;
    }
  } else if (simStep.kind === "combo_skill") {
    c.comboSkillDmg += selfDirect;
    c.casts.combo += 1;
  } else if (
    simStep.kind === "ultimate_skill" ||
    simStep.kind === "ultimate_p2"
  ) {
    c.ultSkillDmg += selfDirect;
    c.casts.ult += 1;
  }

  const reactOwner =
    simStep.kind === "plunging_attack" && followOp === "汤汤"
      ? (contribMap.get("汤汤") ?? c)
      : simStep.kind === "attack_chain" && followOp === "别礼"
        ? (contribMap.get("别礼") ?? c)
        : c;
  if (simStep.reactionDamage > 0) {
    reactOwner.reactionDmg += simStep.reactionDamage;
    reactOwner.casts.reactions += 1;
    if (reactOwner !== c) {
      reactOwner.totalDamage += simStep.reactionDamage;
    } else {
      c.totalDamage += simStep.reactionDamage;
    }
  }
  c.totalDamage += selfDirect;
}

function ceilThreshold(cap: number, baseEarned: number): number {
  return Math.max(1.0, Math.ceil((cap / baseEarned - 1e-9) * 1000) / 1000);
}

function computeRequiredChargeThresholds(
  state: CombatPlannerState,
  rt: SimRuntime,
  mode: StartMode,
  baseUspAtTargetRound: Record<string, number> | null,
  sourcesAtTargetRound: Record<string, RuntimeChargeSourceLedger> | null
): {
  baseUspInChargeByOp: Record<string, number>;
  requiredChargeEffByOp: Record<string, number>;
  chargeBreakdownByOp: Record<string, OperatorChargeBreakdown>;
} {
  const baseUspSource = baseUspAtTargetRound ?? rt.baseUspInCharge;
  const ledgerSource = sourcesAtTargetRound ?? rt.baseUspSourcesInCharge;
  const baseUspInChargeByOp: Record<string, number> = {};
  const requiredChargeEffByOp: Record<string, number> = {};
  const chargeBreakdownByOp: Record<string, OperatorChargeBreakdown> = {};

  for (const slot of state.squad) {
    const nm = slot.operatorName;
    if (!nm) continue;
    const cap = rt.ultMax[nm] ?? 100;
    const ignoresSp = nm === "别礼";
    const baseEarned = Math.round((baseUspSource[nm] ?? 0) * 100) / 100;
    baseUspInChargeByOp[nm] = baseEarned;
    const req =
      mode === "hot" || baseEarned <= 0.5 ? 1.0 : ceilThreshold(cap, baseEarned);
    requiredChargeEffByOp[nm] = req;

    const rawLedger = ledgerSource[nm];
    const spConvertBase = Math.round((rawLedger?.spConvert ?? 0) * 10) / 10;
    const battleExtraBase = Math.round((rawLedger?.battleExtra ?? 0) * 10) / 10;
    const comboBase = Math.round((rawLedger?.combo ?? 0) * 10) / 10;
    const refundBase = Math.round((rawLedger?.refund ?? 0) * 10) / 10;

    const minusBattleBase = ignoresSp ? baseEarned : baseEarned - 6.5;
    const minusComboBase = baseEarned - 10;

    chargeBreakdownByOp[nm] = {
      operatorName: nm,
      ultCost: Math.round(cap * 10) / 10,
      ignoresTeamSpConvert: ignoresSp,
      netSpSpent: Math.round(rawLedger?.netSpSpent ?? 0),
      spConvertBase,
      battleExtraBase,
      comboBase,
      refundBase,
      totalBase: Math.round(baseEarned * 10) / 10,
      requiredChargeEff: req,
      minusOneBattleThreshold:
        mode === "cold" && !ignoresSp && minusBattleBase > 5
          ? ceilThreshold(cap, minusBattleBase)
          : null,
      minusOneComboThreshold:
        mode === "cold" && comboBase >= 10 && minusComboBase > 5
          ? ceilThreshold(cap, minusComboBase)
          : null,
    };
  }
  return { baseUspInChargeByOp, requiredChargeEffByOp, chargeBreakdownByOp };
}

export function simulateMode(
  state: CombatPlannerState,
  panels: Record<string, OperatorPanelStats>,
  timelineWithPhase: ReadonlyArray<{
    spec: RotationStepSpec;
    phase: RotationPhase;
    roundKey?: string;
    roundLabel?: string;
  }>,
  mode: StartMode,
  overrideTarget?: EnemyTargetConfig,
  overrideMicroTechs?: CombatMicroTechConfig
): SingleModeSimulationResult {
  const target = overrideTarget ?? state.target;
  const micro = overrideMicroTechs ?? state.microTechs;
  const enemy =
    COMBAT_CATALOG.enemies.find((e) => e.id === target.enemyId) ??
    COMBAT_CATALOG.enemies[0];
  const lvIdx = Math.max(0, Math.min(89, Math.round(target.level) - 1));
  const enemyMaxHp = enemy.hpByLevel[lvIdx] ?? 2_292_909;
  const rt = initRuntime({ ...state, target }, panels, mode);

  const steps: SimulatedTimelineStep[] = [];
  let cumDmg = 0;
  let directTotal = 0;
  let reactionTotal = 0;
  const targetRoundKey =
    mode === "cold" && state.chargeRounds > 0
      ? `charge-${state.chargeRounds}`
      : null;
  let baseUspAtTargetRound: Record<string, number> | null = null;
  let sourcesAtTargetRound: Record<string, RuntimeChargeSourceLedger> | null =
    null;
  let seenFirstBurstInTargetTrack = false;
  let firstBurstEndedInTargetTrack = false;

  const contribMap = new Map<string, OperatorDamageContribution>();
  for (const slot of state.squad) {
    const nm = slot.operatorName;
    const p = panels[nm];
    if (!nm || !p) continue;
    contribMap.set(nm, {
      operatorName: nm,
      element: p.element,
      panelAtk: Math.round(p.panelAtk),
      ultChargeEff: p.ultChargeEff,
      artsIntensity: p.artsIntensity,
      attackAndFinisherDmg: 0,
      battleSkillDmg: 0,
      comboSkillDmg: 0,
      ultSkillDmg: 0,
      reactionDmg: 0,
      totalDamage: 0,
      sharePct: 0,
      personalDps: 0,
      casts: { attack: 0, battle: 0, combo: 0, ult: 0, reactions: 0 },
    });
  }

  timelineWithPhase.forEach(({ spec, phase, roundKey, roundLabel }, idx) => {
    const effRoundKey =
      roundKey ?? (phase === "setup" || phase === "burst" ? "burst" : "charge-1");
    const effRoundLabel =
      roundLabel ??
      (phase === "setup" || phase === "burst" ? "爆发轴" : "充能第 1 轮");
    const simStep = executeStepOnRuntime(
      rt,
      spec,
      phase,
      state.squad,
      panels,
      target,
      micro,
      enemy.breakAtb || 100,
      idx,
      cumDmg,
      state.mainControlOp,
      effRoundKey,
      effRoundLabel
    );
    if (targetRoundKey && !firstBurstEndedInTargetTrack) {
      const cloneSources = (): Record<string, RuntimeChargeSourceLedger> => {
        const out: Record<string, RuntimeChargeSourceLedger> = {};
        for (const [k, v] of Object.entries(rt.baseUspSourcesInCharge)) {
          out[k] = { ...v };
        }
        return out;
      };
      if (effRoundKey === targetRoundKey) {
        baseUspAtTargetRound = { ...rt.baseUspInCharge };
        sourcesAtTargetRound = cloneSources();
      } else if (baseUspAtTargetRound !== null && effRoundKey === "burst") {
        seenFirstBurstInTargetTrack = true;
        baseUspAtTargetRound = { ...rt.baseUspInCharge };
        sourcesAtTargetRound = cloneSources();
      } else if (seenFirstBurstInTargetTrack && effRoundKey !== "burst") {
        firstBurstEndedInTargetTrack = true;
      }
    }
    cumDmg = simStep.cumulativeDamage;
    directTotal += simStep.directDamage;
    reactionTotal += simStep.reactionDamage;
    steps.push(simStep);

    creditStepDamageToContributions(simStep, contribMap);
  });

  const remainingInkTrueDmg =
    settleExpiredJsspsiInk(rt, true) + rt.jsspsiSettledTrueDamage;
  rt.jsspsiSettledTrueDamage = 0;
  if (remainingInkTrueDmg > 0 && steps.length > 0) {
    const jsspsiContrib = contribMap.get("祀");
    if (jsspsiContrib) {
      jsspsiContrib.battleSkillDmg += remainingInkTrueDmg;
      jsspsiContrib.totalDamage += remainingInkTrueDmg;
    }
    directTotal += remainingInkTrueDmg;
    cumDmg += remainingInkTrueDmg;
    const lastStep = steps[steps.length - 1];
    lastStep.directDamage += remainingInkTrueDmg;
    lastStep.totalDamage += remainingInkTrueDmg;
    lastStep.cumulativeDamage += remainingInkTrueDmg;
    if (
      !lastStep.creditedFollowUpOperator ||
      lastStep.creditedFollowUpOperator === "祀"
    ) {
      lastStep.creditedFollowUpOperator = "祀";
      lastStep.creditedFollowUpDamage =
        (lastStep.creditedFollowUpDamage ?? 0) + remainingInkTrueDmg;
    }
    if (!lastStep.actionLabel.includes("笔意")) {
      lastStep.actionLabel += " + 笔意13%真伤到期结算";
    }
  }

  const durationSeconds = Math.max(1, rt.t);
  const dps = cumDmg / durationSeconds;
  const byOperator = [...contribMap.values()].map((c) => ({
    ...c,
    sharePct: cumDmg > 0 ? (c.totalDamage / cumDmg) * 100 : 0,
    personalDps: c.totalDamage / durationSeconds,
  }));

  const chargeAxis = buildAxisSummary(
    "charge",
    steps.filter((s) => s.axis === "charge"),
    cumDmg
  );
  const burstAxis = buildAxisSummary(
    "burst",
    steps.filter((s) => s.axis === "burst"),
    cumDmg
  );
  const firstBurstStep = steps.find((s) => s.axis === "burst");
  const burstTransitionTime = firstBurstStep ? firstBurstStep.timeStart : null;
  const rounds = buildRoundSummaries(steps);
  const { baseUspInChargeByOp, requiredChargeEffByOp, chargeBreakdownByOp } =
    computeRequiredChargeThresholds(
      state,
      rt,
      mode,
      baseUspAtTargetRound,
      sourcesAtTargetRound
    );

  return {
    mode,
    durationSeconds,
    totalDamage: cumDmg,
    dps,
    directDamageTotal: directTotal,
    reactionDamageTotal: reactionTotal,
    enemyMaxHp,
    hpCutPct: enemyMaxHp > 0 ? (cumDmg / enemyMaxHp) * 100 : 0,
    estimatedTtkSeconds: dps > 0 ? enemyMaxHp / dps : Infinity,
    spConsumedTotal: Math.round(rt.spConsumed),
    spRecoveredTotal: Math.round(rt.spRecovered),
    comboTriggerCount: rt.comboTriggers,
    reactionTriggerCount: rt.reactionTriggers,
    microTechCount: rt.microTechTriggers,
    chargeAxis,
    burstAxis,
    rounds,
    burstTransitionTime,
    ultReadyTimeByOp: { ...rt.ultReadyAt },
    ultOverflowPctByOp: { ...rt.ultOverflowPct },
    baseUspInChargeByOp,
    requiredChargeEffByOp,
    chargeBreakdownByOp,
    steps,
    byOperator,
  };
}

const ALL_OFF_MICRO_TECHS: CombatMicroTechConfig = {
  liinoToggleCharge: false,
  juePrisonPullAndDetonate: false,
  tangPlungeDetonate: false,
  jsspsiInkSoulDetonate: false,
  sweetpieFieldPickup: false,
  earlyBombAndDerivedTech: false,
};

function roundLabelFromKey(roundKey: string, fallbackLabel?: string): string {
  if (fallbackLabel) return fallbackLabel;
  if (roundKey === "burst" || roundKey.startsWith("burst")) return "爆发轴";
  const m = /^charge-(\d+)$/.exec(roundKey);
  if (m) return `充能第 ${m[1]} 轮`;
  return "充能第 1 轮";
}

export function normalizeCustomTimelineMeta(
  specs: readonly RotationStepSpec[],
  mode: StartMode
): Array<{
  spec: RotationStepSpec;
  phase: RotationPhase;
  roundKey: string;
  roundLabel: string;
}> {
  const hasExplicitCharge = specs.some((s) =>
    Boolean(s.roundKey && s.roundKey.startsWith("charge"))
  );
  let curRoundKey =
    mode === "hot" && !hasExplicitCharge ? "burst" : "charge-1";
  let curRoundLabel = curRoundKey === "burst" ? "爆发轴" : "充能第 1 轮";
  let curPhase: RotationPhase = curRoundKey === "burst" ? "burst" : "charge";

  return specs.map((spec, idx) => {
    if (spec.roundKey) {
      curRoundKey = spec.roundKey;
      const isBurstKey =
        curRoundKey === "burst" || curRoundKey.startsWith("burst");
      curRoundLabel = roundLabelFromKey(curRoundKey, spec.roundLabel);
      curPhase = spec.phase ?? (isBurstKey ? "burst" : "charge");
    } else if (spec.phase) {
      curPhase = spec.phase;
      if (curPhase === "setup" || curPhase === "burst") {
        curRoundKey = "burst";
        curRoundLabel = spec.roundLabel ?? "爆发轴";
      } else if (curRoundKey === "burst") {
        curRoundKey = "charge-1";
        curRoundLabel = spec.roundLabel ?? "充能第 1 轮";
      }
    } else if (
      spec.kind === "ultimate_p2" ||
      (spec.kind === "ultimate_skill" &&
        !(spec.operatorName === "秋栗" && idx < 4))
    ) {
      curRoundKey = "burst";
      curRoundLabel = "爆发轴";
      curPhase = "burst";
    } else if (
      curRoundKey === "burst" &&
      spec.kind === "plunging_attack"
    ) {
      curPhase = "setup";
    }

    return {
      spec: {
        ...spec,
        phase: curPhase,
        roundKey: curRoundKey,
        roundLabel: curRoundLabel,
      },
      phase: curPhase,
      roundKey: curRoundKey,
      roundLabel: curRoundLabel,
    };
  });
}

export function evaluateCombatSquad(
  state: CombatPlannerState
): FullCombatEvaluation {
  const activeLoadouts = state.squad.filter((s) =>
    Boolean(s.operatorName && COMBAT_CATALOG.operators[s.operatorName])
  );
  const panelByOp: Record<string, OperatorPanelStats> = {};
  for (const slot of state.squad) {
    const st = computeOperatorPanelStats(slot, activeLoadouts);
    if (st) panelByOp[slot.operatorName] = st;
  }

  const autoCold = planAutoRotation(state, panelByOp, "cold");
  const autoHot = planAutoRotation(state, panelByOp, "hot");
  const activeAuto = state.startMode === "hot" ? autoHot : autoCold;
  const autoTimeline = activeAuto.map((x) => x.spec);

  const timelineForCold = state.customTimeline
    ? normalizeCustomTimelineMeta(state.customTimeline, "cold")
    : autoCold;
  const timelineForHot = state.customTimeline
    ? normalizeCustomTimelineMeta(state.customTimeline, "hot")
    : autoHot;

  const coldResult = simulateMode(state, panelByOp, timelineForCold, "cold");
  const hotResult = simulateMode(state, panelByOp, timelineForHot, "hot");
  const primary = state.startMode === "hot" ? hotResult : coldResult;
  const alternate = state.startMode === "hot" ? coldResult : hotResult;
  const standardResult = state.customTimeline
    ? simulateMode(state, panelByOp, activeAuto, state.startMode)
    : primary;

  const noMicroPlan = planAutoRotation(
    state,
    panelByOp,
    state.startMode,
    ALL_OFF_MICRO_TECHS
  );
  const noMicroSim = simulateMode(
    state,
    panelByOp,
    noMicroPlan,
    state.startMode,
    undefined,
    ALL_OFF_MICRO_TECHS
  );
  const noMicroTechDps = noMicroSim.dps;
  const microTechGainPct =
    noMicroTechDps > 0
      ? ((primary.dps - noMicroTechDps) / noMicroTechDps) * 100
      : 0;

  const activeTimeline =
    state.startMode === "hot" ? timelineForHot : timelineForCold;
  const d0Sim = simulateMode(
    state,
    panelByOp,
    activeTimeline,
    state.startMode,
    {
      ...state.target,
      res: { Physical: 0, Fire: 0, Pulse: 0, Cryst: 0, Natural: 0 },
    }
  );
  const d0Dps = Math.max(1, d0Sim.dps);

  const resistanceMatrix: ResistanceTierEval[] = RESISTANCE_GRADES.map((g) => {
    const uniformRes: EnemyTargetConfig = {
      ...state.target,
      res: {
        Physical: g.value,
        Fire: g.value,
        Pulse: g.value,
        Cryst: g.value,
        Natural: g.value,
      },
    };
    const sim = simulateMode(
      state,
      panelByOp,
      activeTimeline,
      state.startMode,
      uniformRes
    );
    const rawUnshredRatio = Math.max(0.1, 1 - Math.min(90, g.value) / 100);
    const actualRatio = sim.dps / d0Dps;
    const shredGainPct =
      rawUnshredRatio > 0
        ? Math.max(
            0,
            ((actualRatio - rawUnshredRatio) / rawUnshredRatio) * 100
          )
        : 0;
    return {
      grade: g.grade,
      label: g.label,
      resValue: g.value,
      totalDamage: sim.totalDamage,
      dps: sim.dps,
      relativeToDPct: actualRatio * 100,
      shredGainPct,
    };
  });

  return {
    primary,
    alternate,
    coldResult,
    hotResult,
    standardResult,
    noMicroTechDps,
    microTechGainPct,
    panelByOp,
    autoTimeline,
    resistanceMatrix,
  };
}
