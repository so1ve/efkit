import type { RotationStepSpec, StartMode } from "./catalog";
import {
  normalizeCustomTimelineMeta,
  simulateMode,
  type OperatorChargeBreakdown,
  type SingleModeSimulationResult,
} from "./evaluate";
import {
  resolvePrimaryCarryLoadout,
  type CombatPlannerState,
} from "./loadout";
import type { OperatorCombatLoadout, OperatorPanelStats } from "./panel";
import {
  auditRotation,
  type RotationAuditReport,
} from "./rotation-diagnostics";
import {
  planAutoRotation,
  type PlannerSimplicityLevel,
} from "./rotation-planner";

export const TOLERANCE_PRESET_OPTIONS = [
  {
    value: 0,
    label: "极限 0%",
    title: "不让渡输出上限，允许卡线充能、高频重击与极限微操",
  },
  {
    value: 5,
    label: "稳健 5%",
    title: "最多让渡 5% 秒伤：减少站桩凑数重击、留出闪避缓冲与半个战技充能余量",
  },
  {
    value: 10,
    label: "省心 10%",
    title: "最多让渡 10% 秒伤：优先同构复读充能轮、收敛繁琐微操、配装留少1战技容错",
  },
  {
    value: 15,
    label: "轮椅 15%",
    title: "最多让渡 15% 秒伤：零高难微操、高重复度好记循环与充足防乱轴能量垫",
  },
] as const;

export interface RotationErgonomicsReport {
  /** Selected profile tag */
  profileTag: "极限上限" | "实战稳健" | "省心规整" | "轮椅高容错" | "自定义";
  /** Retained DPS % relative to 0% theoretical ceiling (100.0 = ceiling) */
  dpsRetainedPct: number;
  /** DPS concession % relative to 0% theoretical ceiling (0.0 = ceiling) */
  dpsLossPct: number;
  /** Non-wait button press steps */
  actionStepCount: number;
  /** Total stationary full attack chains (`attack_chain`) */
  heavyChainCount: number;
  /** Charge-axis stationary attack chains */
  chargeHeavyCount: number;
  /** Tight micro-operation steps (`下落 / 开关 / 收笔 / 拾取`) */
  microStepCount: number;
  /** Pairwise sequence similarity (0..100%) across Charge Rounds (100% = identical repeatable rounds) */
  roundRegularityPct: number;
  /** Total explicit movement / SP breathing time (`wait_sp` seconds) */
  dodgeBufferSec: number;
  /** Minimum `(panelChargeEff - exactReqEff) * 100` across Ult-casting squad operators */
  minChargeSurplusPct: number;
  /** Whether all Ult-casting squad operators meet the fault-tolerant charge threshold */
  meetsTolerantCharge: boolean;
}

export interface TolerantRotationResolution {
  timeline: RotationStepSpec[];
  result: SingleModeSimulationResult;
  audit: RotationAuditReport;
  ergonomics: RotationErgonomicsReport;
  ceilingTimeline: RotationStepSpec[];
  ceilingResult: SingleModeSimulationResult;
  ceilingAudit: RotationAuditReport;
  ceilingErgonomics: RotationErgonomicsReport;
}

/**
 * Computes the anti-desync required charge efficiency under `tolerancePct`:
 * - At 0% (or Hot Start): equals `exactReqEff`.
 * - At 10% for SP-converting operators: reserves `-6.5` base energy (`少放 1 次战技仍可满能`).
 * - Scales smoothly across `0%..25%` based on actual `totalBase` vs `ultCost`,
 *   never demanding extra charge gear when an operator already has natural base-energy overflow.
 */
export function computeTolerantChargeThreshold(
  brk: OperatorChargeBreakdown | undefined,
  exactReqEff: number,
  tolerancePct: number,
  startMode: StartMode
): number {
  if (startMode === "hot" || tolerancePct <= 0 || !brk || brk.totalBase <= 1) {
    return exactReqEff;
  }
  const perTenPctLoss = brk.ignoresTeamSpConvert ? 12.0 : 6.5;
  const lostBase = (tolerancePct / 10) * perTenPctLoss;
  const bufferedBase = Math.max(brk.ultCost * 0.45, brk.totalBase - lostBase);
  const bufferedEff = Math.max(
    1.0,
    Math.ceil((brk.ultCost / bufferedBase - 1e-9) * 1000) / 1000
  );
  return Math.max(exactReqEff, bufferedEff);
}

