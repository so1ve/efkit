import { useEffect, useMemo, useState } from "react";
import { AlertTriangle, Check, CheckCircle2, Copy } from "lucide-react";
import {
  getCombatOperator,
  computeCombatTablesSync,
  RESOLVED_ROLE_LABELS,
  type CombatPlannerState,
  type SlotLoadoutState,
  type TierSolutionReport,
} from "../lib/combat";
import type {
  CombatSquadSlotDragPayload,
  CombatSuitDragPayload,
  CombatWeaponDragPayload,
} from "../lib/dnd";
import { useDraggable, useDropZone } from "./dnd";
import {
  ChargeTiersSheet,
  MasteryPrioritySheet,
  PotentialLadderSheet,
  SuitSpreadsheetSheet,
  WeaponSpreadsheetSheet,
  type MetricBasis,
} from "./CombatTheorycraftSheets";
import { OperatorAvatar } from "./OperatorAvatar";
import { formatWan, SegmentedControl } from "./OperatorControls";

type SheetSubTab =
  | "mastery"
  | "charge_tiers"
  | "weapons"
  | "suits"
  | "potentials";

const SUB_TAB_OPTIONS: readonly { value: SheetSubTab; label: string }[] = [
  { value: "mastery", label: "专精优先级" },
  { value: "charge_tiers", label: "充能速算" },
  { value: "weapons", label: "武器拉表" },
  { value: "suits", label: "套装拉表" },
  { value: "potentials", label: "潜能阶梯" },
];

const BASIS_OPTIONS: readonly { value: MetricBasis; label: string }[] = [
  { value: "personal", label: "个人伤害%" },
  { value: "team", label: "全队秒伤%" },
];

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
  slot: SlotLoadoutState;
  idx: number;
  active: boolean;
  onSelect: () => void;
  onSwapSquadSlots?: (fromIdx: number, toIdx: number) => void;
  onDropWeaponOnSlot?: (idx: number, payload: CombatWeaponDragPayload) => void;
  onDropSuitOnSlot?: (idx: number, payload: CombatSuitDragPayload) => void;
}) {
  const op = getCombatOperator(slot.operatorId || slot.operatorName);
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
        return Boolean(
          onDropWeaponOnSlot && op && op.weaponType === p.weaponType
        );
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
      className={`inline-flex h-8.5 min-w-0 cursor-grab select-none items-center justify-center gap-1 rounded border px-1.5 text-xs transition-all active:cursor-grabbing sm:h-8 sm:justify-start sm:gap-1.5 sm:px-2.5 ${
        isOver
          ? "border-[var(--accent)] bg-[var(--accent-bg)] ring-2 ring-[var(--accent-bright)] font-bold text-[var(--ink)]"
          : canAccept
            ? "border-dashed border-[var(--accent)] bg-[var(--surface-subtle)] font-semibold text-[var(--ink)]"
            : active
              ? "border-[var(--accent)] bg-[var(--accent-bg)] font-bold text-[var(--ink)]"
              : "border-[var(--border)] bg-[var(--surface-subtle)] font-medium text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
      }`}
    >
      <span className="hidden font-display-num text-[11px] text-[var(--ink-muted)] sm:inline">
        0{idx + 1}
      </span>
      <OperatorAvatar name={slot.operatorName} size="xs" />
      <span className="truncate">{slot.operatorName}</span>
    </button>
  );
}

