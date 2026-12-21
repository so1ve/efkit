import { useEffect, useState } from "react";
import {
  AlertCircle,
  AlertTriangle,
  ArrowLeft,
  ArrowRight,
  ChevronLeft,
  ChevronRight,
  CopyPlus,
  Play,
  Trash2,
  X,
} from "lucide-react";
import {
  CUE_CONDITION_LABELS,
  formatSpBars,
  getCombatOperator,
  HOLD_KIND_LABELS,
  resolveCueSkillIcon,
  resolveInterpolatedTriggerHint,
  SECTION_KIND_LABELS,
  type CueConditionKind,
  type CueInstructionReport,
  type DamageBreakdownReport,
  type HoldKind,
  type ProgramInstruction,
  type SlotLoadoutState,
} from "../lib/combat";
import { OperatorAvatar } from "./OperatorAvatar";
import { formatWan, SelectMenu } from "./OperatorControls";

function HoldDurationInput({
  holdMs,
  onCommit,
}: {
  holdMs: number;
  onCommit: (nextHoldMs: number) => void;
}) {
  const [draft, setDraft] = useState(() => (holdMs / 1000).toFixed(1));
  useEffect(() => {
    setDraft((holdMs / 1000).toFixed(1));
  }, [holdMs]);

  return (
    <label className="inline-flex h-7 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2">
      <input
        type="number"
        min={0.2}
        max={15}
        step={0.2}
        aria-label="停手等待秒数"
        value={draft}
        onChange={(e) => {
          const raw = e.target.value;
          setDraft(raw);
          const parsed = Number(raw);
          if (
            raw.trim() !== "" &&
            Number.isFinite(parsed) &&
            parsed >= 0.2 &&
            parsed <= 15
          ) {
            onCommit(Math.round(parsed * 1000));
          }
        }}
        onBlur={() => {
          const parsed = Number(draft);
          const clampedMs =
            Number.isFinite(parsed) && parsed > 0
              ? Math.round(Math.max(200, Math.min(15000, parsed * 1000)))
              : holdMs;
          setDraft((clampedMs / 1000).toFixed(1));
          if (clampedMs !== holdMs) {
            onCommit(clampedMs);
          }
        }}
        className="w-10 bg-transparent text-right font-display-num text-xs font-bold tabular-nums text-[var(--ink)] focus:outline-none"
      />
      <span className="text-[10px] text-[var(--ink-muted)]">秒</span>
    </label>
  );
}

const CUE_OPTIONS: readonly { value: CueConditionKind; label: string }[] = [
  { value: "on_ready", label: CUE_CONDITION_LABELS.on_ready },
  {
    value: "after_final_strike",
    label: CUE_CONDITION_LABELS.after_final_strike,
  },
  {
    value: "at_inflict_stacks",
    label: CUE_CONDITION_LABELS.at_inflict_stacks,
  },
  { value: "at_break_stacks", label: CUE_CONDITION_LABELS.at_break_stacks },
  { value: "inside_field", label: CUE_CONDITION_LABELS.inside_field },
  { value: "after_p2_open", label: CUE_CONDITION_LABELS.after_p2_open },
  { value: "immediate", label: CUE_CONDITION_LABELS.immediate },
];

const HOLD_OPTIONS: readonly { value: HoldKind; label: string }[] = [
  { value: "max_stacks", label: HOLD_KIND_LABELS.max_stacks },
  { value: "pool_settle", label: HOLD_KIND_LABELS.pool_settle },
  { value: "custom_duration", label: HOLD_KIND_LABELS.custom_duration },
];

