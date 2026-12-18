import {
  COMBAT_CATALOG,
  EQUIP_BY_ID,
  type RotationStepSpec,
} from "./catalog";
import {
  normalizeCustomTimelineMeta,
  simulateMode,
  type OperatorChargeBreakdown,
  type SingleModeSimulationResult,
} from "./evaluate";
import {
  buildEquipCandidatesForSlot,
  prepareWorkingSquadForTier,
  resolvePrimaryCarryLoadout,
  type CombatPlannerState,
} from "./loadout";
import {
  computeOperatorPanelStats,
  weaponRefineFromRanks,
  type OperatorCombatLoadout,
  type OperatorPanelStats,
} from "./panel";
import {
  planAutoRotation,
  type PlannerSimplicityLevel,
} from "./rotation-planner";
import { computeTolerantChargeThreshold } from "./tolerance";

export interface ChargeGearTierRow {
  key: string;
  suitId: string | null;
  suitLabel: string;
  offPieceNote: string;
  pieceNames: [string, string, string, string];
  equipIds: [string, string, string, string];
  chargeEff: number;
  requiredChargeEff: number;
  meetsThreshold: boolean;
  meetsMinusOneBattle: boolean;
  panelAtk: number;
  artsIntensity: number;
  personalDamage: number;
  teamDps: number;
  relTeamDpsPct: number;
  isCurrent: boolean;
  isOptimalForThreshold: boolean;
}

export interface WeaponSpreadsheetRow {
  weaponId: string;
  weaponName: string;
  icon: string;
  rarity: number;
  isSignature: boolean;
  isRecommended: boolean;
  isCurrent: boolean;
  panelAtkR1: number;
  chargeEffR1: number;
  meetsThresholdR1: boolean;
  personalDmgR1: number;
  teamDpsR1: number;
  relPersonalR1Pct: number;
  relTeamR1Pct: number;
  panelAtkR6: number;
  chargeEffR6: number;
  meetsThresholdR6: boolean;
  personalDmgR6: number;
  teamDpsR6: number;
  relPersonalR6Pct: number;
  relTeamR6Pct: number;
  refineTeamGainPct: number;
  refinePersonalGainPct: number;
}

export interface SuitSpreadsheetRow {
  key: string;
  suitId: string | null;
  suitName: string;
  pieceSummary: string;
  equipIds: [string, string, string, string];
  panelAtk: number;
  chargeEff: number;
  artsIntensity: number;
  meetsThreshold: boolean;
  chargeGapPct: number;
  personalDamage: number;
  teamDps: number;
  relPersonalPct: number;
  relTeamPct: number;
  isCurrent: boolean;
}

export interface PotentialLadderRow {
  code: string;
  title: string;
  detail: string;
  potential: 0 | 1 | 2 | 3 | 4 | 5;
  weaponId: string;
  weaponName: string;
  weaponRanks: [number, number, number];
  ultCost: number;
  requiredChargeEff: number;
  meetsThreshold: boolean;
  personalDamage: number;
  teamDps: number;
  relPersonalTo01Pct: number;
  relTeamTo01Pct: number;
  stepMarginalTeamPct: number | null;
  stepMarginalPersonalPct: number | null;
  isCurrent: boolean;
}

export interface CustomChargeCalcInput {
  ultCost: number;
  teamNetSpSpent: number;
  comboCasts: number;
  comboBaseEach: number;
  extraFlatBase: number;
  ignoresTeamSp: boolean;
}

export interface CustomChargeCalcOutput {
  spConvertBase: number;
  comboTotalBase: number;
  totalBaseUsp: number;
  requiredChargeEff: number;
  minusOneBattleEff: number | null;
  minusOneComboEff: number | null;
}

export function evaluateCustomChargeFormula(
  input: CustomChargeCalcInput
): CustomChargeCalcOutput {
  const spConvertBase = input.ignoresTeamSp
    ? 0
    : Math.max(0, input.teamNetSpSpent / 100) * 6.5;
  const comboTotalBase =
    Math.max(0, input.comboCasts) * Math.max(0, input.comboBaseEach);
  const totalBaseUsp =
    spConvertBase + comboTotalBase + Math.max(0, input.extraFlatBase);
  const ultCost = Math.max(10, input.ultCost);
  const ceilEff = (base: number) =>
    base > 0.5
      ? Math.max(1.0, Math.ceil((ultCost / base - 1e-9) * 1000) / 1000)
      : 9.999;

  return {
    spConvertBase: Math.round(spConvertBase * 10) / 10,
    comboTotalBase: Math.round(comboTotalBase * 10) / 10,
    totalBaseUsp: Math.round(totalBaseUsp * 10) / 10,
    requiredChargeEff: ceilEff(totalBaseUsp),
    minusOneBattleEff:
      !input.ignoresTeamSp && totalBaseUsp - 6.5 > 5
        ? ceilEff(totalBaseUsp - 6.5)
        : null,
    minusOneComboEff:
      input.comboCasts >= 1 && totalBaseUsp - input.comboBaseEach > 5
        ? ceilEff(totalBaseUsp - input.comboBaseEach)
        : null,
  };
}

function buildPanelsForSquad(
  squad: readonly OperatorCombatLoadout[]
): Record<string, OperatorPanelStats> {
  const panels: Record<string, OperatorPanelStats> = {};
  for (const s of squad) {
    const p = computeOperatorPanelStats(s, squad);
    if (p) panels[s.operatorName] = p;
  }
  return panels;
}