function lcsLength(a: readonly string[], b: readonly string[]): number {
  const m = a.length;
  const n = b.length;
  if (m === 0 || n === 0) return 0;
  const dp = new Array<number>(n + 1).fill(0);
  for (let i = 1; i <= m; i++) {
    let prevDiag = 0;
    for (let j = 1; j <= n; j++) {
      const temp = dp[j];
      if (a[i - 1] === b[j - 1]) {
        dp[j] = prevDiag + 1;
      } else if (dp[j - 1] > dp[j]) {
        dp[j] = dp[j - 1];
      }
      prevDiag = temp;
    }
  }
  return dp[n];
}

export function computeChargeRoundRegularityPct(
  sim: SingleModeSimulationResult
): number {
  const roundTokens = new Map<string, string[]>();
  const roundOrder: string[] = [];
  for (const st of sim.steps) {
    if (st.axis !== "charge" || st.kind === "wait_sp") continue;
    let list = roundTokens.get(st.roundKey);
    if (!list) {
      list = [];
      roundTokens.set(st.roundKey, list);
      roundOrder.push(st.roundKey);
    }
    list.push(`${st.operatorName}:${st.kind}`);
  }
  if (roundOrder.length <= 1) return 100;

  let simSum = 0;
  let pairs = 0;
  for (let i = 0; i < roundOrder.length - 1; i++) {
    const seqA = roundTokens.get(roundOrder[i]) ?? [];
    const seqB = roundTokens.get(roundOrder[i + 1]) ?? [];
    const denom = seqA.length + seqB.length;
    const score = denom === 0 ? 1 : (2 * lcsLength(seqA, seqB)) / denom;
    simSum += score * 100;
    pairs += 1;
  }
  return pairs > 0 ? Math.round(simSum / pairs) : 100;
}

export function computeRotationErgonomics(
  sim: SingleModeSimulationResult,
  squad: readonly OperatorCombatLoadout[],
  panels: Record<string, OperatorPanelStats>,
  startMode: StartMode,
  tolerancePct: number,
  ceilingDps: number,
  profileTag: RotationErgonomicsReport["profileTag"]
): RotationErgonomicsReport {
  let actionStepCount = 0;
  let heavyChainCount = 0;
  let chargeHeavyCount = 0;
  let microStepCount = 0;
  let dodgeBufferSec = 0;

  for (const st of sim.steps) {
    if (st.kind === "wait_sp") {
      dodgeBufferSec += Math.max(0, st.timeEnd - st.timeStart);
      continue;
    }
    actionStepCount += 1;
    if (st.kind === "attack_chain") {
      heavyChainCount += 1;
      if (st.axis === "charge") chargeHeavyCount += 1;
    } else if (
      st.kind === "plunging_attack" ||
      st.kind === "liino_toggle" ||
      st.kind === "stance_cancel" ||
      st.kind === "field_pickup"
    ) {
      microStepCount += 1;
    }
  }

  const primaryCarryName = resolvePrimaryCarryLoadout(squad).operatorName;
  let minChargeSurplusPct = startMode === "hot" ? 100 : Number.POSITIVE_INFINITY;
  let meetsTolerantCharge = true;

  if (startMode === "cold") {
    for (const slot of squad) {
      const nm = slot.operatorName;
      const p = panels[nm];
      if (!p) continue;
      const contrib = sim.byOperator.find((c) => c.operatorName === nm);
      const castsUlt = (contrib?.casts.ult ?? 0) > 0 || nm === primaryCarryName;
      if (!castsUlt) continue;
      const exactReq = sim.requiredChargeEffByOp[nm] ?? 1.0;
      const brk = sim.chargeBreakdownByOp[nm];
      const tolReq = computeTolerantChargeThreshold(
        brk,
        exactReq,
        tolerancePct,
        startMode
      );
      const surplusPct =
        brk && brk.ultCost > 0 && brk.totalBase > 0
          ? ((brk.totalBase * p.ultChargeEff) / brk.ultCost - 1) * 100
          : (p.ultChargeEff - exactReq) * 100;
      if (surplusPct < minChargeSurplusPct) {
        minChargeSurplusPct = surplusPct;
      }
      if (p.ultChargeEff + 1e-6 < tolReq) {
        meetsTolerantCharge = false;
      }
    }
  }

  if (!Number.isFinite(minChargeSurplusPct)) {
    minChargeSurplusPct = 0;
  }

  const refCeiling = Math.max(1, ceilingDps, sim.dps);
  const dpsRetainedPct = Math.min(100, (sim.dps / refCeiling) * 100);
  const dpsLossPct = Math.max(0, 100 - dpsRetainedPct);

  return {
    profileTag,
    dpsRetainedPct: Math.round(dpsRetainedPct * 10) / 10,
    dpsLossPct: Math.round(dpsLossPct * 10) / 10,
    actionStepCount,
    heavyChainCount,
    chargeHeavyCount,
    microStepCount,
    roundRegularityPct: computeChargeRoundRegularityPct(sim),
    dodgeBufferSec: Math.round(dodgeBufferSec * 10) / 10,
    minChargeSurplusPct: Math.round(minChargeSurplusPct * 10) / 10,
    meetsTolerantCharge,
  };
}