function MultiplierQuickStrip({
  label,
  brk,
}: {
  label: string;
  brk: DamageBreakdownReport;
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
          {brk.isFixedTrueDmg ? (
            <span className="text-[var(--ink-secondary)]">
              {brk.atkFormulaNote}
            </span>
          ) : (
            <>
              <span className="text-[var(--ink-secondary)]">
                实战攻{" "}
                <strong className="font-semibold text-[var(--ink)]">
                  {Math.round(brk.runtimeAtk).toLocaleString()}
                </strong>
              </span>
              <span className="text-[var(--border-strong)]">x</span>
              <span className="text-[var(--ink-secondary)]">
                倍率{" "}
                <strong className="font-semibold text-[var(--ink)]">
                  {(brk.skillMultiplier * 100).toFixed(0)}%
                </strong>
              </span>
              {brk.artsIntensityMult > 1.001 && (
                <>
                  <span className="text-[var(--border-strong)]">x</span>
                  <span className="text-[var(--ink-secondary)]">
                    技艺{" "}
                    <strong className="font-semibold text-[var(--ink)]">
                      {brk.artsIntensityMult.toFixed(2)}
                    </strong>
                  </span>
                </>
              )}
              <span className="text-[var(--border-strong)]">x</span>
              <span className="text-[var(--ink-secondary)]">
                暴击{" "}
                <strong className="font-semibold text-[var(--ink)]">
                  {brk.critMult.toFixed(2)}
                </strong>
              </span>
              <span className="text-[var(--border-strong)]">x</span>
              <span className="text-[var(--ink-secondary)]">
                增伤{" "}
                <strong className="font-semibold text-[var(--ink)]">
                  {brk.dmgBonusMult.toFixed(2)}
                </strong>
              </span>
              {Math.abs(brk.ampMult - 1) > 0.001 && (
                <>
                  <span className="text-[var(--border-strong)]">x</span>
                  <span className="text-[var(--ink-secondary)]">
                    增幅{" "}
                    <strong className="font-semibold text-[var(--ink)]">
                      {brk.ampMult.toFixed(2)}
                    </strong>
                  </span>
                </>
              )}
              <span className="text-[var(--border-strong)]">x</span>
              <span className="text-[var(--ink-secondary)]">
                脆弱{" "}
                <strong className="font-semibold text-[var(--ink)]">
                  {brk.vulnMult.toFixed(2)}
                </strong>
              </span>
              {brk.staggerMult > 1.001 && (
                <>
                  <span className="text-[var(--border-strong)]">x</span>
                  <span className="font-semibold text-[var(--warn)]">
                    失衡 {brk.staggerMult.toFixed(2)}
                  </span>
                </>
              )}
              <span className="text-[var(--border-strong)]">x</span>
              <span className="text-[var(--ink-secondary)]">
                防御 {brk.defMult.toFixed(2)}
              </span>
              <span className="text-[var(--border-strong)]">x</span>
              <span className="text-[var(--ink-secondary)]">
                抗性{" "}
                <strong className="font-semibold text-[var(--ink)]">
                  {brk.resMult.toFixed(2)}
                </strong>
              </span>
            </>
          )}
        </div>

        <div className="flex items-center gap-2">
          <span className="font-display-num font-bold text-[var(--ink)]">
            = {formatWan(brk.expectedDamage)}
          </span>
          {hasSources && (
            <button
              type="button"
              onClick={() => setShowSources((v) => !v)}
              className="rounded border border-[var(--border)] bg-[var(--surface)] px-1.5 py-0.5 text-[10px] font-medium text-[var(--ink-secondary)] hover:text-[var(--ink)]"
            >
              {showSources ? "收起来源" : "乘区来源"}
            </button>
          )}
        </div>
      </div>

      {showSources && hasSources && (
        <div className="mt-1.5 space-y-0.5 border-t border-[var(--border-subtle)] pt-1 text-[10px] text-[var(--ink-secondary)]">
          {brk.dmgBonusSources.length > 0 && (
            <div>增伤：{brk.dmgBonusSources.join(" + ")}</div>
          )}
          {brk.ampSources.length > 0 && (
            <div>增幅：{brk.ampSources.join(" + ")}</div>
          )}
          {brk.vulnSources.length > 0 && (
            <div>脆弱：{brk.vulnSources.join(" + ")}</div>
          )}
          {brk.resSources.length > 0 && (
            <div>减抗：{brk.resSources.join(" + ")}</div>
          )}
        </div>
      )}
    </div>
  );
}

