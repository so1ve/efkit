import { useMemo } from "react";
import { ChevronRight, Clock, Flame, Package, Zap } from "lucide-react";
import {
  resolveStepSkillIcon,
  type OperatorCombatLoadout,
  type TimelineActionKind,
} from "../lib/combat-data";
import type {
  RotationAxis,
  SimulatedTimelineStep,
  SingleModeSimulationResult,
} from "../lib/combat-simulator";
import { OperatorAvatar } from "./OperatorAvatar";
import { formatWan, SegmentedControl, SlashDivider } from "./OperatorControls";

export type AxisFilter = "all" | "charge" | "burst";

function stripInterpunct(s: string): string {
  return s.replace(/\u00b7/g, " ");
}

function orbVisualMeta(kind: TimelineActionKind): {
  shortKind: string;
  sphereCls: string;
  kindTextCls: string;
} {
  if (kind === "ultimate_skill" || kind === "ultimate_p2") {
    return {
      shortKind: kind === "ultimate_p2" ? "二段" : "终结",
      sphereCls:
        "border-[var(--accent-bright)] bg-[#23201b] text-white shadow-[0_0_0_1px_var(--accent)]",
      kindTextCls: "text-[var(--ink)]",
    };
  }
  if (kind === "combo_skill") {
    return {
      shortKind: "连携",
      sphereCls: "border-[#15533b] bg-[#1e7151] text-white",
      kindTextCls: "text-[var(--ok)]",
    };
  }
  if (kind === "battle_skill") {
    return {
      shortKind: "战技",
      sphereCls: "border-[#1d436b] bg-[#29598a] text-white",
      kindTextCls: "text-[var(--cat-op)]",
    };
  }
  if (kind === "plunging_attack") {
    return {
      shortKind: "下落",
      sphereCls: "border-[#743613] bg-[#9b4b1d] text-white",
      kindTextCls: "text-[var(--warn)]",
    };
  }
  if (
    kind === "liino_toggle" ||
    kind === "stance_cancel" ||
    kind === "field_pickup"
  ) {
    return {
      shortKind: "派生",
      sphereCls: "border-[#743613] bg-[#9b4b1d] text-white",
      kindTextCls: "text-[var(--warn)]",
    };
  }
  if (kind === "wait_sp") {
    return {
      shortKind: "走位",
      sphereCls: "border-dashed border-[#706c63] bg-[#7c776d] text-white",
      kindTextCls: "text-[var(--ink-muted)]",
    };
  }
  return {
    shortKind: "重击",
    sphereCls: "border-[#3d3b36] bg-[#55524c] text-white",
    kindTextCls: "text-[var(--ink-secondary)]",
  };
}