function simulateSlotVariant(
  state: CombatPlannerState,
  slotIndex: number,
  nextSlot: OperatorCombatLoadout,
  timelineMeta: ReturnType<typeof normalizeCustomTimelineMeta>
): {
  panel: OperatorPanelStats;
  sim: SingleModeSimulationResult;
  personalDamage: number;
  requiredChargeEff: number;
  meetsThreshold: boolean;
} | null {
  const nextSquad = [...state.squad] as CombatPlannerState["squad"];
  nextSquad[slotIndex] = nextSlot;
  const panels = buildPanelsForSquad(nextSquad);
  const panel = panels[nextSlot.operatorName];
  if (!panel) return null;

  const variantState: CombatPlannerState = {
    ...state,
    squad: nextSquad,
  };
  const sim = simulateMode(
    variantState,
    panels,
    timelineMeta,
    state.startMode
  );
  const contrib = sim.byOperator.find(
    (c) => c.operatorName === nextSlot.operatorName
  );
  const personalDamage = contrib?.totalDamage ?? 0;
  const requiredChargeEff =
    state.startMode === "cold"
      ? (sim.requiredChargeEffByOp[nextSlot.operatorName] ?? 1.0)
      : 1.0;
  const meetsThreshold =
    state.startMode === "hot" ||
    panel.ultChargeEff + 1e-6 >= requiredChargeEff;

  return {
    panel,
    sim,
    personalDamage,
    requiredChargeEff,
    meetsThreshold,
  };
}

function describeFourPieces(
  equipIds: readonly [string, string, string, string],
  activeSuitId: string | null
): {
  pieceNames: [string, string, string, string];
  offPieceNote: string;
} {
  const names = equipIds.map(
    (id) => EQUIP_BY_ID.get(id)?.name ?? id
  ) as [string, string, string, string];

  let chargeCount = 0;
  let offName = "";
  for (const id of equipIds) {
    const eq = EQUIP_BY_ID.get(id);
    if (!eq) continue;
    if (eq.mods.some((m) => m.attr === "UltimateSpGainScalar")) {
      chargeCount += 1;
    }
    if (activeSuitId && eq.suitId !== activeSuitId && !offName) {
      offName = eq.name;
    }
  }

  const chgNote =
    chargeCount > 0 ? `${chargeCount}件充能词条` : "纯输出/属性词条";
  const offPieceNote = offName ? `散件 ${offName} (${chgNote})` : chgNote;
  return { pieceNames: names, offPieceNote };
}

export function computeChargeGearTierTable(
  state: CombatPlannerState,
  slotIndex: number,
  timelineSteps: readonly RotationStepSpec[]
): ChargeGearTierRow[] {
  const slot = state.squad[slotIndex];
  if (!slot) return [];
  const timelineMeta = normalizeCustomTimelineMeta(
    timelineSteps,
    state.startMode
  );
  const candidates = buildEquipCandidatesForSlot(slot, state.squad);
  const currentKey = slot.equipIds.join("|");

  const rawList: Array<{
    equipIds: [string, string, string, string];
    isCurrent: boolean;
  }> = [];
  const seen = new Set<string>();

  rawList.push({ equipIds: [...slot.equipIds], isCurrent: true });
  seen.add(currentKey);

  for (const c of candidates) {
    const k = c.equipIds.join("|");
    if (seen.has(k)) continue;
    seen.add(k);
    rawList.push({ equipIds: c.equipIds, isCurrent: false });
  }

  // Evaluate and keep the highest-DPS representative per (chargePctTenth, suitId) plus current
  const byBucket = new Map<string, Omit<ChargeGearTierRow, "relTeamDpsPct" | "isOptimalForThreshold">>();

  for (const item of rawList) {
    const res = simulateSlotVariant(
      state,
      slotIndex,
      { ...slot, equipIds: item.equipIds },
      timelineMeta
    );
    if (!res) continue;
    const suitId = res.panel.activeSuit?.id ?? null;
    const suitLabel = res.panel.activeSuit
      ? `${res.panel.activeSuit.name} 3件`
      : "散件混搭";
    const { pieceNames, offPieceNote } = describeFourPieces(
      item.equipIds,
      suitId
    );
    const breakdown = res.sim.chargeBreakdownByOp[slot.operatorName];
    const minusOneReq = breakdown?.minusOneBattleThreshold ?? null;
    const meetsMinusOneBattle =
      minusOneReq != null
        ? res.panel.ultChargeEff + 1e-6 >= minusOneReq
        : res.meetsThreshold;

    const bucketKey = item.isCurrent
      ? `__current__`
      : `${Math.round(res.panel.ultChargeEff * 1000)}@${suitId ?? "none"}`;

    const row: Omit<
      ChargeGearTierRow,
      "relTeamDpsPct" | "isOptimalForThreshold"
    > = {
      key: item.equipIds.join("|"),
      suitId,
      suitLabel,
      offPieceNote,
      pieceNames,
      equipIds: item.equipIds,
      chargeEff: res.panel.ultChargeEff,
      requiredChargeEff: res.requiredChargeEff,
      meetsThreshold: res.meetsThreshold,
      meetsMinusOneBattle,
      panelAtk: Math.round(res.panel.panelAtk),
      artsIntensity: res.panel.artsIntensity,
      personalDamage: res.personalDamage,
      teamDps: res.sim.dps,
      isCurrent: item.isCurrent,
    };

    const prev = byBucket.get(bucketKey);
    if (!prev || row.teamDps > prev.teamDps) {
      byBucket.set(bucketKey, row);
    }
  }

  // Deduplicate by exact charge step if multiple weak suits cluster, keeping top 2 per 2% charge band + current
  const sortedAsc = [...byBucket.values()].sort(
    (a, b) => a.chargeEff - b.chargeEff || b.teamDps - a.teamDps
  );
  const bandCounts = new Map<number, number>();
  const kept = sortedAsc.filter((r) => {
    if (r.isCurrent) return true;
    const band = Math.round(r.chargeEff * 50); // 2% bands
    const cnt = bandCounts.get(band) ?? 0;
    if (cnt >= 2) return false;
    bandCounts.set(band, cnt + 1);
    return true;
  });

  // Sort by chargeEff ascending so threshold boundary is crystal clear
  kept.sort((a, b) => a.chargeEff - b.chargeEff || b.teamDps - a.teamDps);

  const passingRows = kept.filter((r) => r.meetsThreshold);
  const optimalRow =
    passingRows.length > 0
      ? passingRows.reduce((best, cur) =>
          cur.teamDps > best.teamDps ? cur : best
        )
      : kept.reduce(
          (best, cur) => (cur.teamDps > best.teamDps ? cur : best),
          kept[0]
        );
  const anchorDps = Math.max(1, optimalRow?.teamDps ?? 1);

  return kept.map((r) => ({
    ...r,
    relTeamDpsPct: (r.teamDps / anchorDps) * 100,
    isOptimalForThreshold: optimalRow ? r.key === optimalRow.key : false,
  }));
}

