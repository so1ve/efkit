import { useEffect, useMemo, useState } from "react";
import {
  AlertTriangle,
  Calculator,
  Check,
  CheckCircle2,
  Copy,
  Minus,
  Plus,
  RotateCcw,
  Sliders,
} from "lucide-react";
import {
  COMBAT_CATALOG,
  computeChargeGearTierTable,
  computePotentialRefineLadder,
  computeSuitSpreadsheet,
  computeTolerantChargeThreshold,
  computeWeaponSpreadsheet,
  evaluateCustomChargeFormula,
  formatSpBars,
  formatTheorycraftMarkdown,
  resolvePrimaryCarryLoadout,
  ROLE_LABELS,
  type CombatPlannerState,
  type CustomChargeCalcInput,
  type OperatorCombatLoadout,
  type OperatorPanelStats,
  type RotationStepSpec,
  type SingleModeSimulationResult,
} from "../lib/combat";
import {
  clearEfkitDrag,
  startEfkitDrag,
  type CombatSquadSlotDragPayload,
  type CombatSuitDragPayload,
  type CombatWeaponDragPayload,
} from "../lib/dnd";
import { DragGrip, useDraggable, useDropZone } from "./dnd";
import { OperatorAvatar } from "./OperatorAvatar";
import {
  formatWan,
  rarityColorVar,
  SegmentedControl,
  SwitchToggle,
} from "./OperatorControls";

type SheetSubTab = "charge_tiers" | "weapons" | "suits" | "potentials";
type MetricBasis = "personal" | "team";

const SUB_TAB_OPTIONS: readonly { value: SheetSubTab; label: string }[] = [
  { value: "charge_tiers", label: "充能挡位与速算" },
  { value: "weapons", label: "武器对比拉表" },
  { value: "suits", label: "套装散件拉表" },
  { value: "potentials", label: "潜能与精炼阶梯" },
];

const BASIS_OPTIONS: readonly { value: MetricBasis; label: string }[] = [
  { value: "personal", label: "个人伤害%" },
  { value: "team", label: "全队秒伤%" },
];

function deriveCalcSeedFromBreakdown(
  slot: OperatorCombatLoadout,
  simResult: SingleModeSimulationResult
): CustomChargeCalcInput {
  const nm = slot.operatorName;
  const brk = simResult.chargeBreakdownByOp[nm];
  const contrib = simResult.byOperator.find((c) => c.operatorName === nm);
  const comboCasts = Math.max(
    0,
    brk && brk.comboBase > 0
      ? Math.max(1, contrib?.casts.combo ?? Math.round(brk.comboBase / 10))
      : 0
  );
  const comboBaseEach =
    comboCasts > 0 && brk
      ? Math.round((brk.comboBase / comboCasts) * 10) / 10
      : nm === "别礼"
        ? 55
        : 10;

  return {
    ultCost: brk?.ultCost ?? 100,
    teamNetSpSpent: brk?.netSpSpent ?? 400,
    comboCasts,
    comboBaseEach,
    extraFlatBase: brk
      ? Math.round((brk.battleExtraBase + brk.refundBase) * 10) / 10
      : 0,
    ignoresTeamSp: nm === "别礼",
  };
}

type TheoryTabDropPayload =
  | CombatSquadSlotDragPayload
  | CombatWeaponDragPayload
  | CombatSuitDragPayload;

function TheorycraftOperatorTab({
  slot,
  idx,
  active,
  onSelect,
  onSwapSquadSlots,
  onDropWeaponOnSlot,
  onDropSuitOnSlot,
}: {
  slot: OperatorCombatLoadout;
  idx: number;
  active: boolean;
  onSelect: () => void;
  onSwapSquadSlots?: (fromIdx: number, toIdx: number) => void;
  onDropWeaponOnSlot?: (idx: number, payload: CombatWeaponDragPayload) => void;
  onDropSuitOnSlot?: (idx: number, payload: CombatSuitDragPayload) => void;
}) {
  const op = COMBAT_CATALOG.operators[slot.operatorName];
  const { dragProps } = useDraggable({
    disabled: !onSwapSquadSlots,
    payload: {
      channel: "combat-squad-slot",
      fromSlotIndex: idx,
      operatorName: slot.operatorName,
    },
  });
  const { isOver, canAccept, dropProps } = useDropZone<TheoryTabDropPayload>({
    accept: (p): p is TheoryTabDropPayload => {
      if (p.channel === "combat-squad-slot") {
        return Boolean(onSwapSquadSlots) && p.fromSlotIndex !== idx;
      }
      if (p.channel === "combat-weapon") {
        return Boolean(onDropWeaponOnSlot && op && op.weaponType === p.weaponType);
      }
      if (p.channel === "combat-suit") {
        return Boolean(onDropSuitOnSlot);
      }
      return false;
    },
    onDrop: (p) => {
      if (p.channel === "combat-squad-slot") {
        onSwapSquadSlots?.(p.fromSlotIndex, idx);
      } else if (p.channel === "combat-weapon") {
        onDropWeaponOnSlot?.(idx, p);
      } else if (p.channel === "combat-suit") {
        onDropSuitOnSlot?.(idx, p);
      }
    },
  });

  return (
    <button
      type="button"
      {...dragProps}
      {...dropProps}
      onClick={onSelect}
      className={`inline-flex h-8 cursor-grab select-none items-center gap-1.5 rounded border px-2.5 text-xs transition-all active:cursor-grabbing ${
        isOver
          ? "border-[var(--accent)] bg-[var(--accent-bg)] ring-2 ring-[var(--accent-bright)] font-bold text-[var(--ink)]"
          : canAccept
            ? "border-dashed border-[var(--accent)] bg-[var(--surface-subtle)] font-semibold text-[var(--ink)]"
            : active
              ? "border-[var(--accent)] bg-[var(--accent-bg)] font-bold text-[var(--ink)]"
              : "border-[var(--border)] bg-[var(--surface-subtle)] font-medium text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
      }`}
    >
      <span className="font-display-num text-[11px] text-[var(--ink-muted)]">
        0{idx + 1}
      </span>
      <OperatorAvatar name={slot.operatorName} size="xs" />
      <span>{slot.operatorName}</span>
    </button>
  );
}

