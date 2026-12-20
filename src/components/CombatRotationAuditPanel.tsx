import {
  AlertCircle,
  AlertTriangle,
  Info,
  RotateCcw,
  Sparkles,
} from "lucide-react";
import type {
  AuditIssueReport,
  AuditSeverity,
  ProgramComparisonReport,
  TierSolutionReport,
} from "../lib/combat";
import { OperatorAvatar } from "./OperatorAvatar";
import { formatWan } from "./OperatorControls";

export { CombatImportModal } from "./CombatImportModal";

function severityMeta(sev: AuditSeverity): {
  icon: typeof AlertCircle;
  boxCls: string;
} {
  if (sev === "error") {
    return {
      icon: AlertCircle,
      boxCls: "border-[var(--danger)]/45 bg-[var(--danger-bg)]/55",
    };
  }
  if (sev === "warn") {
    return {
      icon: AlertTriangle,
      boxCls: "border-[var(--warn)]/45 bg-[var(--warn-bg)]/55",
    };
  }
  return {
    icon: Info,
    boxCls: "border-[var(--border)] bg-[var(--surface-subtle)]/75",
  };
}

export function CombatRotationAuditPanel({
  activeSolution,
  benchmarkSolution,
  comparison,
  isCustom,
  onSelectProgramIndex,
  onOptimizeGearForCustom,
  onResetToRecommended,
}: {
  activeSolution: TierSolutionReport;
  benchmarkSolution: TierSolutionReport | null;
  comparison?: ProgramComparisonReport | null;
  isCustom: boolean;
  onSelectProgramIndex: (idx: number) => void;
  onOptimizeGearForCustom: () => void;
  onResetToRecommended: () => void;
}) {
  const actionableIssues = activeSolution.issues.filter(
    (iss) => iss.severity === "error" || iss.severity === "warn"
  );

  if (!isCustom && actionableIssues.length === 0) {
    return null;
  }

  return (
    <section
      aria-label="排轴诊断与推荐轴对比"
      className="space-y-2.5 rounded-md border border-[var(--border)] bg-[var(--surface)] p-3"
    >
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-2">
        <div className="flex items-center gap-2 text-xs">
          <span className="font-bold text-[var(--ink)]">
            {isCustom ? "手排轴审计与推荐轴对比" : "排轴覆盖与充能审计"}
          </span>
          {actionableIssues.length > 0 ? (
            <span className="rounded bg-[var(--warn-bg)] px-1.5 py-0.5 text-[11px] font-bold text-[var(--warn)]">
              检出 {actionableIssues.length} 项待处理风险
            </span>
          ) : (
            <span className="rounded bg-[var(--ok-bg)] px-1.5 py-0.5 text-[11px] font-bold text-[var(--ok)]">
              全部拍点合法且核心出伤吃满覆盖
            </span>
          )}
        </div>

        {isCustom && (
          <div className="flex items-center gap-1.5">
            <button
              type="button"
              onClick={onOptimizeGearForCustom}
              className="inline-flex h-7 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-xs font-semibold text-[var(--ink)] hover:border-[var(--accent)]"
            >
              <Sparkles className="h-3 w-3 text-[var(--accent)]" />
              <span>按此手排轴配装</span>
            </button>
            <button
              type="button"
              onClick={onResetToRecommended}
              className="inline-flex h-7 items-center gap-1 rounded border border-[var(--accent)] bg-[var(--accent-bg)] px-2 text-xs font-bold text-[var(--ink)] hover:brightness-95"
            >
              <RotateCcw className="h-3 w-3" />
              <span>切换回推荐轴</span>
            </button>
          </div>
        )}
      </div>

      {/* Side-by-Side Comparison with Recommended Tier */}
      {isCustom && comparison && benchmarkSolution && (
        <div className="space-y-2">
          <div className="grid grid-cols-2 gap-2 text-xs tabular-nums sm:grid-cols-4">
            <div className="rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/65 p-2">
              <div className="text-[11px] text-[var(--ink-muted)]">
                手排现实秒伤
              </div>
              <div className="mt-0.5 font-display-num text-sm font-bold text-[var(--ink)]">
                {formatWan(comparison.manualElapsedDps)}/s
              </div>
              <div className="text-[10px] text-[var(--ink-muted)]">
                耗时 {comparison.manualElapsedSec.toFixed(1)}s ({comparison.manualPresses}键)
              </div>
            </div>

            <div className="rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/65 p-2">
              <div className="text-[11px] text-[var(--ink-muted)]">
                推荐轴 ({benchmarkSolution.tierLabel})
              </div>
              <div className="mt-0.5 font-display-num text-sm font-bold text-[var(--ink)]">
                {formatWan(comparison.benchmarkElapsedDps)}/s
              </div>
              <div className="text-[10px] text-[var(--ink-muted)]">
                耗时 {comparison.benchmarkElapsedSec.toFixed(1)}s ({comparison.benchmarkPresses}键)
              </div>
            </div>

            <div className="rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/65 p-2">
              <div className="text-[11px] text-[var(--ink-muted)]">
                秒伤差距
              </div>
              <div
                className={`mt-0.5 font-display-num text-sm font-bold ${
                  comparison.elapsedDpsDeltaPct >= -0.2
                    ? "text-[var(--ok)]"
                    : "text-[var(--warn)]"
                }`}
              >
                {comparison.elapsedDpsDeltaPct >= 0 ? "+" : ""}
                {comparison.elapsedDpsDeltaPct.toFixed(1)}%
              </div>
              <div className="text-[10px] text-[var(--ink-muted)]">
                总伤 {formatWan(comparison.manualTotalDamage)} vs{" "}
                {formatWan(comparison.benchmarkTotalDamage)}
              </div>
            </div>

            <div className="rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/65 p-2">
              <div className="text-[11px] text-[var(--ink-muted)]">
                游戏内战斗表秒伤
              </div>
              <div className="mt-0.5 font-display-num text-sm font-bold text-[var(--ink-secondary)]">
                {formatWan(comparison.manualCombatDps)}/s
              </div>
              <div className="text-[10px] text-[var(--ink-muted)]">
                推荐 {formatWan(comparison.benchmarkCombatDps)}/s
              </div>
            </div>
          </div>

          {comparison.byOperator.length > 0 && (
            <div className="flex flex-wrap gap-1.5 text-[11px] tabular-nums">
              {comparison.byOperator.map((row) => (
                <span
                  key={row.operatorName}
                  className="inline-flex items-center gap-1.5 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/50 px-2 py-1"
                >
                  <OperatorAvatar name={row.operatorName} size="xs" />
                  <span className="font-semibold text-[var(--ink)]">
                    {row.operatorName}
                  </span>
                  <span className="text-[var(--ink-secondary)]">
                    {formatWan(row.manualDamage)}
                  </span>
                  <span
                    className={`font-semibold ${
                      row.deltaPct >= -0.5
                        ? "text-[var(--ok)]"
                        : "text-[var(--warn)]"
                    }`}
                  >
                    ({row.deltaPct >= 0 ? "+" : ""}
                    {row.deltaPct.toFixed(1)}%)
                  </span>
                </span>
              ))}
            </div>
          )}
        </div>
      )}

      {/* Actionable Issues List */}
      {actionableIssues.length > 0 && (
        <div className="space-y-1.5">
          {actionableIssues.map((iss: AuditIssueReport, iIdx: number) => {
            const meta = severityMeta(iss.severity);
            const Icon = meta.icon;
            return (
              <div
                key={`iss-${iIdx}`}
                className={`flex flex-wrap items-start justify-between gap-2 rounded border p-2 text-xs ${meta.boxCls}`}
              >
                <div className="flex min-w-0 flex-1 items-start gap-2">
                  <Icon className="mt-0.5 h-3.5 w-3.5 shrink-0 text-[var(--ink)]" />
                  <div className="min-w-0 space-y-0.5">
                    <div className="flex flex-wrap items-center gap-1.5 font-bold text-[var(--ink)]">
                      {iss.pressNumber != null && (
                        <span className="rounded bg-[var(--ink)] px-1 py-0.2 font-display-num text-[10px] text-[var(--surface)]">
                          #{iss.pressNumber}
                        </span>
                      )}
                      {iss.operatorName && (
                        <OperatorAvatar name={iss.operatorName} size="xs" />
                      )}
                      <span>{iss.title}</span>
                    </div>
                    <p className="text-[11px] text-[var(--ink-secondary)]">
                      {iss.detail}
                    </p>
                    {iss.suggestion && (
                      <p className="text-[11px] font-medium text-[var(--ink)]">
                        建议：{iss.suggestion}
                      </p>
                    )}
                  </div>
                </div>

                {iss.programIndex != null && (
                  <button
                    type="button"
                    onClick={() => onSelectProgramIndex(iss.programIndex!)}
                    className="shrink-0 rounded border border-[var(--border)] bg-[var(--surface)] px-2 py-1 text-[11px] font-semibold text-[var(--ink)] hover:border-[var(--accent)]"
                  >
                    定位拍点
                  </button>
                )}
              </div>
            );
          })}
        </div>
      )}
    </section>
  );
}