export function computeWeaponSpreadsheet(
  state: CombatPlannerState,
  slotIndex: number,
  timelineSteps: readonly RotationStepSpec[]
): WeaponSpreadsheetRow[] {
  const slot = state.squad[slotIndex];
  const op = slot ? COMBAT_CATALOG.operators[slot.operatorName] : undefined;
  if (!slot || !op) return [];

  const timelineMeta = normalizeCustomTimelineMeta(
    timelineSteps,
    state.startMode
  );
  const sigId = op.recommendedWeapons[0] ?? op.defaultWeaponId;
  const recSet = new Set(op.recommendedWeapons);

  const matchingWeapons = Object.values(COMBAT_CATALOG.weapons)
    .filter((w) => w.weaponType === op.weaponType)
    .sort((a, b) => {
      if (a.id === sigId) return -1;
      if (b.id === sigId) return 1;
      if (a.id === slot.weaponId) return -1;
      if (b.id === slot.weaponId) return 1;
      const aRec = recSet.has(a.id) ? 1 : 0;
      const bRec = recSet.has(b.id) ? 1 : 0;
      if (aRec !== bRec) return bRec - aRec;
      return b.rarity - a.rarity || a.name.localeCompare(b.name, "zh-CN");
    });

  let fourStarCount = 0;
  const candidateWeapons = matchingWeapons.filter((w) => {
    if (w.id === slot.weaponId || w.id === sigId || w.rarity >= 5) return true;
    if (w.rarity === 4 && fourStarCount < 2) {
      fourStarCount += 1;
      return true;
    }
    return false;
  });

  const rawRows: Array<
    Omit<
      WeaponSpreadsheetRow,
      | "relPersonalR1Pct"
      | "relTeamR1Pct"
      | "relPersonalR6Pct"
      | "relTeamR6Pct"
    >
  > = [];

  for (const w of candidateWeapons) {
    const r1 = simulateSlotVariant(
      state,
      slotIndex,
      {
        ...slot,
        weaponId: w.id,
        weaponLevel: Math.max(80, slot.weaponLevel),
        weaponRanks: [9, 9, 4],
      },
      timelineMeta
    );
    const r6 = simulateSlotVariant(
      state,
      slotIndex,
      {
        ...slot,
        weaponId: w.id,
        weaponLevel: Math.max(80, slot.weaponLevel),
        weaponRanks: [9, 9, 9],
      },
      timelineMeta
    );
    if (!r1 || !r6) continue;

    rawRows.push({
      weaponId: w.id,
      weaponName: w.name,
      icon: w.icon,
      rarity: w.rarity,
      isSignature: w.id === sigId,
      isRecommended: recSet.has(w.id),
      isCurrent: w.id === slot.weaponId,
      panelAtkR1: Math.round(r1.panel.panelAtk),
      chargeEffR1: r1.panel.ultChargeEff,
      meetsThresholdR1: r1.meetsThreshold,
      personalDmgR1: r1.personalDamage,
      teamDpsR1: r1.sim.dps,
      panelAtkR6: Math.round(r6.panel.panelAtk),
      chargeEffR6: r6.panel.ultChargeEff,
      meetsThresholdR6: r6.meetsThreshold,
      personalDmgR6: r6.personalDamage,
      teamDpsR6: r6.sim.dps,
      refineTeamGainPct:
        r1.sim.dps > 0 ? ((r6.sim.dps - r1.sim.dps) / r1.sim.dps) * 100 : 0,
      refinePersonalGainPct:
        r1.personalDamage > 0
          ? ((r6.personalDamage - r1.personalDamage) / r1.personalDamage) * 100
          : 0,
    });
  }

  const sigRow =
    rawRows.find((r) => r.isSignature) ??
    rawRows.find((r) => r.isCurrent) ??
    rawRows[0];
  const basePersonal = Math.max(1, sigRow?.personalDmgR1 ?? 1);
  const baseTeam = Math.max(1, sigRow?.teamDpsR1 ?? 1);

  const isCarryLike = slot.role === "main_dps" || slot.role === "sub_dps";

  return rawRows
    .map((r) => ({
      ...r,
      relPersonalR1Pct: (r.personalDmgR1 / basePersonal) * 100,
      relTeamR1Pct: (r.teamDpsR1 / baseTeam) * 100,
      relPersonalR6Pct: (r.personalDmgR6 / basePersonal) * 100,
      relTeamR6Pct: (r.teamDpsR6 / baseTeam) * 100,
    }))
    .sort((a, b) =>
      isCarryLike
        ? b.personalDmgR1 - a.personalDmgR1
        : b.teamDpsR1 - a.teamDpsR1
    );
}