export function CombatHorizontalTrack({
  squad,
  mainControlOp,
  simResult,
  axisFilter,
  selectedStepIndex,
  isCustom,
  isBeamSearched = false,
  onChangeAxisFilter,
  onSelectStep,
}: {
  squad: readonly OperatorCombatLoadout[];
  mainControlOp: string;
  simResult: SingleModeSimulationResult;
  axisFilter: AxisFilter;
  selectedStepIndex: number | null;
  isCustom: boolean;
  isBeamSearched?: boolean;
  onChangeAxisFilter: (next: AxisFilter) => void;
  onSelectStep: (stepIndex: number) => void;
}) {
  void squad;
  void mainControlOp;

  const visibleSteps = useMemo(() => {
    if (axisFilter === "all") return simResult.steps;
    return simResult.steps.filter((s) => s.axis === axisFilter);
  }, [simResult.steps, axisFilter]);

  const chargeRoundCount = useMemo(
    () => simResult.rounds.filter((r) => r.axis === "charge").length,
    [simResult.rounds]
  );

  const groupedRounds = useMemo(() => {
    const groups: Array<{
      roundKey: string;
      roundLabel: string;
      axis: RotationAxis;
      startTime: number;
      endTime: number;
      totalDamage: number;
      steps: SimulatedTimelineStep[];
    }> = [];
    for (const st of visibleSteps) {
      const last = groups[groups.length - 1];
      if (last && last.roundKey === st.roundKey) {
        last.endTime = st.timeEnd;
        last.totalDamage += st.totalDamage;
        last.steps.push(st);
      } else {
        groups.push({
          roundKey: st.roundKey,
          roundLabel: st.roundLabel,
          axis: st.axis,
          startTime: st.timeStart,
          endTime: st.timeEnd,
          totalDamage: st.totalDamage,
          steps: [st],
        });
      }
    }
    return groups;
  }, [visibleSteps]);

  const actionStepCount = useMemo(
    () => simResult.steps.filter((s) => s.kind !== "wait_sp").length,
    [simResult.steps]
  );
  const chargeActionCount = useMemo(
    () =>
      simResult.steps.filter((s) => s.axis === "charge" && s.kind !== "wait_sp")
        .length,
    [simResult.steps]
  );
  const burstActionCount = useMemo(
    () =>
      simResult.steps.filter((s) => s.axis === "burst" && s.kind !== "wait_sp")
        .length,
    [simResult.steps]
  );

  const axisFilterOptions = useMemo(
    () =>
      [
        {
          value: "all" as const,
          label: `完整循环 (${actionStepCount}动作)`,
        },
        {
          value: "charge" as const,
          label:
            chargeRoundCount > 0
              ? `充能轴 (${chargeRoundCount}轮 / ${simResult.chargeAxis.durationSeconds.toFixed(1)}s)`
              : "充能轴 (0动作)",
        },
        {
          value: "burst" as const,
          label: `爆发轴 (${burstActionCount}动作 / ${simResult.burstAxis.durationSeconds.toFixed(1)}s)`,
        },
      ] as const,
    [simResult, chargeRoundCount, actionStepCount, burstActionCount]
  );

  return (
    <section
      data-tour="combat-horizontal-axis"
      className="rounded-md border border-[var(--border)] bg-[var(--surface)] p-3.5 sm:p-4"
    >
      {/* Top Header + Axis Filter */}
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-2.5">
        <div className="flex flex-wrap items-center gap-2">
          <h2 className="text-sm font-bold text-[var(--ink)]">分轮技能球排轴</h2>
          <span
            className={`rounded px-2 py-0.5 text-[11px] font-semibold ${
              isBeamSearched
                ? "bg-[var(--ok-bg)] text-[var(--ok)]"
                : isCustom
                  ? "bg-[var(--warn-bg)] text-[var(--warn)]"
                  : "bg-[var(--accent-bg)] text-[var(--ink)]"
            }`}
          >
            {isBeamSearched
              ? chargeRoundCount > 0
                ? `全局搜轴 (${chargeRoundCount}轮 + 爆发)`
                : "全局搜轴爆发"
              : isCustom
                ? "自定义轴序"
                : chargeRoundCount > 0
                  ? `${chargeRoundCount}轮充能 + 爆发`
                  : "热启动爆发"}
          </span>
          <span className="hidden text-xs text-[var(--ink-muted)] sm:inline">
            每轮一行横向展开，点击任意技能球可定位下方分步乘区明细
          </span>
        </div>

        <SegmentedControl
          value={axisFilter}
          options={axisFilterOptions}
          ariaLabel="切换完整循环、充能轴与爆发轴"
          onChange={onChangeAxisFilter}
        />
      </div>

      {/* Compact Charge vs Burst Axis Metrics Bar */}
      <div className="mt-2.5 grid grid-cols-1 gap-2 sm:grid-cols-2">
        <button
          type="button"
          onClick={() =>
            onChangeAxisFilter(axisFilter === "charge" ? "all" : "charge")
          }
          className={`flex items-center justify-between gap-3 rounded border px-3 py-1.5 text-left transition-colors ${
            axisFilter === "charge"
              ? "border-[var(--cat-op)] bg-[var(--cat-op)]/10"
              : "border-[var(--border-subtle)] bg-[var(--surface-subtle)]/65 hover:border-[var(--border-strong)]"
          }`}
        >
          <div className="flex items-center gap-1.5 text-xs">
            <Zap className="h-3.5 w-3.5 shrink-0 text-[var(--cat-op)]" />
            <span className="font-bold text-[var(--ink)]">充能轴</span>
            <span className="tabular-nums text-[var(--ink-muted)]">
              {simResult.chargeAxis.stepCount > 0 ? (
                <>
                  {chargeRoundCount}轮 ({simResult.chargeAxis.durationSeconds.toFixed(1)}s)
                  <SlashDivider />
                  {chargeActionCount}动作
                </>
              ) : (
                "热启动满能免充能"
              )}
            </span>
          </div>
          <div className="shrink-0 font-display-num text-xs font-bold tabular-nums text-[var(--ink)]">
            {simResult.chargeAxis.stepCount > 0
              ? `${formatWan(simResult.chargeAxis.totalDamage)} (${formatWan(simResult.chargeAxis.dps)}/s)`
              : "0.0s"}
          </div>
        </button>

        <button
          type="button"
          onClick={() =>
            onChangeAxisFilter(axisFilter === "burst" ? "all" : "burst")
          }
          className={`flex items-center justify-between gap-3 rounded border px-3 py-1.5 text-left transition-colors ${
            axisFilter === "burst"
              ? "border-[var(--accent)] bg-[var(--accent-bg)]"
              : "border-[var(--border-subtle)] bg-[var(--surface-subtle)]/65 hover:border-[var(--border-strong)]"
          }`}
        >
          <div className="flex items-center gap-1.5 text-xs">
            <Flame className="h-3.5 w-3.5 shrink-0 text-[var(--accent)]" />
            <span className="font-bold text-[var(--ink)]">爆发轴</span>
            <span className="tabular-nums text-[var(--ink-muted)]">
              {simResult.burstAxis.stepCount > 0 ? (
                <>
                  窗口 {simResult.burstAxis.durationSeconds.toFixed(1)}s
                  <SlashDivider />
                  {burstActionCount}动作
                </>
              ) : (
                "尚未进入爆发轴"
              )}
            </span>
          </div>
          <div className="shrink-0 font-display-num text-xs font-bold tabular-nums text-[var(--ok)]">
            {simResult.burstAxis.stepCount > 0
              ? `${formatWan(simResult.burstAxis.totalDamage)} (${formatWan(simResult.burstAxis.dps)}/s)`
              : "—"}
          </div>
        </button>
      </div>

      {/* One Horizontal Row Per Round (`每轮一行`), Official Skill Icons Inside Orbs */}
      {groupedRounds.length === 0 ? (
        <div className="mt-3 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)] px-4 py-5 text-center text-xs text-[var(--ink-muted)]">
          当前筛选轴段暂无动作（热启动满能直入爆发轴，可切换至「爆发轴」或「完整循环」查看）。
        </div>
      ) : (
        <div className="mt-3 space-y-2">
          {groupedRounds.map((group, gIdx) => {
            const isBurst = group.axis === "burst";
            return (
              <div
                key={`${group.roundKey}-${gIdx}`}
                data-rotation-round-row={group.roundKey}
                className={`flex flex-col rounded border sm:flex-row sm:items-stretch ${
                  isBurst
                    ? "border-[var(--accent)] bg-[var(--accent-bg)]/25"
                    : "border-[var(--border)] bg-[var(--surface-subtle)]/40"
                }`}
              >
                {/* Left Fixed Round Header Rail */}
                <div
                  className={`flex shrink-0 items-center justify-between gap-2 border-b px-3 py-2 sm:w-36 sm:flex-col sm:items-start sm:justify-center sm:gap-1 sm:border-r sm:border-b-0 ${
                    isBurst
                      ? "border-[var(--accent)]/45 bg-[var(--accent-bg)]/45"
                      : "border-[var(--border-subtle)] bg-[var(--surface)]"
                  }`}
                >
                  <span className="inline-flex items-center gap-1.5 text-xs font-bold text-[var(--ink)]">
                    {isBurst ? (
                      <Flame className="h-3.5 w-3.5 shrink-0 text-[var(--accent)]" />
                    ) : (
                      <Zap className="h-3.5 w-3.5 shrink-0 text-[var(--cat-op)]" />
                    )}
                    <span>{group.roundLabel}</span>
                  </span>
                  <div className="flex items-center gap-1 text-[11px] tabular-nums text-[var(--ink-muted)] sm:flex-col sm:items-start sm:gap-0.5">
                    <span>
                      {group.startTime.toFixed(1)}s–{group.endTime.toFixed(1)}s
                    </span>
                    <span className="font-medium text-[var(--ink-secondary)]">
                      {group.steps.filter((s) => s.kind !== "wait_sp").length}动作
                      <SlashDivider />
                      {formatWan(group.totalDamage)}
                    </span>
                  </div>
                </div>

                {/* Right Horizontal Chain of Skill Icon Orbs */}
                <div className="min-w-0 flex-1 overflow-x-auto px-3 py-2.5">
                  <div className="inline-flex min-w-max items-start gap-1">
                    {group.steps.map((step, sIdx) => {
                      const meta = orbVisualMeta(step.kind);
                      const isSelected = selectedStepIndex === step.index;
                      const subNote =
                        step.orbHint ?? `${step.timeStart.toFixed(1)}s`;
                      const iconSrc = resolveStepSkillIcon(
                        step.operatorName,
                        step.kind,
                        step.actionLabel
                      );

                      if (step.kind === "wait_sp") {
                        const waitSec = Math.max(
                          0.1,
                          step.timeEnd - step.timeStart
                        ).toFixed(1);
                        return (
                          <div
                            key={`orb-${step.index}`}
                            className="flex items-start gap-1"
                          >
                            {sIdx > 0 && (
                              <ChevronRight
                                aria-hidden="true"
                                className="mt-4 h-3.5 w-3.5 shrink-0 text-[var(--border-strong)]"
                              />
                            )}
                            <button
                              type="button"
                              onClick={() => onSelectStep(step.index)}
                              aria-label={`第 ${step.index + 1} 步 走位回技 ${waitSec}秒`}
                              title={`#${step.index + 1} (${step.timeStart.toFixed(1)}s–${step.timeEnd.toFixed(1)}s) ${stripInterpunct(step.actionLabel)}`}
                              className={`mt-1.5 flex shrink-0 flex-col items-center rounded border border-dashed px-2 py-1 text-center transition-colors focus:outline-none ${
                                isSelected
                                  ? "border-[var(--ink)] bg-[var(--accent-bg)] text-[var(--ink)]"
                                  : "border-[var(--border-strong)] bg-[var(--surface)] text-[var(--ink-secondary)] hover:border-[var(--ink-muted)]"
                              }`}
                            >
                              <span className="inline-flex items-center gap-1 text-[10px] font-bold tabular-nums">
                                <Clock
                                  aria-hidden="true"
                                  className="h-3 w-3 shrink-0 text-[var(--ink-muted)]"
                                />
                                <span>{waitSec}s</span>
                              </span>
                              <span className="mt-0.5 text-[9px] leading-none text-[var(--ink-muted)]">
                                {stripInterpunct(step.orbHint ?? "走位回技")}
                              </span>
                            </button>
                          </div>
                        );
                      }

                      return (
                        <div
                          key={`orb-${step.index}`}
                          className="flex items-start gap-1"
                        >
                          {sIdx > 0 && (
                            <ChevronRight
                              aria-hidden="true"
                              className="mt-4 h-3.5 w-3.5 shrink-0 text-[var(--border-strong)]"
                            />
                          )}

                          <button
                            type="button"
                            onClick={() => onSelectStep(step.index)}
                            aria-label={`第 ${step.index + 1} 步 ${step.operatorName} ${stripInterpunct(step.actionLabel)}`}
                            title={`#${step.index + 1} (${step.timeStart.toFixed(1)}s) ${step.operatorName} ${stripInterpunct(step.actionLabel)}`}
                            className="group flex w-[56px] shrink-0 flex-col items-center text-center focus:outline-none"
                          >
                            {/* Circular Skill Sphere with Official Skill Icon + Step Index + Operator Avatar Corner Badge */}
                            <span
                              className={`relative flex h-11 w-11 items-center justify-center rounded-full border-2 transition-transform ${meta.sphereCls} ${
                                isSelected
                                  ? "scale-105 ring-2 ring-[var(--ink)] ring-offset-2 ring-offset-[var(--surface)]"
                                  : "group-hover:scale-103"
                              }`}
                            >
                              {step.kind === "field_pickup" ? (
                                <Package
                                  aria-hidden="true"
                                  className="h-5 w-5 text-white"
                                />
                              ) : (
                                <img
                                  src={iconSrc}
                                  alt=""
                                  loading="lazy"
                                  draggable={false}
                                  className="h-7 w-7 select-none object-contain"
                                />
                              )}

                              {/* Top-Left Step Index Mini Pill */}
                              <span className="absolute -top-1 -left-1 inline-flex h-4 min-w-4 items-center justify-center rounded-full border border-[var(--border)] bg-[var(--surface)] px-0.5 font-display-num text-[9px] font-bold tabular-nums text-[var(--ink-secondary)]">
                                {step.index + 1}
                              </span>

                              {/* Bottom-Right Operator Circular Corner Badge (`角色小角标`) */}
                              <span className="absolute -right-1.5 -bottom-1 inline-flex h-5 w-5 items-center justify-center overflow-hidden rounded-full bg-[var(--surface)] ring-2 ring-[var(--surface)] shadow-xs">
                                <OperatorAvatar
                                  name={step.operatorName}
                                  size="sm"
                                  className="!h-5 !w-5 !rounded-full"
                                />
                              </span>
                            </span>

                            {/* Bottom Text (`底下文字`: 战技/连携/终结/重击 + 关键层数提示) */}
                            <span
                              className={`mt-1.5 text-[11px] leading-tight font-bold ${
                                isSelected
                                  ? "underline decoration-2 underline-offset-2 text-[var(--ink)]"
                                  : meta.kindTextCls
                              }`}
                            >
                              {meta.shortKind}
                            </span>
                            <span className="mt-0.5 h-3.5 w-full truncate text-[10px] leading-tight tabular-nums text-[var(--ink-muted)]">
                              {stripInterpunct(subNote)}
                            </span>
                          </button>
                        </div>
                      );
                    })}
                  </div>
                </div>
              </div>
            );
          })}
        </div>
      )}
    </section>
  );
}