function coalesceAdjacentRoundWaits(
  steps: readonly RotationStepSpec[]
): RotationStepSpec[] {
  const out: RotationStepSpec[] = [];
  for (const st of steps) {
    const prev = out[out.length - 1];
    if (
      prev &&
      prev.kind === "wait_sp" &&
      st.kind === "wait_sp" &&
      prev.roundKey === st.roundKey
    ) {
      prev.waitSeconds =
        Math.round(
          ((prev.waitSeconds ?? 1.5) + (st.waitSeconds ?? 1.5)) * 10
        ) / 10;
      if (st.phase === "ready") {
        prev.phase = "ready";
      }
      continue;
    }
    out.push({ ...st });
  }
  return out;
}

/**
 * Derives simplified / forgiving variants directly from a high-DPS ceiling timeline
 * (such as WASM Beam Search) so 5% / 10% / 15% tolerance tiers have smooth intermediate
 * options even when Beam Search is >10% ahead of the heuristic planner:
 * - Dodge-buffered ceiling (+0.5s / +1.0s inter-round & pre-burst cushion)
 * - De-micro ceiling (removes jump-plunge, background toggles, stance-cancels, pickups)
 * - De-heavy ceiling (prunes non-essential charge-axis stationary heavy chains)
 */
function buildCeilingSimplificationCandidates(
  ceilingSteps: readonly RotationStepSpec[],
  startMode: StartMode
): Array<{
  steps: RotationStepSpec[];
  tag: RotationErgonomicsReport["profileTag"];
}> {
  const results: Array<{
    steps: RotationStepSpec[];
    tag: RotationErgonomicsReport["profileTag"];
  }> = [];
  if (ceilingSteps.length === 0) return results;

  // 1. Dodge-buffered ceiling (+0.55s and +1.0s at round boundaries)
  for (const [padSec, tag] of [
    [0.55, "实战稳健"],
    [1.05, "省心规整"],
  ] as const) {
    let seq = 0;
    const padded: RotationStepSpec[] = [];
    for (let i = 0; i < ceilingSteps.length; i++) {
      const cur = ceilingSteps[i];
      const next = ceilingSteps[i + 1];
      padded.push({ ...cur });
      if (
        next &&
        cur.roundKey &&
        next.roundKey &&
        cur.roundKey !== next.roundKey
      ) {
        padded.push({
          id: `ceil-pad-${padSec}-${++seq}`,
          operatorName: cur.operatorName,
          kind: "wait_sp",
          waitSeconds: padSec,
          roundKey: cur.roundKey,
          roundLabel: cur.roundLabel,
          phase: next.roundKey === "burst" ? "ready" : "charge",
        });
      }
    }
    results.push({ steps: coalesceAdjacentRoundWaits(padded), tag });
  }

  // 2. De-micro ceiling (replace optional tight micro-cancels)
  const microKinds = new Set([
    "plunging_attack",
    "liino_toggle",
    "stance_cancel",
    "field_pickup",
  ]);
  if (ceilingSteps.some((s) => microKinds.has(s.kind))) {
    const noChargeMicro = ceilingSteps.filter(
      (s) =>
        !(
          microKinds.has(s.kind) &&
          s.roundKey !== "burst" &&
          s.phase !== "burst"
        )
    );
    if (noChargeMicro.length < ceilingSteps.length) {
      results.push({
        steps: coalesceAdjacentRoundWaits(noChargeMicro),
        tag: "省心规整",
      });
    }
    const noAllMicro = ceilingSteps.filter((s) => !microKinds.has(s.kind));
    if (noAllMicro.length < ceilingSteps.length) {
      results.push({
        steps: coalesceAdjacentRoundWaits(noAllMicro),
        tag: "轮椅高容错",
      });
    }
  }

  // 3. De-heavy ceiling: prune individual & paired charge-axis stationary attack_chains
  if (startMode === "cold") {
    const chargeHeavyIndices: number[] = [];
    for (let i = 0; i < ceilingSteps.length; i++) {
      const s = ceilingSteps[i];
      if (
        s.kind === "attack_chain" &&
        s.roundKey !== "burst" &&
        s.phase !== "burst"
      ) {
        // Keep heavy attack if immediately preceded by 别礼 battle_skill (低温灌注)
        const prev = i > 0 ? ceilingSteps[i - 1] : undefined;
        const isLastriteInfuseConsume =
          prev?.operatorName === "别礼" && prev.kind === "battle_skill";
        if (!isLastriteInfuseConsume) {
          chargeHeavyIndices.push(i);
        }
      }
    }

    for (const rmIdx of chargeHeavyIndices) {
      const copy = ceilingSteps.map((s, idx) =>
        idx === rmIdx
          ? {
              ...s,
              id: `rm-hvy-${rmIdx}`,
              kind: "wait_sp" as const,
              waitSeconds: 0.9,
            }
          : { ...s }
      );
      results.push({
        steps: coalesceAdjacentRoundWaits(copy),
        tag: "实战稳健",
      });
    }

    if (chargeHeavyIndices.length >= 2) {
      const rmSet = new Set(chargeHeavyIndices);
      const copyAll = ceilingSteps.map((s, idx) =>
        rmSet.has(idx)
          ? {
              ...s,
              id: `rm-all-hvy-${idx}`,
              kind: "wait_sp" as const,
              waitSeconds: 1.0,
            }
          : { ...s }
      );
      results.push({
        steps: coalesceAdjacentRoundWaits(copyAll),
        tag: "省心规整",
      });
    }
  }

  return results;
}