export function computeSuitSpreadsheet(
  state: CombatPlannerState,
  slotIndex: number,
  timelineSteps: readonly RotationStepSpec[]
): SuitSpreadsheetRow[] {
  const slot = state.squad[slotIndex];
  if (!slot) return [];

  const timelineMeta = normalizeCustomTimelineMeta(
    timelineSteps,
    state.startMode
  );
  const candidates = buildEquipCandidatesForSlot(slot, state.squad);
  const currentKey = slot.equipIds.join("|");

  const pool: Array<[string, string, string, string]> = [
    [...slot.equipIds],
    ...candidates.map((c) => c.equipIds),
  ];

  const seen = new Set<string>();
  const bestPassingBySuit = new Map<
    string,
    Omit<SuitSpreadsheetRow, "relPersonalPct" | "relTeamPct">
  >();
  const bestRawBySuit = new Map<
    string,
    Omit<SuitSpreadsheetRow, "relPersonalPct" | "relTeamPct">
  >();

  for (const eqIds of pool) {
    const k = eqIds.join("|");
    if (seen.has(k)) continue;
    seen.add(k);

    const res = simulateSlotVariant(
      state,
      slotIndex,
      { ...slot, equipIds: eqIds },
      timelineMeta
    );
    if (!res) continue;

    const suitId = res.panel.activeSuit?.id ?? null;
    const suitMapKey = suitId ?? "__custom__";
    const suitName = res.panel.activeSuit
      ? `${res.panel.activeSuit.name} 3件套`
      : "散件混搭";
    const { offPieceNote } = describeFourPieces(eqIds, suitId);

    const row: Omit<SuitSpreadsheetRow, "relPersonalPct" | "relTeamPct"> = {
      key: k,
      suitId,
      suitName,
      pieceSummary: offPieceNote,
      equipIds: eqIds,
      panelAtk: Math.round(res.panel.panelAtk),
      chargeEff: res.panel.ultChargeEff,
      artsIntensity: res.panel.artsIntensity,
      meetsThreshold: res.meetsThreshold,
      chargeGapPct: Math.max(
        0,
        (res.requiredChargeEff - res.panel.ultChargeEff) * 100
      ),
      personalDamage: res.personalDamage,
      teamDps: res.sim.dps,
      isCurrent: k === currentKey,
    };

    if (row.isCurrent) {
      bestPassingBySuit.set("__current_exact__", row);
    }

    if (row.meetsThreshold) {
      const prev = bestPassingBySuit.get(suitMapKey);
      if (!prev || row.teamDps > prev.teamDps) {
        bestPassingBySuit.set(suitMapKey, row);
      }
    }
    const prevRaw = bestRawBySuit.get(suitMapKey);
    if (!prevRaw || row.teamDps > prevRaw.teamDps) {
      bestRawBySuit.set(suitMapKey, row);
    }
  }

  const mergedByKey = new Map<
    string,
    Omit<SuitSpreadsheetRow, "relPersonalPct" | "relTeamPct">
  >();
  const curExact = bestPassingBySuit.get("__current_exact__");
  if (curExact) {
    mergedByKey.set(curExact.key, curExact);
  }
  for (const [sKey, row] of bestPassingBySuit.entries()) {
    if (sKey === "__current_exact__") continue;
    if (!mergedByKey.has(row.key)) mergedByKey.set(row.key, row);
  }
  for (const [sKey, row] of bestRawBySuit.entries()) {
    if (!bestPassingBySuit.has(sKey) && !mergedByKey.has(row.key)) {
      mergedByKey.set(row.key, row);
    }
  }

  const rows = [...mergedByKey.values()].sort(
    (a, b) =>
      Number(b.meetsThreshold) - Number(a.meetsThreshold) ||
      b.teamDps - a.teamDps
  );

  const baseline =
    rows.find((r) => r.isCurrent) ??
    rows.find((r) => r.meetsThreshold) ??
    rows[0];
  const basePersonal = Math.max(1, baseline?.personalDamage ?? 1);
  const baseTeam = Math.max(1, baseline?.teamDps ?? 1);

  return rows.map((r) => ({
    ...r,
    relPersonalPct: (r.personalDamage / basePersonal) * 100,
    relTeamPct: (r.teamDps / baseTeam) * 100,
  }));
}

