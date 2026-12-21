import {
  AlertTriangle,
  ArrowRight,
  CheckCircle2,
  GitBranch,
  Info,
  Repeat,
  ShieldAlert,
  Sparkles,
} from "lucide-react";
import {
  ELEMENT_COLORS,
  type SquadSynergyReport,
} from "../lib/combat";
import { OperatorAvatar } from "./OperatorAvatar";

const VERDICT_TONE_CLASSES: Record<SquadSynergyReport["verdictTone"], string> = {
  ok: "border-[var(--ok)]/40 bg-[var(--ok-bg)] text-[var(--ok)]",
  accent: "border-[var(--accent)] bg-[var(--accent-bg)] text-[var(--ink)]",
  warn: "border-[var(--warn)]/45 bg-[var(--warn-bg)] text-[var(--warn)]",
  danger: "border-[var(--danger)]/45 bg-[var(--danger-bg)] text-[var(--danger)]",
};

const SCORE_TEXT_CLASSES: Record<SquadSynergyReport["verdictTone"], string> = {
  ok: "text-[var(--ok)]",
  accent: "text-[var(--ink)]",
  warn: "text-[var(--warn)]",
  danger: "text-[var(--danger)]",
};

const DIM_BAR_CLASSES: Record<string, string> = {
  combo: "bg-[var(--ok)]",
  coherence: "bg-[var(--cat-op)]",
  sp: "bg-[var(--accent)]",
  charge: "bg-[var(--cat-wp)]",
};

