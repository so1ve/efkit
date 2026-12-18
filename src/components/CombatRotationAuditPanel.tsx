import { useMemo, useState } from "react";
import {
  AlertCircle,
  AlertTriangle,
  ArrowRight,
  Check,
  ClipboardPaste,
  Copy,
  FileWarning,
  Info,
  RotateCcw,
  Sliders,
  X,
} from "lucide-react";
import {
  buildSampleFlawedRotationText,
  compareRotations,
  formatRotationBlueprint,
  formatStepShortToken,
  parseRotationText,
  resolveStepSkillIcon,
  type AuditSeverity,
  type OperatorCombatLoadout,
  type RotationAuditIssue,
  type RotationAuditReport,
  type RotationStepSpec,
  type SimulatedTimelineStep,
  type SingleModeSimulationResult,
  type StartMode,
} from "../lib/combat";
import { OperatorAvatar } from "./OperatorAvatar";
import { formatWan, SlashDivider, SwitchToggle } from "./OperatorControls";

export function CombatImportModal({
  open,
  squad,
  mainControlOp,
  startMode,
  currentTimeline,
  onClose,
  onImportRotation,
}: {
  open: boolean;
  squad: readonly OperatorCombatLoadout[];
  mainControlOp: string;
  startMode: StartMode;
  currentTimeline: readonly RotationStepSpec[];
  onClose: () => void;
  onImportRotation: (opts: {
    steps: RotationStepSpec[];
    syncSquadOperators: boolean;
    mentionedOperators: string[];
    detectedMainControl?: string;
    detectedStartMode?: StartMode;
  }) => void;
}) {
  const [text, setText] = useState("");
  const [syncSquad, setSyncSquad] = useState(true);
  const [copiedCurrent, setCopiedCurrent] = useState(false);

  const sampleFlawed = useMemo(
    () => buildSampleFlawedRotationText(squad, mainControlOp),
    [squad, mainControlOp]
  );

  const currentBlueprint = useMemo(
    () =>
      formatRotationBlueprint(
        currentTimeline,
        squad,
        mainControlOp,
        startMode
      ),
    [currentTimeline, squad, mainControlOp, startMode]
  );

  const parsed = useMemo(
    () => parseRotationText(text, squad, mainControlOp),
    [text, squad, mainControlOp]
  );

  if (!open) return null;

  const canSyncSquad =
    parsed.missingFromSquad.length > 0 &&
    parsed.mentionedOperators.length >= 1 &&
    parsed.mentionedOperators.length <= 4;

  const handleCopyCurrent = async () => {
    try {
      await navigator.clipboard.writeText(currentBlueprint);
      setCopiedCurrent(true);
      setTimeout(() => setCopiedCurrent(false), 1800);
    } catch {
      setText(currentBlueprint);
    }
  };

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="导入排轴"
      className="rounded-md border border-[var(--border-strong)] bg-[var(--surface)] p-3.5 shadow-md"
    >
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-2.5">
        <div className="flex items-center gap-2">
          <ClipboardPaste className="h-4 w-4 text-[var(--accent)]" />
          <h3 className="text-sm font-bold text-[var(--ink)]">导入排轴</h3>
        </div>

        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={() => setText(sampleFlawed.text)}
            className="inline-flex h-7 items-center gap-1 rounded border border-[var(--warn)]/45 bg-[var(--warn-bg)] px-2 text-xs font-semibold text-[var(--warn)] hover:brightness-95"
          >
            <FileWarning className="h-3.5 w-3.5" />
            <span>填入错轴示例</span>
          </button>
          <button
            type="button"
            onClick={handleCopyCurrent}
            className="inline-flex h-7 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-xs font-medium text-[var(--ink-secondary)] hover:text-[var(--ink)]"
          >
            {copiedCurrent ? (
              <>
                <Check className="h-3.5 w-3.5 text-[var(--ok)]" />
                <span className="text-[var(--ok)]">已复制</span>
              </>
            ) : (
              <>
                <Copy className="h-3.5 w-3.5" />
                <span>复制当前口令</span>
              </>
            )}
          </button>
          <button
            type="button"
            onClick={onClose}
            aria-label="关闭"
            className="inline-flex h-7 w-7 items-center justify-center rounded border border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink-muted)] hover:text-[var(--ink)]"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      </div>

      <div className="mt-3 grid grid-cols-1 gap-3 lg:grid-cols-12">
        <div className="lg:col-span-7">
          <textarea
            aria-label="排轴文本"
            rows={5}
            value={text}
            onChange={(e) => setText(e.target.value)}
            placeholder={
              "充能第 1 轮: 祀战技 > 诀连携 > 汤汤连携 > 别礼战技 > 祀重击 > 汤汤战技 > 别礼连携 > 祀连携\n爆发轴: 诀终结 > 祀终结 > 汤汤终结 > 祀下落 > 别礼终结 > 祀重击*2 > 诀二段"
            }
            className="w-full rounded border border-[var(--border)] bg-[var(--surface-subtle)] p-2.5 font-mono text-xs leading-relaxed text-[var(--ink)] placeholder:text-[var(--ink-muted)] focus:border-[var(--accent)] focus:bg-[var(--surface)] focus:outline-none"
          />
        </div>

        <div className="flex flex-col justify-between rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/65 p-2.5 lg:col-span-5">
          <div className="space-y-2">
            <div className="flex items-center justify-between text-xs">
              <span className="font-bold text-[var(--ink)]">解析预览</span>
              <span className="tabular-nums text-[var(--ink-muted)]">
                {parsed.steps.length} 步
              </span>
            </div>

            {parsed.steps.length > 0 ? (
              <div className="flex max-h-24 flex-wrap gap-1 overflow-y-auto pr-0.5">
                {parsed.steps.map((st, idx) => (
                  <span
                    key={st.id}
                    className="inline-flex items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface)] px-1.5 py-0.5 text-[11px] text-[var(--ink)]"
                  >
                    <span className="font-display-num text-[10px] text-[var(--ink-muted)]">
                      {idx + 1}
                    </span>
                    <span className="font-medium">
                      {formatStepShortToken(st)}
                    </span>
                  </span>
                ))}
              </div>
            ) : (
              <div className="py-4 text-center text-xs text-[var(--ink-muted)]">
                粘贴排轴文本后预览动作序列
              </div>
            )}

            {parsed.unparsedTokens.length > 0 && (
              <div className="rounded border border-[var(--warn)]/45 bg-[var(--warn-bg)] px-2 py-1 text-[11px] text-[var(--warn)]">
                未识别：{parsed.unparsedTokens.slice(0, 8).join("、")}
              </div>
            )}

            {canSyncSquad && (
              <div className="flex items-center justify-between gap-2 rounded border border-[var(--accent)]/55 bg-[var(--accent-bg)] px-2.5 py-1.5 text-xs">
                <span className="text-[var(--ink)]">
                  同步切换编队（{parsed.missingFromSquad.join("、")}）
                </span>
                <SwitchToggle
                  checked={syncSquad}
                  ariaLabel="同步切换编队"
                  onChange={setSyncSquad}
                />
              </div>
            )}
          </div>

          <div className="mt-3 flex items-center justify-end gap-2 border-t border-[var(--border-subtle)] pt-2">
            <button
              type="button"
              onClick={onClose}
              className="inline-flex h-7 items-center rounded border border-[var(--border)] bg-[var(--surface)] px-3 text-xs font-medium text-[var(--ink-secondary)] hover:text-[var(--ink)]"
            >
              取消
            </button>
            <button
              type="button"
              disabled={parsed.steps.length === 0}
              onClick={() => {
                onImportRotation({
                  steps: parsed.steps,
                  syncSquadOperators: canSyncSquad && syncSquad,
                  mentionedOperators: parsed.mentionedOperators,
                  detectedMainControl: parsed.detectedMainControl,
                  detectedStartMode: parsed.detectedStartMode,
                });
                onClose();
              }}
              className="inline-flex h-7 items-center rounded bg-[var(--accent-bright)] px-3.5 text-xs font-bold text-[var(--accent-ink)] hover:brightness-95 disabled:opacity-45"
            >
              导入
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}

