import { useMemo } from "react";
import {
  AlertCircle,
  AlertTriangle,
  ChevronDown,
  ChevronUp,
  Flame,
  Zap,
} from "lucide-react";
import {
  ELEMENT_COLORS,
  ELEMENT_LABELS,
  formatSpBars,
  PHASE_LABELS,
  resolveOfficialSubNoteIcon,
  resolveStepSkillIcon,
  type DamageMultiplierBreakdown,
  type OperatorCombatLoadout,
  type RotationAuditReport,
  type RotationPhase,
  type SimulatedTimelineStep,
  type SingleModeSimulationResult,
  type TimelineActionKind,
} from "../lib/combat";
import type { AxisFilter } from "./CombatHorizontalTrack";
import { OperatorAvatar } from "./OperatorAvatar";
import { formatWan, SlashDivider } from "./OperatorControls";

const PHASE_STYLES: Record<
  RotationPhase,
  { badge: string; border: string }
> = {
  charge: {
    badge: "bg-[var(--surface-subtle)] text-[var(--ink-secondary)]",
    border: "border-l-[var(--cat-op)]",
  },
  ready: {
    badge: "bg-[var(--ok-bg)] text-[var(--ok)]",
    border: "border-l-[var(--ok)]",
  },
  setup: {
    badge: "bg-[var(--warn-bg)] text-[var(--warn)]",
    border: "border-l-[var(--warn)]",
  },
  burst: {
    badge: "bg-[var(--accent-bright)] text-[var(--accent-ink)]",
    border: "border-l-[var(--accent)]",
  },
};

function actionKindBadge(kind: TimelineActionKind): {
  label: string;
  cls: string;
} {
  if (kind === "ultimate_skill" || kind === "ultimate_p2") {
    return {
      label: kind === "ultimate_p2" ? "二段" : "终结技",
      cls: "bg-[var(--accent-bright)] text-[var(--accent-ink)]",
    };
  }
  if (kind === "combo_skill") {
    return {
      label: "连携技",
      cls: "bg-[var(--ok-bg)] text-[var(--ok)]",
    };
  }
  if (kind === "battle_skill") {
    return {
      label: "战技",
      cls: "bg-[var(--cat-op)]/16 text-[var(--cat-op)]",
    };
  }
  if (
    kind === "plunging_attack" ||
    kind === "finisher" ||
    kind === "stance_cancel" ||
    kind === "liino_toggle" ||
    kind === "field_pickup"
  ) {
    return {
      label:
        kind === "plunging_attack"
          ? "下落"
          : kind === "liino_toggle"
            ? "开关"
            : kind === "field_pickup"
              ? "拾取"
              : "收笔/收尾",
      cls: "bg-[var(--warn-bg)] text-[var(--warn)]",
    };
  }
  if (kind === "wait_sp") {
    return {
      label: "攒技",
      cls: "bg-[var(--surface-subtle)] text-[var(--ink-muted)]",
    };
  }
  return {
    label: "重击",
    cls: "bg-[var(--surface-subtle)] text-[var(--ink-secondary)]",
  };
}