/**
 * Attempts to synthesize 100%-identical repeating Charge Round templates from a planned timeline
 * (cloning Round 1 or Round 2's clean action sequence across all charge rounds with a safe
 * inter-round breath, followed by the Burst Axis). Candidates are later validated strictly by
 * `simulateMode` + `auditRotation` (`errorCount === 0` + `dps >= dpsFloor`).
 */
function buildSymmetricRoundCandidates(
  baseTimeline: readonly RotationStepSpec[],
  startMode: StartMode
): RotationStepSpec[][] {
  if (startMode === "hot") return [];
  const chargeByRound = new Map<string, RotationStepSpec[]>();
  const roundKeys: string[] = [];
  const burstSteps: RotationStepSpec[] = [];

  for (const st of baseTimeline) {
    if (
      st.roundKey === "burst" ||
      st.phase === "setup" ||
      st.phase === "burst"
    ) {
      burstSteps.push(st);
      continue;
    }
    const rk = st.roundKey ?? "charge-1";
    let list = chargeByRound.get(rk);
    if (!list) {
      list = [];
      chargeByRound.set(rk, list);
      roundKeys.push(rk);
    }
    list.push(st);
  }

  if (roundKeys.length < 2 || burstSteps.length === 0) return [];

  const out: RotationStepSpec[][] = [];
  const templateIndices =
    roundKeys.length >= 2 ? [0, 1] : [0];

  for (const tIdx of templateIndices) {
    const rawTemplate = (chargeByRound.get(roundKeys[tIdx]) ?? []).filter(
      (s) => s.kind !== "wait_sp"
    );
    if (rawTemplate.length < 3 || rawTemplate.length > 14) continue;
    const driverOp = rawTemplate[0].operatorName;

    for (const breathSec of [1.8, 3.0, 4.2]) {
      let seq = 0;
      const built: RotationStepSpec[] = [];
      for (let r = 1; r <= roundKeys.length; r++) {
        const rk = `charge-${r}`;
        const rl = `充能第 ${r} 轮`;
        for (const item of rawTemplate) {
          built.push({
            ...item,
            id: `sym-${tIdx}-${breathSec}-${++seq}`,
            roundKey: rk,
            roundLabel: rl,
            phase: "charge",
          });
        }
        built.push({
          id: `sym-wait-${tIdx}-${breathSec}-${++seq}`,
          operatorName: driverOp,
          kind: "wait_sp",
          waitSeconds: breathSec,
          roundKey: rk,
          roundLabel: rl,
          phase: r === roundKeys.length ? "ready" : "charge",
        });
      }
      for (const b of burstSteps) {
        built.push({
          ...b,
          id: `sym-burst-${tIdx}-${breathSec}-${++seq}`,
          roundKey: "burst",
          roundLabel: "爆发轴",
        });
      }
      out.push(built);
    }
  }

  return out;
}