function severityBadgeMeta(sev: AuditSeverity): {
  icon: typeof AlertCircle;
  boxCls: string;
  tagCls: string;
} {
  if (sev === "error") {
    return {
      icon: AlertCircle,
      boxCls: "border-[var(--danger)]/45 bg-[var(--danger-bg)]/55",
      tagCls: "bg-[var(--danger)] text-white",
    };
  }
  if (sev === "warn") {
    return {
      icon: AlertTriangle,
      boxCls: "border-[var(--warn)]/45 bg-[var(--warn-bg)]/55",
      tagCls: "bg-[var(--warn)] text-white",
    };
  }
  return {
    icon: Info,
    boxCls: "border-[var(--border)] bg-[var(--surface-subtle)]/75",
    tagCls:
      "bg-[var(--surface)] text-[var(--ink-secondary)] border border-[var(--border)]",
  };
}

function MiniStepPill({
  step,
  severity,
  onClick,
}: {
  step: SimulatedTimelineStep;
  severity?: AuditSeverity;
  onClick?: () => void;
}) {
  const iconSrc = resolveStepSkillIcon(
    step.operatorName,
    step.kind,
    step.actionLabel
  );
  const borderCls =
    severity === "error"
      ? "border-[var(--danger)] bg-[var(--danger-bg)] text-[var(--danger)]"
      : severity === "warn"
        ? "border-[var(--warn)] bg-[var(--warn-bg)] text-[var(--warn)]"
        : "border-[var(--border)] bg-[var(--surface)] text-[var(--ink)]";

  const durSec = Math.max(0.1, step.timeEnd - step.timeStart).toFixed(1);
  const shortText =
    step.kind === "wait_sp"
      ? step.waitReason === "ink_settle" || step.orbHint === "等待笔意炸"
        ? `等待笔意${durSec}s`
        : step.waitReason === "combo_cd"
          ? `${step.orbHint ?? "等待连携"}${durSec}s`
          : `→${ step.orbHint ?? `回技${durSec}s` }`
      : formatStepShortToken({
          id: step.specId,
          operatorName: step.operatorName,
          kind: step.kind,
        });

  return (
    <button
      type="button"
      onClick={onClick}
      disabled={!onClick}
      title={`#${step.index + 1} (${step.timeStart.toFixed(1)}s) ${step.operatorName} ${step.actionLabel}`}
      className={`inline-flex items-center gap-1 rounded border px-1.5 py-0.5 text-[11px] transition-colors disabled:cursor-default ${borderCls} ${
        onClick ? "hover:border-[var(--ink)]" : ""
      }`}
    >
      <span className="font-display-num text-[10px] opacity-70">
        {step.index + 1}
      </span>
      {step.kind !== "wait_sp" && step.kind !== "field_pickup" && (
        <img
          src={iconSrc}
          alt=""
          loading="lazy"
          className="h-3.5 w-3.5 rounded-full bg-[#35332e] p-0.5 object-contain"
        />
      )}
      <span className="font-medium">{shortText}</span>
    </button>
  );
}