export function computePotentialRefineLadder(
  state: CombatPlannerState,
  slotIndex: number,
  timelineSteps: readonly RotationStepSpec[]
): PotentialLadderRow[] {
  const slot = state.squad[slotIndex];
  const op = slot ? COMBAT_CATALOG.operators[slot.operatorName] : undefined;
  if (!slot || !op) return [];

  const timelineMeta = normalizeCustomTimelineMeta(
    timelineSteps,
    state.startMode
  );
  const sigId = op.recommendedWeapons[0] ?? slot.weaponId;
  const sigWpn = COMBAT_CATALOG.weapons[sigId];
  const altWeaponId =
    op.recommendedWeapons.find((id) => id !== sigId && COMBAT_CATALOG.weapons[id]) ??
    Object.values(COMBAT_CATALOG.weapons)
      .filter((w) => w.weaponType === op.weaponType && w.id !== sigId)
      .sort((a, b) => b.rarity - a.rarity)[0]?.id;

  const currentPot = slot.potential ?? 0;
  const currentRef = weaponRefineFromRanks(slot.weaponRanks);

  const specs: Array<{
    code: string;
    title: string;
    detail: string;
    potential: 0 | 1 | 2 | 3 | 4 | 5;
    weaponId: string;
    weaponRanks: [number, number, number];
    prevCodeForMarginal?: string;
  }> = [];

  if (altWeaponId && COMBAT_CATALOG.weapons[altWeaponId]) {
    const altWpn = COMBAT_CATALOG.weapons[altWeaponId];
    specs.push({
      code: "0+0",
      title: `0潜 + 下位精1 (${altWpn.name})`,
      detail: `使用 ${altWpn.rarity}星 ${altWpn.name} 精1 无瑕基质`,
      potential: 0,
      weaponId: altWeaponId,
      weaponRanks: [9, 9, 4],
    });
  }

  specs.push({
    code: "0+1",
    title: `0潜 + 专武精1 (${sigWpn?.name ?? "专武"})`,
    detail: "0+1 基准配置 (100.0%)",
    potential: 0,
    weaponId: sigId,
    weaponRanks: [9, 9, 4],
    ...(altWeaponId ? { prevCodeForMarginal: "0+0" } : {}),
  });

  for (const potLv of [1, 2, 3, 4, 5] as const) {
    const potMeta = op.potentials?.find((p) => p.level === potLv);
    specs.push({
      code: `${potLv}+1`,
      title: potMeta ? `${potLv}潜 ${potMeta.name}` : `${potLv}潜 + 专武精1`,
      detail: potMeta?.desc ?? `${potLv}潜属性与倍率提升`,
      potential: potLv,
      weaponId: sigId,
      weaponRanks: [9, 9, 4],
      prevCodeForMarginal: `${potLv - 1}+1`,
    });
  }

  specs.push({
    code: "0+6",
    title: `0潜 + 专武满精 (${sigWpn?.name ?? "专武"} 精6)`,
    detail: "对比只抽满精武器不抽潜能的提升幅度",
    potential: 0,
    weaponId: sigId,
    weaponRanks: [9, 9, 9],
    prevCodeForMarginal: "0+1",
  });

  specs.push({
    code: "5+6",
    title: `5潜满潜 + 专武满精`,
    detail: "满潜满精完全体上限",
    potential: 5,
    weaponId: sigId,
    weaponRanks: [9, 9, 9],
    prevCodeForMarginal: "5+1",
  });

  const evaluated = new Map<
    string,
    {
      spec: (typeof specs)[number];
      ultCost: number;
      requiredChargeEff: number;
      meetsThreshold: boolean;
      personalDamage: number;
      teamDps: number;
      isCurrent: boolean;
    }
  >();

  for (const sp of specs) {
    const res = simulateSlotVariant(
      state,
      slotIndex,
      {
        ...slot,
        potential: sp.potential,
        weaponId: sp.weaponId,
        weaponLevel: Math.max(80, slot.weaponLevel),
        weaponRanks: sp.weaponRanks,
      },
      timelineMeta
    );
    if (!res) continue;
    const spRef = weaponRefineFromRanks(sp.weaponRanks);
    evaluated.set(sp.code, {
      spec: sp,
      ultCost: res.panel.effectiveUltCost,
      requiredChargeEff: res.requiredChargeEff,
      meetsThreshold: res.meetsThreshold,
      personalDamage: res.personalDamage,
      teamDps: res.sim.dps,
      isCurrent:
        currentPot === sp.potential &&
        slot.weaponId === sp.weaponId &&
        currentRef === spRef,
    });
  }

  const base01 = evaluated.get("0+1");
  const basePersonal = Math.max(1, base01?.personalDamage ?? 1);
  const baseTeam = Math.max(1, base01?.teamDps ?? 1);

  const out: PotentialLadderRow[] = [];
  for (const sp of specs) {
    const cur = evaluated.get(sp.code);
    if (!cur) continue;
    const prev = sp.prevCodeForMarginal
      ? evaluated.get(sp.prevCodeForMarginal)
      : undefined;

    out.push({
      code: sp.code,
      title: sp.title,
      detail: sp.detail,
      potential: sp.potential,
      weaponId: sp.weaponId,
      weaponName: COMBAT_CATALOG.weapons[sp.weaponId]?.name ?? sp.weaponId,
      weaponRanks: sp.weaponRanks,
      ultCost: cur.ultCost,
      requiredChargeEff: cur.requiredChargeEff,
      meetsThreshold: cur.meetsThreshold,
      personalDamage: cur.personalDamage,
      teamDps: cur.teamDps,
      relPersonalTo01Pct: (cur.personalDamage / basePersonal) * 100,
      relTeamTo01Pct: (cur.teamDps / baseTeam) * 100,
      stepMarginalTeamPct:
        prev && prev.teamDps > 0
          ? ((cur.teamDps - prev.teamDps) / prev.teamDps) * 100
          : null,
      stepMarginalPersonalPct:
        prev && prev.personalDamage > 0
          ? ((cur.personalDamage - prev.personalDamage) /
              prev.personalDamage) *
            100
          : null,
      isCurrent: cur.isCurrent,
    });
  }

  return out;
}

function fmtWanPlain(v: number): string {
  if (v <= 0) return "0";
  if (v < 10_000) return `${(v / 1000).toFixed(1)}千`;
  return `${(v / 10_000).toFixed(1)}万`;
}

