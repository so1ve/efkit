import { useState } from "react";
import {
  AlertCircle,
  AlertTriangle,
  ArrowLeft,
  ArrowRight,
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  ChevronUp,
  CopyPlus,
  Crosshair,
  Flame,
  Minus,
  Package,
  Play,
  Plus,
  Scissors,
  Trash2,
  X,
} from "lucide-react";
import {
  COMBAT_CATALOG,
  EMPTY_ENEMY_SNAPSHOT,
  formatSpBars,
  OFFICIAL_INFLICTION_ICONS,
  resolveEnemyOfficialStatusTiles,
  resolveStepSkillIcon,
  SP_NATURAL_REGEN_PER_SEC,
  type DamageMultiplierBreakdown,
  type OperatorCombatLoadout,
  type RotationAuditIssue,
  type RotationPhase,
  type RotationStepSpec,
  type SimulatedTimelineStep,
  type SingleModeSimulationResult,
  type StartMode,
  type TimelineActionKind,
} from "../lib/combat";
import { EnemyAvatar } from "./EnemyAvatar";
import { OperatorAvatar } from "./OperatorAvatar";
import { formatWan, SlashDivider } from "./OperatorControls";

export interface InspectorRoundOption {
  roundKey: string;
  roundLabel: string;
  phase: RotationPhase;
}

function MultiplierQuickStrip({
  label,
  brk,
}: {
  label: string;
  brk: DamageMultiplierBreakdown;
}) {
  const [showSources, setShowSources] = useState(false);
  const hasSources =
    brk.dmgBonusSources.length > 0 ||
    brk.ampSources.length > 0 ||
    brk.vulnSources.length > 0 ||
    brk.resSources.length > 0;

  return (
    <div className="rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/65 px-2.5 py-1.5 text-[11px] tabular-nums">
      <div className="flex flex-wrap items-center justify-between gap-x-2 gap-y-1">
        <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5">
          <span className="font-bold text-[var(--ink)]">{label}</span>
          <span className="text-[var(--ink-secondary)]">
            实战攻{" "}
            <strong className="font-semibold text-[var(--ink)]">
              {Math.round(brk.runtimeAtk).toLocaleString()}
            </strong>
          </span>
          <span className="text-[var(--border-strong)]">×</span>
          <span className="text-[var(--ink-secondary)]">
            倍率{" "}
            <strong className="font-semibold text-[var(--ink)]">
              {(brk.skillMultiplier * 100).toFixed(0)}%
            </strong>
          </span>
          {brk.artsIntensityMult > 1.001 && (
            <>
              <span className="text-[var(--border-strong)]">×</span>
              <span className="text-[var(--ink-secondary)]">
                技艺{" "}
                <strong className="font-semibold text-[var(--ink)]">
                  {brk.artsIntensityMult.toFixed(2)}
                </strong>
              </span>
            </>
          )}
          <span className="text-[var(--border-strong)]">×</span>
          <span className="text-[var(--ink-secondary)]">
            暴击{" "}
            <strong className="font-semibold text-[var(--ink)]">
              {brk.critMult.toFixed(2)}
            </strong>
          </span>
          <span className="text-[var(--border-strong)]">×</span>
          <span className="text-[var(--ink-secondary)]">
            增伤{" "}
            <strong className="font-semibold text-[var(--ink)]">
              {brk.dmgBonusMult.toFixed(2)}
            </strong>
          </span>
          {Math.abs(brk.ampMult - 1) > 0.001 && (
            <>
              <span className="text-[var(--border-strong)]">×</span>
              <span className="text-[var(--ink-secondary)]">
                增幅{" "}
                <strong className="font-semibold text-[var(--ink)]">
                  {brk.ampMult.toFixed(2)}
                </strong>
              </span>
            </>
          )}
          <span className="text-[var(--border-strong)]">×</span>
          <span className="text-[var(--ink-secondary)]">
            脆弱{" "}
            <strong className="font-semibold text-[var(--ink)]">
              {brk.vulnMult.toFixed(2)}
            </strong>
          </span>
          {brk.staggerMult > 1.001 && (
            <>
              <span className="text-[var(--border-strong)]">×</span>
              <span className="font-semibold text-[var(--warn)]">
                失衡 {brk.staggerMult.toFixed(2)}
              </span>
            </>
          )}
          <span className="text-[var(--border-strong)]">×</span>
          <span className="text-[var(--ink-secondary)]">
            防御 {brk.defMult.toFixed(2)}
          </span>
          <span className="text-[var(--border-strong)]">×</span>
          <span className="text-[var(--ink-secondary)]">
            抗性{" "}
            <strong
              className={`font-semibold ${
                brk.resMult > 1.001
                  ? "text-[var(--ok)]"
                  : brk.resMult < 0.999
                    ? "text-[var(--warn)]"
                    : "text-[var(--ink)]"
              }`}
            >
              {brk.resMult.toFixed(2)}
            </strong>
            <span className="ml-0.5 text-[10px] text-[var(--ink-muted)]">
              (抗{Math.round(brk.effectiveRes)})
            </span>
          </span>
        </div>

        <div className="flex items-center gap-2">
          <span className="font-display-num font-bold text-[var(--ink)]">
            = {formatWan(brk.expectedDamage)}
          </span>
          {hasSources && (
            <button
              type="button"
              onClick={() => setShowSources((v) => !v)}
              className="inline-flex h-5 items-center gap-0.5 rounded border border-[var(--border)] bg-[var(--surface)] px-1.5 text-[10px] font-medium text-[var(--ink-secondary)] hover:text-[var(--ink)]"
            >
              <span>词条来源</span>
              {showSources ? (
                <ChevronUp className="h-2.5 w-2.5" />
              ) : (
                <ChevronDown className="h-2.5 w-2.5" />
              )}
            </button>
          )}
        </div>
      </div>

      {showSources && hasSources && (
        <div className="mt-1.5 flex flex-wrap gap-x-3 gap-y-1 border-t border-[var(--border-subtle)] pt-1 text-[10px] text-[var(--ink-muted)]">
          {brk.atkFormulaNote && <span>攻击：{brk.atkFormulaNote}</span>}
          {brk.dmgBonusSources.length > 0 && (
            <span>增伤：{brk.dmgBonusSources.join(" + ")}</span>
          )}
          {brk.ampSources.length > 0 && (
            <span>增幅：{brk.ampSources.join(" + ")}</span>
          )}
          {brk.vulnSources.length > 0 && (
            <span>脆弱/易伤：{brk.vulnSources.join(" + ")}</span>
          )}
          {brk.resSources.length > 0 && (
            <span>减抗：{brk.resSources.join(" + ")}</span>
          )}
        </div>
      )}
    </div>
  );
}

