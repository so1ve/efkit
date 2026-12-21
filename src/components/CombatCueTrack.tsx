import { useState } from "react";
import {
  AlertCircle,
  AlertTriangle,
  ChevronDown,
  ClipboardPaste,
  Clock,
  Flag,
  Flame,
  GanttChartSquare,
  Lock,
  Package,
  Pause,
  Play,
  Plus,
  Repeat,
  RotateCcw,
  Sliders,
  Sparkles,
  Zap,
} from "lucide-react";
import {
  COMBAT_CATALOG,
  DERIVED_POLICY_MODE_LABELS,
  getCombatOperator,
  instructionVisualKind,
  resolveCueSkillIcon,
  resolveInterpolatedTriggerHint,
  resolveOfficialSubNoteIcon,
  TIER_LABELS,
  type CueDropTarget,
  type CueInstructionReport,
  type CueSectionReport,
  type DerivedMovePolicyMode,
  type DerivedPolicyMeta,
  type HoldKind,
  type InstructionActionKind,
  type SlotLoadoutState,
  type TierKey,
  type TierSolutionReport,
} from "../lib/combat";
import {
  clearEfkitDrag,
  computeLinearDropPosition,
  readEfkitDrag,
  startEfkitDrag,
  type CombatStepDragPayload,
} from "../lib/dnd";
import type { CombatPlaybackController } from "./useCombatPlayback";
import { CombatMultiLaneTimeline } from "./CombatMultiLaneTimeline";
import { CombatPlaybackHud } from "./CombatPlaybackBar";
import { SkillPaletteRows } from "./CombatSkillPalette";
import { OperatorAvatar } from "./OperatorAvatar";
import {
  formatWan,
  SegmentedControl,
} from "./OperatorControls";

const POLICY_OPTIONS: readonly {
  value: DerivedMovePolicyMode;
  label: string;
}[] = [
  { value: "auto", label: DERIVED_POLICY_MODE_LABELS.auto },
  { value: "prefer", label: DERIVED_POLICY_MODE_LABELS.prefer },
  { value: "once_per_round", label: DERIVED_POLICY_MODE_LABELS.once_per_round },
  { value: "forbid", label: DERIVED_POLICY_MODE_LABELS.forbid },
];

function orbRingClasses(cue: CueInstructionReport, selected: boolean): string {
  if (cue.blockedReason) {
    return selected
      ? "border-[var(--danger)] bg-[#2a1518] ring-2 ring-[var(--danger)]"
      : "border-[var(--danger)] bg-[#261417]";
  }
  if (cue.coverageWarning) {
    return selected
      ? "border-[var(--warn)] bg-[#2a2013] ring-2 ring-[var(--warn)]"
      : "border-[var(--warn)] bg-[#261d12]";
  }
  const baseRing = selected ? "ring-2 ring-[var(--accent-bright)] scale-105" : "";
  switch (cue.action) {
    case "ultimate":
    case "ultimate_p2":
      return `border-[#f2ca27] bg-[#1e2129] ${baseRing}`;
    case "combo":
      return `border-[#34d399] bg-[#182428] ${baseRing}`;
    case "plunge":
    case "pickup":
      return `border-[#d97736] bg-[#281e19] ${baseRing}`;
    case "hold":
      return `border-dashed border-[var(--border-strong)] bg-[var(--surface-subtle)] ${baseRing}`;
    default:
      return `border-[#4d7bb0] bg-[#1c232d] ${baseRing}`;
  }
}