export function formatTheorycraftMarkdown(opts: {
  squad: readonly OperatorCombatLoadout[];
  panels: Record<string, OperatorPanelStats>;
  simResult: SingleModeSimulationResult;
  focusOperatorName: string;
  weapons: readonly WeaponSpreadsheetRow[];
  suits: readonly SuitSpreadsheetRow[];
  potentials: readonly PotentialLadderRow[];
}): string {
  const lines: string[] = [];
  const teamNames = opts.squad.map((s) => s.operatorName).join(" + ");
  lines.push(
    `### ${teamNames} 拉表与充能阈值 (${opts.simResult.durationSeconds.toFixed(1)}s / 全队秒伤 ${fmtWanPlain(opts.simResult.dps)}/s)`
  );
  lines.push("");
  lines.push("#### 1. 全队充能阈值拆解");
  lines.push(
    "| 干员 | 大招能量 | 耗技转化 | 战技额外 | 连携回能 | 总基础能 | 充能阈值 | 当前充能 | 状态 |"
  );
  lines.push("| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: |");
  for (const slot of opts.squad) {
    const nm = slot.operatorName;
    const p = opts.panels[nm];
    const brk: OperatorChargeBreakdown | undefined =
      opts.simResult.chargeBreakdownByOp[nm];
    if (!p || !brk) continue;
    const reqPct = (brk.requiredChargeEff * 100).toFixed(1);
    const curPct = (p.ultChargeEff * 100).toFixed(1);
    const ok =
      opts.simResult.mode === "hot" ||
      p.ultChargeEff + 1e-6 >= brk.requiredChargeEff;
    lines.push(
      `| ${nm} | ${brk.ultCost} | ${brk.ignoresTeamSpConvert ? "不吃耗技" : `+${brk.spConvertBase.toFixed(1)}`} | +${brk.battleExtraBase.toFixed(1)} | +${brk.comboBase.toFixed(1)} | ${brk.totalBase.toFixed(1)} | ${reqPct}% | ${curPct}% | ${ok ? "达标" : "未达标"} |`
    );
  }

  lines.push("");
  lines.push(`#### 2. ${opts.focusOperatorName} 武器对比拉表 (专武精1 = 100%)`);
  lines.push(
    "| 武器 | 精1个人伤 | 精1相对% | 精1全队DPS | 满精个人伤 | 满精相对% | 满精提升 |"
  );
  lines.push("| :--- | :---: | :---: | :---: | :---: | :---: | :---: |");
  for (const w of opts.weapons) {
    lines.push(
      `| ${w.weaponName} (${w.rarity}★) | ${fmtWanPlain(w.personalDmgR1)} | ${w.relPersonalR1Pct.toFixed(1)}% | ${fmtWanPlain(w.teamDpsR1)}/s (${w.relTeamR1Pct.toFixed(1)}%) | ${fmtWanPlain(w.personalDmgR6)} | ${w.relPersonalR6Pct.toFixed(1)}% | +${w.refineTeamGainPct.toFixed(1)}% |`
    );
  }

  lines.push("");
  lines.push(`#### 3. ${opts.focusOperatorName} 套装对比拉表`);
  lines.push("| 套装方案 | 面板攻 | 充能 | 阈值 | 个人总伤 | 全队DPS | 相对当前% |");
  lines.push("| :--- | :---: | :---: | :---: | :---: | :---: | :---: |");
  for (const s of opts.suits) {
    lines.push(
      `| ${s.suitName} (${s.pieceSummary}) | ${s.panelAtk} | ${(s.chargeEff * 100).toFixed(1)}% | ${s.meetsThreshold ? "达标" : `缺${s.chargeGapPct.toFixed(1)}%`} | ${fmtWanPlain(s.personalDamage)} | ${fmtWanPlain(s.teamDps)}/s | ${s.relTeamPct.toFixed(1)}% |`
    );
  }

  lines.push("");
  lines.push(`#### 4. ${opts.focusOperatorName} 潜能与精炼收益阶梯`);
  lines.push("| 配置 | 说明 | 充能阈值 | 个人相对0+1 | 全队相对0+1 | 单步全队提升 |");
  lines.push("| :--- | :--- | :---: | :---: | :---: | :---: |");
  for (const p of opts.potentials) {
    lines.push(
      `| ${p.code} | ${p.title} | ${(p.requiredChargeEff * 100).toFixed(1)}% | ${p.relPersonalTo01Pct.toFixed(1)}% | ${p.relTeamTo01Pct.toFixed(1)}% | ${p.stepMarginalTeamPct != null ? `${p.stepMarginalTeamPct >= 0 ? "+" : ""}${p.stepMarginalTeamPct.toFixed(1)}%` : "-"} |`
    );
  }

  return lines.join("\n");
}

const SYNERGY_WEAPON_CANDIDATES: readonly string[] = [
  "wpn_pistol_0013", // 明日之星
  "wpn_funnel_0004", // 迷失荒野
  "wpn_sword_0026", // 遥望
  "wpn_sword_0012", // 热熔切割器
  "wpn_sword_0020", // 逐鳞3.0
  "wpn_lance_0014", // 曜夜的首演
  "wpn_lance_0011", // J.E.T.
  "wpn_lance_0016", // 黄金时代
  "wpn_lance_0017", // 甜美交易
  "wpn_lance_0018", // 突击流星
  "wpn_funnel_0016", // 四二式 肃阵
  "wpn_funnel_0018", // 联结点
];

function buildWeaponPoolForOptimizer(
  slot: OperatorCombatLoadout,
  includeWeapons: boolean
): string[] {
  if (!includeWeapons) return [slot.weaponId];
  const op = COMBAT_CATALOG.operators[slot.operatorName];
  if (!op) return [slot.weaponId];

  const pool = new Set<string>([slot.weaponId]);
  for (const wid of op.recommendedWeapons) {
    if (COMBAT_CATALOG.weapons[wid]) pool.add(wid);
  }
  for (const wid of SYNERGY_WEAPON_CANDIDATES) {
    const w = COMBAT_CATALOG.weapons[wid];
    if (w && w.weaponType === op.weaponType) pool.add(wid);
  }
  const topMatching = Object.values(COMBAT_CATALOG.weapons)
    .filter((w) => w.weaponType === op.weaponType && w.rarity >= 5)
    .sort((a, b) => b.rarity - a.rarity)
    .slice(0, 4);
  for (const w of topMatching) pool.add(w.id);

  return [...pool];
}