export function CombatStepInspector({
  squad,
  mainControlOp,
  startMode,
  enemyId,
  enemyName,
  enemyLevel,
  simResult,
  step,
  spec,
  issues,
  validKindsForSelectedOp,
  availableRoundButtons,
  isPlayerOpen,
  isPlayerSyncedPostStep,
  onSelectStep,
  onSyncStagePostStep,
  onPlayFromStep,
  onInsertBefore,
  onInsertAfter,
  onMoveStep,
  onDuplicateStep,
  onDeleteStep,
  onSplitNewRoundFromStep,
  onMutateStep,
  onChangeOperator,
}: {
  squad: readonly OperatorCombatLoadout[];
  mainControlOp: string;
  startMode: StartMode;
  enemyId: string;
  enemyName: string;
  enemyLevel: number;
  simResult: SingleModeSimulationResult;
  step: SimulatedTimelineStep;
  spec: RotationStepSpec;
  issues: readonly RotationAuditIssue[];
  validKindsForSelectedOp: ReadonlyArray<{
    kind: TimelineActionKind;
    label: string;
  }>;
  availableRoundButtons: readonly InspectorRoundOption[];
  isPlayerOpen: boolean;
  isPlayerSyncedPostStep: boolean;
  onSelectStep: (stepIndex: number | null) => void;
  onSyncStagePostStep: (step: SimulatedTimelineStep) => void;
  onPlayFromStep: (step: SimulatedTimelineStep) => void;
  onInsertBefore: () => void;
  onInsertAfter: () => void;
  onMoveStep: (delta: -1 | 1) => void;
  onDuplicateStep: () => void;
  onDeleteStep: () => void;
  onSplitNewRoundFromStep: (toBurst: boolean) => void;
  onMutateStep: (
    patch: Partial<
      Pick<
        RotationStepSpec,
        | "operatorName"
        | "kind"
        | "waitSeconds"
        | "roundKey"
        | "roundLabel"
        | "phase"
      >
    >
  ) => void;
  onChangeOperator: (nextOperatorName: string) => void;
}) {
  const prevStep =
    step.index > 0 ? simResult.steps[step.index - 1] : undefined;
  const totalSteps = simResult.steps.length;
  const stepDuration = Math.max(0.1, step.timeEnd - step.timeStart);
  const hud = step.hudState;
  const poisePct = hud.poisePct;
  const enemyVisual = hud.enemy ?? EMPTY_ENEMY_SNAPSHOT;
  const officialEnemyTiles = resolveEnemyOfficialStatusTiles(enemyVisual);
  const skillIcon = resolveStepSkillIcon(
    step.operatorName,
    step.kind,
    step.actionLabel
  );

  // Estimate cumulative Boss HP cut % at end of this step
  const finalDmg = Math.max(1, simResult.totalDamage);
  const cumHpCutPct =
    simResult.hpCutPct > 0
      ? (step.cumulativeDamage / finalDmg) * simResult.hpCutPct
      : 0;

  const inflictIconSpec =
    enemyVisual.inflictElement && enemyVisual.inflictStacks > 0
      ? OFFICIAL_INFLICTION_ICONS[enemyVisual.inflictElement]
      : null;

  return (
    <div
      data-testid="combat-step-inspector"
      className="mt-2 rounded-md border border-[var(--ink)]/30 bg-[var(--surface)] p-2.5 text-xs shadow-2xs"
    >
      {/* Row 1: Step Navigation, Identity, Player Linkage & Step Edit Controls */}
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-2">
        <div className="flex flex-wrap items-center gap-1.5">
          <div className="inline-flex items-center rounded border border-[var(--border)] bg-[var(--surface-subtle)]">
            <button
              type="button"
              disabled={step.index <= 0}
              onClick={() => onSelectStep(step.index - 1)}
              title="检视上一步操作后状态"
              aria-label="检视上一步"
              className="inline-flex h-6 w-6 items-center justify-center text-[var(--ink-secondary)] hover:text-[var(--ink)] disabled:opacity-30"
            >
              <ChevronLeft className="h-3.5 w-3.5" />
            </button>
            <span className="border-x border-[var(--border)] bg-[var(--ink)] px-2 py-0.5 font-display-num text-[11px] font-bold tabular-nums text-[var(--surface)]">
              #{step.index + 1}
              <span className="ml-0.5 font-normal opacity-75">
                /{totalSteps}
              </span>
            </span>
            <button
              type="button"
              disabled={step.index >= totalSteps - 1}
              onClick={() => onSelectStep(step.index + 1)}
              title="检视下一步操作后状态"
              aria-label="检视下一步"
              className="inline-flex h-6 w-6 items-center justify-center text-[var(--ink-secondary)] hover:text-[var(--ink)] disabled:opacity-30"
            >
              <ChevronRight className="h-3.5 w-3.5" />
            </button>
          </div>

          <span className="rounded bg-[var(--surface-subtle)] px-1.5 py-0.5 font-display-num text-[11px] font-semibold tabular-nums text-[var(--ink-secondary)]">
            {step.timeStart.toFixed(1)}s → {step.timeEnd.toFixed(1)}s (
            {stepDuration.toFixed(1)}s)
          </span>

          <span className="inline-flex items-center gap-1.5 font-bold text-[var(--ink)]">
            <OperatorAvatar name={step.operatorName} size="xs" />
            {step.kind === "field_pickup" ? (
              <Package className="h-3.5 w-3.5 text-[var(--warn)]" />
            ) : (
              <img
                src={skillIcon}
                alt=""
                className="h-4 w-4 rounded-xs bg-[#1b1f27] p-0.5 object-contain"
              />
            )}
            <span>
              {step.operatorName} {step.actionLabel}
            </span>
          </span>

          {step.triggerSource && step.triggerSource !== "主动施放" && (
            <span className="rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-1.5 py-0.5 text-[10px] font-medium text-[var(--ink-secondary)]">
              {step.triggerSource}
            </span>
          )}

          {step.microTechTag && (
            <span className="rounded bg-[var(--accent-bg)] px-1.5 py-0.5 text-[10px] font-bold text-[var(--ink)]">
              {step.microTechTag}
            </span>
          )}
        </div>

        <div className="flex flex-wrap items-center gap-1">
          <button
            type="button"
            onClick={() => onSyncStagePostStep(step)}
            title="打开/联动播放器并定格在此步结算后的舞台 HUD 帧"
            className={`inline-flex h-6 items-center gap-1 rounded border px-2 text-[11px] font-semibold transition-colors ${
              isPlayerOpen && isPlayerSyncedPostStep
                ? "border-[var(--accent)] bg-[var(--accent-bg)] text-[var(--ink)]"
                : "border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink-secondary)] hover:border-[var(--accent)] hover:text-[var(--ink)]"
            }`}
          >
            <Crosshair className="h-3 w-3 text-[var(--accent)]" />
            <span>
              {isPlayerOpen && isPlayerSyncedPostStep
                ? "舞台已定格此步后"
                : "舞台定格此步后"}
            </span>
          </button>

          <button
            type="button"
            onClick={() => onPlayFromStep(step)}
            className="inline-flex h-6 items-center gap-1 rounded border border-transparent bg-[var(--accent-bright)] px-2 text-[11px] font-bold text-[var(--accent-ink)] hover:brightness-95"
          >
            <Play className="h-2.5 w-2.5 fill-current" />
            <span>从此步播</span>
          </button>

          <SlashDivider />

          <button
            type="button"
            onClick={onInsertBefore}
            className="inline-flex h-6 items-center gap-0.5 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-1.5 text-[11px] font-semibold text-[var(--ink)] hover:border-[var(--accent)]"
          >
            <Plus className="h-3 w-3" />
            <span>前插</span>
          </button>
          <button
            type="button"
            onClick={onInsertAfter}
            className="inline-flex h-6 items-center gap-0.5 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-1.5 text-[11px] font-semibold text-[var(--ink)] hover:border-[var(--accent)]"
          >
            <Plus className="h-3 w-3" />
            <span>后插</span>
          </button>
          <button
            type="button"
            disabled={step.index === 0}
            onClick={() => onMoveStep(-1)}
            className="inline-flex h-6 items-center gap-0.5 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-1.5 text-[11px] font-medium text-[var(--ink-secondary)] hover:text-[var(--ink)] disabled:opacity-35"
          >
            <ArrowLeft className="h-3 w-3" />
            <span>左移</span>
          </button>
          <button
            type="button"
            disabled={step.index >= totalSteps - 1}
            onClick={() => onMoveStep(1)}
            className="inline-flex h-6 items-center gap-0.5 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-1.5 text-[11px] font-medium text-[var(--ink-secondary)] hover:text-[var(--ink)] disabled:opacity-35"
          >
            <span>右移</span>
            <ArrowRight className="h-3 w-3" />
          </button>
          <button
            type="button"
            onClick={onDuplicateStep}
            className="inline-flex h-6 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-1.5 text-[11px] font-medium text-[var(--ink-secondary)] hover:text-[var(--ink)]"
          >
            <CopyPlus className="h-3 w-3" />
            <span>复制</span>
          </button>
          {step.axis === "charge" && (
            <>
              <button
                type="button"
                onClick={() => onSplitNewRoundFromStep(false)}
                className="inline-flex h-6 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-1.5 text-[11px] font-medium text-[var(--ink-secondary)] hover:text-[var(--ink)]"
              >
                <Scissors className="h-3 w-3" />
                <span>拆新轮</span>
              </button>
              <button
                type="button"
                onClick={() => onSplitNewRoundFromStep(true)}
                className="inline-flex h-6 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-1.5 text-[11px] font-medium text-[var(--ink-secondary)] hover:text-[var(--ink)]"
              >
                <Flame className="h-3 w-3 text-[var(--accent)]" />
                <span>划入爆发</span>
              </button>
            </>
          )}
          <button
            type="button"
            onClick={onDeleteStep}
            className="inline-flex h-6 items-center gap-1 rounded border border-[var(--danger)]/40 bg-[var(--danger-bg)] px-1.5 text-[11px] font-semibold text-[var(--danger)] hover:brightness-95"
          >
            <Trash2 className="h-3 w-3" />
            <span>删除</span>
          </button>
          <button
            type="button"
            onClick={() => onSelectStep(null)}
            aria-label="关闭单步状态检视"
            className="inline-flex h-6 w-6 items-center justify-center rounded border border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink-muted)] hover:text-[var(--ink)]"
          >
            <X className="h-3 w-3" />
          </button>
        </div>
      </div>

      {/* Audit Diagnostics (if any) */}
      {issues.length > 0 && (
        <div className="mt-2 space-y-1">
          {issues.map((iss) => (
            <div
              key={iss.id}
              className={`flex items-start gap-1.5 rounded border px-2 py-1 text-[11px] ${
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
        </div>
      )}

      {/* Row 2: Post-Operation Combat State Snapshot (SP & Damage | 4 Operators | Boss) */}
      <div className="mt-2 grid grid-cols-1 gap-2 lg:grid-cols-12">
        {/* Block 1: Post-Operation SP & Step Damage */}
        <div className="flex flex-col justify-between gap-2 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/55 p-2 lg:col-span-3">
          <div>
            <div className="flex items-center justify-between text-[11px]">
              <span className="font-bold text-[var(--ink)]">操作后公共技力</span>
              <span className="font-display-num font-bold tabular-nums text-[var(--ink)]">
                {formatSpBars(step.spBefore)} → {formatSpBars(step.spAfter)}
              </span>
            </div>

            {/* 3-Bar Segmented SP Gauge */}
            <div className="mt-1 grid grid-cols-3 gap-1">
              {[0, 1, 2].map((barIdx) => {
                const afterFill = Math.max(
                  0,
                  Math.min(100, step.spAfter - barIdx * 100)
                );
                const beforeFill = Math.max(
                  0,
                  Math.min(100, step.spBefore - barIdx * 100)
                );
                return (
                  <div
                    key={`sp-seg-${barIdx}`}
                    className="relative h-2 overflow-hidden rounded-xs border border-[var(--border-strong)]/45 bg-[var(--surface)]"
                  >
                    {beforeFill > afterFill && (
                      <span
                        style={{ width: `${beforeFill}%` }}
                        className="absolute inset-y-0 left-0 bg-[var(--ink)]/18"
                      />
                    )}
                    <span
                      style={{ width: `${afterFill}%` }}
                      className={`absolute inset-y-0 left-0 ${
                        afterFill >= 99.9
                          ? "bg-[var(--accent-bright)]"
                          : "bg-[var(--accent)]"
                      }`}
                    />
                  </div>
                );
              })}
            </div>

            <div className="mt-1 flex flex-wrap items-center justify-between gap-1 text-[10px] tabular-nums text-[var(--ink-muted)]">
              <span>{step.spDeltaNote || "无技力变动"}</span>
              <span>
                {Math.round(step.spBefore)}→{Math.round(step.spAfter)}/300
              </span>
            </div>

            {(step.diag?.spOverflow || step.diag?.forcedSpWaitSec) && (
              <div className="mt-1 flex flex-wrap gap-1">
                {step.diag.forcedSpWaitSec != null &&
                  step.diag.forcedSpWaitSec > 0.05 && (
                    <span className="rounded bg-[var(--warn-bg)] px-1.5 py-0.5 text-[10px] font-semibold text-[var(--warn)]">
                      卡手等技力 {step.diag.forcedSpWaitSec.toFixed(1)}s
                    </span>
                  )}
                {step.diag.spOverflow != null && step.diag.spOverflow >= 5 && (
                  <span className="rounded bg-[var(--warn-bg)] px-1.5 py-0.5 text-[10px] font-semibold text-[var(--warn)]">
                    溢出亏损 {Math.round(step.diag.spOverflow)}点
                  </span>
                )}
              </div>
            )}
          </div>

          <div className="border-t border-[var(--border-subtle)] pt-1.5 tabular-nums">
            <div className="flex items-baseline justify-between">
              <span className="text-[11px] font-bold text-[var(--ink)]">
                本步结算伤害
              </span>
              <span className="font-display-num text-sm font-bold text-[var(--ink)]">
                {step.totalDamage > 0 ? formatWan(step.totalDamage) : "0"}
              </span>
            </div>
            <div className="mt-0.5 flex flex-wrap items-center gap-x-2 gap-y-0.5 text-[10px] text-[var(--ink-secondary)]">
              {step.directDamage > 0 && (
                <span>直伤 {formatWan(step.directDamage)}</span>
              )}
              {step.reactionDamage > 0 && (
                <span className="font-semibold text-[var(--cat-op)]">
                  异常/反应 {formatWan(step.reactionDamage)}
                </span>
              )}
              {step.creditedFollowUpOperator &&
                (step.creditedFollowUpDamage ?? 0) > 0 && (
                  <span className="font-semibold text-[var(--ok)]">
                    {step.creditedFollowUpOperator}结算{" "}
                    {formatWan(step.creditedFollowUpDamage!)}
                  </span>
                )}
            </div>
            <div className="mt-0.5 flex items-center justify-between text-[10px] text-[var(--ink-muted)]">
              <span>累计 {formatWan(step.cumulativeDamage)}</span>
              {cumHpCutPct > 0 && (
                <span>已削血 {cumHpCutPct.toFixed(1)}%</span>
              )}
            </div>
          </div>
        </div>

        {/* Block 2: All 4 Squad Operators Post-Step Energy & Mechanisms */}
        <div className="rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/55 p-2 lg:col-span-5">
          <div className="mb-1.5 flex items-center justify-between text-[11px]">
            <span className="font-bold text-[var(--ink)]">
              四名干员操作后能量与机制
            </span>
            {hud && hud.hudBuffChips.length > 0 && (
              <span className="truncate text-[10px] text-[var(--ink-muted)]">
                全队增益 {hud.hudBuffChips.length} 项生效中
              </span>
            )}
          </div>

          <div className="grid grid-cols-1 gap-1.5 sm:grid-cols-2">
            {squad.map((slot, sIdx) => {
              const opName = slot.operatorName;
              const isActor = opName === step.operatorName;
              const curPct = Math.max(
                0,
                Math.min(100, step.ultPctAfter[opName] ?? 0)
              );
              const prevPct = prevStep
                ? (prevStep.ultPctAfter[opName] ?? 0)
                : startMode === "hot"
                  ? 100
                  : 0;
              const deltaPct = curPct - prevPct;
              const isUltReady = curPct >= 99.95;
              const jueP2 =
                opName === "诀" && hud?.jueP2?.active ? hud.jueP2 : null;
              const ultDur = hud?.activeUltDurations[opName];
              const opMechs =
                hud?.mechanisms.filter(
                  (m) =>
                    m.operatorName === opName &&
                    !(jueP2 && m.label.includes("破晦")) &&
                    !(ultDur && m.label === ultDur.label)
                ) ?? [];
              const bsOvr = hud?.battleSkillOverride[opName];

              return (
                <div
                  key={`insp-op-${sIdx}-${opName}`}
                  className={`rounded border px-2 py-1.5 ${
                    isActor
                      ? "border-[var(--accent)] bg-[var(--surface)]"
                      : "border-[var(--border-subtle)] bg-[var(--surface)]/80"
                  }`}
                >
                  <div className="flex items-center justify-between gap-1">
                    <span className="inline-flex min-w-0 items-center gap-1">
                      <span className="font-display-num text-[10px] font-bold text-[var(--ink-muted)]">
                        0{sIdx + 1}
                      </span>
                      <OperatorAvatar name={opName} size="xs" />
                      <span className="truncate text-[11px] font-bold text-[var(--ink)]">
                        {opName}
                      </span>
                      {opName === mainControlOp && (
                        <span className="rounded-xs bg-[var(--accent-bg)] px-1 text-[9px] font-bold text-[var(--ink)]">
                          主控
                        </span>
                      )}
                    </span>

                    <span className="shrink-0 font-display-num text-[11px] font-bold tabular-nums">
                      <span
                        className={
                          isUltReady ? "text-[var(--ok)]" : "text-[var(--ink)]"
                        }
                      >
                        {curPct.toFixed(1)}%
                      </span>
                      {Math.abs(deltaPct) >= 0.1 && (
                        <span
                          className={`ml-1 text-[10px] ${
                            deltaPct > 0
                              ? "text-[var(--ok)]"
                              : "text-[var(--ink-muted)]"
                          }`}
                        >
                          {deltaPct > 0
                            ? `+${deltaPct.toFixed(1)}%`
                            : `${deltaPct.toFixed(0)}%`}
                        </span>
                      )}
                    </span>
                  </div>

                  {/* Energy Mini-Bar */}
                  <div className="mt-1 h-1.5 overflow-hidden rounded-full bg-[var(--surface-subtle)]">
                    <div
                      style={{
                        width: `${jueP2 ? (jueP2.p2Ready ? 100 : jueP2.clusterHits * 50) : curPct}%`,
                      }}
                      className={`h-full transition-all ${
                        jueP2
                          ? "bg-[#2ebd85]"
                          : isUltReady
                            ? "bg-[var(--accent-bright)]"
                            : "bg-[var(--cat-op)]"
                      }`}
                    />
                  </div>

                  {/* Personal Mechanisms / Active Ultimate / Jue P2 */}
                  <div className="mt-1 flex min-h-[18px] flex-wrap items-center gap-1">
                    {ultDur && (
                      <span className="inline-flex items-center gap-1 rounded bg-[var(--accent-bg)] px-1.5 py-0.2 text-[10px] font-bold tabular-nums text-[var(--ink)]">
                        <img
                          src={
                            COMBAT_CATALOG.operators[opName]?.skills.ultimate
                              .icon ?? skillIcon
                          }
                          alt=""
                          className="h-3 w-3 rounded-xs bg-[#1d2129] object-contain"
                        />
                        <span>
                          {ultDur.label} {ultDur.remainSec.toFixed(1)}s
                        </span>
                      </span>
                    )}

                    {jueP2 && (
                      <span className="inline-flex items-center gap-1 rounded border border-[#2ebd85]/60 bg-[#194d39] px-1.5 py-0.2 text-[10px] font-bold tabular-nums text-white">
                        <span>
                          {jueP2.p2Ready
                            ? "二段就绪"
                            : `集束 ${jueP2.clusterHits}/2`}
                        </span>
                        <span className="opacity-85">
                          {jueP2.windowRemainSec.toFixed(1)}s
                        </span>
                      </span>
                    )}

                    {opMechs.map((m) => (
                      <span
                        key={`${opName}-${m.label}`}
                        className="inline-flex items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-1.5 py-0.2 text-[10px] font-semibold tabular-nums text-[var(--ink)]"
                      >
                        <img
                          src={m.icon}
                          alt=""
                          className="h-3 w-3 rounded-xs bg-[#1b1f27] object-contain"
                        />
                        <span>
                          {m.label} {m.valueText}
                        </span>
                        {m.remainSec != null && (
                          <span className="text-[var(--ink-muted)]">
                            {m.remainSec.toFixed(1)}s
                          </span>
                        )}
                      </span>
                    ))}

                    {bsOvr?.highlight && opMechs.length === 0 && (
                      <span className="rounded border border-[var(--cat-op)]/45 bg-[var(--cat-op)]/10 px-1.5 py-0.2 text-[10px] font-semibold text-[var(--ink)]">
                        {bsOvr.label}
                      </span>
                    )}

                    {!ultDur &&
                      !jueP2 &&
                      opMechs.length === 0 &&
                      !bsOvr?.highlight && (
                        <span className="text-[10px] text-[var(--ink-muted)]">
                          {isUltReady ? "终结技就绪" : "蓄能中"}
                        </span>
                      )}
                  </div>
                </div>
              );
            })}
          </div>
        </div>

        {/* Block 3: Post-Step Boss Inflictions, Poise & Debuffs */}
        <div className="flex flex-col justify-between gap-1.5 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/55 p-2 lg:col-span-4">
          <div>
            <div className="flex items-center justify-between gap-2">
              <span className="inline-flex min-w-0 items-center gap-1.5">
                <EnemyAvatar enemyId={enemyId} name={enemyName} size="xs" />
                <span className="truncate text-[11px] font-bold text-[var(--ink)]">
                  Lv.{enemyLevel} {enemyName}
                </span>
              </span>
              <span
                className={`shrink-0 font-display-num text-[11px] font-bold tabular-nums ${
                  enemyVisual.isStaggered
                    ? "text-[var(--warn)]"
                    : "text-[var(--ink-secondary)]"
                }`}
              >
                {enemyVisual.isStaggered
                  ? "失衡易伤 ×1.3"
                  : `失衡 ${poisePct.toFixed(0)}%`}
              </span>
            </div>

            {/* Stagger Bar */}
            <div className="mt-1 h-1.5 overflow-hidden rounded-full bg-[var(--surface)]">
              <div
                style={{
                  width: `${enemyVisual.isStaggered ? 100 : Math.min(100, poisePct)}%`,
                }}
                className={`h-full ${
                  enemyVisual.isStaggered
                    ? "bg-[var(--warn)]"
                    : "bg-[var(--ink-secondary)]"
                }`}
              />
            </div>

            {/* Infliction & Armor Break Stack Pills (Official Icons) */}
            <div className="mt-1.5 flex flex-wrap items-center gap-1.5">
              {inflictIconSpec ? (
                <span
                  style={{
                    borderColor: inflictIconSpec.accent,
                    backgroundColor: inflictIconSpec.plateBg,
                  }}
                  className="inline-flex h-6 items-center gap-1.5 rounded border px-2 text-[11px] font-bold text-white"
                >
                  <img
                    src={inflictIconSpec.hudIcon}
                    alt=""
                    className="h-3.5 w-3.5 object-contain"
                  />
                  <span>
                    {inflictIconSpec.label} {enemyVisual.inflictStacks}/4层
                  </span>
                  <span className="inline-flex gap-0.5">
                    {[1, 2, 3, 4].map((n) => (
                      <span
                        key={n}
                        style={{
                          backgroundColor:
                            n <= enemyVisual.inflictStacks
                              ? inflictIconSpec.accent
                              : "rgba(255,255,255,0.22)",
                        }}
                        className="h-2 w-1.5 rounded-[1px]"
                      />
                    ))}
                  </span>
                </span>
              ) : (
                <span className="inline-flex h-6 items-center rounded border border-[var(--border)] bg-[var(--surface)] px-2 text-[10px] text-[var(--ink-muted)]">
                  法术附着 0层
                </span>
              )}

              {enemyVisual.armorBreakStacks > 0 ? (
                <span
                  style={{
                    borderColor: OFFICIAL_INFLICTION_ICONS.Break.accent,
                    backgroundColor: OFFICIAL_INFLICTION_ICONS.Break.plateBg,
                  }}
                  className="inline-flex h-6 items-center gap-1.5 rounded border px-2 text-[11px] font-bold text-white"
                >
                  <img
                    src={OFFICIAL_INFLICTION_ICONS.Break.hudIcon}
                    alt=""
                    className="h-3.5 w-3.5 object-contain"
                  />
                  <span>破防 {enemyVisual.armorBreakStacks}/4层</span>
                </span>
              ) : (
                <span className="inline-flex h-6 items-center rounded border border-[var(--border)] bg-[var(--surface)] px-2 text-[10px] text-[var(--ink-muted)]">
                  破防 0层
                </span>
              )}
            </div>
          </div>

          {/* Active Official Status Tiles + Raw Debuff Values */}
          <div className="border-t border-[var(--border-subtle)] pt-1.5">
            {officialEnemyTiles.length === 0 ? (
              <span className="text-[10px] text-[var(--ink-muted)]">
                操作后首领无生效中的异常、脆弱或减抗状态
              </span>
            ) : (
              <div className="flex flex-wrap items-center gap-1">
                {officialEnemyTiles.map((tile) => (
                  <span
                    key={tile.id}
                    title={tile.label}
                    className="inline-flex items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface)] px-1.5 py-0.5 text-[10px] font-semibold text-[var(--ink)]"
                  >
                    <img
                      src={tile.icon}
                      alt=""
                      className="h-3.5 w-3.5 rounded-xs bg-[#181c22] p-0.5 object-contain"
                    />
                    <span className="max-w-[210px] truncate">{tile.label}</span>
                  </span>
                ))}
              </div>
            )}
          </div>
        </div>
      </div>

      {/* Row 3: 8-Zone Multiplier Formula Snapshot (when step deals damage) */}
      {(step.primaryBreakdown || step.reactionBreakdown) && (
        <div className="mt-2 space-y-1">
          {step.primaryBreakdown && (
            <MultiplierQuickStrip
              label={step.primaryBreakdown.hitLabel}
              brk={step.primaryBreakdown}
            />
          )}
          {step.reactionBreakdown && (
            <MultiplierQuickStrip
              label={step.reactionBreakdown.hitLabel}
              brk={step.reactionBreakdown}
            />
          )}
        </div>
      )}

      {/* Row 4: Inline Quick Step Editor */}
      <div className="mt-2 flex flex-wrap items-center gap-x-4 gap-y-1.5 border-t border-[var(--border-subtle)] pt-2">
        {spec.kind !== "wait_sp" && (
          <div className="flex flex-wrap items-center gap-1">
            <span className="text-[11px] font-semibold text-[var(--ink-muted)]">
              换干员
            </span>
            {squad.map((s) => {
              const nm = s.operatorName;
              const active = spec.operatorName === nm;
              return (
                <button
                  key={nm}
                  type="button"
                  onClick={() => onChangeOperator(nm)}
                  className={`inline-flex h-6 items-center gap-1 rounded border px-1.5 text-[11px] transition-colors ${
                    active
                      ? "border-[var(--accent)] bg-[var(--accent-bg)] font-bold text-[var(--ink)]"
                      : "border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink-secondary)] hover:text-[var(--ink)]"
                  }`}
                >
                  <OperatorAvatar name={nm} size="xs" />
                  <span>{nm}</span>
                </button>
              );
            })}
          </div>
        )}

        <div className="flex flex-wrap items-center gap-1">
          <span className="text-[11px] font-semibold text-[var(--ink-muted)]">
            改动作
          </span>
          {validKindsForSelectedOp.map((item) => {
            const active = spec.kind === item.kind;
            return (
              <button
                key={item.kind}
                type="button"
                onClick={() =>
                  onMutateStep({
                    kind: item.kind,
                    ...(item.kind === "wait_sp"
                      ? { waitSeconds: spec.waitSeconds ?? 1.5 }
                      : {}),
                  })
                }
                className={`inline-flex h-6 items-center rounded border px-2 text-[11px] transition-colors ${
                  active
                    ? "border-[var(--ink)] bg-[var(--ink)] font-bold text-[var(--surface)]"
                    : "border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink-secondary)] hover:text-[var(--ink)]"
                }`}
              >
                {item.label}
              </button>
            );
          })}
        </div>

        {spec.kind === "wait_sp" && (
          <div className="flex flex-wrap items-center gap-1">
            <span className="text-[11px] font-semibold text-[var(--ink-muted)]">
              等待 / 过渡时长
            </span>
            {step.waitReason === "sp_process" && (
              <button
                type="button"
                onClick={() =>
                  onMutateStep({
                    kind: "attack_chain",
                  })
                }
                className="inline-flex h-6 items-center rounded border border-[var(--accent)] bg-[var(--accent-bg)] px-2 text-[11px] font-bold text-[var(--ink)] hover:brightness-95"
              >
                换重击加速回技
              </button>
            )}
            {([100, 200, 300] as const).map((targetSp, bIdx) => {
              const needSec =
                targetSp > step.spBefore
                  ? Math.max(
                      0.4,
                      Math.ceil(
                        ((targetSp - step.spBefore) /
                          SP_NATURAL_REGEN_PER_SEC) *
                          10
                      ) / 10
                    )
                  : null;
              if (needSec == null) return null;
              return (
                <button
                  key={targetSp}
                  type="button"
                  onClick={() =>
                    onMutateStep({
                      waitSeconds: Math.min(24, needSec),
                    })
                  }
                  className="inline-flex h-6 items-center rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-[11px] font-semibold text-[var(--ink-secondary)] hover:border-[var(--accent)] hover:text-[var(--ink)]"
                >
                  攒满{bIdx + 1}格
                </button>
              );
            })}
            <button
              type="button"
              onClick={() =>
                onMutateStep({
                  waitSeconds: Math.max(
                    0.5,
                    Math.round(((spec.waitSeconds ?? 1.5) - 0.5) * 10) / 10
                  ),
                })
              }
              className="inline-flex h-6 w-6 items-center justify-center rounded border border-[var(--border)] bg-[var(--surface-subtle)]"
            >
              <Minus className="h-3 w-3" />
            </button>
            <span className="w-10 text-center font-display-num font-bold tabular-nums">
              {(spec.waitSeconds ?? 1.5).toFixed(1)}s
            </span>
            <button
              type="button"
              onClick={() =>
                onMutateStep({
                  waitSeconds: Math.min(
                    24,
                    Math.round(((spec.waitSeconds ?? 1.5) + 0.5) * 10) / 10
                  ),
                })
              }
              className="inline-flex h-6 w-6 items-center justify-center rounded border border-[var(--border)] bg-[var(--surface-subtle)]"
            >
              <Plus className="h-3 w-3" />
            </button>
            {prevStep?.inkRemainingSec != null && (
              <button
                type="button"
                onClick={() =>
                  onMutateStep({
                    waitSeconds: prevStep.inkRemainingSec,
                  })
                }
                className="inline-flex h-6 items-center rounded border border-[var(--accent)]/60 bg-[var(--accent-bg)] px-2 text-[11px] font-semibold text-[var(--ink)] hover:border-[var(--accent)]"
              >
                对齐笔意到期 ({prevStep.inkRemainingSec.toFixed(1)}s)
              </button>
            )}
          </div>
        )}

        <div className="flex flex-wrap items-center gap-1">
          <span className="text-[11px] font-semibold text-[var(--ink-muted)]">
            归属轮次
          </span>
          {availableRoundButtons.map((rb) => {
            const active = step.roundKey === rb.roundKey;
            return (
              <button
                key={rb.roundKey}
                type="button"
                onClick={() =>
                  onMutateStep({
                    roundKey: rb.roundKey,
                    roundLabel:
                      rb.roundKey === "burst"
                        ? "爆发轴"
                        : `充能第 ${rb.roundKey.replace("charge-", "")} 轮`,
                    phase: rb.phase,
                  })
                }
                className={`inline-flex h-6 items-center rounded border px-2 text-[11px] transition-colors ${
                  active
                    ? "border-[var(--accent)] bg-[var(--accent-bg)] font-bold text-[var(--ink)]"
                    : "border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink-secondary)] hover:text-[var(--ink)]"
                }`}
              >
                {rb.roundLabel}
              </button>
            );
          })}
        </div>
      </div>
    </div>
  );
}