function CueOrbButton({
  cue,
  isSelected,
  isPlayingActive,
  activeStance,
  onSelect,
  onDropCue,
}: {
  cue: CueInstructionReport;
  isSelected: boolean;
  isPlayingActive: boolean;
  activeStance?: string | null;
  onSelect: () => void;
  onDropCue: (
    payload: CombatStepDragPayload,
    target: CueDropTarget
  ) => void;
}) {
  const [dropSide, setDropSide] = useState<"before" | "after" | null>(null);
  const visualKind = instructionVisualKind({
    action: cue.action,
    formId: cue.formId,
  });
  const iconSrc = resolveCueSkillIcon(
    cue.operatorName,
    cue.action,
    cue.formId,
    cue.actionLabel
  );
  const noteIcon = resolveOfficialSubNoteIcon(cue.cueBadge);
  const comboTriggerText =
    cue.action === "combo"
      ? resolveInterpolatedTriggerHint(
          getCombatOperator(cue.operatorId || cue.operatorName),
          undefined,
          activeStance
        )
      : "";

  return (
    <div
      data-playback-orb={cue.programIndex}
      onDragOver={(e) => {
        const p = readEfkitDrag(e);
        if (!p || p.channel !== "combat-step") return;
        e.preventDefault();
        setDropSide(computeLinearDropPosition(e, "x"));
      }}
      onDragLeave={() => setDropSide(null)}
      onDrop={(e) => {
        const p = readEfkitDrag(e);
        const side = dropSide ?? computeLinearDropPosition(e, "x");
        setDropSide(null);
        if (!p || p.channel !== "combat-step") return;
        e.preventDefault();
        onDropCue(p, {
          anchorProgramIndex: cue.programIndex,
          position: side,
          section: cue.section,
          loopRound: cue.loopRound,
        });
      }}
      className="relative flex w-[70px] shrink-0 snap-start flex-col items-center text-center select-none sm:w-[80px]"
    >
      {dropSide && (
        <span
          aria-hidden="true"
          className={`pointer-events-none absolute top-2 bottom-2 z-20 w-0.5 rounded-full bg-[var(--accent-bright)] ${
            dropSide === "before" ? "-left-1" : "-right-1"
          }`}
        />
      )}

      {/* Top Row: Press Index + Off-Field / Main-Control Tag */}
      <div className="mb-1 flex h-4 items-center justify-center gap-1 text-[10px] leading-none">
        {cue.pressNumber != null ? (
          <span className="font-display-num font-bold tabular-nums text-[var(--ink-secondary)]">
            #{cue.pressNumber}
          </span>
        ) : (
          <span className="font-semibold text-[var(--ink-muted)]">停手</span>
        )}
        {cue.isOffField && (
          <span className="rounded-xs border border-[#4b83bd]/35 bg-[#4b83bd]/12 px-1 py-0.5 text-[9px] font-semibold text-[var(--ink-secondary)]">
            脱手
          </span>
        )}
      </div>

      {/* Center Circular Action Orb */}
      <button
        type="button"
        draggable
        onDragStart={(e) =>
          startEfkitDrag(
            e,
            {
              channel: "combat-step",
              mode: "move",
              fromIndex: cue.programIndex,
              visualKind,
            },
            { kind: "orb", actionKind: visualKind }
          )
        }
        onDragEnd={clearEfkitDrag}
        onClick={onSelect}
        title={`${
          cue.pressNumber != null ? `#${cue.pressNumber} ` : ""
        }${cue.operatorName} ${cue.actionLabel} (${(
          cue.pressElapsedMs / 1000
        ).toFixed(2)}s)${
          comboTriggerText ? ` | 触发：${comboTriggerText}` : ""
        }${cue.cueBadge ? ` | 作用：${cue.cueBadge}` : ""}${
          cue.blockedReason ? ` | 受阻：${cue.blockedReason}` : ""
        }${cue.coverageWarning ? ` | 增益中断：${cue.coverageWarning}` : ""}`}
        className={`group relative flex h-11 w-11 cursor-pointer items-center justify-center rounded-full border-2 transition-transform active:cursor-grabbing ${orbRingClasses(
          cue,
          isSelected || isPlayingActive
        )}`}
      >
        {cue.action === "hold" ? (
          <Clock className="h-4.5 w-4.5 text-[var(--ink-secondary)]" />
        ) : cue.action === "pickup" ? (
          <Package className="h-4.5 w-4.5 text-[#fdba74]" />
        ) : (
          <img
            src={iconSrc}
            alt={cue.actionLabel}
            draggable={false}
            className="h-6 w-6 object-contain"
          />
        )}

        {/* Operator Mini Avatar Corner Badge */}
        {cue.action !== "hold" && (
          <span className="pointer-events-none absolute -top-1 -left-1 rounded-full ring-1 ring-[#14171d]">
            <OperatorAvatar
              name={cue.operatorName}
              size="xs"
              className="!h-4 !w-4 !rounded-full"
            />
          </span>
        )}

        {/* Error or Dropped-Buff Pinpoint Badge */}
        {cue.blockedReason ? (
          <span
            title={cue.blockedReason}
            className="pointer-events-none absolute -top-1 -right-1 inline-flex h-4 w-4 items-center justify-center rounded-full bg-[var(--danger)] text-white shadow-xs"
          >
            <AlertCircle className="h-3 w-3" />
          </span>
        ) : cue.coverageWarning ? (
          <span
            title={cue.coverageWarning}
            className="pointer-events-none absolute -top-1 -right-1 inline-flex h-4 w-4 items-center justify-center rounded-full bg-[var(--warn)] text-white shadow-xs"
          >
            <AlertTriangle className="h-2.5 w-2.5" />
          </span>
        ) : null}
      </button>

      {/* Bottom Labels: Operator + Concise Action + Practical Cue Timing */}
      <span className="mt-1 w-full truncate text-[11px] leading-tight font-bold text-[var(--ink)]">
        {cue.action === "hold"
          ? cue.actionLabel
          : `${cue.operatorName}${cue.shortLabel || "战技"}`}
      </span>

      {cue.blockedReason ? (
        <span
          title={cue.blockedReason}
          className="mt-0.5 w-full truncate rounded-xs bg-[var(--danger-bg)] px-1 py-0.5 text-[9.5px] leading-none font-bold text-[var(--danger)]"
        >
          {cue.blockedReason}
        </span>
      ) : cue.coverageWarning ? (
        <span
          title={cue.coverageWarning}
          className="mt-0.5 w-full truncate rounded-xs bg-[var(--warn-bg)] px-1 py-0.5 text-[9.5px] leading-none font-bold text-[var(--warn)]"
        >
          {cue.coverageWarning}
        </span>
      ) : cue.cueBadge ? (
        <span
          title={cue.cueBadge}
          className="mt-0.5 inline-flex max-w-full items-center justify-center gap-0.5 truncate text-[10px] leading-tight text-[var(--ink-muted)]"
        >
          {noteIcon && (
            <img
              src={noteIcon}
              alt=""
              className="h-2.5 w-2.5 shrink-0 object-contain"
              draggable={false}
            />
          )}
          <span className="truncate">{cue.cueBadge}</span>
        </span>
      ) : null}
    </div>
  );
}

function OnFieldGapBridge({
  gapMs,
  heavyCount,
  controllerName,
  buildsSp,
}: {
  gapMs: number;
  heavyCount: number;
  controllerName: string;
  buildsSp: boolean;
}) {
  const secLabel = `${(gapMs / 1000).toFixed(1)}s`;
  const topLabel =
    heavyCount > 0 ? `重击x${heavyCount}` : buildsSp ? "驻场攒技" : "驻场走位";
  const subLabel = buildsSp ? `+${secLabel}攒技` : `+${secLabel}`;
  return (
    <div
      aria-label={`${controllerName} ${topLabel} ${subLabel}`}
      title={`${controllerName} 驻场持续普攻 / 重击 / 走位攒技 ${secLabel}${
        heavyCount > 0 ? ` (打出 ${heavyCount} 次重击回技)` : ""
      }`}
      className="flex shrink-0 snap-start flex-col items-center justify-start px-0.5 pt-5 text-center select-none"
    >
      <span className="rounded border border-dashed border-[var(--accent)]/55 bg-[var(--accent-bg)]/30 px-1.5 py-0.5 text-[9.5px] leading-none font-bold whitespace-nowrap text-[var(--ink-secondary)]">
        {topLabel}
      </span>
      <span className="my-1 h-px w-8 border-t border-dashed border-[var(--border-strong)]" />
      <span className="font-display-num text-[9.5px] leading-none tabular-nums text-[var(--ink-muted)]">
        {subLabel}
      </span>
    </div>
  );
}

export function CombatCueTrack({
  tiers,
  activeTier,
  activeSolution,
  heroSolution,
  synergyScore,
  isSolving = false,
  isPendingSolve = false,
  isStale = false,
  isCustom,
  hasUnlockedGearDiff,
  squad,
  squadNames,
  paletteBySlot,
  enemyId,
  enemyLevel,
  derivedPoliciesMeta,
  derivedPolicyValues,
  selectedProgramIndex,
  playback,
  trackContainerRef,
  onSelectTier,
  onSelectProgramIndex,
  onApplyMatchedGearToCards,
  onOptimizeGearForCustomProgram,
  onResetToRecommended,
  onOpenImportModal,
  onInspectSynergy,
  onChangeDerivedPolicy,
  onInsertMove,
  onInsertHold,
  onDropCue,
}: {
  tiers: readonly TierSolutionReport[];
  activeTier: TierKey;
  activeSolution: TierSolutionReport | null;
  heroSolution?: TierSolutionReport | null;
  synergyScore?: {
    score: number;
    verdictLabel: string;
    tone: "ok" | "accent" | "warn" | "danger";
  } | null;
  isSolving?: boolean;
  isPendingSolve?: boolean;
  isStale?: boolean;
  isCustom: boolean;
  hasUnlockedGearDiff: boolean;
  squad: readonly SlotLoadoutState[];
  squadNames: readonly string[];
  paletteBySlot?: readonly import("../lib/combat").OperatorPaletteReport[];
  enemyId: string;
  enemyLevel: number;
  derivedPoliciesMeta: readonly DerivedPolicyMeta[];
  derivedPolicyValues: Record<string, DerivedMovePolicyMode>;
  selectedProgramIndex: number | null;
  playback: CombatPlaybackController;
  trackContainerRef: React.RefObject<HTMLDivElement | null>;
  onSelectTier: (tier: TierKey) => void;
  onSelectProgramIndex: (idx: number | null) => void;
  onApplyMatchedGearToCards: () => void;
  onOptimizeGearForCustomProgram: () => void;
  onResetToRecommended: () => void;
  onOpenImportModal: () => void;
  onInspectSynergy?: () => void;
  onChangeDerivedPolicy: (key: string, mode: DerivedMovePolicyMode) => void;
  onInsertMove: (
    operatorName: string,
    action: InstructionActionKind,
    formId?: string
  ) => void;
  onInsertHold: (holdKind: HoldKind, holdMs?: number) => void;
  onDropCue: (payload: CombatStepDragPayload, target: CueDropTarget) => void;
}) {
  const [expandedSections, setExpandedSections] = useState<
    Record<string, boolean>
  >({});
  const [showMultiLane, setShowMultiLane] = useState(false);
  const [showPalette, setShowPalette] = useState(false);
  const [showPolicyPopover, setShowPolicyPopover] = useState(false);

  const enemyName =
    COMBAT_CATALOG.enemies.find((e) => e.id === enemyId)?.name ?? "测试目标";

  const cueByProgramIdx = new Map<number, CueInstructionReport>();
  if (activeSolution) {
    for (const c of activeSolution.cues) {
      cueByProgramIdx.set(c.programIndex, c);
    }
  }

  const activePolicyOverrideCount = Object.values(derivedPolicyValues).filter(
    (m) => m && m !== "auto"
  ).length;

  const buildTrackRows = (sections: readonly CueSectionReport[]) => {
    const totalBursts = sections.filter((s) => s.kind === "burst_payoff").length;
    const totalChargeRounds = sections
      .filter((s) => s.kind === "charge_loop")
      .reduce((acc, s) => acc + Math.max(1, s.roundProgramIndices.length), 0);

    let chargeRoundNo = 0;
    let burstNo = 0;
    let prevRowCursorMs = 0;

    const rows: Array<{
      key: string;
      title: string;
      rowKind: "opener" | "charge" | "burst";
      isBurst: boolean;
      repeatBadge?: string;
      startElapsedMs: number;
      endElapsedMs: number;
      prevCursorMs: number;
      totalDamage: number;
      indices: readonly number[];
      toggleAction?: { label: string; onClick: () => void };
    }> = [];

    for (const sec of sections) {
      if (sec.kind === "charge_loop") {
        const roundCount = sec.roundProgramIndices.length;
        const expandStateKey = `${squadNames.join(",")}:${isCustom ? "custom" : activeTier}:${sec.key}`;
        // Only collapse long identical solo-squad loops (>=5 identical rounds); standard 1-4 round & varied schedules stack vertically per round
        const canCollapseLongUniform =
          !sec.hasTailVariation && sec.repeatCount >= 5 && roundCount >= 5;
        const isExpanded = canCollapseLongUniform
          ? (expandedSections[expandStateKey] ?? false)
          : true;

        if (canCollapseLongUniform && !isExpanded) {
          chargeRoundNo += roundCount;
          rows.push({
            key: sec.key,
            title: "充能循环",
            rowKind: "charge",
            isBurst: false,
            repeatBadge: `x${sec.repeatCount}`,
            startElapsedMs: sec.startElapsedMs,
            endElapsedMs: sec.endElapsedMs,
            prevCursorMs: prevRowCursorMs,
            totalDamage: sec.totalDamage,
            indices: sec.templateProgramIndices,
            toggleAction: {
              label: `展开${sec.repeatCount}轮`,
              onClick: () =>
                setExpandedSections((prev) => ({
                  ...prev,
                  [expandStateKey]: true,
                })),
            },
          });
          prevRowCursorMs = sec.endElapsedMs;
          continue;
        }

        const rounds =
          roundCount > 0 ? sec.roundProgramIndices : [sec.templateProgramIndices];
        rounds.forEach((rIndices, rIdx) => {
          chargeRoundNo += 1;
          const firstCue =
            rIndices.length > 0 ? cueByProgramIdx.get(rIndices[0]!) : undefined;
          const lastCue =
            rIndices.length > 0
              ? cueByProgramIdx.get(rIndices[rIndices.length - 1]!)
              : undefined;
          const roundDamage = rIndices.reduce(
            (sum, pIdx) => sum + (cueByProgramIdx.get(pIdx)?.totalDamage ?? 0),
            0
          );
          const rowStartMs = firstCue?.pressElapsedMs ?? sec.startElapsedMs;
          const rowEndMs = lastCue?.releaseElapsedMs ?? sec.endElapsedMs;
          const rowPrevCursorMs = prevRowCursorMs;
          prevRowCursorMs = lastCue
            ? lastCue.isOffField
              ? lastCue.pressElapsedMs
              : lastCue.releaseElapsedMs
            : rowEndMs;
          rows.push({
            key: `${sec.key}-r-${rIdx}`,
            title:
              totalChargeRounds <= 1
                ? "充能铺垫"
                : `充能第 ${chargeRoundNo} 轮`,
            rowKind: "charge",
            isBurst: false,
            startElapsedMs: rowStartMs,
            endElapsedMs: rowEndMs,
            prevCursorMs: rowPrevCursorMs,
            totalDamage: roundDamage,
            indices: rIndices,
            toggleAction:
              canCollapseLongUniform && rIdx === 0
                ? {
                    label: "折叠循环",
                    onClick: () =>
                      setExpandedSections((prev) => ({
                        ...prev,
                        [expandStateKey]: false,
                      })),
                  }
                : undefined,
          });
        });
      } else {
        const isBurst = sec.kind === "burst_payoff";
        if (isBurst) burstNo += 1;
        rows.push({
          key: sec.key,
          title:
            isBurst && totalBursts > 1
              ? `第 ${burstNo} 轮爆发`
              : sec.title,
          rowKind: isBurst ? "burst" : "opener",
          isBurst,
          startElapsedMs: sec.startElapsedMs,
          endElapsedMs: sec.endElapsedMs,
          prevCursorMs: prevRowCursorMs,
          totalDamage: sec.totalDamage,
          indices: sec.templateProgramIndices,
        });
        prevRowCursorMs = sec.endElapsedMs;
      }
    }

    return rows;
  };

  const displayHero = heroSolution !== undefined ? heroSolution : activeSolution;
  const elapsedSec = displayHero ? displayHero.elapsedMs / 1000 : 0;
  const combatSec = displayHero ? displayHero.combatMs / 1000 : 0;
  const showSolvingBar = isSolving || isPendingSolve;

  return (
    <section
      ref={trackContainerRef}
      data-tour="combat-horizontal-axis"
      className="relative overflow-hidden rounded-lg border border-[var(--border-strong)]/80 bg-[var(--surface)] shadow-xs"
    >
      {/* Sleek Top-Edge Progress Bar (replaces floating spinner with zero layout shift) */}
      <div
        aria-hidden="true"
        className="h-[2px] w-full overflow-hidden bg-[var(--border-subtle)]"
      >
        {showSolvingBar && (
          <div className="ef-progress-bar h-full w-1/2 bg-[var(--accent-bright)]" />
        )}
      </div>

      {/* Primary Centerpiece Header: Hero DPS Telemetry + Unified 3-Tier Switcher + Primary Play CTA */}
      <div className="flex flex-col gap-3 border-b border-[var(--border)] bg-[var(--surface-raised)]/65 px-3 py-3 sm:px-4 lg:flex-row lg:items-center lg:justify-between">
        {/* Focal Telemetry Block */}
        <div className="flex min-w-0 flex-wrap items-end gap-x-4 gap-y-1.5">
          <div
            title="含大招动画耗时的实际秒伤"
            className="flex flex-col"
          >
            <div className="flex items-center gap-2">
              <span className="text-[11px] font-semibold text-[var(--ink-muted)]">
                实机秒伤
              </span>
              <span
                aria-live="polite"
                className={`inline-flex h-4 items-center gap-1 rounded px-1.5 text-[10px] font-semibold transition-opacity ${
                  showSolvingBar
                    ? "bg-[var(--auto-bg)] text-[var(--auto)] opacity-100"
                    : "pointer-events-none opacity-0"
                }`}
              >
                <span className="h-1.5 w-1.5 rounded-full bg-[var(--auto)] animate-pulse motion-reduce:animate-none" />
                <span>重算中</span>
              </span>
            </div>
            <div className="mt-0.5 flex items-baseline gap-2 tabular-nums">
              {displayHero ? (
                <strong className="font-display-num text-[28px] leading-none font-bold tracking-tight text-[var(--ink)] sm:text-[32px]">
                  {formatWan(displayHero.elapsedDps)}
                  <span className="ml-0.5 text-base font-semibold text-[var(--ink-secondary)]">
                    /s
                  </span>
                </strong>
              ) : (
                <span className="inline-block h-8 w-28 rounded bg-[var(--border)]/75 animate-pulse motion-reduce:animate-none" />
              )}
              {displayHero ? (
                <span className="text-xs text-[var(--ink-secondary)]">
                  总伤 {formatWan(displayHero.totalDamage)} ({elapsedSec.toFixed(1)}s)
                </span>
              ) : (
                <span className="inline-block h-4 w-24 rounded bg-[var(--border)]/55 animate-pulse motion-reduce:animate-none" />
              )}
            </div>
          </div>

          <div className="hidden h-8 w-px bg-[var(--border)] sm:block" />

          <div className="flex flex-wrap items-center gap-x-3.5 gap-y-1 pb-0.5 text-xs tabular-nums">
            <div
              title="扣除大招动画时停后的局内计时秒伤"
              className="flex flex-col"
            >
              <span className="text-[10.5px] text-[var(--ink-muted)]">
                停表秒伤
              </span>
              {displayHero ? (
                <span className="font-display-num text-sm font-bold text-[var(--ok)]">
                  {formatWan(displayHero.combatDps)}/s{" "}
                  <span className="font-sans text-[11px] font-normal text-[var(--ink-muted)]">
                    ({combatSec.toFixed(1)}s)
                  </span>
                </span>
              ) : (
                <span className="mt-0.5 inline-block h-4 w-20 rounded bg-[var(--border)]/60 animate-pulse motion-reduce:animate-none" />
              )}
            </div>

            <div className="flex flex-col">
              <span className="text-[10.5px] text-[var(--ink-muted)]">
                Lv.{enemyLevel}削血
              </span>
              {displayHero ? (
                <span className="font-display-num text-sm font-bold text-[var(--ink)]">
                  {displayHero.hpCutPct.toFixed(1)}%
                </span>
              ) : (
                <span className="mt-0.5 inline-block h-4 w-11 rounded bg-[var(--border)]/60 animate-pulse motion-reduce:animate-none" />
              )}
            </div>

            {synergyScore && onInspectSynergy && (
              <button
                type="button"
                onClick={onInspectSynergy}
                title={`查看配队契合度与连携触发链（${synergyScore.verdictLabel}）`}
                className="group flex cursor-pointer flex-col text-left"
              >
                <span className="text-[10.5px] text-[var(--ink-muted)] group-hover:text-[var(--ink)]">
                  配队契合
                </span>
                <span
                  className={`font-display-num text-sm font-bold group-hover:underline ${
                    synergyScore.tone === "ok"
                      ? "text-[var(--ok)]"
                      : synergyScore.tone === "warn"
                        ? "text-[var(--warn)]"
                        : synergyScore.tone === "danger"
                          ? "text-[var(--danger)]"
                          : "text-[var(--ink)]"
                  }`}
                >
                  {synergyScore.score}%{" "}
                  <span className="font-sans text-[10.5px] font-medium text-[var(--ink-muted)]">
                    {synergyScore.verdictLabel}
                  </span>
                </span>
              </button>
            )}
          </div>
        </div>

        {/* Right: Unified 3-Tier Switcher + Signature Primary Action */}
        <div className="flex flex-col gap-2 sm:flex-row sm:items-center sm:justify-between lg:justify-end">
          <div
            role="tablist"
            aria-label="排轴难度档位"
            className="grid w-full grid-cols-3 gap-0.5 rounded-md border border-[var(--border)] bg-[var(--surface-subtle)] p-0.5 sm:inline-flex sm:w-auto"
          >
            {(["easy", "standard", "limit"] as const).map((tierKey) => {
              const tierSol = tiers.find((t) => t.tier === tierKey);
              const active = !isCustom && activeTier === tierKey;
              return (
                <button
                  key={tierKey}
                  type="button"
                  role="tab"
                  aria-selected={active}
                  onClick={() => onSelectTier(tierKey)}
                  className={`flex flex-col items-center justify-center rounded-[5px] px-2 py-1 text-xs transition-all sm:px-3 sm:py-1.5 ${
                    active
                      ? "bg-[var(--surface)] font-bold text-[var(--ink)] shadow-2xs ring-1 ring-[var(--border-strong)]/70"
                      : "font-medium text-[var(--ink-secondary)] hover:text-[var(--ink)]"
                  }`}
                >
                  <span className="whitespace-nowrap">{TIER_LABELS[tierKey]}</span>
                  {isPendingSolve ? (
                    <span
                      aria-hidden="true"
                      className="mt-0.5 inline-block h-3.5 w-14 rounded bg-[var(--border)]/70 animate-pulse motion-reduce:animate-none"
                    />
                  ) : (
                    tierSol && (
                      <span className="inline-flex items-baseline gap-1 whitespace-nowrap tabular-nums">
                        <span className="font-display-num text-xs font-bold text-[var(--ink)]">
                          {formatWan(tierSol.elapsedDps)}/s
                        </span>
                        <span className="text-[10px] text-[var(--ink-muted)]">
                          {tierSol.buttonPressCount}键
                        </span>
                      </span>
                    )
                  )}
                </button>
              );
            })}
          </div>

          <button
            type="button"
            onClick={playback.handleTogglePlay}
            className={`inline-flex h-9 shrink-0 items-center justify-center gap-1.5 rounded-md px-3.5 text-xs font-extrabold whitespace-nowrap transition-all sm:h-10 ${
              playback.isPlayerOpen
                ? "bg-[var(--ink)] text-[var(--surface)]"
                : "bg-[var(--accent-bright)] text-[var(--accent-ink)] shadow-2xs hover:brightness-95"
            }`}
          >
            {playback.isPlaying ? (
              <>
                <Pause className="h-3.5 w-3.5 fill-current" />
                <span>暂停实机</span>
              </>
            ) : (
              <>
                <Play className="h-3.5 w-3.5 fill-current" />
                <span>实机播放</span>
              </>
            )}
          </button>
        </div>
      </div>

      {/* Quiet Stage Utility & Metadata Strip */}
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--surface)] px-3 py-2 sm:px-4">
        {/* Left: Cycle Metadata & Custom / Lock Actions */}
        <div className="flex min-w-0 flex-wrap items-center gap-x-2.5 gap-y-1 text-xs">
          {isCustom ? (
            <div className="flex flex-wrap items-center gap-1.5">
              <span className="inline-flex h-6.5 items-center gap-1 rounded border border-[var(--accent)] bg-[var(--accent-bg)] px-2 text-[11px] font-bold text-[var(--ink)]">
                <Lock className="h-3 w-3" />
                <span>自定义轴</span>
              </span>
              <button
                type="button"
                onClick={onOptimizeGearForCustomProgram}
                title="锁定当前按键顺序，为未锁定的装备槽位重新推荐配装与充能"
                className="inline-flex h-6.5 items-center gap-1 rounded border border-dashed border-[var(--auto-border)] bg-[var(--auto-bg)] px-2 text-[11px] font-semibold text-[var(--ink)] hover:border-[var(--auto)]"
              >
                <Sparkles className="h-3 w-3 text-[var(--auto)]" />
                <span>按当前轴配装</span>
              </button>
              <button
                type="button"
                onClick={onResetToRecommended}
                className="inline-flex h-6.5 items-center gap-1 rounded px-2 text-[11px] font-medium text-[var(--ink-secondary)] hover:bg-[var(--surface-subtle)] hover:text-[var(--ink)]"
              >
                <RotateCcw className="h-3 w-3" />
                <span>恢复自动排轴</span>
              </button>
            </div>
          ) : activeSolution ? (
            <div
              className={`flex flex-wrap items-center gap-x-2 gap-y-0.5 text-[11.5px] text-[var(--ink-secondary)] transition-opacity ${
                isStale ? "opacity-55" : ""
              }`}
            >
              <span className="rounded bg-[var(--surface-subtle)] px-1.5 py-0.5 text-[11px] font-bold text-[var(--ink)]">
                {activeSolution.cycleBadge}
              </span>
              <span>
                主控{" "}
                <strong className="font-bold text-[var(--ink)]">
                  {activeSolution.mainControlOperator}
                </strong>
              </span>
              <span className="text-[var(--border-strong)]">/</span>
              <span className="tabular-nums">
                {activeSolution.buttonPressCount} 键
              </span>
              {activeSolution.tightestSlackMs > 0 &&
                activeSolution.tightestSlackMs < 9000 && (
                  <>
                    <span className="hidden text-[var(--border-strong)] sm:inline">
                      /
                    </span>
                    <span className="hidden tabular-nums text-[var(--ink-muted)] sm:inline">
                      余量 {activeSolution.tightestSlackMs}ms
                    </span>
                  </>
                )}
            </div>
          ) : (
            isPendingSolve && (
              <div aria-hidden="true" className="flex items-center gap-2">
                <span className="h-4 w-24 rounded bg-[var(--border)]/75 animate-pulse motion-reduce:animate-none" />
                <span className="h-3.5 w-28 rounded bg-[var(--border)]/55 animate-pulse motion-reduce:animate-none" />
              </div>
            )
          )}
        </div>

        {/* Right: Quiet Secondary Tools (visually subordinate to Hero & Play CTA) */}
        <div className="no-scrollbar flex items-center gap-1 overflow-x-auto sm:flex-wrap sm:overflow-visible">
          <button
            type="button"
            aria-pressed={showMultiLane}
            onClick={() => setShowMultiLane((v) => !v)}
            className={`inline-flex h-7 shrink-0 items-center gap-1 rounded px-2 text-xs font-medium whitespace-nowrap transition-colors ${
              showMultiLane
                ? "bg-[var(--ink)] font-semibold text-[var(--surface)]"
                : "text-[var(--ink-secondary)] hover:bg-[var(--surface-subtle)] hover:text-[var(--ink)]"
            }`}
          >
            <GanttChartSquare className="h-3.5 w-3.5" />
            <span className="sm:hidden">多轨</span>
            <span className="hidden sm:inline">多轨时间轴</span>
          </button>

          <button
            type="button"
            aria-pressed={showPalette}
            onClick={() => setShowPalette((v) => !v)}
            className={`inline-flex h-7 shrink-0 items-center gap-1 rounded px-2 text-xs font-medium whitespace-nowrap transition-colors ${
              showPalette
                ? "bg-[var(--ink)] font-semibold text-[var(--surface)]"
                : "text-[var(--ink-secondary)] hover:bg-[var(--surface-subtle)] hover:text-[var(--ink)]"
            }`}
          >
            <Plus className="h-3.5 w-3.5" />
            <span className="sm:hidden">编轴</span>
            <span className="hidden sm:inline">手动编轴</span>
          </button>

          {derivedPoliciesMeta.length > 0 && (
            <button
              type="button"
              aria-expanded={showPolicyPopover}
              aria-controls="combat-derived-policy-drawer"
              onClick={() => setShowPolicyPopover((v) => !v)}
              className={`inline-flex h-7 shrink-0 items-center gap-1 rounded px-2 text-xs font-medium whitespace-nowrap transition-colors ${
                showPolicyPopover || activePolicyOverrideCount > 0
                  ? "bg-[var(--accent-bg)] font-semibold text-[var(--ink)]"
                  : "text-[var(--ink-secondary)] hover:bg-[var(--surface-subtle)] hover:text-[var(--ink)]"
              }`}
            >
              <Sliders className="h-3 w-3" />
              <span className="sm:hidden">
                约束
                {activePolicyOverrideCount > 0
                  ? `(${activePolicyOverrideCount})`
                  : ""}
              </span>
              <span className="hidden sm:inline">
                高级约束
                {activePolicyOverrideCount > 0
                  ? ` (${activePolicyOverrideCount})`
                  : ""}
              </span>
              <ChevronDown
                className={`h-3 w-3 opacity-65 transition-transform ${
                  showPolicyPopover ? "rotate-180" : ""
                }`}
              />
            </button>
          )}

          <button
            type="button"
            onClick={onOpenImportModal}
            className="inline-flex h-7 shrink-0 items-center gap-1 rounded px-2 text-xs font-medium whitespace-nowrap text-[var(--ink-secondary)] transition-colors hover:bg-[var(--surface-subtle)] hover:text-[var(--ink)]"
          >
            <ClipboardPaste className="h-3.5 w-3.5" />
            <span className="sm:hidden">导入</span>
            <span className="hidden sm:inline">轴文本导入/导出</span>
          </button>

          {!isCustom && hasUnlockedGearDiff && (
            <button
              type="button"
              onClick={onApplyMatchedGearToCards}
              title="将当前自动推荐的装备全部转为手动锁定，避免后续调整被替换"
              className="inline-flex h-7 shrink-0 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-xs font-medium whitespace-nowrap text-[var(--ink-secondary)] transition-colors hover:border-[var(--accent)] hover:bg-[var(--accent-bg)] hover:text-[var(--ink)]"
            >
              <Lock className="h-3 w-3" />
              <span className="sm:hidden">锁配装</span>
              <span className="hidden sm:inline">锁定当前配装</span>
            </button>
          )}
        </div>
      </div>

      {/* Stage Content Body */}
      <div className="px-3 pb-3 sm:px-4">
        {/* Optional Derived Policy Inline Disclosure Drawer */}
        {showPolicyPopover && derivedPoliciesMeta.length > 0 && (
          <div
            id="combat-derived-policy-drawer"
            className="mt-2.5 space-y-2 rounded-md border border-[var(--border)] bg-[var(--surface-subtle)]/65 p-2.5"
          >
            <div className="flex items-center justify-between gap-2">
              <span className="text-xs font-bold text-[var(--ink)]">
                当前编队派生动作策略
              </span>
              <button
                type="button"
                onClick={() => setShowPolicyPopover(false)}
                className="rounded border border-[var(--border)] bg-[var(--surface)] px-2 py-0.5 text-[11px] font-medium text-[var(--ink-secondary)] hover:text-[var(--ink)]"
              >
                收起
              </button>
            </div>
            <div className="grid grid-cols-1 gap-2 md:grid-cols-2">
              {derivedPoliciesMeta.map((meta) => {
                const curMode = derivedPolicyValues[meta.key] ?? "auto";
                return (
                  <div
                    key={meta.key}
                    className="space-y-1.5 rounded border border-[var(--border-subtle)] bg-[var(--surface)] p-2 text-xs"
                  >
                    <div className="flex items-center gap-1.5">
                      <OperatorAvatar name={meta.operatorName} size="xs" />
                      <span className="font-bold text-[var(--ink)]">
                        {meta.title}
                      </span>
                    </div>
                    <p className="text-[11px] leading-snug text-[var(--ink-muted)]">
                      {meta.detail}
                    </p>
                    <SegmentedControl
                      value={curMode}
                      options={POLICY_OPTIONS}
                      fullWidth
                      ariaLabel={meta.title}
                      onChange={(nextMode) =>
                        onChangeDerivedPolicy(meta.key, nextMode)
                      }
                    />
                  </div>
                );
              })}
            </div>
          </div>
        )}

        {/* Optional Manual Skill Palette Drawer */}
        {showPalette && activeSolution && (
          <div className="mt-2.5 rounded-md border border-[var(--border)] bg-[var(--surface-subtle)]/65 p-2">
            <SkillPaletteRows
              squadNames={squadNames}
              paletteBySlot={paletteBySlot}
              mainControlOp={activeSolution.mainControlOperator}
              onInsertMove={onInsertMove}
              onInsertHold={onInsertHold}
            />
          </div>
        )}

        {/* De-boxed Vertical Per-Round Player Cue Track (clean hairline bands, burst accent rail) */}
        {activeSolution && activeSolution.sections.length > 0 ? (
          <div
            aria-busy={isStale}
            className={`divide-y divide-[var(--border-subtle)] transition-opacity ${
              isStale ? "pointer-events-none opacity-45 select-none" : ""
            }`}
          >
            {buildTrackRows(activeSolution.sections).map((row) => (
              <div
                key={row.key}
                className={`-mx-3 flex flex-col gap-1.5 border-l-[3px] px-3 py-2.5 sm:-mx-4 sm:flex-row sm:items-center sm:gap-3 sm:px-4 ${
                  row.rowKind === "burst"
                    ? "border-l-[var(--accent)] bg-[var(--accent-bg)]/18"
                    : row.rowKind === "charge"
                      ? "border-l-[var(--auto)]/55 bg-[var(--auto-bg)]/[0.04]"
                      : "border-l-[var(--ink)]/50"
                }`}
              >
                <div className="flex items-center justify-between gap-2 pb-1 sm:w-32 sm:shrink-0 sm:flex-col sm:items-start sm:justify-center sm:gap-1 sm:self-stretch sm:border-r sm:border-[var(--border-subtle)] sm:pr-2.5 sm:pb-0">
                  <div className="flex items-center gap-1.5">
                    <span
                      aria-hidden="true"
                      className={`inline-flex h-5 w-5 shrink-0 items-center justify-center rounded ${
                        row.rowKind === "burst"
                          ? "bg-[var(--accent-bright)] text-[var(--accent-ink)]"
                          : row.rowKind === "charge"
                            ? "bg-[var(--auto-bg)] text-[var(--auto)]"
                            : "bg-[var(--ink)] text-[var(--surface)]"
                      }`}
                    >
                      {row.rowKind === "burst" ? (
                        <Flame className="h-3 w-3" />
                      ) : row.repeatBadge ? (
                        <Repeat className="h-3 w-3" />
                      ) : row.rowKind === "charge" ? (
                        <Zap className="h-3 w-3" />
                      ) : (
                        <Flag className="h-3 w-3" />
                      )}
                    </span>
                    <span
                      className={`text-xs font-bold whitespace-nowrap ${
                        row.isBurst ? "text-[var(--ink)]" : "text-[var(--ink)]"
                      }`}
                    >
                      {row.title}
                    </span>
                    {row.repeatBadge && (
                      <span className="rounded bg-[var(--ink)] px-1.5 py-0.2 font-display-num text-[10px] font-bold text-[var(--surface)]">
                        {row.repeatBadge}
                      </span>
                    )}
                  </div>
                  <div className="flex items-center gap-1.5 whitespace-nowrap tabular-nums text-[10.5px] text-[var(--ink-muted)] sm:flex-col sm:items-start sm:gap-0.5 sm:pl-6.5">
                    <span>
                      {(row.startElapsedMs / 1000).toFixed(1)}s -{" "}
                      {(row.endElapsedMs / 1000).toFixed(1)}s
                    </span>
                    <span className="font-medium text-[var(--ink-secondary)]">
                      {row.indices.length}步
                      {row.totalDamage > 0
                        ? ` / ${formatWan(row.totalDamage)}`
                        : ""}
                    </span>
                  </div>
                  {row.toggleAction && (
                    <button
                      type="button"
                      onClick={row.toggleAction.onClick}
                      className="rounded border border-[var(--border)] bg-[var(--surface)] px-1.5 py-0.5 text-[10px] font-semibold text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)] sm:mt-0.5 sm:ml-6.5"
                    >
                      {row.toggleAction.label}
                    </button>
                  )}
                </div>

                <div
                  data-round-scroller
                  className="flex min-w-0 flex-1 snap-x items-start gap-1 overflow-x-auto pb-0.5"
                >
                  {row.indices.map((pIdx, posInRow) => {
                    const cue = cueByProgramIdx.get(pIdx);
                    if (!cue) return null;
                    const prevCue =
                      posInRow > 0
                        ? cueByProgramIdx.get(row.indices[posInRow - 1]!)
                        : undefined;
                    const gapStartMs = prevCue
                      ? prevCue.action === "hold"
                        ? cue.pressElapsedMs
                        : prevCue.isOffField
                          ? prevCue.pressElapsedMs
                          : prevCue.releaseElapsedMs
                      : !row.isBurst && row.prevCursorMs > 0
                        ? row.prevCursorMs
                        : cue.pressElapsedMs;
                    const gapMs = cue.pressElapsedMs - gapStartMs;
                    const showOnFieldBridge =
                      cue.action !== "hold" && gapMs >= 2400;
                    const heavyCount = showOnFieldBridge
                      ? activeSolution.multiLane.controllerChains.filter(
                          (ch) =>
                            ch.isFinalStrike &&
                            ch.hitElapsedMs > gapStartMs + 80 &&
                            ch.hitElapsedMs <= cue.pressElapsedMs + 80
                        ).length
                      : 0;

                    return (
                      <div
                        key={`cue-item-${pIdx}`}
                        className="flex shrink-0 items-start gap-1"
                      >
                        {showOnFieldBridge && (
                          <OnFieldGapBridge
                            gapMs={gapMs}
                            heavyCount={heavyCount}
                            controllerName={activeSolution.mainControlOperator}
                            buildsSp={cue.spCost > 0}
                          />
                        )}
                        <CueOrbButton
                          cue={cue}
                          isSelected={selectedProgramIndex === pIdx}
                          isPlayingActive={playback.activePlayStepIndex === pIdx}
                          activeStance={
                            activeSolution.panels.find(
                              (p) => p.operatorName === cue.operatorName
                            )?.activeStance
                          }
                          onSelect={() => {
                            const simStep = playback.playbackWindow.steps.find(
                              (s) => s.index === pIdx
                            );
                            if (simStep) {
                              playback.handleOrbClick(
                                simStep,
                                selectedProgramIndex === pIdx
                              );
                            } else {
                              onSelectProgramIndex(
                                selectedProgramIndex === pIdx ? null : pIdx
                              );
                            }
                          }}
                          onDropCue={onDropCue}
                        />
                      </div>
                    );
                  })}
                </div>
              </div>
            ))}
          </div>
        ) : isPendingSolve ? (
          <div
            data-testid="combat-cue-track-skeleton"
            aria-busy="true"
            aria-label="正在求解排轴与配装"
            className="divide-y divide-[var(--border-subtle)]"
          >
            {(
              [
                ["skel-r1", 7, false],
                ["skel-r2", 6, false],
                ["skel-burst", 7, true],
              ] as const
            ).map(([key, count, isBurst]) => (
              <div
                key={key}
                className={`-mx-3 flex flex-col gap-1.5 px-3 py-2.5 sm:-mx-4 sm:flex-row sm:items-center sm:gap-3 sm:px-4 ${
                  isBurst
                    ? "border-l-[3px] border-l-[var(--accent)]/60 bg-[var(--accent-bg)]/12"
                    : ""
                }`}
              >
                <div className="flex items-center justify-between gap-2 pb-1 sm:w-28 sm:shrink-0 sm:flex-col sm:items-start sm:justify-center sm:gap-1 sm:self-stretch sm:border-r sm:border-[var(--border-subtle)] sm:pr-2.5 sm:pb-0">
                  <span className="h-3.5 w-16 rounded bg-[var(--border)]/75 animate-pulse motion-reduce:animate-none" />
                  <span className="h-3 w-20 rounded bg-[var(--border)]/60 animate-pulse motion-reduce:animate-none" />
                </div>
                <div className="flex min-w-0 flex-1 items-start gap-1 overflow-hidden pb-0.5">
                  {Array.from({ length: count }, (_, idx) => (
                    <div
                      key={`${key}-${idx}`}
                      className="flex w-[80px] shrink-0 flex-col items-center"
                    >
                      <span className="mb-1 h-3 w-7 rounded bg-[var(--border)]/60 animate-pulse motion-reduce:animate-none" />
                      <span className="h-11 w-11 rounded-full border-2 border-[var(--border)] bg-[var(--surface-subtle)] animate-pulse motion-reduce:animate-none" />
                      <span className="mt-1 h-3 w-14 rounded bg-[var(--border)]/75 animate-pulse motion-reduce:animate-none" />
                      <span className="mt-1 h-2.5 w-12 rounded bg-[var(--border)]/55 animate-pulse motion-reduce:animate-none" />
                    </div>
                  ))}
                </div>
              </div>
            ))}
          </div>
        ) : (
          <div className="mt-3 rounded border border-dashed border-[var(--border)] py-6 text-center text-xs text-[var(--ink-muted)]">
            {activeSolution?.infeasibleReason ?? "暂无可用排轴"}
          </div>
        )}

        {/* Synchronized Canvas Concurrent Stage Player */}
        {playback.isPlayerOpen && activeSolution && (
          <CombatPlaybackHud
            squad={squad}
            mainControlOp={activeSolution.mainControlOperator}
            enemyId={enemyId}
            enemyName={enemyName}
            enemyLevel={enemyLevel}
            playbackWindow={playback.playbackWindow}
            frame={playback.playbackFrame}
            isPlaying={playback.isPlaying}
            isAtEnd={playback.isAtPlaybackEnd}
            speed={playback.playSpeed}
            loop={playback.playLoop}
            followInspect={playback.followInspect}
            isInspectingActiveStep={
              playback.playbackFrame.activeStep != null &&
              selectedProgramIndex === playback.playbackFrame.activeStep.index
            }
            onTogglePlay={playback.handleTogglePlay}
            onRestart={playback.handleRestart}
            onStepPrev={() => playback.handleStepJump(-1)}
            onStepNext={() => playback.handleStepJump(1)}
            onSeekTime={playback.handleSeekTime}
            onChangeSpeed={playback.setPlaySpeed}
            onToggleLoop={() => playback.setPlayLoop((v) => !v)}
            onToggleFollowInspect={() => playback.setFollowInspect((v) => !v)}
            onInspectActiveStep={() => {
              if (playback.playbackFrame.activeStep) {
                onSelectProgramIndex(playback.playbackFrame.activeStep.index);
              }
            }}
            onClose={() => {
              playback.setIsPlaying(false);
              playback.setIsPlayerOpen(false);
            }}
          />
        )}

        {/* Expandable Multi-Lane Real-Time Gantt Timeline */}
        {showMultiLane && activeSolution && (
          <CombatMultiLaneTimeline
            solution={activeSolution}
            squad={squad}
            selectedProgramIndex={selectedProgramIndex}
            playTimeSec={playback.playTimeSec}
            isPlayerOpen={playback.isPlayerOpen}
            onSelectProgramIndex={(idx) => onSelectProgramIndex(idx)}
            onSeekTime={(t) => {
              if (!playback.isPlayerOpen) {
                playback.setIsPlayerOpen(true);
              }
              playback.handleSeekTime(t);
            }}
          />
        )}
      </div>
    </section>
  );
}