function simplicityLevelForTolerance(tolerancePct: number): PlannerSimplicityLevel {
  if (tolerancePct >= 14) return 3;
  if (tolerancePct >= 8) return 2;
  if (tolerancePct >= 3) return 1;
  return 0;
}

function computeArmorChargeScalar(slot: OperatorCombatLoadout): number {
  const forgeIdx = Math.max(0, Math.min(3, slot.equipForge ?? 3));
  let armorCharge = 0;
  for (const eqId of slot.equipIds) {
    const eq = COMBAT_CATALOG.t4Equips.find((e) => e.id === eqId);
    if (!eq) continue;
    for (const m of eq.mods) {
      if (m.attr === "UltimateSpGainScalar") {
        armorCharge += m.values[forgeIdx] ?? m.values[0] ?? 0;
      }
    }
  }
  return armorCharge;
}

function scoreSquadOnSimulation(
  squad: readonly OperatorCombatLoadout[],
  panels: Record<string, OperatorPanelStats>,
  sim: SingleModeSimulationResult,
  primaryCarryName: string,
  isHot: boolean,
  tolerancePct = 0,
  dpsFloor = 0
): number {
  const carryContrib = sim.byOperator.find(
    (c) => c.operatorName === primaryCarryName
  );
  const carryFiredUlt = (carryContrib?.casts.ult ?? 0) > 0;
  let metThresholds = 0;
  let metTolerantThresholds = 0;
  let headroomProgressBonus = 0;
  let tolerantShortfallPenalty = 0;
  let shortfallPenalty = 0;
  let excessChargePenalty = 0;
  let usp02Cnt = 0;
  let atb01Cnt = 0;

  for (const slot of squad) {
    const nm = slot.operatorName;
    const p = panels[nm];
    if (!p) continue;
    if (p.activeSuit?.id === "suit_usp02") usp02Cnt += 1;
    else if (p.activeSuit?.id === "suit_atb01") atb01Cnt += 1;

    const contrib = sim.byOperator.find((c) => c.operatorName === nm);
    const uCasts = contrib?.casts.ult ?? 0;
    const reqEff = isHot ? 1.0 : (sim.requiredChargeEffByOp[nm] ?? 1.0);
    const tolReqEff = isHot
      ? 1.0
      : computeTolerantChargeThreshold(
          sim.chargeBreakdownByOp[nm],
          reqEff,
          tolerancePct,
          "cold"
        );

    const armorCharge = computeArmorChargeScalar(slot);
    const innateChargeFloor = Math.max(1.0, p.ultChargeEff - armorCharge);

    if (uCasts === 0 && !isHot && nm !== primaryCarryName) {
      const excess = Math.max(0, p.ultChargeEff - innateChargeFloor);
      excessChargePenalty += excess * 40_000;
      continue;
    }

    if (p.ultChargeEff + 1e-6 >= reqEff && (uCasts > 0 || isHot)) {
      metThresholds += 1;
      if (tolerancePct > 0 && !isHot) {
        if (p.ultChargeEff + 1e-6 >= tolReqEff) {
          metTolerantThresholds += 1;
          headroomProgressBonus += 3_200_000;
        } else if (tolReqEff > reqEff + 1e-6) {
          const tolGap = tolReqEff - p.ultChargeEff;
          tolerantShortfallPenalty += tolGap * 1.8e7;
          const ratio =
            (p.ultChargeEff - reqEff) / Math.max(0.01, tolReqEff - reqEff);
          headroomProgressBonus += Math.max(0, Math.min(1, ratio)) * 1_200_000;
        }
      }
      // Never penalize innate weapon/passive charge efficiency as wasted armor charge
      const excessAboveSafe = Math.max(
        0,
        p.ultChargeEff - Math.max(tolReqEff, innateChargeFloor)
      );
      excessChargePenalty += excessAboveSafe * 65_000;
    } else {
      const gap = Math.max(0, reqEff - p.ultChargeEff);
      const w = nm === primaryCarryName ? 6e7 : 1.2e7;
      shortfallPenalty += gap * w + (uCasts === 0 ? 5e6 : 0);
    }
  }

  const dupAura =
    (Math.max(0, usp02Cnt - 1) + Math.max(0, atb01Cnt - 1)) * 220_000;

  const belowFloorPenalty =
    tolerancePct > 0 && dpsFloor > 0 && sim.dps + 1e-6 < dpsFloor
      ? (dpsFloor - sim.dps) * 2400 + 8_000_000
      : 0;

  return (
    (carryFiredUlt || isHot ? 1e9 : 0) +
    metThresholds * 2.5e7 +
    metTolerantThresholds * 2.8e6 +
    headroomProgressBonus -
    tolerantShortfallPenalty -
    shortfallPenalty -
    belowFloorPenalty +
    sim.dps * 280 +
    sim.burstAxis.dps * 12 -
    excessChargePenalty -
    dupAura
  );
}

/**
 * Flexible coordinate-descent optimizer supporting:
 * 1) Custom/imported rotation gear optimization (matching exact thresholds of `state.customTimeline`)
 * 2) Joint weapon + 4-piece gear optimization (including 3-piece suits and 2+2 mixed off-pieces)
 * 3) Anti-desync fault-tolerant gear headroom allocation bounded by `state.tolerancePct`
 */