function BreakdownCard({
  title,
  brk,
}: {
  title: string;
  brk: DamageMultiplierBreakdown;
}) {
  return (
    <div className="space-y-1.5 rounded border border-[var(--border)] bg-[var(--surface)] p-2.5 text-xs">
      <div className="flex items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-1.5">
        <span className="font-semibold text-[var(--ink)]">
          {title}：{brk.hitLabel}
        </span>
        <span
          className="font-display-num text-sm font-bold"
          style={{ color: ELEMENT_COLORS[brk.element] }}
        >
          {Math.round(brk.expectedDamage).toLocaleString()} (
          {ELEMENT_LABELS[brk.element]})
        </span>
      </div>

      <div className="grid grid-cols-2 gap-x-3 gap-y-1 text-[11px] tabular-nums sm:grid-cols-4">
        <div>
          <span className="text-[var(--ink-muted)]">1 实战攻击 </span>
          <span className="font-semibold text-[var(--ink)]">
            {brk.runtimeAtk.toLocaleString()}
          </span>
        </div>
        <div>
          <span className="text-[var(--ink-muted)]">2 倍率区 </span>
          <span className="font-semibold text-[var(--ink)]">
            {(brk.skillMultiplier * 100).toFixed(0)}%
          </span>
        </div>
        <div>
          <span className="text-[var(--ink-muted)]">3 暴击期望 </span>
          <span className="font-semibold text-[var(--ink)]">
            ×{brk.critMult.toFixed(3)}
          </span>
        </div>
        <div>
          <span className="text-[var(--ink-muted)]">4 增伤乘区 </span>
          <span className="font-semibold text-[var(--ink)]">
            ×{brk.dmgBonusMult.toFixed(3)}
          </span>
        </div>
        <div>
          <span className="text-[var(--ink-muted)]">5 增幅乘区 </span>
          <span className="font-semibold text-[var(--ink)]">
            ×{brk.ampMult.toFixed(3)}
          </span>
        </div>
        <div>
          <span className="text-[var(--ink-muted)]">6 脆弱易伤 </span>
          <span className="font-semibold text-[var(--ink)]">
            ×{brk.vulnMult.toFixed(3)}
          </span>
        </div>
        <div>
          <span className="text-[var(--ink-muted)]">7 失衡×防御 </span>
          <span className="font-semibold text-[var(--ink)]">
            ×{brk.staggerMult.toFixed(2)} × {brk.defMult.toFixed(3)}
          </span>
        </div>
        <div>
          <span className="text-[var(--ink-muted)]">8 抗性乘区 </span>
          <span className="font-semibold text-[var(--ink)]">
            ×{brk.resMult.toFixed(3)} ({brk.baseRes}→{brk.effectiveRes})
          </span>
        </div>
      </div>

      {brk.isReaction && (
        <div className="text-[11px] tabular-nums text-[var(--ink-secondary)]">
          等级系数 ×{brk.levelCoeff.toFixed(3)}
          <SlashDivider />
          源石技艺系数 ×{brk.artsIntensityMult.toFixed(3)}
        </div>
      )}

      <div className="text-[11px] text-[var(--ink-muted)]">
        攻击公式：{brk.atkFormulaNote}
      </div>

      {(brk.dmgBonusSources.length > 0 ||
        brk.ampSources.length > 0 ||
        brk.vulnSources.length > 0 ||
        brk.resSources.length > 0) && (
        <div className="flex flex-wrap gap-1 pt-0.5">
          {brk.dmgBonusSources.map((s) => (
            <span
              key={`dmg-${s}`}
              className="rounded-xs bg-[var(--surface-subtle)] px-1.5 py-0.5 text-[10px] text-[var(--ink-secondary)]"
            >
              {s}
            </span>
          ))}
          {brk.ampSources.map((s) => (
            <span
              key={`amp-${s}`}
              className="rounded-xs bg-[var(--accent-bg)] px-1.5 py-0.5 text-[10px] font-medium text-[var(--ink)]"
            >
              {s}
            </span>
          ))}
          {brk.vulnSources.map((s) => (
            <span
              key={`vul-${s}`}
              className="rounded-xs bg-[var(--warn-bg)] px-1.5 py-0.5 text-[10px] font-medium text-[var(--warn)]"
            >
              {s}
            </span>
          ))}
          {brk.resSources.map((s) => (
            <span
              key={`res-${s}`}
              className="rounded-xs bg-[var(--ok-bg)] px-1.5 py-0.5 text-[10px] font-medium text-[var(--ok)]"
            >
              {s}
            </span>
          ))}
        </div>
      )}
    </div>
  );
}