export function CombatRotationAuditPanel({
  currentResult,
  currentAudit,
  recommendedResult,
  recommendedAudit,
  selectedStepIndex,
  onSelectStep,
  onApplyRecommended,
  onTuneGearForThreshold,
}: {
  currentResult: SingleModeSimulationResult;
  currentAudit: RotationAuditReport;
  recommendedResult: SingleModeSimulationResult;
  recommendedAudit: RotationAuditReport;
  selectedStepIndex: number | null;
  onSelectStep: (idx: number) => void;
  onApplyRecommended: () => void;
  onTuneGearForThreshold: () => void;
}) {
  const comparison = useMemo(
    () =>
      compareRotations(
        currentResult,
        currentAudit,
        recommendedResult,
        recommendedAudit,
        "推荐轴"
      ),
    [currentResult, currentAudit, recommendedResult, recommendedAudit]
  );

  const canImproveDps = comparison.dpsDelta > 80;

  return (
    <div className="grid grid-cols-1 items-start gap-3 lg:grid-cols-12">
      {/* Left 5 Cols: Concrete Rotation Problems */}
      <section className="rounded-md border border-[var(--border)] bg-[var(--surface)] p-3.5 lg:col-span-5">
        <div className="flex items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-2">
          <h3 className="text-sm font-bold text-[var(--ink)]">排轴问题</h3>
          <span className="text-xs tabular-nums text-[var(--ink-muted)]">
            {currentAudit.issues.length > 0
              ? `共 ${currentAudit.issues.length} 项`
              : "无冲突"}
          </span>
        </div>

        {currentAudit.issues.length === 0 ? (
          <div className="mt-2.5 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/65 px-3 py-2.5 text-xs text-[var(--ink-secondary)]">
            当前序列无连携断链、卡技力空等或终结技未满问题。
          </div>
        ) : (
          <div className="mt-2.5 max-h-[420px] space-y-2 overflow-y-auto pr-0.5">
            {currentAudit.issues.map((issue: RotationAuditIssue) => {
              const meta = severityBadgeMeta(issue.severity);
              const Icon = meta.icon;
              const isSelected =
                issue.stepIndex != null &&
                selectedStepIndex === issue.stepIndex;

              return (
                <div
                  key={issue.id}
                  className={`rounded border p-2.5 text-xs transition-colors ${meta.boxCls} ${
                    isSelected ? "ring-2 ring-[var(--ink)]" : ""
                  }`}
                >
                  <div className="flex items-start justify-between gap-2">
                    <div className="flex min-w-0 items-start gap-1.5">
                      <Icon className="mt-0.5 h-3.5 w-3.5 shrink-0 text-[var(--ink)]" />
                      <div className="min-w-0">
                        <div className="flex flex-wrap items-center gap-1.5">
                          <span
                            className={`rounded-xs px-1.5 py-0.5 text-[10px] font-bold ${meta.tagCls}`}
                          >
                            {issue.category}
                          </span>
                          <span className="font-bold text-[var(--ink)]">
                            {issue.title}
                          </span>
                        </div>
                        <p className="mt-1 text-[11px] leading-relaxed text-[var(--ink-secondary)]">
                          {issue.detail}
                        </p>
                      </div>
                    </div>

                    {issue.stepIndex != null && (
                      <button
                        type="button"
                        onClick={() => onSelectStep(issue.stepIndex!)}
                        className="shrink-0 rounded border border-[var(--border-strong)] bg-[var(--surface)] px-2 py-1 text-[11px] font-semibold text-[var(--ink)] hover:bg-[var(--accent-bg)]"
                      >
                        #{issue.stepIndex + 1}
                      </button>
                    )}
                  </div>

                  {issue.fixKind === "tune_gear" && (
                    <div className="mt-2 flex justify-end">
                      <button
                        type="button"
                        onClick={onTuneGearForThreshold}
                        className="inline-flex h-6 items-center gap-1 rounded border border-[var(--border-strong)] bg-[var(--surface)] px-2 text-[11px] font-semibold text-[var(--ink)] hover:border-[var(--accent)]"
                      >
                        <Sliders className="h-3 w-3" />
                        <span>自动配装</span>
                      </button>
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        )}
      </section>

      {/* Right 7 Cols: Direct Comparison Against Single Unified Recommended Rotation */}
      <section className="rounded-md border border-[var(--border)] bg-[var(--surface)] p-3.5 lg:col-span-7">
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-2">
          <h3 className="text-sm font-bold text-[var(--ink)]">
            当前轴 vs 推荐轴
          </h3>

          <button
            type="button"
            onClick={onApplyRecommended}
            className="inline-flex h-7 items-center gap-1 rounded bg-[var(--accent-bright)] px-2.5 text-xs font-bold text-[var(--accent-ink)] hover:brightness-95"
          >
            <RotateCcw className="h-3 w-3" />
            <span>采用推荐轴</span>
          </button>
        </div>

        <div className="mt-2.5 grid grid-cols-2 gap-2 sm:grid-cols-4">
          <div className="min-w-0 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/60 p-2">
            <div className="text-[11px] text-[var(--ink-muted)]">秒伤</div>
            <div className="mt-0.5 flex flex-wrap items-baseline gap-1 whitespace-nowrap font-display-num text-xs font-bold tabular-nums text-[var(--ink)] sm:text-sm">
              <span>{formatWan(comparison.dpsCurrent)}</span>
              <ArrowRight className="h-3 w-3 shrink-0 text-[var(--ink-muted)]" />
              <span
                className={
                  canImproveDps ? "text-[var(--ok)]" : "text-[var(--ink)]"
                }
              >
                {formatWan(comparison.dpsCandidate)}/s
              </span>
            </div>
            <div
              className={`mt-0.5 text-[11px] font-semibold tabular-nums ${
                comparison.dpsGainPct > 0.3
                  ? "text-[var(--ok)]"
                  : comparison.dpsGainPct < -0.3
                    ? "text-[var(--warn)]"
                    : "text-[var(--ink-muted)]"
              }`}
            >
              {comparison.dpsGainPct >= 0 ? "+" : ""}
              {comparison.dpsGainPct.toFixed(1)}%
            </div>
          </div>

          <div className="min-w-0 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/60 p-2">
            <div className="text-[11px] text-[var(--ink-muted)]">总伤</div>
            <div className="mt-0.5 flex flex-wrap items-baseline gap-1 whitespace-nowrap font-display-num text-xs font-bold tabular-nums text-[var(--ink)] sm:text-sm">
              <span>{formatWan(comparison.totalDamageCurrent)}</span>
              <ArrowRight className="h-3 w-3 shrink-0 text-[var(--ink-muted)]" />
              <span>{formatWan(comparison.totalDamageCandidate)}</span>
            </div>
            <div className="mt-0.5 whitespace-nowrap text-[11px] tabular-nums text-[var(--ink-muted)]">
              {comparison.durationCurrentSec.toFixed(1)}s →{" "}
              {comparison.durationCandidateSec.toFixed(1)}s
            </div>
          </div>

          <div className="min-w-0 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/60 p-2">
            <div className="text-[11px] text-[var(--ink-muted)]">爆发秒伤</div>
            <div className="mt-0.5 flex flex-wrap items-baseline gap-1 whitespace-nowrap font-display-num text-xs font-bold tabular-nums text-[var(--ink)] sm:text-sm">
              <span>{formatWan(comparison.burstDpsCurrent)}</span>
              <ArrowRight className="h-3 w-3 shrink-0 text-[var(--ink-muted)]" />
              <span className="text-[var(--ok)]">
                {formatWan(comparison.burstDpsCandidate)}/s
              </span>
            </div>
            <div className="mt-0.5 whitespace-nowrap text-[11px] tabular-nums text-[var(--ink-muted)]">
              {comparison.burstEntryCurrentSec != null &&
              comparison.burstEntryCandidateSec != null
                ? `${comparison.burstEntryCurrentSec.toFixed(1)}s → ${comparison.burstEntryCandidateSec.toFixed(1)}s 进爆发`
                : `${comparison.burstDpsGainPct >= 0 ? "+" : ""}${comparison.burstDpsGainPct.toFixed(1)}%`}
            </div>
          </div>

          <div className="min-w-0 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/60 p-2">
            <div className="text-[11px] text-[var(--ink-muted)]">问题 / 空等</div>
            <div className="mt-0.5 flex flex-wrap items-baseline gap-1 whitespace-nowrap font-display-num text-xs font-bold tabular-nums text-[var(--ink)] sm:text-sm">
              <span
                className={
                  comparison.issueCountCurrent > 0
                    ? "text-[var(--danger)]"
                    : "text-[var(--ink)]"
                }
              >
                {comparison.issueCountCurrent}处
              </span>
              <ArrowRight className="h-3 w-3 shrink-0 text-[var(--ink-muted)]" />
              <span className="text-[var(--ok)]">
                {comparison.issueCountCandidate}处
              </span>
            </div>
            <div className="mt-0.5 whitespace-nowrap text-[11px] tabular-nums text-[var(--ink-muted)]">
              空等 {comparison.forcedWaitCurrentSec.toFixed(1)}s →{" "}
              {comparison.forcedWaitCandidateSec.toFixed(1)}s
            </div>
          </div>
        </div>

        {comparison.keyTakeaways.length > 0 && (
          <ul className="mt-2.5 list-inside list-disc space-y-0.5 rounded border border-[var(--accent)]/45 bg-[var(--accent-bg)]/50 px-3 py-2 text-[11px] text-[var(--ink-secondary)]">
            {comparison.keyTakeaways.map((line) => (
              <li key={line}>{line}</li>
            ))}
          </ul>
        )}

        <div className="mt-2.5 overflow-x-auto">
          <table className="w-full min-w-[300px] text-left text-xs tabular-nums">
            <thead>
              <tr className="border-b border-[var(--border-subtle)] text-[11px] text-[var(--ink-muted)]">
                <th className="whitespace-nowrap py-1 pr-2 font-medium">干员</th>
                <th className="whitespace-nowrap px-1.5 py-1 font-medium sm:px-2">
                  当前轴
                </th>
                <th className="whitespace-nowrap px-1.5 py-1 font-medium sm:px-2">
                  推荐轴
                </th>
                <th className="whitespace-nowrap py-1 pl-2 text-right font-medium">
                  差值
                </th>
              </tr>
            </thead>
            <tbody className="divide-y divide-[var(--border-subtle)]">
              {comparison.byOperatorDiff.map((row) => (
                <tr key={row.operatorName}>
                  <td className="whitespace-nowrap py-1.5 pr-2">
                    <span className="inline-flex items-center gap-1.5 font-semibold text-[var(--ink)]">
                      <OperatorAvatar name={row.operatorName} size="xs" />
                      <span>{row.operatorName}</span>
                    </span>
                  </td>
                  <td className="whitespace-nowrap px-1.5 py-1.5 text-[var(--ink-secondary)] sm:px-2">
                    <div className="flex flex-col leading-tight sm:flex-row sm:items-baseline sm:gap-1">
                      <span className="font-semibold text-[var(--ink)]">
                        {formatWan(row.currentDamage)}
                      </span>
                      <span className="text-[10px] text-[var(--ink-muted)] sm:text-[11px]">
                        {row.currentCasts}
                      </span>
                    </div>
                  </td>
                  <td className="whitespace-nowrap px-1.5 py-1.5 text-[var(--ink-secondary)] sm:px-2">
                    <div className="flex flex-col leading-tight sm:flex-row sm:items-baseline sm:gap-1">
                      <span className="font-semibold text-[var(--ink)]">
                        {formatWan(row.candidateDamage)}
                      </span>
                      <span className="text-[10px] text-[var(--ink-muted)] sm:text-[11px]">
                        {row.candidateCasts}
                      </span>
                    </div>
                  </td>
                  <td
                    className={`whitespace-nowrap py-1.5 pl-2 text-right font-semibold ${
                      row.damageDelta > 5000
                        ? "text-[var(--ok)]"
                        : row.damageDelta < -5000
                          ? "text-[var(--warn)]"
                          : "text-[var(--ink-muted)]"
                    }`}
                  >
                    {row.damageDelta >= 0 ? "+" : "-"}
                    {formatWan(Math.abs(row.damageDelta))}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>

        <div className="mt-2.5 space-y-2">
          {comparison.roundDiffs.map((rd) => (
            <div
              key={rd.roundKey}
              className="rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/45 p-2 text-xs"
            >
              <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-1">
                <span className="font-bold text-[var(--ink)]">
                  {rd.roundLabel}
                </span>
                <span className="text-[11px] tabular-nums text-[var(--ink-muted)]">
                  当前 {rd.currentDurationSec.toFixed(1)}s ({formatWan(rd.currentDamage)})
                  <SlashDivider />
                  推荐 {rd.candidateDurationSec.toFixed(1)}s (
                  {formatWan(rd.candidateDamage)})
                </span>
              </div>

              <div className="mt-1.5 grid grid-cols-1 gap-2 sm:grid-cols-2">
                <div>
                  <div className="mb-1 text-[10px] font-semibold text-[var(--ink-muted)]">
                    当前（{rd.currentSteps.length} 步）
                  </div>
                  <div className="flex flex-wrap gap-1">
                    {rd.currentSteps.length > 0 ? (
                      rd.currentSteps.map((st) => (
                        <MiniStepPill
                          key={`cur-${st.index}`}
                          step={st}
                          severity={currentAudit.stepSeverityByIndex[st.index]}
                          onClick={() => onSelectStep(st.index)}
                        />
                      ))
                    ) : (
                      <span className="text-[11px] text-[var(--ink-muted)]">
                        无
                      </span>
                    )}
                  </div>
                </div>

                <div>
                  <div className="mb-1 text-[10px] font-semibold text-[var(--ok)]">
                    推荐轴（{rd.candidateSteps.length} 步）
                  </div>
                  <div className="flex flex-wrap gap-1">
                    {rd.candidateSteps.length > 0 ? (
                      rd.candidateSteps.map((st) => (
                        <MiniStepPill key={`cand-${st.index}`} step={st} />
                      ))
                    ) : (
                      <span className="text-[11px] text-[var(--ink-muted)]">
                        无
                      </span>
                    )}
                  </div>
                </div>
              </div>
            </div>
          ))}
        </div>
      </section>
    </div>
  );
}