export function optimizeSquadLoadoutsDirect(
  state: CombatPlannerState,
  opts: {
    presetTier?: "0+1" | "5+6";
    includeWeapons?: boolean;
    respectCustomTimeline?: boolean;
    ceilingSeedSquad?: CombatPlannerState["squad"];
  } = {}
): CombatPlannerState["squad"] {
  const working = opts.ceilingSeedSquad
    ? ([...opts.ceilingSeedSquad] as CombatPlannerState["squad"])
    : prepareWorkingSquadForTier(state.squad, opts.presetTier);
  const tolerancePct = Math.max(0, Math.min(25, state.tolerancePct ?? 0));
  const simLevel = simplicityLevelForTolerance(tolerancePct);
  const useCustom =
    Boolean(opts.respectCustomTimeline) &&
    state.customTimeline !== null &&
    state.customTimeline.length > 0;
  const fixedCustomMeta = useCustom
    ? normalizeCustomTimelineMeta(state.customTimeline!, state.startMode)
    : null;

  const primaryCarryName = resolvePrimaryCarryLoadout(working).operatorName;
  const slotOrder = [0, 1, 2, 3].sort((a, b) => {
    const prio = (s: OperatorCombatLoadout) =>
      s.operatorName === primaryCarryName
        ? 0
        : s.role === "sub_dps"
          ? 1
          : s.role === "battery"
            ? 2
            : 3;
    return prio(working[a]) - prio(working[b]);
  });

  // Measure baseline 0%-tolerance DPS floor from the seed squad
  const seedPanels = buildPanelsForSquad(working);
  const seedTrialState: CombatPlannerState = { ...state, squad: working };
  const seedMeta =
    fixedCustomMeta ??
    planAutoRotation(seedTrialState, seedPanels, state.startMode, undefined, 0);
  const seedSim = simulateMode(
    seedTrialState,
    seedPanels,
    seedMeta,
    state.startMode
  );
  const dpsFloor =
    tolerancePct > 0 ? seedSim.dps * (1 - tolerancePct / 100) : 0;

  const evalSquad = (candSquad: CombatPlannerState["squad"]): number => {
    const panels = buildPanelsForSquad(candSquad);
    const trialState: CombatPlannerState = { ...state, squad: candSquad };
    const meta =
      fixedCustomMeta ??
      planAutoRotation(
        trialState,
        panels,
        state.startMode,
        undefined,
        simLevel
      );
    const sim = simulateMode(trialState, panels, meta, state.startMode);
    return scoreSquadOnSimulation(
      candSquad,
      panels,
      sim,
      primaryCarryName,
      state.startMode === "hot",
      tolerancePct,
      dpsFloor
    );
  };

  // Build a second seed where non-primary teammates start with armor charge headroom
  // so joint weapon+gear search never gets trapped in a long-duration 100%-charge local minimum.
  const headroomSeed = working.map((slot) => {
    if (slot.operatorName === primaryCarryName || state.startMode === "hot") {
      return slot;
    }
    const cands = buildEquipCandidatesForSlot(slot, working);
    if (cands.length === 0) return slot;
    const targetEff = slot.role === "sub_dps" ? 1.25 : 1.45;
    const picked =
      cands.find((c) => c.panel.ultChargeEff >= targetEff) ??
      cands[cands.length - 1];
    return { ...slot, equipIds: picked.equipIds };
  }) as CombatPlannerState["squad"];

  const nonCarryFirstOrder = [0, 1, 2, 3].sort((a, b) => {
    const prio = (s: OperatorCombatLoadout) =>
      s.operatorName === primaryCarryName
        ? 3
        : s.role === "support" || s.role === "battery"
          ? 0
          : 1;
    return prio(working[a]) - prio(working[b]);
  });

  const runCoordinateDescent = (
    initialSeed: CombatPlannerState["squad"],
    firstPassOrder: readonly number[]
  ): { squad: CombatPlannerState["squad"]; score: number } => {
    let curBest = [...initialSeed] as CombatPlannerState["squad"];
    let curScore = evalSquad(curBest);

    for (let pass = 0; pass < 2; pass++) {
      let improved = false;
      const order = pass === 0 ? firstPassOrder : slotOrder;
      for (const sIdx of order) {
        const baseSlot = curBest[sIdx];
        const weapons = buildWeaponPoolForOptimizer(
          baseSlot,
          Boolean(opts.includeWeapons)
        );
        let slotBest = baseSlot;
        let slotBestScore = curScore;

        for (const wid of weapons) {
          const wSlot: OperatorCombatLoadout = {
            ...baseSlot,
            weaponId: wid,
            weaponLevel: Math.max(80, baseSlot.weaponLevel),
          };
          const equipCands = buildEquipCandidatesForSlot(wSlot, curBest);
          const minCandEff = equipCands.reduce(
            (acc, c) => Math.min(acc, c.panel.ultChargeEff),
            Infinity
          );
          const sampledCands =
            weapons.length > 1 && equipCands.length > 24
              ? equipCands.filter(
                  (c, idx) =>
                    idx < 14 ||
                    c.panel.ultChargeEff <= minCandEff + 0.002 ||
                    idx % 2 === 0
                )
              : equipCands;

          for (const c of sampledCands) {
            const trialSquad = [...curBest] as CombatPlannerState["squad"];
            trialSquad[sIdx] = { ...wSlot, equipIds: c.equipIds };
            const sc = evalSquad(trialSquad);
            if (sc > slotBestScore + 1) {
              slotBestScore = sc;
              slotBest = trialSquad[sIdx];
            }
          }
        }

        if (slotBest !== baseSlot) {
          curBest = [...curBest] as CombatPlannerState["squad"];
          curBest[sIdx] = slotBest;
          curScore = slotBestScore;
          improved = true;
        }
      }
      if (!improved) break;
    }

    return { squad: curBest, score: curScore };
  };

  const resPrimaryFirst = runCoordinateDescent(working, slotOrder);
  if (state.startMode === "hot") {
    return resPrimaryFirst.squad;
  }
  const resHeadroomFirst = runCoordinateDescent(
    headroomSeed,
    nonCarryFirstOrder
  );
  return resHeadroomFirst.score > resPrimaryFirst.score + 1
    ? resHeadroomFirst.squad
    : resPrimaryFirst.squad;
}