export function CombatStepInspector({
  cue,
  instruction,
  totalCues,
  squad,
  activeStance,
  dockedMobile = false,
  onSelectPrev,
  onSelectNext,
  onPlayFromCue,
  onMoveStep,
  onDuplicateStep,
  onDeleteStep,
  onPatchInstruction,
  onInspectOperator,
  onClose,
}: {
  cue: CueInstructionReport;
  instruction?: ProgramInstruction;
  totalCues: number;
  squad: readonly SlotLoadoutState[];
  activeStance?: string | null;
  dockedMobile?: boolean;
  onSelectPrev: () => void;
  onSelectNext: () => void;
  onPlayFromCue: () => void;
  onMoveStep: (delta: -1 | 1) => void;
  onDuplicateStep: () => void;
  onDeleteStep: () => void;
  onPatchInstruction: (patch: Partial<ProgramInstruction>) => void;
  onInspectOperator?: (operatorIdOrName: string) => void;
  onClose: () => void;
}) {
  const iconSrc = resolveCueSkillIcon(
    cue.operatorName,
    cue.action,
    cue.formId,
    cue.actionLabel
  );
  const triggerRuleText =
    cue.action === "combo"
      ? resolveInterpolatedTriggerHint(
          getCombatOperator(cue.operatorId || cue.operatorName),
          undefined,
          activeStance
        )
      : cue.action === "ultimate_p2"
        ? "破晦阵内完成 2 次主控重击"
        : cue.action === "plunge"
          ? "古老图形水阵存在期间"
          : instruction && instruction.action !== "hold" && instruction.cue !== "on_ready"
            ? CUE_CONDITION_LABELS[instruction.cue]
            : null;

  return (
    <section
      aria-label="操作步骤详情"
      className={`rounded-md border border-[var(--accent)]/65 bg-[var(--surface)] p-2.5 sm:p-3 ${
        dockedMobile
          ? "max-md:fixed max-md:inset-x-2 max-md:bottom-[calc(3.6rem+env(safe-area-inset-bottom)+0.35rem)] max-md:z-30 max-md:max-h-[46dvh] max-md:overflow-y-auto max-md:overscroll-contain max-md:rounded-lg max-md:border-[var(--accent)] max-md:shadow-2xl"
          : ""
      }`}
    >
      {/* Header Row */}
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-2">
        <div className="flex min-w-0 flex-wrap items-center gap-1.5 sm:gap-2">
          <div className="inline-flex shrink-0 items-center rounded border border-[var(--border)] bg-[var(--surface-subtle)]">
            <button
              type="button"
              disabled={cue.programIndex <= 0}
              onClick={onSelectPrev}
              aria-label="检视上一步"
              className="inline-flex h-7 w-7 items-center justify-center text-[var(--ink-secondary)] hover:text-[var(--ink)] disabled:opacity-35 sm:h-6 sm:w-6"
            >
              <ChevronLeft className="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
              disabled={cue.programIndex >= totalCues - 1}
              onClick={onSelectNext}
              aria-label="检视下一步"
              className="inline-flex h-7 w-7 items-center justify-center border-l border-[var(--border)] text-[var(--ink-secondary)] hover:text-[var(--ink)] disabled:opacity-35 sm:h-6 sm:w-6"
            >
              <ChevronRight className="h-3.5 w-3.5" />
            </button>
          </div>

          <span className="shrink-0 whitespace-nowrap rounded bg-[var(--ink)] px-1.5 py-0.5 font-display-num text-xs font-bold text-[var(--surface)]">
            {cue.pressNumber != null ? `#${cue.pressNumber}` : "停手"}
          </span>

          {onInspectOperator && cue.action !== "hold" ? (
            <button
              type="button"
              onClick={() => onInspectOperator(cue.operatorId || cue.operatorName)}
              title={`查看 ${cue.operatorName} 能力详情`}
              className="inline-flex min-w-0 items-center gap-1.5 rounded px-0.5 hover:bg-[var(--surface-subtle)]"
            >
              <OperatorAvatar name={cue.operatorName} size="xs" />
              <img
                src={iconSrc}
                alt=""
                className="h-5 w-5 shrink-0 rounded-full bg-[#252830] p-0.5 object-contain"
              />
              <span className="min-w-0 text-sm font-bold text-[var(--ink)] underline-offset-2 hover:underline">
                {cue.operatorName} {cue.actionLabel}
              </span>
            </button>
          ) : (
            <span className="inline-flex min-w-0 items-center gap-1.5">
              <OperatorAvatar name={cue.operatorName} size="xs" />
              <img
                src={iconSrc}
                alt=""
                className="h-5 w-5 shrink-0 rounded-full bg-[#252830] p-0.5 object-contain"
              />
              <span className="min-w-0 text-sm font-bold text-[var(--ink)]">
                {cue.operatorName} {cue.actionLabel}
              </span>
            </span>
          )}
          <span className="shrink-0 whitespace-nowrap rounded bg-[var(--surface-subtle)] px-1.5 py-0.5 text-[11px] font-medium text-[var(--ink-secondary)]">
            {SECTION_KIND_LABELS[cue.section]}
          </span>
          {cue.isOffField && (
            <span className="shrink-0 whitespace-nowrap rounded bg-[var(--accent-bg)] px-1.5 py-0.5 text-[10px] font-bold text-[var(--ink)]">
              后台脱手并发
            </span>
          )}
        </div>

        {/* Step Edit Actions */}
        <div className="flex flex-wrap items-center gap-1">
          <button
            type="button"
            onClick={onPlayFromCue}
            className="inline-flex h-7.5 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-xs font-semibold text-[var(--ink)] hover:border-[var(--accent)] sm:h-7"
          >
            <Play className="h-3 w-3 fill-current" />
            <span>从此处播放</span>
          </button>
          <button
            type="button"
            disabled={cue.programIndex <= 0}
            onClick={() => onMoveStep(-1)}
            title="前移一位"
            className="inline-flex h-7.5 w-7.5 items-center justify-center rounded border border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink-secondary)] hover:text-[var(--ink)] disabled:opacity-35 sm:h-7 sm:w-7"
          >
            <ArrowLeft className="h-3.5 w-3.5" />
          </button>
          <button
            type="button"
            disabled={cue.programIndex >= totalCues - 1}
            onClick={() => onMoveStep(1)}
            title="后移一位"
            className="inline-flex h-7.5 w-7.5 items-center justify-center rounded border border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink-secondary)] hover:text-[var(--ink)] disabled:opacity-35 sm:h-7 sm:w-7"
          >
            <ArrowRight className="h-3.5 w-3.5" />
          </button>
          <button
            type="button"
            onClick={onDuplicateStep}
            title="复制此步"
            className="inline-flex h-7.5 w-7.5 items-center justify-center rounded border border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink-secondary)] hover:text-[var(--ink)] sm:h-7 sm:w-7"
          >
            <CopyPlus className="h-3.5 w-3.5" />
          </button>
          <button
            type="button"
            onClick={onDeleteStep}
            title="删除此步"
            className="inline-flex h-7.5 w-7.5 items-center justify-center rounded border border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--danger)] hover:border-[var(--danger)] sm:h-7 sm:w-7"
          >
            <Trash2 className="h-3.5 w-3.5" />
          </button>
          <button
            type="button"
            onClick={onClose}
            aria-label="关闭检视栏"
            className="inline-flex h-7.5 w-7.5 items-center justify-center rounded border border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink-muted)] hover:text-[var(--ink)] sm:h-7 sm:w-7"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      </div>

      {/* Pinpoint Block / Dropped-Buff Diagnostic Alert */}
      {cue.blockedReason && (
        <div className="mt-2 flex items-center gap-2 rounded border border-[var(--danger)]/45 bg-[var(--danger-bg)] px-2.5 py-1.5 text-xs font-semibold text-[var(--danger)]">
          <AlertCircle className="h-4 w-4 shrink-0" />
          <span>无法施放：{cue.blockedReason}</span>
        </div>
      )}
      {cue.coverageWarning && (
        <div className="mt-2 flex items-center gap-2 rounded border border-[var(--warn)]/45 bg-[var(--warn-bg)] px-2.5 py-1.5 text-xs font-semibold text-[var(--warn)]">
          <AlertTriangle className="h-4 w-4 shrink-0" />
          <span>增益中断：{cue.coverageWarning}</span>
        </div>
      )}

      {/* Dual-Clock & Resource Telemetry Strip */}
      <div className="mt-2 flex flex-wrap items-center justify-between gap-2 text-xs tabular-nums">
        <div className="flex flex-wrap items-center gap-x-3 gap-y-1 text-[var(--ink-secondary)]">
          <span className="whitespace-nowrap">
            操作时间{" "}
            <strong className="font-display-num text-[var(--ink)]">
              {(cue.pressElapsedMs / 1000).toFixed(2)}s -{" "}
              {(cue.releaseElapsedMs / 1000).toFixed(2)}s
            </strong>
          </span>
          <span className="whitespace-nowrap">
            停表时间{" "}
            <strong className="font-display-num text-[var(--ink)]">
              {(cue.pressCombatMs / 1000).toFixed(2)}s
            </strong>
            {cue.cinematicMs > 0 && (
              <span className="ml-1 text-[11px] text-[var(--ink-muted)]">
                (播片时停 {(cue.cinematicMs / 1000).toFixed(2)}s)
              </span>
            )}
          </span>
          <span className="whitespace-nowrap">
            技力 {formatSpBars(cue.spBefore)} →{" "}
            <strong className="text-[var(--ink)]">
              {formatSpBars(cue.spAfter)}
            </strong>
            {cue.spDeltaNote && (
              <span className="ml-1 text-[11px] text-[var(--ink-muted)]">
                ({cue.spDeltaNote})
              </span>
            )}
          </span>
          {cue.totalDamage > 0 && (
            <span className="whitespace-nowrap">
              本步伤害{" "}
              <strong className="font-display-num text-sm font-bold text-[var(--ink)]">
                {formatWan(cue.totalDamage)}
              </strong>
            </span>
          )}
        </div>

        {/* Squad Ultimate Energy Snapshot After Step */}
        <div className="flex flex-wrap items-center gap-1.5">
          {squad.map((s, idx) =>
            s.operatorName ? (
              <span
                key={`ult-snap-${idx}`}
                className="inline-flex items-center gap-1 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)] px-1.5 py-0.5 text-[10px]"
              >
                <OperatorAvatar name={s.operatorName} size="xs" />
                <span className="font-display-num font-bold text-[var(--ink)]">
                  {Math.round(cue.ultPctAfter[idx] ?? 0)}%
                </span>
              </span>
            ) : null
          )}
        </div>
      </div>

      {/* Inline Cue / Hold Condition Editor + Active Buffs & Enemy State */}
      <div className="mt-2 flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border-subtle)] pt-2 text-[11px]">
        <div className="flex flex-wrap items-center gap-1.5">
          {triggerRuleText && (
            <span className="inline-flex items-center gap-1 rounded border border-[var(--ok)]/35 bg-[var(--ok-bg)] px-1.5 py-0.5 text-[10.5px] font-semibold text-[var(--ink)]">
              <span className="text-[var(--ok)]">触发条件</span>
              <span>{triggerRuleText}</span>
            </span>
          )}
          {cue.cueBadge && (
            <span className="inline-flex items-center gap-1 rounded bg-[var(--surface-subtle)] px-1.5 py-0.5 text-[10.5px] font-semibold text-[var(--ink)]">
              <span className="text-[var(--ink-muted)]">本步作用</span>
              <span>{cue.cueBadge}</span>
            </span>
          )}
          {cue.enemyBadges.map((b, bIdx) => (
            <span
              key={`eb-${bIdx}`}
              className="rounded border border-[var(--border)] bg-[var(--surface)] px-1.5 py-0.5 text-[10px] font-medium text-[var(--ink-secondary)]"
            >
              {b}
            </span>
          ))}
          {cue.coveredBuffs.map((bf, bfIdx) => (
            <span
              key={`cb-${bfIdx}`}
              className="rounded bg-[var(--accent-bg)]/65 px-1.5 py-0.5 text-[10px] font-semibold text-[var(--ink)]"
            >
              {bf}
            </span>
          ))}
          {cue.slackMs > 0 && cue.slackMs < 9000 && (
            <span className="text-[10px] text-[var(--ok)]">
              覆盖余量 {cue.slackMs}ms
            </span>
          )}
        </div>

        {instruction && (
          <div className="flex flex-wrap items-center gap-1.5">
            {instruction.action === "hold" ? (
              <>
                <SelectMenu
                  value={instruction.holdKind ?? "custom_duration"}
                  options={HOLD_OPTIONS}
                  ariaLabel="停手等待类型"
                  surface="subtle"
                  onChange={(holdKind) => onPatchInstruction({ holdKind })}
                />
                {(instruction.holdKind ?? "custom_duration") ===
                  "custom_duration" && (
                  <HoldDurationInput
                    holdMs={instruction.holdMs ?? 1500}
                    onCommit={(holdMs) => onPatchInstruction({ holdMs })}
                  />
                )}
              </>
            ) : (
              <>
                <SelectMenu
                  value={instruction.cue}
                  options={CUE_OPTIONS}
                  ariaLabel="施放时机"
                  surface="subtle"
                  onChange={(nextCue) =>
                    onPatchInstruction({
                      cue: nextCue,
                      cueValue:
                        nextCue === "at_inflict_stacks" ||
                        nextCue === "at_break_stacks"
                          ? Math.max(1, instruction.cueValue || 4)
                          : 0,
                    })
                  }
                />
                {(instruction.cue === "at_inflict_stacks" ||
                  instruction.cue === "at_break_stacks") && (
                  <label className="inline-flex h-7 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2">
                    <input
                      type="number"
                      min={1}
                      max={4}
                      step={1}
                      aria-label="目标层数"
                      value={instruction.cueValue || 4}
                      onChange={(e) =>
                        onPatchInstruction({
                          cueValue: Math.max(
                            1,
                            Math.min(4, Number(e.target.value) || 4)
                          ),
                        })
                      }
                      className="w-7 bg-transparent text-right font-display-num text-xs font-bold tabular-nums text-[var(--ink)] focus:outline-none"
                    />
                    <span className="text-[10px] text-[var(--ink-muted)]">
                      层
                    </span>
                  </label>
                )}
              </>
            )}
          </div>
        )}
      </div>

      {/* Exact Multiplier Breakdown */}
      {(cue.primaryBreakdown || cue.reactionBreakdown) && (
        <div className="mt-2 space-y-1.5">
          {cue.primaryBreakdown && (
            <MultiplierQuickStrip
              label={cue.primaryBreakdown.hitLabel}
              brk={cue.primaryBreakdown}
            />
          )}
          {cue.reactionBreakdown && (
            <MultiplierQuickStrip
              label={cue.reactionBreakdown.hitLabel}
              brk={cue.reactionBreakdown}
            />
          )}
        </div>
      )}
    </section>
  );
}