function scoreErgonomicCandidate(
  erg: RotationErgonomicsReport,
  audit: RotationAuditReport,
  dpsRatio: number
): number {
  const symmetricBonus = erg.roundRegularityPct >= 99.5 ? 22 : 0;
  const chargeSafetyBonus =
    (erg.meetsTolerantCharge ? 24 : 0) +
    Math.min(18, Math.max(-20, erg.minChargeSurplusPct)) * 1.4;
  const dodgeBonus = Math.min(4.8, erg.dodgeBufferSec) * 4.2;

  return (
    erg.roundRegularityPct * 0.62 +
    symmetricBonus +
    chargeSafetyBonus +
    dodgeBonus -
    erg.chargeHeavyCount * 28 -
    Math.max(0, erg.heavyChainCount - erg.chargeHeavyCount) * 8 -
    erg.microStepCount * 24 -
    erg.actionStepCount * 2.4 -
    audit.warnCount * 48 +
    dpsRatio * 34
  );
}

interface EvaluatedCandidate {
  timeline: RotationStepSpec[];
  result: SingleModeSimulationResult;
  audit: RotationAuditReport;
  profileTag: RotationErgonomicsReport["profileTag"];
}

export function resolveTolerantRotation(opts: {
  state: CombatPlannerState;
  panels: Record<string, OperatorPanelStats>;
  standardTimeline: RotationStepSpec[];
  standardResult: SingleModeSimulationResult;
  beamTimeline?: RotationStepSpec[] | null;
}): TolerantRotationResolution {
  const { state, panels, standardTimeline, standardResult, beamTimeline } = opts;
  const tolerancePct = Math.max(0, Math.min(25, state.tolerancePct ?? 0));
  const primaryCarryName = resolvePrimaryCarryLoadout(state.squad).operatorName;

  const candidates: EvaluatedCandidate[] = [];

  const pushCandidate = (
    rawSteps: RotationStepSpec[],
    profileTag: RotationErgonomicsReport["profileTag"],
    precomputedResult?: SingleModeSimulationResult
  ) => {
    if (rawSteps.length === 0) return;
    const cleanedSteps = precomputedResult
      ? [...rawSteps]
      : coalesceAdjacentRoundWaits(rawSteps);
    const meta = normalizeCustomTimelineMeta(cleanedSteps, state.startMode);
    const result =
      precomputedResult ??
      simulateMode(state, panels, meta, state.startMode);
    const audit = auditRotation(result, state.squad, panels, state.startMode);
    candidates.push({
      timeline: meta.map((m) => m.spec),
      result,
      audit,
      profileTag,
    });
  };

  // 1. Level 0 Standard Planner
  pushCandidate(standardTimeline, "极限上限", standardResult);

  // 2. WASM Beam Search Ceiling (when valid & zero errors)
  if (beamTimeline && beamTimeline.length > 0) {
    pushCandidate(beamTimeline, "极限上限");
  }

  // Only run forgiving candidate lattice when tolerancePct > 0
  if (tolerancePct > 0) {
    const levelTags: ReadonlyArray<{
      level: PlannerSimplicityLevel;
      tag: RotationErgonomicsReport["profileTag"];
    }> = [
      { level: 1, tag: "实战稳健" },
      { level: 2, tag: "省心规整" },
      { level: 3, tag: "轮椅高容错" },
    ];

    for (const { level, tag } of levelTags) {
      const planned = planAutoRotation(
        state,
        panels,
        state.startMode,
        undefined,
        level
      );
      const specs = planned.map((p) => p.spec);
      pushCandidate(specs, tag);

      if (level >= 2 && state.horizonSeconds <= 0) {
        const symVariants = buildSymmetricRoundCandidates(
          specs,
          state.startMode
        );
        for (const sym of symVariants) {
          pushCandidate(sym, tag);
        }
      }
    }

    // Also synthesize forgiving & symmetric derivatives directly from Beam / Standard ceiling timelines
    const seedCeilingTimelines: RotationStepSpec[][] = [standardTimeline];
    if (beamTimeline && beamTimeline.length > 0) {
      seedCeilingTimelines.push(beamTimeline);
    }
    for (const baseTl of seedCeilingTimelines) {
      for (const deriv of buildCeilingSimplificationCandidates(
        baseTl,
        state.startMode
      )) {
        pushCandidate(deriv.steps, deriv.tag);
      }
      if (state.horizonSeconds <= 0) {
        for (const sym of buildSymmetricRoundCandidates(
          baseTl,
          state.startMode
        )) {
          pushCandidate(sym, "省心规整");
        }
      }
    }
  }

  // Determine the true 0% legal ceiling candidate
  const stdCandidate = candidates[0];
  let ceilingCand = stdCandidate;
  for (const c of candidates) {
    const cIssues = c.audit.errorCount + c.audit.warnCount;
    const ceilIssues = ceilingCand.audit.errorCount + ceilingCand.audit.warnCount;
    if (
      c.audit.errorCount === 0 &&
      (ceilingCand.audit.errorCount > 0 ||
        (cIssues <= ceilIssues && c.result.dps > ceilingCand.result.dps + 50))
    ) {
      ceilingCand = c;
    }
  }

  const ceilingDps = Math.max(1, ceilingCand.result.dps);
  const ceilingErgonomics = computeRotationErgonomics(
    ceilingCand.result,
    state.squad,
    panels,
    state.startMode,
    tolerancePct,
    ceilingDps,
    "极限上限"
  );

  if (tolerancePct <= 0) {
    return {
      timeline: ceilingCand.timeline,
      result: ceilingCand.result,
      audit: ceilingCand.audit,
      ergonomics: ceilingErgonomics,
      ceilingTimeline: ceilingCand.timeline,
      ceilingResult: ceilingCand.result,
      ceilingAudit: ceilingCand.audit,
      ceilingErgonomics,
    };
  }

  const dpsFloor = ceilingDps * (1 - tolerancePct / 100);
  const ceilingCarryFiredUlt =
    (ceilingCand.result.byOperator.find(
      (x) => x.operatorName === primaryCarryName
    )?.casts.ult ?? 0) > 0;

  let bestCand = ceilingCand;
  let bestErg = computeRotationErgonomics(
    ceilingCand.result,
    state.squad,
    panels,
    state.startMode,
    tolerancePct,
    ceilingDps,
    ceilingCand.profileTag
  );
  let bestScore = scoreErgonomicCandidate(
    bestErg,
    ceilingCand.audit,
    ceilingCand.result.dps / ceilingDps
  );

  for (const cand of candidates) {
    if (cand.audit.errorCount > ceilingCand.audit.errorCount) continue;
    if (cand.audit.warnCount > ceilingCand.audit.warnCount) continue;
    if (cand.result.dps + 1e-6 < dpsFloor) continue;

    if (ceilingCarryFiredUlt) {
      const carryUlt =
        cand.result.byOperator.find((x) => x.operatorName === primaryCarryName)
          ?.casts.ult ?? 0;
      if (carryUlt === 0) continue;
    }

    const erg = computeRotationErgonomics(
      cand.result,
      state.squad,
      panels,
      state.startMode,
      tolerancePct,
      ceilingDps,
      cand.profileTag
    );
    const sc = scoreErgonomicCandidate(
      erg,
      cand.audit,
      cand.result.dps / ceilingDps
    );
    if (sc > bestScore + 0.05) {
      bestScore = sc;
      bestCand = cand;
      bestErg = erg;
    }
  }

  return {
    timeline: bestCand.timeline,
    result: bestCand.result,
    audit: bestCand.audit,
    ergonomics: bestErg,
    ceilingTimeline: ceilingCand.timeline,
    ceilingResult: ceilingCand.result,
    ceilingAudit: ceilingCand.audit,
    ceilingErgonomics,
  };
}