export function CombatTheorycraftPanel({
  state,
  effectiveSquad,
  solution,
  focusSlotIndex,
  onSelectFocusSlot,
  onSwapSquadSlots,
  onDropWeaponOnSlot,
  onDropSuitOnSlot,
  onChangeSlot,
}: {
  state: CombatPlannerState;
  effectiveSquad: readonly SlotLoadoutState[];
  solution: TierSolutionReport;
  focusSlotIndex: number;
  onSelectFocusSlot: (slotIdx: number) => void;
  onSwapSquadSlots?: (fromIdx: number, toIdx: number) => void;
  onDropWeaponOnSlot?: (idx: number, payload: CombatWeaponDragPayload) => void;
  onDropSuitOnSlot?: (idx: number, payload: CombatSuitDragPayload) => void;
  onChangeSlot: (
    slotIdx: number,
    nextSlot: SlotLoadoutState,
    label: string
  ) => void;
}) {
  const activeSlotIdx = Math.max(0, Math.min(3, focusSlotIndex));
  const [subTab, setSubTab] = useState<SheetSubTab>("mastery");
  const [copiedMd, setCopiedMd] = useState(false);

  const focusSlot = effectiveSquad[activeSlotIdx] ?? effectiveSquad[0];
  const focusRole = solution.resolvedRoles[activeSlotIdx]?.resolved ?? "sub_core";
  const isCarryRole =
    focusRole === "primary_core" || focusRole === "sub_core";

  const [metricBasis, setMetricBasis] = useState<MetricBasis>(
    isCarryRole ? "personal" : "team"
  );

  useEffect(() => {
    setMetricBasis(isCarryRole ? "personal" : "team");
  }, [activeSlotIdx, focusSlot.operatorName, isCarryRole]);

  const tablesResponse = useMemo(
    () =>
      computeCombatTablesSync({
        squad: [...effectiveSquad],
        target: state.target,
        scenario: state.scenario,
        timedSeconds: state.timedSeconds,
        mainControlOperator: solution.mainControlOperator,
        focusSlot: activeSlotIdx,
        program: solution.program,
      }),
    [
      effectiveSquad,
      state.target,
      state.scenario,
      state.timedSeconds,
      solution.mainControlOperator,
      solution.program,
      activeSlotIdx,
    ]
  );

  const focusPanel = solution.panels[activeSlotIdx] ?? null;
  const focusCharge = solution.chargeBySlot[activeSlotIdx];

  const handleCopyMarkdown = async () => {
    const lines: string[] = [
      `## ${focusSlot.operatorName} 拉表数据 (${solution.tierLabel} / 现实秒伤 ${formatWan(solution.elapsedDps)}/s)`,
      "",
      "### 全队充能阈值",
      "| 干员 | 定位 | 大招能量 | 战技回能 | 连携回能 | 耗技转化 | 所需充能 | 当前充能 | 状态 |",
      "| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |",
    ];
    for (let i = 0; i < effectiveSquad.length; i++) {
      const ch = solution.chargeBySlot[i];
      const rl = solution.resolvedRoles[i];
      if (!ch) continue;
      lines.push(
        `| ${ch.operatorName} | ${
          rl?.badge ?? RESOLVED_ROLE_LABELS[rl?.resolved ?? "sub_core"]
        } | ${Math.round(ch.ultCost)} | +${ch.baseFromBattle.toFixed(
          1
        )} | +${ch.baseFromCombo.toFixed(1)} | +${ch.baseFromSpConvert.toFixed(
          1
        )} | ${(ch.requiredEff * 100).toFixed(1)}% | ${(
          ch.actualEff * 100
        ).toFixed(1)}% | ${ch.label} |`
      );
    }
    lines.push("");
    if (solution.masteryBySlot && solution.masteryBySlot.length > 0) {
      lines.push("### 全队技能专精优先级 (= 表示同优先级)");
      lines.push("| 干员 | 专精优先级 | 全专三总提升 | 核心收益说明 |");
      lines.push("| --- | --- | ---: | --- |");
      for (const m of solution.masteryBySlot) {
        const topNotes = m.skills
          .filter((s) => s.priorityTier === 1)
          .map((s) => `${s.slotLabel}: ${s.highlightNote}`)
          .join("; ");
        lines.push(
          `| ${m.operatorName} | ${m.expression} | +${m.fullM3TeamGainPct.toFixed(
            1
          )}% | ${topNotes || "常规提升"} |`
        );
      }
      lines.push("");
    }
    lines.push(`### ${focusSlot.operatorName} 武器对比`);
    lines.push(
      "| 武器 | 0潜全队秒伤 | 0潜相对% | 满潜全队秒伤 | 满潜相对% | 面板攻 | 充能 |"
    );
    lines.push("| --- | ---: | ---: | ---: | ---: | ---: | ---: |");
    for (const w of tablesResponse.weaponRows) {
      const t0 = w.tiers[0];
      const t5 = w.tiers[5] ?? t0;
      if (!t0) continue;
      lines.push(
        `| ${w.weaponName} (${w.rarity}★) | ${formatWan(
          t0.teamElapsedDps
        )}/s | ${t0.relTeamPct.toFixed(1)}% | ${formatWan(
          t5.teamElapsedDps
        )}/s | ${t5.relTeamPct.toFixed(1)}% | ${Math.round(t0.panelAtk)} | ${(
          t0.ultChargeEff * 100
        ).toFixed(1)}% |`
      );
    }

    try {
      await navigator.clipboard.writeText(lines.join("\n"));
      setCopiedMd(true);
      setTimeout(() => setCopiedMd(false), 1800);
    } catch {
      // ignore clipboard errors
    }
  };

  return (
    <div className="space-y-3">
      {/* Section 1: Squad-Wide Exact Charge Threshold Ledger */}
      <section className="rounded-md border border-[var(--border)] bg-[var(--surface)] p-2.5 sm:p-3.5">
        <div className="mb-2.5 flex flex-wrap items-center justify-between gap-2">
          <h3 className="text-sm font-bold text-[var(--ink)]">
            全队充能阈值与回能拆解
          </h3>

          <button
            type="button"
            onClick={handleCopyMarkdown}
            className="inline-flex h-7 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-xs font-semibold text-[var(--ink-secondary)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--ink)] sm:px-2.5"
          >
            {copiedMd ? (
              <>
                <Check className="h-3.5 w-3.5 text-[var(--ok)]" />
                <span className="text-[var(--ok)]">已复制</span>
              </>
            ) : (
              <>
                <Copy className="h-3.5 w-3.5" />
                <span className="sm:hidden">复制拉表</span>
                <span className="hidden sm:inline">复制 Markdown 拉表</span>
              </>
            )}
          </button>
        </div>

        {/* Mobile Zero-Horizontal-Scroll Charge Breakdown Cards (< md) */}
        <div className="grid grid-cols-1 gap-2 text-xs tabular-nums md:hidden">
          {effectiveSquad.map((slot, idx) => {
            if (!slot.operatorName) return null;
            const ch = solution.chargeBySlot.find((c) => c.slot === idx);
            const rl = solution.resolvedRoles.find((r) => r.slot === idx);
            if (!ch) return null;
            const isSelected = idx === activeSlotIdx;

            return (
              <button
                key={`m-thr-${idx}-${slot.operatorName}`}
                type="button"
                onClick={() => onSelectFocusSlot(idx)}
                className={`flex w-full flex-col gap-1.5 rounded border p-2 text-left transition-colors ${
                  isSelected
                    ? "border-[var(--accent)] bg-[var(--accent-bg)]/35"
                    : "border-[var(--border-subtle)] bg-[var(--surface-subtle)]/40"
                }`}
              >
                <div className="flex items-center justify-between gap-2">
                  <div className="flex min-w-0 items-center gap-1.5">
                    <OperatorAvatar name={slot.operatorName} size="xs" />
                    <span className="truncate font-bold text-[var(--ink)]">
                      {slot.operatorName}
                    </span>
                    <span className="shrink-0 rounded bg-[var(--surface)] px-1.5 py-0.2 text-[10px] text-[var(--ink-muted)]">
                      {rl?.badge ??
                        RESOLVED_ROLE_LABELS[rl?.resolved ?? "sub_core"]}
                    </span>
                  </div>

                  <div className="shrink-0 text-right">
                    {ch.status === "no_target" ? (
                      <span className="text-[11px] text-[var(--ink-muted)]">
                        {ch.label} ({(ch.actualEff * 100).toFixed(1)}%)
                      </span>
                    ) : (
                      <span className="inline-flex items-center gap-1.5">
                        <span className="text-[11px] text-[var(--ink-secondary)]">
                          需{" "}
                          <strong className="font-display-num text-xs font-bold text-[var(--ink)]">
                            {(ch.requiredEff * 100).toFixed(1)}%
                          </strong>{" "}
                          / 面板{" "}
                          <strong className="font-display-num text-xs font-bold text-[var(--ink)]">
                            {(ch.actualEff * 100).toFixed(1)}%
                          </strong>
                        </span>
                        {ch.status === "deficit" ? (
                          <span className="rounded bg-[var(--danger-bg)] px-1 py-0.5 text-[10px] font-bold text-[var(--danger)]">
                            缺{Math.abs(ch.marginPctPoints).toFixed(1)}%
                          </span>
                        ) : (
                          <span
                            className={`rounded px-1 py-0.5 text-[10px] font-bold ${
                              ch.status === "tight"
                                ? "bg-[var(--warn-bg)] text-[var(--warn)]"
                                : "bg-[var(--ok-bg)] text-[var(--ok)]"
                            }`}
                          >
                            +{Math.max(0, ch.marginPctPoints).toFixed(1)}%
                          </span>
                        )}
                      </span>
                    )}
                  </div>
                </div>

                <div className="grid grid-cols-4 gap-1 rounded bg-[var(--surface)]/80 px-2 py-1 text-[10.5px] text-[var(--ink-secondary)]">
                  <span>
                    能量 <strong className="text-[var(--ink)]">{Math.round(ch.ultCost)}</strong>
                  </span>
                  <span>
                    耗技{" "}
                    <strong className="text-[var(--ink)]">
                      {ch.acceptsSpConvert === false
                        ? "—"
                        : `+${ch.baseFromSpConvert.toFixed(1)}`}
                    </strong>
                  </span>
                  <span>
                    战技 <strong className="text-[var(--ink)]">+{ch.baseFromBattle.toFixed(1)}</strong>
                  </span>
                  <span>
                    连携{" "}
                    <strong className="text-[var(--ink)]">
                      +{(ch.baseFromCombo + ch.flatEnergy).toFixed(1)}
                    </strong>
                  </span>
                </div>
              </button>
            );
          })}
        </div>

        {/* Desktop 9-Column Charge Breakdown Table (md and up) */}
        <div className="hidden overflow-x-auto md:block">
          <table className="w-full min-w-[740px] border-collapse text-xs tabular-nums">
            <thead>
              <tr className="border-b border-[var(--border)] bg-[var(--surface-subtle)]/75 text-left text-[11px] font-semibold text-[var(--ink-muted)]">
                <th className="px-2.5 py-2">干员 / 实际定位</th>
                <th className="px-2 py-2 text-right">大招能量</th>
                <th className="px-2 py-2 text-right">全队耗技转化</th>
                <th className="px-2 py-2 text-right">战技基础能</th>
                <th className="px-2 py-2 text-right">连携基础能</th>
                <th className="px-2 py-2 text-right">固定返能</th>
                <th className="px-2 py-2 text-right">精确充能阈值</th>
                <th className="px-2 py-2 text-right">当前面板充能</th>
                <th className="px-2.5 py-2 text-right">达标状态</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-[var(--border-subtle)]">
              {effectiveSquad.map((slot, idx) => {
                if (!slot.operatorName) return null;
                const ch = solution.chargeBySlot.find((c) => c.slot === idx);
                const rl = solution.resolvedRoles.find((r) => r.slot === idx);
                if (!ch) return null;
                const isSelected = idx === activeSlotIdx;

                return (
                  <tr
                    key={`thr-${idx}-${slot.operatorName}`}
                    onClick={() => onSelectFocusSlot(idx)}
                    className={`cursor-pointer transition-colors ${
                      isSelected
                        ? "bg-[var(--accent-bg)]/45"
                        : "hover:bg-[var(--surface-subtle)]/60"
                    }`}
                  >
                    <td className="px-2.5 py-2">
                      <div className="flex items-center gap-2">
                        <OperatorAvatar name={slot.operatorName} size="xs" />
                        <span className="font-bold text-[var(--ink)]">
                          {slot.operatorName}
                        </span>
                        <span className="rounded bg-[var(--surface-subtle)] px-1.5 py-0.2 text-[10px] text-[var(--ink-muted)]">
                          {rl?.badge ??
                            RESOLVED_ROLE_LABELS[rl?.resolved ?? "sub_core"]}
                        </span>
                      </div>
                    </td>
                    <td className="px-2 py-2 text-right font-semibold text-[var(--ink)]">
                      {Math.round(ch.ultCost)}
                    </td>
                    <td className="px-2 py-2 text-right text-[var(--ink-secondary)]">
                      {ch.acceptsSpConvert === false
                        ? "不吃耗技"
                        : `+${ch.baseFromSpConvert.toFixed(1)}`}
                    </td>
                    <td className="px-2 py-2 text-right text-[var(--ink-secondary)]">
                      +{ch.baseFromBattle.toFixed(1)}
                    </td>
                    <td className="px-2 py-2 text-right text-[var(--ink-secondary)]">
                      +{ch.baseFromCombo.toFixed(1)}
                    </td>
                    <td className="px-2 py-2 text-right text-[var(--ink-secondary)]">
                      {ch.flatEnergy > 0 ? `+${ch.flatEnergy.toFixed(1)}` : "0.0"}
                    </td>
                    <td className="px-2 py-2 text-right font-display-num text-sm font-bold text-[var(--ink)]">
                      {ch.status === "no_target"
                        ? "—"
                        : `${(ch.requiredEff * 100).toFixed(1)}%`}
                    </td>
                    <td className="px-2 py-2 text-right font-display-num text-sm font-bold text-[var(--ink)]">
                      {(ch.actualEff * 100).toFixed(1)}%
                    </td>
                    <td className="px-2.5 py-2 text-right">
                      {ch.status === "no_target" ? (
                        <span className="text-[11px] text-[var(--ink-muted)]">
                          {ch.label}
                        </span>
                      ) : ch.status === "deficit" ? (
                        <span className="inline-flex items-center justify-end gap-1 font-bold text-[var(--danger)]">
                          <AlertTriangle className="h-3.5 w-3.5" />
                          <span>
                            缺 {Math.abs(ch.marginPctPoints).toFixed(1)}%
                          </span>
                        </span>
                      ) : ch.status === "tight" ? (
                        <span className="inline-flex items-center justify-end gap-1 font-semibold text-[var(--warn)]">
                          <AlertTriangle className="h-3.5 w-3.5" />
                          <span>
                            余 +{Math.max(0, ch.marginPctPoints).toFixed(1)}%
                          </span>
                        </span>
                      ) : (
                        <span className="inline-flex items-center justify-end gap-1 font-semibold text-[var(--ok)]">
                          <CheckCircle2 className="h-3.5 w-3.5" />
                          <span>
                            余 +{Math.max(0, ch.marginPctPoints).toFixed(1)}%
                          </span>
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

      {/* Section 2: Rust-Powered Single-Operator Theorycraft Spreadsheets */}
      <section className="rounded-md border border-[var(--border)] bg-[var(--surface)] p-2.5 sm:p-3.5">
        <div className="flex flex-col gap-2 border-b border-[var(--border-subtle)] pb-2.5 lg:flex-row lg:flex-wrap lg:items-center lg:justify-between">
          <div className="grid grid-cols-4 gap-1 sm:flex sm:flex-wrap sm:items-center sm:gap-1.5">
            {effectiveSquad.map((slot, idx) => (
              <TheorycraftOperatorTab
                key={`sheet-op-${idx}`}
                slot={slot}
                idx={idx}
                active={idx === activeSlotIdx}
                onSelect={() => onSelectFocusSlot(idx)}
                onSwapSquadSlots={onSwapSquadSlots}
                onDropWeaponOnSlot={onDropWeaponOnSlot}
                onDropSuitOnSlot={onDropSuitOnSlot}
              />
            ))}
          </div>

          <div className="flex flex-col gap-1.5 sm:flex-row sm:flex-wrap sm:items-center sm:gap-2">
            <SegmentedControl
              value={subTab}
              options={SUB_TAB_OPTIONS}
              fullWidth
              ariaLabel="切换拉表维度"
              onChange={setSubTab}
            />

            {(subTab === "weapons" ||
              subTab === "suits" ||
              subTab === "potentials") && (
              <SegmentedControl
                value={metricBasis}
                options={BASIS_OPTIONS}
                fullWidth
                ariaLabel="拉表对比口径"
                onChange={setMetricBasis}
              />
            )}
          </div>
        </div>

        {subTab === "mastery" && (
          <MasteryPrioritySheet
            effectiveSquad={effectiveSquad}
            solution={solution}
            activeSlotIdx={activeSlotIdx}
            onSelectFocusSlot={onSelectFocusSlot}
            onChangeSlot={onChangeSlot}
          />
        )}

        {subTab === "charge_tiers" && (
          <ChargeTiersSheet
            rows={tablesResponse.chargeRows}
            requiredChargeEff={tablesResponse.requiredChargeEff}
            activeSlotIdx={activeSlotIdx}
            focusSlot={focusSlot}
            focusPanel={focusPanel}
            chargeReport={focusCharge}
            onChangeSlot={onChangeSlot}
          />
        )}

        {subTab === "weapons" && (
          <WeaponSpreadsheetSheet
            rows={tablesResponse.weaponRows}
            metricBasis={metricBasis}
            activeSlotIdx={activeSlotIdx}
            focusSlot={focusSlot}
            onChangeSlot={onChangeSlot}
          />
        )}

        {subTab === "suits" && (
          <SuitSpreadsheetSheet
            rows={tablesResponse.suitRows}
            metricBasis={metricBasis}
            activeSlotIdx={activeSlotIdx}
            focusSlot={focusSlot}
            onChangeSlot={onChangeSlot}
          />
        )}

        {subTab === "potentials" && (
          <PotentialLadderSheet
            rows={tablesResponse.potentialRows}
            metricBasis={metricBasis}
            activeSlotIdx={activeSlotIdx}
            focusSlot={focusSlot}
            onChangeSlot={onChangeSlot}
          />
        )}
      </section>
    </div>
  );
}