export function CombatTheorycraftPanel({
  state,
  panels,
  simResult,
  timelineSteps,
  focusSlotIndex,
  onSelectFocusSlot,
  onSwapSquadSlots,
  onDropWeaponOnSlot,
  onDropSuitOnSlot,
  onChangeSlot,
  onAutoOptimizeTeamGear,
}: {
  state: CombatPlannerState;
  panels: Record<string, OperatorPanelStats>;
  simResult: SingleModeSimulationResult;
  timelineSteps: readonly RotationStepSpec[];
  focusSlotIndex?: number;
  onSelectFocusSlot?: (slotIdx: number) => void;
  onSwapSquadSlots?: (fromIdx: number, toIdx: number) => void;
  onDropWeaponOnSlot?: (idx: number, payload: CombatWeaponDragPayload) => void;
  onDropSuitOnSlot?: (idx: number, payload: CombatSuitDragPayload) => void;
  onChangeSlot: (
    slotIdx: number,
    nextSlot: OperatorCombatLoadout,
    label: string
  ) => void;
  onAutoOptimizeTeamGear: () => void;
}) {
  const defaultCarryIdx = useMemo(() => {
    const carryName = resolvePrimaryCarryLoadout(state.squad).operatorName;
    const found = state.squad.findIndex((s) => s.operatorName === carryName);
    return found >= 0 ? found : 0;
  }, [state.squad]);

  const [internalSlotIdx, setInternalSlotIdx] = useState(defaultCarryIdx);
  const activeSlotIdx =
    focusSlotIndex != null && focusSlotIndex >= 0 && focusSlotIndex < 4
      ? focusSlotIndex
      : internalSlotIdx;

  const setActiveSlotIdx = (idx: number) => {
    setInternalSlotIdx(idx);
    onSelectFocusSlot?.(idx);
  };

  const [subTab, setSubTab] = useState<SheetSubTab>("weapons");
  const [copiedMd, setCopiedMd] = useState(false);

  const focusSlot = state.squad[activeSlotIdx] ?? state.squad[0];
  const focusPanel = panels[focusSlot.operatorName];
  const isCarryRole =
    focusSlot.role === "main_dps" || focusSlot.role === "sub_dps";

  const [metricBasis, setMetricBasis] = useState<MetricBasis>(
    isCarryRole ? "personal" : "team"
  );

  useEffect(() => {
    setMetricBasis(isCarryRole ? "personal" : "team");
  }, [activeSlotIdx, focusSlot.operatorName, isCarryRole]);

  const [calcInput, setCalcInput] = useState<CustomChargeCalcInput>(() =>
    deriveCalcSeedFromBreakdown(focusSlot, simResult)
  );

  useEffect(() => {
    setCalcInput(deriveCalcSeedFromBreakdown(focusSlot, simResult));
  }, [
    focusSlot.operatorName,
    focusSlot.potential,
    simResult.durationSeconds,
    simResult.spConsumedTotal,
    state.startMode,
  ]);

  const calcOutput = useMemo(
    () => evaluateCustomChargeFormula(calcInput),
    [calcInput]
  );

  // Lazy-compute active table (and compute all 3 only when copying Markdown)
  const chargeTierRows = useMemo(
    () =>
      subTab === "charge_tiers"
        ? computeChargeGearTierTable(state, activeSlotIdx, timelineSteps)
        : [],
    [subTab, state, activeSlotIdx, timelineSteps]
  );

  const weaponRows = useMemo(
    () =>
      subTab === "weapons"
        ? computeWeaponSpreadsheet(state, activeSlotIdx, timelineSteps)
        : [],
    [subTab, state, activeSlotIdx, timelineSteps]
  );

  const suitRows = useMemo(
    () =>
      subTab === "suits"
        ? computeSuitSpreadsheet(state, activeSlotIdx, timelineSteps)
        : [],
    [subTab, state, activeSlotIdx, timelineSteps]
  );

  const potentialRows = useMemo(
    () =>
      subTab === "potentials"
        ? computePotentialRefineLadder(state, activeSlotIdx, timelineSteps)
        : [],
    [subTab, state, activeSlotIdx, timelineSteps]
  );

  const anyThresholdDeficit = useMemo(
    () =>
      state.startMode === "cold" &&
      state.squad.some((s) => {
        const p = panels[s.operatorName];
        const req = simResult.requiredChargeEffByOp[s.operatorName] ?? 1.0;
        return p ? p.ultChargeEff + 1e-6 < req : false;
      }),
    [state.startMode, state.squad, panels, simResult.requiredChargeEffByOp]
  );

  const handleCopyMarkdown = async () => {
    const weapons =
      weaponRows.length > 0
        ? weaponRows
        : computeWeaponSpreadsheet(state, activeSlotIdx, timelineSteps);
    const suits =
      suitRows.length > 0
        ? suitRows
        : computeSuitSpreadsheet(state, activeSlotIdx, timelineSteps);
    const potentials =
      potentialRows.length > 0
        ? potentialRows
        : computePotentialRefineLadder(state, activeSlotIdx, timelineSteps);

    const md = formatTheorycraftMarkdown({
      squad: state.squad,
      panels,
      simResult,
      focusOperatorName: focusSlot.operatorName,
      weapons,
      suits,
      potentials,
    });
    try {
      await navigator.clipboard.writeText(md);
      setCopiedMd(true);
      setTimeout(() => setCopiedMd(false), 1800);
    } catch {
      // Ignore clipboard permission failure
    }
  };

  return (
    <div className="space-y-3">
      {/* Section 1: Squad-Wide Exact Charge Threshold & Base Energy Ledger */}
      <section className="rounded-md border border-[var(--border)] bg-[var(--surface)] p-3.5">
        <div className="mb-2.5 flex flex-wrap items-center justify-between gap-2">
          <div className="flex flex-wrap items-center gap-2">
            <h3 className="text-sm font-bold text-[var(--ink)]">
              全队充能阈值与回能拆解
            </h3>
            <span className="rounded bg-[var(--surface-subtle)] px-2 py-0.5 text-[11px] font-medium tabular-nums text-[var(--ink-secondary)]">
              公式：所需充能 = 大招能量 / (净耗格数×6.5 + 战技额外 + 连携回能)
            </span>
          </div>

          <div className="flex flex-wrap items-center gap-1.5">
            {anyThresholdDeficit && (
              <button
                type="button"
                onClick={onAutoOptimizeTeamGear}
                className="inline-flex h-7 items-center gap-1 rounded border border-[var(--accent)] bg-[var(--accent-bg)] px-2.5 text-xs font-bold text-[var(--ink)] hover:brightness-95"
              >
                <Sliders className="h-3 w-3" />
                <span>一键补齐充能缺口</span>
              </button>
            )}

            <button
              type="button"
              onClick={handleCopyMarkdown}
              className="inline-flex h-7 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2.5 text-xs font-semibold text-[var(--ink-secondary)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
            >
              {copiedMd ? (
                <>
                  <Check className="h-3.5 w-3.5 text-[var(--ok)]" />
                  <span className="text-[var(--ok)]">已复制 Markdown</span>
                </>
              ) : (
                <>
                  <Copy className="h-3.5 w-3.5" />
                  <span>复制 Markdown 拉表</span>
                </>
              )}
            </button>
          </div>
        </div>

        <div className="overflow-x-auto">
          <table className="w-full min-w-[780px] border-collapse text-xs tabular-nums">
            <thead>
              <tr className="border-b border-[var(--border)] bg-[var(--surface-subtle)]/75 text-left text-[11px] font-semibold text-[var(--ink-muted)]">
                <th className="px-2.5 py-2">干员 / 定位</th>
                <th className="px-2 py-2 text-right">大招能量</th>
                <th className="px-2 py-2 text-right">全队耗技转化</th>
                <th className="px-2 py-2 text-right">战技/派生回能</th>
                <th className="px-2 py-2 text-right">连携/返能</th>
                <th className="px-2 py-2 text-right">总基础能</th>
                <th className="px-2 py-2 text-right">精确充能阈值</th>
                <th className="px-2 py-2 text-right">
                  {(state.tolerancePct ?? 0) > 0
                    ? `容错阈值 (${state.tolerancePct}%)`
                    : "少1战技容错"}
                </th>
                <th className="px-2 py-2 text-right">当前面板充能</th>
                <th className="px-2.5 py-2 text-right">达标状态 / 满能时刻</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-[var(--border-subtle)]">
              {state.squad.map((slot, idx) => {
                const nm = slot.operatorName;
                const p = panels[nm];
                const brk = simResult.chargeBreakdownByOp[nm];
                if (!p || !brk) return null;

                const isSelected = idx === activeSlotIdx;
                const isHot = state.startMode === "hot";
                const diffPct =
                  (p.ultChargeEff - brk.requiredChargeEff) * 100;
                const passed = isHot || diffPct >= -1e-4;
                const readyTime = simResult.ultReadyTimeByOp[nm];
                const tolPct = state.tolerancePct ?? 0;
                const activeToleranceThreshold =
                  tolPct > 0
                    ? computeTolerantChargeThreshold(
                        brk,
                        brk.requiredChargeEff,
                        tolPct,
                        state.startMode
                      )
                    : brk.minusOneBattleThreshold;
                const survivesMinusOne =
                  activeToleranceThreshold != null &&
                  p.ultChargeEff + 1e-6 >= activeToleranceThreshold;

                return (
                  <tr
                    key={`thr-${idx}-${nm}`}
                    onClick={() => {
                      setActiveSlotIdx(idx);
                    }}
                    className={`cursor-pointer transition-colors ${
                      isSelected
                        ? "bg-[var(--accent-bg)]/45"
                        : "hover:bg-[var(--surface-subtle)]/60"
                    }`}
                  >
                    <td className="px-2.5 py-2">
                      <div className="flex items-center gap-2">
                        <OperatorAvatar name={nm} size="xs" />
                        <span className="font-bold text-[var(--ink)]">{nm}</span>
                        <span className="rounded bg-[var(--surface-subtle)] px-1.5 py-0.2 text-[10px] text-[var(--ink-muted)]">
                          {ROLE_LABELS[slot.role]}
                        </span>
                      </div>
                    </td>
                    <td className="px-2 py-2 text-right font-semibold text-[var(--ink)]">
                      {brk.ultCost}
                    </td>
                    <td className="px-2 py-2 text-right text-[var(--ink-secondary)]">
                      {brk.ignoresTeamSpConvert ? (
                        <span className="text-[11px] text-[var(--ink-muted)]">
                          不吃耗技
                        </span>
                      ) : isHot ? (
                        "—"
                      ) : (
                        <span
                          title={`蓄能期全队净耗 ${formatSpBars(brk.netSpSpent)}技力`}
                        >
                          +{brk.spConvertBase.toFixed(1)}
                          <span className="ml-1 text-[10px] text-[var(--ink-muted)]">
                            (耗{formatSpBars(brk.netSpSpent)})
                          </span>
                        </span>
                      )}
                    </td>
                    <td className="px-2 py-2 text-right text-[var(--ink-secondary)]">
                      {isHot
                        ? "—"
                        : brk.battleExtraBase > 0
                          ? `+${brk.battleExtraBase.toFixed(1)}`
                          : "0.0"}
                    </td>
                    <td className="px-2 py-2 text-right text-[var(--ink-secondary)]">
                      {isHot
                        ? "—"
                        : brk.comboBase + brk.refundBase > 0
                          ? `+${(brk.comboBase + brk.refundBase).toFixed(1)}`
                          : "0.0"}
                    </td>
                    <td className="px-2 py-2 text-right font-semibold text-[var(--ink)]">
                      {isHot ? "满能进战" : brk.totalBase.toFixed(1)}
                    </td>
                    <td className="px-2 py-2 text-right font-display-num text-sm font-bold text-[var(--ink)]">
                      {isHot
                        ? "100.0%"
                        : `${(brk.requiredChargeEff * 100).toFixed(1)}%`}
                    </td>
                    <td className="px-2 py-2 text-right text-[var(--ink-secondary)]">
                      {!isHot && activeToleranceThreshold != null ? (
                        <span
                          className={
                            survivesMinusOne
                              ? "font-semibold text-[var(--ok)]"
                              : tolPct > 0
                                ? "font-semibold text-[var(--warn)]"
                                : "text-[var(--ink-muted)]"
                          }
                        >
                          {(activeToleranceThreshold * 100).toFixed(1)}%
                        </span>
                      ) : (
                        "—"
                      )}
                    </td>
                    <td className="px-2 py-2 text-right font-display-num text-sm font-bold text-[var(--ink)]">
                      {(p.ultChargeEff * 100).toFixed(1)}%
                    </td>
                    <td className="px-2.5 py-2 text-right">
                      {isHot ? (
                        <span className="text-[11px] font-semibold text-[var(--ok)]">
                          0.0s 满能
                        </span>
                      ) : passed ? (
                        <span className="inline-flex items-center justify-end gap-1 font-semibold text-[var(--ok)]">
                          <CheckCircle2 className="h-3.5 w-3.5" />
                          <span>
                            余 +{Math.max(0, diffPct).toFixed(1)}%
                            {readyTime != null
                              ? ` (${readyTime.toFixed(1)}s满)`
                              : ""}
                          </span>
                        </span>
                      ) : (
                        <span className="inline-flex items-center justify-end gap-1 font-bold text-[var(--warn)]">
                          <AlertTriangle className="h-3.5 w-3.5" />
                          <span>缺 {Math.abs(diffPct).toFixed(1)}%</span>
                        </span>
                      )}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      </section>

      {/* Section 2: Single-Operator Theorycraft Comparison Sheets */}
      <section className="rounded-md border border-[var(--border)] bg-[var(--surface)] p-3.5">
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-2.5">
          {/* Operator Focus Tabs (Draggable & Droppable for Gear/Weapon Rows) */}
          <div className="flex flex-wrap items-center gap-1.5">
            {state.squad.map((slot, idx) => (
              <TheorycraftOperatorTab
                key={`sheet-op-${idx}`}
                slot={slot}
                idx={idx}
                active={idx === activeSlotIdx}
                onSelect={() => setActiveSlotIdx(idx)}
                onSwapSquadSlots={onSwapSquadSlots}
                onDropWeaponOnSlot={onDropWeaponOnSlot}
                onDropSuitOnSlot={onDropSuitOnSlot}
              />
            ))}
          </div>

          {/* Sub-Sheet Switcher + Metric Basis */}
          <div className="flex flex-wrap items-center gap-2">
            {(subTab === "weapons" ||
              subTab === "suits" ||
              subTab === "potentials") && (
              <SegmentedControl
                value={metricBasis}
                options={BASIS_OPTIONS}
                ariaLabel="拉表对比口径"
                onChange={setMetricBasis}
              />
            )}

            <SegmentedControl
              value={subTab}
              options={SUB_TAB_OPTIONS}
              ariaLabel="切换拉表维度"
              onChange={setSubTab}
            />
          </div>
        </div>

        {/* Sub-Tab A: Charge Gear Tiers + Custom Loop Formula Calculator */}
        {subTab === "charge_tiers" && (
          <div className="mt-3 grid grid-cols-1 gap-3 lg:grid-cols-12">
            <div className="overflow-x-auto lg:col-span-8">
              <table className="w-full min-w-[560px] border-collapse text-xs tabular-nums">
                <thead>
                  <tr className="border-b border-[var(--border)] bg-[var(--surface-subtle)]/75 text-left text-[11px] font-semibold text-[var(--ink-muted)]">
                    <th className="px-2.5 py-2">套装与充能散件方案</th>
                    <th className="px-2 py-2 text-right">充能效率</th>
                    <th className="px-2 py-2 text-right">阈值</th>
                    <th className="px-2 py-2 text-right">面板攻</th>
                    <th className="px-2 py-2 text-right">个人总伤</th>
                    <th className="px-2 py-2 text-right">全队秒伤 (相对阈值最优)</th>
                    <th className="px-2 py-2 text-right">操作</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-[var(--border-subtle)]">
                  {chargeTierRows.map((row) => (
                    <tr
                      key={row.key}
                      draggable
                      onDragStart={(e) =>
                        startEfkitDrag(e, {
                          channel: "combat-suit",
                          suitId: row.key,
                          suitName: `${row.suitLabel} (${(row.chargeEff * 100).toFixed(1)}%)`,
                          equipIds: [...row.equipIds],
                        })
                      }
                      onDragEnd={clearEfkitDrag}
                      className={
                        row.isCurrent
                          ? "bg-[var(--accent-bg)]/45"
                          : row.isOptimalForThreshold
                            ? "bg-[var(--ok-bg)]/35"
                            : "hover:bg-[var(--surface-subtle)]/50"
                      }
                    >
                      <td className="px-2.5 py-2">
                        <div className="flex flex-wrap items-center gap-1.5">
                          <DragGrip title="拖动此配装方案到干员卡片或号位标签即可套用" />
                          <span className="font-bold text-[var(--ink)]">
                            {row.suitLabel}
                          </span>
                          {row.isOptimalForThreshold && (
                            <span className="rounded bg-[var(--ok-bg)] px-1.5 py-0.2 text-[10px] font-bold text-[var(--ok)]">
                              阈值最优
                            </span>
                          )}
                          {row.isCurrent && (
                            <span className="rounded bg-[var(--accent-bright)] px-1.5 py-0.2 text-[10px] font-bold text-[var(--accent-ink)]">
                              当前
                            </span>
                          )}
                        </div>
                        <div className="mt-0.5 text-[11px] text-[var(--ink-muted)]">
                          {row.offPieceNote}
                        </div>
                      </td>
                      <td className="px-2 py-2 text-right font-display-num text-sm font-bold text-[var(--ink)]">
                        {(row.chargeEff * 100).toFixed(1)}%
                      </td>
                      <td className="px-2 py-2 text-right">
                        {row.meetsThreshold ? (
                          <span className="font-semibold text-[var(--ok)]">
                            {row.meetsMinusOneBattle ? "高容错" : "达标"}
                          </span>
                        ) : (
                          <span className="font-semibold text-[var(--warn)]">
                            缺{" "}
                            {(
                              (row.requiredChargeEff - row.chargeEff) *
                              100
                            ).toFixed(1)}
                            %
                          </span>
                        )}
                      </td>
                      <td className="px-2 py-2 text-right text-[var(--ink-secondary)]">
                        {row.panelAtk.toLocaleString()}
                      </td>
                      <td className="px-2 py-2 text-right font-semibold text-[var(--ink)]">
                        {formatWan(row.personalDamage)}
                      </td>
                      <td className="px-2 py-2 text-right">
                        <span className="font-bold text-[var(--ink)]">
                          {formatWan(row.teamDps)}/s
                        </span>
                        <span className="ml-1.5 text-[11px] font-semibold text-[var(--ink-secondary)]">
                          ({row.relTeamDpsPct.toFixed(1)}%)
                        </span>
                      </td>
                      <td className="px-2 py-2 text-right">
                        {row.isCurrent ? (
                          <span className="text-[11px] font-semibold text-[var(--ink-muted)]">
                            使用中
                          </span>
                        ) : (
                          <button
                            type="button"
                            onClick={() =>
                              onChangeSlot(
                                activeSlotIdx,
                                { ...focusSlot, equipIds: row.equipIds },
                                `切换「${focusSlot.operatorName}」至 ${row.suitLabel} (${(row.chargeEff * 100).toFixed(1)}%充能)`
                              )
                            }
                            className="inline-flex h-6 items-center rounded border border-[var(--border)] bg-[var(--surface)] px-2 text-[11px] font-semibold text-[var(--ink)] hover:border-[var(--accent)] hover:bg-[var(--accent-bg)]"
                          >
                            换上
                          </button>
                        )}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>

            {/* Interactive Custom Rotation Threshold Calculator */}
            <div className="rounded border border-[var(--border)] bg-[var(--surface-subtle)]/55 p-3 lg:col-span-4">
              <div className="mb-2 flex items-center justify-between gap-2">
                <span className="inline-flex items-center gap-1.5 text-xs font-bold text-[var(--ink)]">
                  <Calculator className="h-3.5 w-3.5 text-[var(--accent)]" />
                  <span>自定义循环阈值速算</span>
                </span>
                <button
                  type="button"
                  onClick={() =>
                    setCalcInput(deriveCalcSeedFromBreakdown(focusSlot, simResult))
                  }
                  className="inline-flex h-6 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface)] px-2 text-[11px] font-medium text-[var(--ink-secondary)] hover:text-[var(--ink)]"
                >
                  <RotateCcw className="h-3 w-3" />
                  <span>同步当前轴</span>
                </button>
              </div>

              <div className="space-y-2 text-xs tabular-nums">
                <div className="grid grid-cols-2 gap-2">
                  <label className="flex h-8 items-center justify-between rounded border border-[var(--border)] bg-[var(--surface)] px-2">
                    <span className="text-[11px] text-[var(--ink-muted)]">
                      大招能量
                    </span>
                    <input
                      type="number"
                      min={10}
                      max={300}
                      step={5}
                      value={calcInput.ultCost}
                      aria-label="速算大招能量"
                      onChange={(e) =>
                        setCalcInput((p) => ({
                          ...p,
                          ultCost: Number(e.target.value) || 80,
                        }))
                      }
                      className="w-14 bg-transparent text-right font-bold text-[var(--ink)] focus:outline-none"
                    />
                  </label>

                  <label className="flex h-8 items-center justify-between rounded border border-[var(--border)] bg-[var(--surface)] px-2">
                    <span className="text-[11px] text-[var(--ink-muted)]">
                      不吃耗技
                    </span>
                    <SwitchToggle
                      checked={calcInput.ignoresTeamSp}
                      ariaLabel="不吃全队耗技转化"
                      onChange={(ignoresTeamSp) =>
                        setCalcInput((p) => ({ ...p, ignoresTeamSp }))
                      }
                    />
                  </label>
                </div>

                {!calcInput.ignoresTeamSp && (
                  <div className="flex h-8 items-center justify-between rounded border border-[var(--border)] bg-[var(--surface)] px-2">
                    <span className="text-[11px] text-[var(--ink-muted)]">
                      全队净耗格数 (+{calcOutput.spConvertBase.toFixed(1)}能)
                    </span>
                    <div className="inline-flex items-center gap-1">
                      <button
                        type="button"
                        onClick={() =>
                          setCalcInput((p) => ({
                            ...p,
                            teamNetSpSpent: Math.max(0, p.teamNetSpSpent - 100),
                          }))
                        }
                        className="inline-flex h-5 w-5 items-center justify-center rounded border border-[var(--border)] bg-[var(--surface-subtle)]"
                      >
                        <Minus className="h-3 w-3" />
                      </button>
                      <input
                        type="number"
                        min={0}
                        max={25}
                        step={0.5}
                        value={Math.round(calcInput.teamNetSpSpent / 10) / 10}
                        aria-label="全队净耗技力格数"
                        onChange={(e) =>
                          setCalcInput((p) => ({
                            ...p,
                            teamNetSpSpent: Math.max(
                              0,
                              Math.round((Number(e.target.value) || 0) * 100)
                            ),
                          }))
                        }
                        className="w-11 bg-transparent text-center font-bold text-[var(--ink)] focus:outline-none"
                      />
                      <span className="text-[11px] text-[var(--ink-muted)]">
                        格
                      </span>
                      <button
                        type="button"
                        onClick={() =>
                          setCalcInput((p) => ({
                            ...p,
                            teamNetSpSpent: p.teamNetSpSpent + 100,
                          }))
                        }
                        className="inline-flex h-5 w-5 items-center justify-center rounded border border-[var(--border)] bg-[var(--surface-subtle)]"
                      >
                        <Plus className="h-3 w-3" />
                      </button>
                    </div>
                  </div>
                )}

                <div className="grid grid-cols-2 gap-2">
                  <div className="flex h-8 items-center justify-between rounded border border-[var(--border)] bg-[var(--surface)] px-2">
                    <span className="text-[11px] text-[var(--ink-muted)]">
                      连携次数
                    </span>
                    <div className="inline-flex items-center gap-1">
                      <button
                        type="button"
                        onClick={() =>
                          setCalcInput((p) => ({
                            ...p,
                            comboCasts: Math.max(0, p.comboCasts - 1),
                          }))
                        }
                        className="inline-flex h-5 w-5 items-center justify-center rounded border border-[var(--border)] bg-[var(--surface-subtle)]"
                      >
                        <Minus className="h-3 w-3" />
                      </button>
                      <span className="w-5 text-center font-bold">
                        {calcInput.comboCasts}
                      </span>
                      <button
                        type="button"
                        onClick={() =>
                          setCalcInput((p) => ({
                            ...p,
                            comboCasts: p.comboCasts + 1,
                          }))
                        }
                        className="inline-flex h-5 w-5 items-center justify-center rounded border border-[var(--border)] bg-[var(--surface-subtle)]"
                      >
                        <Plus className="h-3 w-3" />
                      </button>
                    </div>
                  </div>

                  <label className="flex h-8 items-center justify-between rounded border border-[var(--border)] bg-[var(--surface)] px-2">
                    <span className="text-[11px] text-[var(--ink-muted)]">
                      单次连携能
                    </span>
                    <input
                      type="number"
                      min={0}
                      max={100}
                      step={5}
                      value={calcInput.comboBaseEach}
                      aria-label="单次连携基础回能"
                      onChange={(e) =>
                        setCalcInput((p) => ({
                          ...p,
                          comboBaseEach: Math.max(
                            0,
                            Number(e.target.value) || 0
                          ),
                        }))
                      }
                      className="w-12 bg-transparent text-right font-bold text-[var(--ink)] focus:outline-none"
                    />
                  </label>
                </div>

                <label className="flex h-8 items-center justify-between rounded border border-[var(--border)] bg-[var(--surface)] px-2">
                  <span className="text-[11px] text-[var(--ink-muted)]">
                    战技/天赋额外回能
                  </span>
                  <input
                    type="number"
                    min={0}
                    max={300}
                    step={5}
                    value={calcInput.extraFlatBase}
                    aria-label="战技或天赋额外基础回能"
                    onChange={(e) =>
                      setCalcInput((p) => ({
                        ...p,
                        extraFlatBase: Math.max(
                          0,
                          Number(e.target.value) || 0
                        ),
                      }))
                    }
                    className="w-14 bg-transparent text-right font-bold text-[var(--ink)] focus:outline-none"
                  />
                </label>

                <div className="rounded border border-[var(--accent)]/55 bg-[var(--surface)] p-2.5">
                  <div className="flex items-baseline justify-between">
                    <span className="text-[11px] text-[var(--ink-muted)]">
                      总基础回能 {calcOutput.totalBaseUsp.toFixed(1)} → 所需充能
                    </span>
                    <span className="font-display-num text-lg font-bold text-[var(--ink)]">
                      {(calcOutput.requiredChargeEff * 100).toFixed(1)}%
                    </span>
                  </div>

                  {focusPanel && (
                    <div className="mt-1 flex items-center justify-between border-t border-[var(--border-subtle)] pt-1 text-[11px]">
                      <span className="text-[var(--ink-secondary)]">
                        {focusSlot.operatorName}当前{" "}
                        {(focusPanel.ultChargeEff * 100).toFixed(1)}%
                      </span>
                      {focusPanel.ultChargeEff + 1e-6 >=
                      calcOutput.requiredChargeEff ? (
                        <span className="font-semibold text-[var(--ok)]">
                          已超出 +
                          {(
                            (focusPanel.ultChargeEff -
                              calcOutput.requiredChargeEff) *
                            100
                          ).toFixed(1)}
                          %
                        </span>
                      ) : (
                        <span className="font-bold text-[var(--warn)]">
                          还差{" "}
                          {(
                            (calcOutput.requiredChargeEff -
                              focusPanel.ultChargeEff) *
                            100
                          ).toFixed(1)}
                          %
                        </span>
                      )}
                    </div>
                  )}

                  {calcOutput.minusOneBattleEff != null && (
                    <div className="mt-0.5 flex items-center justify-between text-[11px] text-[var(--ink-muted)]">
                      <span>少打 1 次战技容错阈值</span>
                      <span className="font-semibold text-[var(--ink-secondary)]">
                        {(calcOutput.minusOneBattleEff * 100).toFixed(1)}%
                      </span>
                    </div>
                  )}
                </div>
              </div>
            </div>
          </div>
        )}

        {/* Sub-Tab B: Weapon Spreadsheet (Signature R1 = 100.0% Baseline) */}
        {subTab === "weapons" && (
          <div className="mt-3 overflow-x-auto">
            <table className="w-full min-w-[780px] border-collapse text-xs tabular-nums">
              <thead>
                <tr className="border-b border-[var(--border)] bg-[var(--surface-subtle)]/75 text-left text-[11px] font-semibold text-[var(--ink-muted)]">
                  <th className="px-2.5 py-2">武器 (以专武精1为 100% 基准)</th>
                  <th className="px-2 py-2 text-right">精1 攻 / 充能</th>
                  <th className="px-2 py-2 text-right">
                    精1 {metricBasis === "personal" ? "个人伤" : "全队秒伤"}
                  </th>
                  <th className="w-44 px-2.5 py-2">精1 相对专武百分比</th>
                  <th className="px-2 py-2 text-right">
                    满精 {metricBasis === "personal" ? "个人伤" : "全队秒伤"} (相对%)
                  </th>
                  <th className="px-2 py-2 text-right">满精提升</th>
                  <th className="px-2.5 py-2 text-right">换装测试</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-[var(--border-subtle)]">
                {weaponRows.map((w) => {
                  const r1Pct =
                    metricBasis === "personal"
                      ? w.relPersonalR1Pct
                      : w.relTeamR1Pct;
                  const r6Pct =
                    metricBasis === "personal"
                      ? w.relPersonalR6Pct
                      : w.relTeamR6Pct;
                  const gainPct =
                    metricBasis === "personal"
                      ? w.refinePersonalGainPct
                      : w.refineTeamGainPct;
                  const maxBar = Math.max(
                    115,
                    ...weaponRows.map((x) =>
                      metricBasis === "personal"
                        ? x.relPersonalR6Pct
                        : x.relTeamR6Pct
                    )
                  );
                  const r1Width = Math.max(
                    4,
                    Math.min(100, (r1Pct / maxBar) * 100)
                  );

                  const focusOpWeaponType =
                    COMBAT_CATALOG.operators[focusSlot.operatorName]
                      ?.weaponType ?? 1;
                  return (
                    <tr
                      key={w.weaponId}
                      draggable
                      onDragStart={(e) =>
                        startEfkitDrag(
                          e,
                          {
                            channel: "combat-weapon",
                            weaponId: w.weaponId,
                            weaponName: w.weaponName,
                            weaponType: focusOpWeaponType,
                          },
                          {
                            kind: "pill",
                            badge: "武器",
                            label: w.weaponName,
                            iconUrl: w.icon,
                          }
                        )
                      }
                      onDragEnd={clearEfkitDrag}
                      className={
                        w.isCurrent
                          ? "bg-[var(--accent-bg)]/45"
                          : "hover:bg-[var(--surface-subtle)]/50"
                      }
                    >
                      <td className="px-2.5 py-2">
                        <div className="flex items-center gap-1.5">
                          <DragGrip title="拖动武器到兼容干员卡片或标签即可换上" />
                          <img
                            src={w.icon}
                            alt={w.weaponName}
                            draggable={false}
                            className="h-6 w-6 shrink-0 rounded-xs bg-[var(--surface-subtle)] object-contain"
                          />
                          <div className="min-w-0">
                            <div className="flex flex-wrap items-center gap-1">
                              <span className="font-bold text-[var(--ink)]">
                                {w.weaponName}
                              </span>
                              <span
                                className="text-[11px] font-semibold"
                                style={{ color: rarityColorVar(w.rarity) }}
                              >
                                {w.rarity}★
                              </span>
                              {w.isSignature && (
                                <span className="rounded bg-[var(--accent-bg)] px-1 py-0.2 text-[10px] font-bold text-[var(--ink)]">
                                  专武基准
                                </span>
                              )}
                              {w.isCurrent && (
                                <span className="rounded bg-[var(--ink)] px-1 py-0.2 text-[10px] font-bold text-[var(--surface)]">
                                  当前
                                </span>
                              )}
                            </div>
                          </div>
                        </div>
                      </td>

                      <td className="px-2 py-2 text-right text-[var(--ink-secondary)]">
                        <div>{w.panelAtkR1.toLocaleString()}</div>
                        <div
                          className={`text-[10px] ${
                            w.meetsThresholdR1
                              ? "text-[var(--ink-muted)]"
                              : "font-semibold text-[var(--warn)]"
                          }`}
                        >
                          {(w.chargeEffR1 * 100).toFixed(1)}%
                          {!w.meetsThresholdR1 ? " 缺充能" : ""}
                        </div>
                      </td>

                      <td className="px-2 py-2 text-right font-semibold text-[var(--ink)]">
                        {metricBasis === "personal"
                          ? formatWan(w.personalDmgR1)
                          : `${formatWan(w.teamDpsR1)}/s`}
                      </td>

                      <td className="px-2.5 py-2">
                        <div className="flex items-center gap-2">
                          <div className="h-2.5 flex-1 overflow-hidden rounded-full bg-[var(--surface-subtle)]">
                            <div
                              className={`h-full rounded-full ${
                                w.isSignature
                                  ? "bg-[var(--accent-bright)]"
                                  : "bg-[var(--cat-op)]"
                              }`}
                              style={{ width: `${r1Width}%` }}
                            />
                          </div>
                          <span className="w-12 text-right font-display-num text-xs font-bold text-[var(--ink)]">
                            {r1Pct.toFixed(1)}%
                          </span>
                        </div>
                      </td>

                      <td className="px-2 py-2 text-right">
                        <span className="font-semibold text-[var(--ink)]">
                          {metricBasis === "personal"
                            ? formatWan(w.personalDmgR6)
                            : `${formatWan(w.teamDpsR6)}/s`}
                        </span>
                        <span className="ml-1 text-[11px] font-semibold text-[var(--ink-secondary)]">
                          ({r6Pct.toFixed(1)}%)
                        </span>
                      </td>

                      <td className="px-2 py-2 text-right font-semibold text-[var(--ok)]">
                        +{Math.max(0, gainPct).toFixed(1)}%
                      </td>

                      <td className="px-2.5 py-2 text-right">
                        <div className="inline-flex items-center gap-1">
                          <button
                            type="button"
                            onClick={() =>
                              onChangeSlot(
                                activeSlotIdx,
                                {
                                  ...focusSlot,
                                  weaponId: w.weaponId,
                                  weaponRanks: [9, 9, 4],
                                },
                                `切换「${focusSlot.operatorName}」武器为 ${w.weaponName} (精1)`
                              )
                            }
                            className="inline-flex h-6 items-center rounded border border-[var(--border)] bg-[var(--surface)] px-1.5 text-[11px] font-semibold text-[var(--ink)] hover:border-[var(--accent)] hover:bg-[var(--accent-bg)]"
                          >
                            精1
                          </button>
                          <button
                            type="button"
                            onClick={() =>
                              onChangeSlot(
                                activeSlotIdx,
                                {
                                  ...focusSlot,
                                  weaponId: w.weaponId,
                                  weaponRanks: [9, 9, 9],
                                },
                                `切换「${focusSlot.operatorName}」武器为 ${w.weaponName} (满精)`
                              )
                            }
                            className="inline-flex h-6 items-center rounded border border-[var(--border)] bg-[var(--surface)] px-1.5 text-[11px] font-semibold text-[var(--ink-secondary)] hover:border-[var(--accent)] hover:text-[var(--ink)]"
                          >
                            满精
                          </button>
                        </div>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        )}

        {/* Sub-Tab C: 3-Piece Suit & Off-Piece Comparison Spreadsheet */}
        {subTab === "suits" && (
          <div className="mt-3 overflow-x-auto">
            <table className="w-full min-w-[740px] border-collapse text-xs tabular-nums">
              <thead>
                <tr className="border-b border-[var(--border)] bg-[var(--surface-subtle)]/75 text-left text-[11px] font-semibold text-[var(--ink-muted)]">
                  <th className="px-2.5 py-2">套装与散件搭配 (当前配装 = 100%)</th>
                  <th className="px-2 py-2 text-right">面板攻 / 技艺</th>
                  <th className="px-2 py-2 text-right">充能 / 阈值</th>
                  <th className="px-2 py-2 text-right">个人总伤</th>
                  <th className="px-2 py-2 text-right">全队秒伤</th>
                  <th className="w-44 px-2.5 py-2">相对当前百分比</th>
                  <th className="px-2.5 py-2 text-right">操作</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-[var(--border-subtle)]">
                {suitRows.map((s) => {
                  const pct =
                    metricBasis === "personal"
                      ? s.relPersonalPct
                      : s.relTeamPct;
                  const maxBar = Math.max(
                    110,
                    ...suitRows.map((x) =>
                      metricBasis === "personal"
                        ? x.relPersonalPct
                        : x.relTeamPct
                    )
                  );
                  const barW = Math.max(4, Math.min(100, (pct / maxBar) * 100));

                  return (
                    <tr
                      key={s.key}
                      draggable
                      onDragStart={(e) =>
                        startEfkitDrag(e, {
                          channel: "combat-suit",
                          suitId: s.key,
                          suitName: s.suitName,
                          equipIds: [...s.equipIds],
                        })
                      }
                      onDragEnd={clearEfkitDrag}
                      className={
                        s.isCurrent
                          ? "bg-[var(--accent-bg)]/45"
                          : "hover:bg-[var(--surface-subtle)]/50"
                      }
                    >
                      <td className="px-2.5 py-2">
                        <div className="flex items-center gap-1.5">
                          <DragGrip title="拖动此套装搭配到任意干员卡片或标签即可换上" />
                          <span className="font-bold text-[var(--ink)]">
                            {s.suitName}
                          </span>
                          {s.isCurrent && (
                            <span className="rounded bg-[var(--ink)] px-1.5 py-0.2 text-[10px] font-bold text-[var(--surface)]">
                              当前
                            </span>
                          )}
                        </div>
                        <div className="mt-0.5 text-[11px] text-[var(--ink-muted)]">
                          {s.pieceSummary}
                        </div>
                      </td>

                      <td className="px-2 py-2 text-right text-[var(--ink-secondary)]">
                        {s.panelAtk.toLocaleString()}
                        {s.artsIntensity > 0 ? ` / 技艺${s.artsIntensity}` : ""}
                      </td>

                      <td className="px-2 py-2 text-right">
                        <span className="font-semibold text-[var(--ink)]">
                          {(s.chargeEff * 100).toFixed(1)}%
                        </span>
                        {s.meetsThreshold ? (
                          <span className="ml-1 text-[11px] font-semibold text-[var(--ok)]">
                            达标
                          </span>
                        ) : (
                          <span className="ml-1 text-[11px] font-semibold text-[var(--warn)]">
                            缺{s.chargeGapPct.toFixed(1)}%
                          </span>
                        )}
                      </td>

                      <td className="px-2 py-2 text-right font-semibold text-[var(--ink)]">
                        {formatWan(s.personalDamage)}
                      </td>

                      <td className="px-2 py-2 text-right font-bold text-[var(--ink)]">
                        {formatWan(s.teamDps)}/s
                      </td>

                      <td className="px-2.5 py-2">
                        <div className="flex items-center gap-2">
                          <div className="h-2.5 flex-1 overflow-hidden rounded-full bg-[var(--surface-subtle)]">
                            <div
                              className={`h-full rounded-full ${
                                s.isCurrent
                                  ? "bg-[var(--accent-bright)]"
                                  : s.meetsThreshold
                                    ? "bg-[var(--ok)]"
                                    : "bg-[var(--warn)]"
                              }`}
                              style={{ width: `${barW}%` }}
                            />
                          </div>
                          <span className="w-12 text-right font-display-num text-xs font-bold text-[var(--ink)]">
                            {pct.toFixed(1)}%
                          </span>
                        </div>
                      </td>

                      <td className="px-2.5 py-2 text-right">
                        {s.isCurrent ? (
                          <span className="text-[11px] font-semibold text-[var(--ink-muted)]">
                            使用中
                          </span>
                        ) : (
                          <button
                            type="button"
                            onClick={() =>
                              onChangeSlot(
                                activeSlotIdx,
                                { ...focusSlot, equipIds: s.equipIds },
                                `切换「${focusSlot.operatorName}」装备为 ${s.suitName}`
                              )
                            }
                            className="inline-flex h-6 items-center rounded border border-[var(--border)] bg-[var(--surface)] px-2 text-[11px] font-semibold text-[var(--ink)] hover:border-[var(--accent)] hover:bg-[var(--accent-bg)]"
                          >
                            换上
                          </button>
                        )}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        )}

        {/* Sub-Tab D: Potential & Signature Refine Investment Ladder (0+0 -> 5+6) */}
        {subTab === "potentials" && (
          <div className="mt-3 overflow-x-auto">
            <table className="w-full min-w-[780px] border-collapse text-xs tabular-nums">
              <thead>
                <tr className="border-b border-[var(--border)] bg-[var(--surface-subtle)]/75 text-left text-[11px] font-semibold text-[var(--ink-muted)]">
                  <th className="px-2.5 py-2">配置阶梯</th>
                  <th className="px-2 py-2">潜能 / 精炼效果说明</th>
                  <th className="px-2 py-2 text-right">大招 / 充能阈值</th>
                  <th className="px-2 py-2 text-right">
                    {metricBasis === "personal" ? "个人总伤" : "全队秒伤"}
                  </th>
                  <th className="w-44 px-2.5 py-2">相对 0+1 基准</th>
                  <th className="px-2 py-2 text-right">单步边际提升</th>
                  <th className="px-2.5 py-2 text-right">操作</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-[var(--border-subtle)]">
                {potentialRows.map((p) => {
                  const relPct =
                    metricBasis === "personal"
                      ? p.relPersonalTo01Pct
                      : p.relTeamTo01Pct;
                  const stepGain =
                    metricBasis === "personal"
                      ? p.stepMarginalPersonalPct
                      : p.stepMarginalTeamPct;
                  const maxBar = Math.max(
                    130,
                    ...potentialRows.map((x) =>
                      metricBasis === "personal"
                        ? x.relPersonalTo01Pct
                        : x.relTeamTo01Pct
                    )
                  );
                  const barW = Math.max(
                    4,
                    Math.min(100, (relPct / maxBar) * 100)
                  );

                  return (
                    <tr
                      key={p.code}
                      className={
                        p.isCurrent
                          ? "bg-[var(--accent-bg)]/45"
                          : p.code === "0+1"
                            ? "bg-[var(--surface-subtle)]/40"
                            : "hover:bg-[var(--surface-subtle)]/50"
                      }
                    >
                      <td className="px-2.5 py-2 whitespace-nowrap">
                        <span className="inline-flex min-w-10 items-center justify-center rounded bg-[var(--ink)] px-1.5 py-0.5 font-display-num text-xs font-bold text-[var(--surface)]">
                          {p.code}
                        </span>
                        {p.isCurrent && (
                          <span className="ml-1.5 rounded bg-[var(--accent-bright)] px-1.5 py-0.5 text-[10px] font-bold text-[var(--accent-ink)]">
                            当前
                          </span>
                        )}
                      </td>

                      <td className="max-w-xs px-2 py-2">
                        <div className="font-bold text-[var(--ink)]">
                          {p.title}
                        </div>
                        <div className="mt-0.5 line-clamp-1 text-[11px] text-[var(--ink-muted)]">
                          {p.detail}
                        </div>
                      </td>

                      <td className="px-2 py-2 text-right whitespace-nowrap text-[var(--ink-secondary)]">
                        <span>{p.ultCost}能</span>
                        <span className="mx-1 text-[var(--border-strong)]">/</span>
                        <span className="font-semibold text-[var(--ink)]">
                          {(p.requiredChargeEff * 100).toFixed(1)}%
                        </span>
                      </td>

                      <td className="px-2 py-2 text-right font-bold text-[var(--ink)]">
                        {metricBasis === "personal"
                          ? formatWan(p.personalDamage)
                          : `${formatWan(p.teamDps)}/s`}
                      </td>

                      <td className="px-2.5 py-2">
                        <div className="flex items-center gap-2">
                          <div className="h-2.5 flex-1 overflow-hidden rounded-full bg-[var(--surface-subtle)]">
                            <div
                              className={`h-full rounded-full ${
                                p.code === "0+1" || p.isCurrent
                                  ? "bg-[var(--accent-bright)]"
                                  : "bg-[var(--cat-op)]"
                              }`}
                              style={{ width: `${barW}%` }}
                            />
                          </div>
                          <span className="w-12 text-right font-display-num text-xs font-bold text-[var(--ink)]">
                            {relPct.toFixed(1)}%
                          </span>
                        </div>
                      </td>

                      <td className="px-2 py-2 text-right font-semibold">
                        {stepGain != null ? (
                          <span
                            className={
                              stepGain > 0.05
                                ? "text-[var(--ok)]"
                                : "text-[var(--ink-muted)]"
                            }
                          >
                            {stepGain >= 0 ? "+" : ""}
                            {stepGain.toFixed(1)}%
                          </span>
                        ) : (
                          <span className="text-[var(--ink-muted)]">—</span>
                        )}
                      </td>

                      <td className="px-2.5 py-2 text-right">
                        {p.isCurrent ? (
                          <span className="text-[11px] font-semibold text-[var(--ink-muted)]">
                            使用中
                          </span>
                        ) : (
                          <button
                            type="button"
                            onClick={() =>
                              onChangeSlot(
                                activeSlotIdx,
                                {
                                  ...focusSlot,
                                  potential: p.potential,
                                  weaponId: p.weaponId,
                                  weaponRanks: p.weaponRanks,
                                },
                                `应用「${focusSlot.operatorName}」${p.code} 配置`
                              )
                            }
                            className="inline-flex h-6 items-center rounded border border-[var(--border)] bg-[var(--surface)] px-2 text-[11px] font-semibold text-[var(--ink)] hover:border-[var(--accent)] hover:bg-[var(--accent-bg)]"
                          >
                            应用
                          </button>
                        )}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        )}
      </section>
    </div>
  );
}