export function CombatSynergyPanel({
  synergy,
  onInspectOperator,
}: {
  synergy: SquadSynergyReport;
  onInspectOperator?: (operatorIdOrName: string) => void;
}) {
  return (
    <div className="grid grid-cols-1 items-start gap-4 lg:grid-cols-12">
      {/* Left Column: Compatibility Score + 4-Dim Breakdown + Diagnostics + Buff Ecosystem */}
      <div className="space-y-4 lg:col-span-5">
        <section
          data-tour="combat-synergy"
          className="rounded-md border border-[var(--border)] bg-[var(--surface)] p-3.5 sm:p-4"
        >
          <div className="flex items-start justify-between gap-3 border-b border-[var(--border-subtle)] pb-3">
            <div>
              <h2 className="text-sm font-bold text-[var(--ink)]">
                配队契合度评估
              </h2>
              <p className="mt-1 text-xs leading-relaxed text-[var(--ink-secondary)]">
                {synergy.summary}
              </p>
            </div>
            <div className="flex shrink-0 flex-col items-end">
              <div className="flex items-baseline gap-0.5 tabular-nums">
                <span
                  className={`font-display-num text-3xl leading-none font-bold tracking-tight ${SCORE_TEXT_CLASSES[synergy.verdictTone]}`}
                >
                  {synergy.compatibilityScore}
                </span>
                <span className="font-display-num text-xs font-medium text-[var(--ink-muted)]">
                  /100
                </span>
              </div>
              <span
                className={`mt-1 inline-flex items-center rounded border px-1.5 py-0.5 text-[10.5px] font-bold ${VERDICT_TONE_CLASSES[synergy.verdictTone]}`}
              >
                {synergy.verdictLabel}
              </span>
            </div>
          </div>

          {/* 4-Dimension Score Breakdown */}
          <div className="mt-3 space-y-2.5 text-xs tabular-nums">
            {synergy.dimensionScores.map((dim) => {
              const pct = dim.max > 0 ? Math.min(100, (dim.score / dim.max) * 100) : 0;
              return (
                <div key={dim.key} className="space-y-1">
                  <div className="flex items-center justify-between gap-2">
                    <div className="flex items-center gap-2">
                      <span className="font-semibold text-[var(--ink)]">
                        {dim.label}
                      </span>
                      <span className="text-[11px] text-[var(--ink-muted)]">
                        {dim.note}
                      </span>
                    </div>
                    <span className="font-display-num font-bold text-[var(--ink)]">
                      {dim.score}
                      <span className="font-normal text-[var(--ink-muted)]">
                        /{dim.max}
                      </span>
                    </span>
                  </div>
                  <div className="h-1.5 w-full overflow-hidden rounded-full bg-[var(--surface-subtle)]">
                    <div
                      style={{ width: `${Math.max(4, pct)}%` }}
                      className={`h-full rounded-full transition-all ${
                        DIM_BAR_CLASSES[dim.key] ?? "bg-[var(--ink)]"
                      }`}
                    />
                  </div>
                </div>
              );
            })}
          </div>

          {/* Transparent Structural Cap / Roster-Integrity Penalty Note */}
          {synergy.penaltyNote && (
            <div className="mt-3 flex items-start gap-2 rounded border border-[var(--danger)]/40 bg-[var(--danger-bg)] px-2.5 py-1.5 text-[11px] leading-snug text-[var(--ink)]">
              <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0 text-[var(--danger)]" />
              <span>{synergy.penaltyNote}</span>
            </div>
          )}

          {/* Diagnostics & Positive Linkages */}
          {synergy.diagnostics.length > 0 && (
            <div className="mt-3.5 space-y-1.5 border-t border-[var(--border-subtle)] pt-3">
              {synergy.diagnostics.map((d, idx) => (
                <div
                  key={`${d.title}-${idx}`}
                  className={`flex items-start gap-2 rounded border px-2.5 py-1.5 text-xs ${
                    d.severity === "warn"
                      ? "border-[var(--warn)]/40 bg-[var(--warn-bg)] text-[var(--ink)]"
                      : d.severity === "ok"
                        ? "border-[var(--ok)]/35 bg-[var(--ok-bg)] text-[var(--ink)]"
                        : "border-[var(--border-subtle)] bg-[var(--surface-subtle)]/70 text-[var(--ink-secondary)]"
                  }`}
                >
                  {d.severity === "warn" ? (
                    <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0 text-[var(--warn)]" />
                  ) : d.severity === "ok" ? (
                    <CheckCircle2 className="mt-0.5 h-3.5 w-3.5 shrink-0 text-[var(--ok)]" />
                  ) : (
                    <Info className="mt-0.5 h-3.5 w-3.5 shrink-0 text-[var(--ink-muted)]" />
                  )}
                  <div className="min-w-0 flex-1">
                    <div className="font-semibold text-[var(--ink)]">
                      {d.title}
                    </div>
                    <div className="mt-0.5 text-[11px] leading-relaxed text-[var(--ink-secondary)]">
                      {d.detail}
                    </div>
                  </div>
                </div>
              ))}
            </div>
          )}
        </section>

        {/* Real Simulated Buff & Vulnerability Coverage */}
        <section className="rounded-md border border-[var(--border)] bg-[var(--surface)] p-3.5 sm:p-4">
          <div className="flex items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-2.5">
            <h2 className="text-sm font-bold text-[var(--ink)]">
              团队协同增益与脆弱
            </h2>
            <span className="text-[11px] tabular-nums text-[var(--ink-muted)]">
              共 {synergy.buffCoverage.length} 项生效
            </span>
          </div>

          {synergy.buffCoverage.length === 0 ? (
            <div className="py-5 text-center text-xs text-[var(--ink-muted)]">
              当前轴内未检测到持续性团队增益或易伤覆盖
            </div>
          ) : (
            <div className="mt-2.5 space-y-2 text-xs tabular-nums">
              {synergy.buffCoverage.slice(0, 12).map((b) => (
                <div key={b.key} className="space-y-1">
                  <div className="flex items-center justify-between gap-2">
                    <div className="flex min-w-0 items-center gap-1.5">
                      {b.ownerName ? (
                        <OperatorAvatar name={b.ownerName} size="xs" />
                      ) : (
                        <Sparkles className="h-3.5 w-3.5 shrink-0 text-[var(--ink-muted)]" />
                      )}
                      <span className="truncate font-medium text-[var(--ink)]">
                        {b.label}
                      </span>
                      {b.valueLabel && (
                        <span className="shrink-0 rounded bg-[var(--surface-subtle)] px-1 py-0.2 font-display-num text-[10.5px] font-bold text-[var(--ink-secondary)]">
                          {b.valueLabel}
                        </span>
                      )}
                    </div>
                    <span className="shrink-0 font-display-num text-[11px] font-semibold text-[var(--ink-secondary)]">
                      {b.uptimePct.toFixed(0)}%
                    </span>
                  </div>
                  <div className="h-1 w-full overflow-hidden rounded-full bg-[var(--surface-subtle)]">
                    <div
                      style={{
                        width: `${Math.max(3, b.uptimePct)}%`,
                        backgroundColor: b.element
                          ? ELEMENT_COLORS[b.element]
                          : "var(--ink-secondary)",
                      }}
                      className="h-full rounded-full"
                    />
                  </div>
                </div>
              ))}
            </div>
          )}
        </section>
      </div>

      {/* Right Column: Directed Trigger Chains + Per-Operator Role & Loop Map */}
      <div className="space-y-4 lg:col-span-7">
        <section className="rounded-md border border-[var(--border)] bg-[var(--surface)] p-3.5 sm:p-4">
          <div className="flex items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-2.5">
            <div className="flex items-center gap-1.5">
              <GitBranch className="h-4 w-4 text-[var(--ink-secondary)]" />
              <h2 className="text-sm font-bold text-[var(--ink)]">
                连携触发链路
              </h2>
            </div>
            <span className="text-[11px] tabular-nums text-[var(--ink-muted)]">
              共 {synergy.edges.length} 条触发链
            </span>
          </div>

          {synergy.edges.length === 0 ? (
            <div className="mt-3 rounded border border-dashed border-[var(--border)] bg-[var(--surface-subtle)]/50 px-3 py-5 text-center text-xs text-[var(--ink-muted)]">
              当前排轴中未产生连携技触发链路，请检查下方干员触发条件
            </div>
          ) : (
            <div className="mt-2.5 divide-y divide-[var(--border-subtle)]">
              {synergy.edges.map((edge, idx) => (
                <div
                  key={`${edge.fromSlot}-${edge.toSlot}-${idx}`}
                  className="flex flex-wrap items-center justify-between gap-2 py-2 text-xs"
                >
                  <div className="flex min-w-0 flex-wrap items-center gap-1.5">
                    <span className="inline-flex items-center gap-1.5 font-bold text-[var(--ink)]">
                      <OperatorAvatar name={edge.fromName} size="xs" />
                      <span>{edge.fromName}</span>
                    </span>
                    <span className="rounded bg-[var(--surface-subtle)] px-1.5 py-0.5 text-[10.5px] font-semibold text-[var(--ink-secondary)]">
                      {edge.sourceAction}
                    </span>
                    {edge.isSelfTrigger ? (
                      <Repeat className="h-3.5 w-3.5 shrink-0 text-[var(--ok)]" />
                    ) : (
                      <ArrowRight className="h-3.5 w-3.5 shrink-0 text-[var(--ink-muted)]" />
                    )}
                    <span className="inline-flex items-center gap-1.5 font-bold text-[var(--ink)]">
                      <OperatorAvatar name={edge.toName} size="xs" />
                      <span>{edge.toName}连携</span>
                    </span>
                    <span className="text-[11px] text-[var(--ink-muted)]">
                      {edge.reason}
                    </span>
                  </div>

                  <span className="shrink-0 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-1.5 py-0.5 font-display-num text-[11px] font-bold tabular-nums text-[var(--ink)]">
                    ×{edge.castCount}
                  </span>
                </div>
              ))}
            </div>
          )}

          {/* Unmet / Reactive Combo Triggers */}
          {synergy.unmetTriggers.length > 0 && (
            <div className="mt-3 space-y-1.5 border-t border-[var(--border-subtle)] pt-2.5">
              {synergy.unmetTriggers.map((u) => (
                <div
                  key={`unmet-${u.slot}-${u.operatorName}`}
                  className={`flex items-start gap-2 rounded border px-2.5 py-2 text-xs ${
                    u.kind === "idle_slot"
                      ? "border-[var(--danger)]/40 bg-[var(--danger-bg)] text-[var(--ink)]"
                      : u.kind === "reactive_hit"
                        ? "border-[var(--border-subtle)] bg-[var(--surface-subtle)]/65 text-[var(--ink-secondary)]"
                        : "border-[var(--warn)]/40 bg-[var(--warn-bg)] text-[var(--ink)]"
                  }`}
                >
                  {u.kind === "reactive_hit" ? (
                    <ShieldAlert className="mt-0.5 h-3.5 w-3.5 shrink-0 text-[var(--ink-muted)]" />
                  ) : (
                    <AlertTriangle
                      className={`mt-0.5 h-3.5 w-3.5 shrink-0 ${
                        u.kind === "idle_slot"
                          ? "text-[var(--danger)]"
                          : "text-[var(--warn)]"
                      }`}
                    />
                  )}
                  <div className="min-w-0 flex-1">
                    <span className="font-bold text-[var(--ink)]">
                      {u.operatorName}
                    </span>
                    <span
                      className={`ml-1.5 text-[11px] font-semibold ${
                        u.kind === "idle_slot"
                          ? "text-[var(--danger)]"
                          : "text-[var(--ink-secondary)]"
                      }`}
                    >
                      {u.kind === "idle_slot"
                        ? "全程未出手（挂机）"
                        : u.kind === "reactive_hit"
                          ? "受击/防反型连携"
                          : u.kind === "unused_prompt"
                            ? "窗口亮起未编入"
                            : "连携未触发"}
                    </span>
                    <div className="mt-0.5 text-[11px] leading-relaxed text-[var(--ink-secondary)]">
                      {u.reason}
                    </div>
                  </div>
                </div>
              ))}
            </div>
          )}
        </section>

        {/* Per-Operator Loop Roles & Trigger Conditions */}
        <section className="rounded-md border border-[var(--border)] bg-[var(--surface)] p-3.5 sm:p-4">
          <div className="border-b border-[var(--border-subtle)] pb-2.5">
            <h2 className="text-sm font-bold text-[var(--ink)]">
              队伍分工与连携条件
            </h2>
          </div>

          <div className="mt-3 grid grid-cols-1 gap-2.5 sm:grid-cols-2">
            {synergy.operatorLoops.map((op) => (
              <div
                key={`loop-${op.slot}-${op.operatorName}`}
                className="flex flex-col gap-1.5 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/45 p-2.5 text-xs"
              >
                <div className="flex items-center justify-between gap-2">
                  <div className="flex min-w-0 items-center gap-1.5">
                    <span className="rounded bg-[var(--surface)] px-1 py-0.2 font-display-num text-[10px] font-bold text-[var(--ink-muted)]">
                      0{op.slot + 1}
                    </span>
                    {onInspectOperator ? (
                      <button
                        type="button"
                        onClick={() => onInspectOperator(op.operatorName)}
                        title={`查看 ${op.operatorName} 能力详情`}
                        className="inline-flex min-w-0 items-center gap-1.5 rounded hover:underline"
                      >
                        <OperatorAvatar name={op.operatorName} size="xs" />
                        <span className="truncate font-bold text-[var(--ink)]">
                          {op.operatorName}
                        </span>
                      </button>
                    ) : (
                      <>
                        <OperatorAvatar name={op.operatorName} size="xs" />
                        <span className="truncate font-bold text-[var(--ink)]">
                          {op.operatorName}
                        </span>
                      </>
                    )}
                    <span className="shrink-0 rounded bg-[var(--surface)] px-1 py-0.2 text-[10px] font-semibold text-[var(--ink-secondary)]">
                      {op.roleLabel}
                    </span>
                    {op.comboStatus === "idle" && (
                      <span className="shrink-0 rounded border border-[var(--danger)]/40 bg-[var(--danger-bg)] px-1 py-0.2 text-[10px] font-bold text-[var(--danger)]">
                        未参战
                      </span>
                    )}
                    {op.activeStance && (
                      <span className="shrink-0 rounded bg-[var(--auto-bg)] px-1 py-0.2 text-[10px] font-semibold text-[var(--auto)]">
                        {op.activeStance}
                      </span>
                    )}
                  </div>
                  <span className="shrink-0 font-display-num text-[11px] tabular-nums text-[var(--ink-muted)]">
                    战{op.battleCasts} / 连{op.comboCasts} / 终{op.ultCasts}
                  </span>
                </div>

                <div className="flex flex-wrap items-center gap-x-2.5 gap-y-0.5 text-[11px]">
                  <span className="text-[var(--ink-secondary)]">
                    触发来源：
                    <strong className="font-semibold text-[var(--ink)]">
                      {op.comboStatus === "idle"
                        ? "全程未出手"
                        : op.triggeredBy.length > 0
                          ? op.triggeredBy.join("、")
                          : op.comboStatus === "reactive_hit"
                            ? "敌方攻击"
                            : "无触发"}
                    </strong>
                  </span>
                  <span className="text-[var(--ink-secondary)]">
                    触发队友：
                    <strong className="font-semibold text-[var(--ink)]">
                      {op.triggersOthers.length > 0
                        ? op.triggersOthers.join("、")
                        : "直伤/增益"}
                    </strong>
                  </span>
                </div>

                <p className="text-[11px] leading-snug text-[var(--ink-muted)]">
                  {op.triggerHint}
                </p>
              </div>
            ))}
          </div>
        </section>
      </div>
    </div>
  );
}