export function CombatTimelinePanel({
  squad,
  simResult,
  audit,
  axisFilter,
  selectedStepIndex,
  onSelectStep,
}: {
  squad: readonly OperatorCombatLoadout[];
  simResult: SingleModeSimulationResult;
  audit: RotationAuditReport;
  axisFilter: AxisFilter;
  selectedStepIndex: number | null;
  onSelectStep: (idx: number | null) => void;
}) {
  const squadNames = useMemo(
    () => squad.map((s) => s.operatorName).filter(Boolean),
    [squad]
  );

  const phaseCounts = useMemo(() => {
    const counts: Record<RotationPhase, number> = {
      charge: 0,
      ready: 0,
      setup: 0,
      burst: 0,
    };
    for (const s of simResult.steps) {
      counts[s.phase] += 1;
    }
    return counts;
  }, [simResult.steps]);

  const visibleSteps = useMemo(() => {
    if (axisFilter === "all") return simResult.steps;
    return simResult.steps.filter((s) => s.axis === axisFilter);
  }, [simResult.steps, axisFilter]);

  const pinnedStep =
    selectedStepIndex != null ? simResult.steps[selectedStepIndex] : undefined;
  const pinnedIssues =
    selectedStepIndex != null
      ? (audit.stepIssuesByIndex[selectedStepIndex] ?? [])
      : [];

  return (
    <section className="rounded-md border border-[var(--border)] bg-[var(--surface)] p-3.5">
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-2.5">
        <div className="flex items-center gap-2">
          <h2 className="text-sm font-bold text-[var(--ink)]">乘区明细</h2>
          <span className="text-xs tabular-nums text-[var(--ink-muted)]">
            {visibleSteps.length} 步
          </span>
        </div>

        <div className="flex flex-wrap items-center gap-1.5">
          {(["charge", "ready", "setup", "burst"] as const).map((ph) => (
            <span
              key={ph}
              className={`inline-flex items-center gap-1 rounded px-2 py-0.5 text-[11px] font-semibold tabular-nums ${PHASE_STYLES[ph].badge}`}
            >
              <span>{PHASE_LABELS[ph]}</span>
              <span className="opacity-75">({phaseCounts[ph]})</span>
            </span>
          ))}
        </div>
      </div>

      {pinnedStep && (
        <div className="mt-3 space-y-2 rounded border border-[var(--ink)] bg-[var(--surface-subtle)]/70 p-3">
          <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
            <div className="flex flex-wrap items-center gap-2">
              <span className="rounded bg-[var(--ink)] px-1.5 py-0.5 font-display-num text-[11px] font-bold text-[var(--surface)]">
                #{pinnedStep.index + 1}
              </span>
              <span className="font-bold text-[var(--ink)]">
                {pinnedStep.operatorName} {pinnedStep.actionLabel}
              </span>
              <span className="text-[11px] tabular-nums text-[var(--ink-muted)]">
                {pinnedStep.roundLabel}
                <SlashDivider />
                {pinnedStep.timeStart.toFixed(2)}s →{" "}
                {pinnedStep.timeEnd.toFixed(2)}s
              </span>
            </div>
            <span className="font-display-num text-xs font-bold tabular-nums text-[var(--ink)]">
              本步 {formatWan(pinnedStep.totalDamage)}
              <SlashDivider />
              累计 {Math.round(pinnedStep.cumulativeDamage).toLocaleString()}
            </span>
          </div>

          {pinnedIssues.map((iss) => (
            <div
              key={iss.id}
              className={`flex items-start gap-1.5 rounded border px-2.5 py-1.5 text-xs ${
                iss.severity === "error"
                  ? "border-[var(--danger)]/45 bg-[var(--danger-bg)] text-[var(--danger)]"
                  : "border-[var(--warn)]/45 bg-[var(--warn-bg)] text-[var(--warn)]"
              }`}
            >
              {iss.severity === "error" ? (
                <AlertCircle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
              ) : (
                <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
              )}
              <span>
                <strong>{iss.title}：</strong>
                {iss.detail}
              </span>
            </div>
          ))}

          <div className="grid grid-cols-1 gap-2 lg:grid-cols-2">
            {pinnedStep.primaryBreakdown && (
              <BreakdownCard
                title="技能直伤"
                brk={pinnedStep.primaryBreakdown}
              />
            )}
            {pinnedStep.reactionBreakdown && (
              <BreakdownCard
                title="异常/爆发"
                brk={pinnedStep.reactionBreakdown}
              />
            )}
          </div>
        </div>
      )}

      <div className="mt-3 space-y-1.5">
        {visibleSteps.map((step: SimulatedTimelineStep, listPos) => {
          const prevStep = listPos > 0 ? visibleSteps[listPos - 1] : null;
          const showSectionHeader =
            !prevStep || prevStep.roundKey !== step.roundKey;
          const roundSummary = showSectionHeader
            ? simResult.rounds.find((r) => r.roundKey === step.roundKey)
            : undefined;
          const isOpen = selectedStepIndex === step.index;
          const phStyle = PHASE_STYLES[step.phase];
          const kindMeta = actionKindBadge(step.kind);
          const stepSev = audit.stepSeverityByIndex[step.index];
          const stepIssues = audit.stepIssuesByIndex[step.index] ?? [];

          return (
            <div key={`${step.specId}-${step.index}`} className="space-y-1.5">
              {showSectionHeader && (
                <div
                  className={`mt-2 flex flex-wrap items-center justify-between gap-2 rounded border px-3 py-1.5 text-xs font-bold ${
                    step.axis === "burst"
                      ? "border-[var(--accent)] bg-[var(--accent-bg)] text-[var(--ink)]"
                      : "border-[var(--cat-op)]/45 bg-[var(--cat-op)]/10 text-[var(--ink)]"
                  }`}
                >
                  <span className="inline-flex items-center gap-1.5">
                    {step.axis === "burst" ? (
                      <Flame className="h-3.5 w-3.5 text-[var(--accent)]" />
                    ) : (
                      <Zap className="h-3.5 w-3.5 text-[var(--cat-op)]" />
                    )}
                    <span>{step.roundLabel}</span>
                  </span>
                  <span className="font-normal tabular-nums text-[var(--ink-secondary)]">
                    {roundSummary ? (
                      <>
                        {roundSummary.startTime.toFixed(1)}s–
                        {roundSummary.endTime.toFixed(1)}s（
                        {roundSummary.stepCount}步 /{" "}
                        {formatWan(roundSummary.totalDamage)}）
                      </>
                    ) : null}
                  </span>
                </div>
              )}

              <div
                className={`rounded border border-l-4 ${phStyle.border} transition-colors ${
                  isOpen
                    ? "border-[var(--ink)] bg-[var(--surface)] shadow-xs"
                    : stepSev === "error"
                      ? "border-[var(--danger)]/55 bg-[var(--danger-bg)]/20"
                      : stepSev === "warn"
                        ? "border-[var(--warn)]/55 bg-[var(--warn-bg)]/20"
                        : "border-[var(--border)] bg-[var(--surface-raised)] hover:border-[var(--border-strong)]"
                }`}
              >
                <div
                  role="button"
                  tabIndex={0}
                  onClick={() => onSelectStep(isOpen ? null : step.index)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      onSelectStep(isOpen ? null : step.index);
                    }
                  }}
                  className="flex cursor-pointer flex-wrap items-center justify-between gap-2 px-2.5 py-2"
                >
                  <div className="flex min-w-0 flex-1 items-center gap-2">
                    <span className="w-14 shrink-0 font-display-num text-xs font-semibold tabular-nums text-[var(--ink-muted)]">
                      #{step.index + 1} {step.timeStart.toFixed(1)}s
                    </span>
                    <OperatorAvatar name={step.operatorName} size="sm" />
                    <span className="inline-flex h-6 w-6 shrink-0 items-center justify-center rounded-full bg-[#383631]">
                      <img
                        src={resolveStepSkillIcon(
                          step.operatorName,
                          step.kind,
                          step.actionLabel
                        )}
                        alt=""
                        loading="lazy"
                        className="h-4 w-4 object-contain"
                      />
                    </span>
                    <div className="min-w-0 flex-1">
                      <div className="flex flex-wrap items-center gap-1.5">
                        <span className="text-xs font-bold text-[var(--ink)]">
                          {step.operatorName}
                        </span>
                        <span
                          className={`shrink-0 rounded px-1.5 py-0.5 text-[10px] font-bold ${kindMeta.cls}`}
                        >
                          {kindMeta.label}
                        </span>
                        <span className="truncate text-xs font-medium text-[var(--ink-secondary)]">
                          {step.actionLabel}
                        </span>
                        {stepIssues.map((iss) => (
                          <span
                            key={iss.id}
                            className={`shrink-0 rounded-xs px-1.5 py-0.5 text-[10px] font-semibold ${
                              iss.severity === "error"
                                ? "bg-[var(--danger-bg)] text-[var(--danger)]"
                                : "bg-[var(--warn-bg)] text-[var(--warn)]"
                            }`}
                          >
                            {iss.category}
                          </span>
                        ))}
                      </div>

                      <div className="mt-1 flex flex-wrap items-center gap-x-2.5 gap-y-1 text-[10px] tabular-nums text-[var(--ink-muted)]">
                        <span className="inline-flex items-center gap-1">
                          <span>技力 {formatSpBars(step.spAfter)}/3格</span>
                          <span className="inline-flex gap-0.5">
                            {[0, 1, 2].map((barIdx) => {
                              const fillPct = Math.max(
                                0,
                                Math.min(100, step.spAfter - barIdx * 100)
                              );
                              return (
                                <span
                                  key={barIdx}
                                  className="inline-block h-1.5 w-3.5 overflow-hidden rounded-xs bg-[var(--border)]"
                                >
                                  <span
                                    className="block h-full bg-[var(--accent-bright)]"
                                    style={{ width: `${fillPct}%` }}
                                  />
                                </span>
                              );
                            })}
                          </span>
                          <span>({step.spDeltaNote})</span>
                        </span>

                        <span className="inline-flex flex-wrap items-center gap-1">
                          {squadNames.map((nm) => {
                            const pctVal = step.ultPctAfter[nm] ?? 0;
                            const full = pctVal >= 100;
                            return (
                              <span
                                key={nm}
                                className={`rounded-xs px-1 ${
                                  full
                                    ? "bg-[var(--ok-bg)] font-semibold text-[var(--ok)]"
                                    : "bg-[var(--surface-subtle)]"
                                }`}
                              >
                                {nm.slice(0, 1)}
                                {full ? "100%" : `${pctVal.toFixed(1)}%`}
                              </span>
                            );
                          })}
                        </span>

                        {step.enemyBadges.slice(0, 4).map((b) => {
                          const badgeIcon = resolveOfficialSubNoteIcon(b);
                          return (
                            <span
                              key={b}
                              className="inline-flex items-center gap-0.5 rounded-xs border border-[var(--border-subtle)] bg-[var(--surface)] px-1 text-[10px] text-[var(--ink-secondary)]"
                            >
                              {badgeIcon && (
                                <img
                                  src={badgeIcon}
                                  alt=""
                                  loading="lazy"
                                  className="h-3 w-3 shrink-0 object-contain"
                                />
                              )}
                              <span>{b}</span>
                            </span>
                          );
                        })}
                      </div>
                    </div>
                  </div>

                  <div className="flex shrink-0 items-center gap-2">
                    <div className="text-right tabular-nums">
                      <div className="font-display-num text-sm font-bold text-[var(--ink)]">
                        {step.totalDamage > 0
                          ? formatWan(step.totalDamage)
                          : "—"}
                      </div>
                      {step.reactionDamage > 0 && (
                        <div className="text-[10px] text-[var(--ok)]">
                          反应 {formatWan(step.reactionDamage)}
                        </div>
                      )}
                      {step.creditedFollowUpOperator &&
                        (step.creditedFollowUpDamage ?? 0) > 0 && (
                          <div className="text-[10px] text-[var(--cat-op)]">
                            {step.creditedFollowUpOperator}{" "}
                            {formatWan(step.creditedFollowUpDamage ?? 0)}
                          </div>
                        )}
                    </div>

                    {isOpen ? (
                      <ChevronUp className="h-3.5 w-3.5 text-[var(--ink-muted)]" />
                    ) : (
                      <ChevronDown className="h-3.5 w-3.5 text-[var(--ink-muted)]" />
                    )}
                  </div>
                </div>
              </div>
            </div>
          );
        })}
      </div>
    </section>
  );
}
