import { useState } from "react";
import {
  AlertCircle,
  AlertTriangle,
  Check,
  ChevronDown,
  ClipboardPaste,
  Clock,
  GanttChartSquare,
  Package,
  Pause,
  Play,
  Plus,
  RotateCcw,
  Sliders,
  Sparkles,
} from "lucide-react";
import {
  COMBAT_CATALOG,
  DERIVED_POLICY_MODE_LABELS,
  instructionVisualKind,
  resolveCueSkillIcon,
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
  onSelect,
  onDropCue,
}: {
  cue: CueInstructionReport;
  isSelected: boolean;
  isPlayingActive: boolean;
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
      className="relative flex w-[80px] shrink-0 flex-col items-center text-center select-none"
    >
      {dropSide && (
        <span
          aria-hidden="true"
          className={`pointer-events-none absolute top-2 bottom-2 z-20 w-0.5 rounded-full bg-[var(--accent-bright)] ${
            dropSide === "before" ? "-left-1" : "-right-1"
          }`}
        />
      )}

      {/* Top Row: Press Index + Off-Field / Tail Adjustment Tag */}
      <div className="mb-1 flex h-4 items-center justify-center gap-1 text-[10px] leading-none">
        {cue.pressNumber != null ? (
          <span className="font-display-num font-bold tabular-nums text-[var(--ink-secondary)]">
            #{cue.pressNumber}
          </span>
        ) : (
          <span className="font-semibold text-[var(--ink-muted)]">停手</span>
        )}
        {cue.isOffField && (
          <span className="rounded-xs bg-[var(--surface-subtle)] px-1 py-0.5 text-[9px] font-semibold text-[var(--ink-muted)]">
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
          cue.blockedReason ? ` | 阻塞: ${cue.blockedReason}` : ""
        }${cue.coverageWarning ? ` | 掉拐: ${cue.coverageWarning}` : ""}`}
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
      ) : (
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
      )}
    </div>
  );
}

export function CombatCueTrack({
  tiers,
  activeTier,
  activeSolution,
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
  onChangeDerivedPolicy,
  onInsertMove,
  onInsertHold,
  onDropCue,
}: {
  tiers: readonly TierSolutionReport[];
  activeTier: TierKey;
  activeSolution: TierSolutionReport | null;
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

  const renderSection = (sec: CueSectionReport) => {
    const canCollapse =
      sec.repeatCount > 1 && sec.roundProgramIndices.length > 1;
    const isExpanded = Boolean(expandedSections[sec.key]);

    const indicesToRender: Array<{
      roundBanner?: string;
      indices: number[];
    }> =
      canCollapse && isExpanded
        ? sec.roundProgramIndices.map((rIndices, rIdx) => ({
            roundBanner: `第 ${rIdx + 1} 轮`,
            indices: rIndices,
          }))
        : [{ indices: sec.templateProgramIndices }];

    const isBurst = sec.kind === "burst_payoff";

    return (
      <div
        key={sec.key}
        className={`flex shrink-0 flex-col rounded-md border p-2 ${
          isBurst
            ? "border-[var(--accent)]/65 bg-[var(--accent-bg)]/20"
            : "border-[var(--border)] bg-[var(--surface-subtle)]/45"
        }`}
      >
        <div className="mb-1.5 flex items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-1 text-[11px]">
          <div className="flex items-center gap-1.5">
            <span className="font-bold text-[var(--ink)]">{sec.title}</span>
            {canCollapse && (
              <span className="rounded bg-[var(--ink)] px-1.5 py-0.2 font-display-num text-[10px] font-bold text-[var(--surface)]">
                x{sec.repeatCount}
              </span>
            )}
            {sec.hasTailVariation && !isExpanded && (
              <span
                title="最后一轮充能有收尾微调（展开全部轮次可逐轮查看）"
                className="rounded border border-[var(--cat-op)]/45 bg-[var(--cat-op)]/10 px-1 py-0.2 text-[10px] font-semibold text-[var(--ink)]"
              >
                含末轮微调
              </span>
            )}
          </div>

          <div className="flex shrink-0 items-center gap-2 whitespace-nowrap tabular-nums text-[10px] text-[var(--ink-muted)]">
            <span className="shrink-0 whitespace-nowrap">
              {(sec.startElapsedMs / 1000).toFixed(1)}s -{" "}
              {(sec.endElapsedMs / 1000).toFixed(1)}s
            </span>
            {sec.totalDamage > 0 && (
              <span className="font-semibold text-[var(--ink-secondary)]">
                {formatWan(sec.totalDamage)}
              </span>
            )}
            {canCollapse && (
              <button
                type="button"
                onClick={() =>
                  setExpandedSections((prev) => ({
                    ...prev,
                    [sec.key]: !prev[sec.key],
                  }))
                }
                className="rounded border border-[var(--border)] bg-[var(--surface)] px-1.5 py-0.5 text-[10px] font-semibold text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
              >
                {isExpanded ? "折叠模板" : `展开${sec.repeatCount}轮`}
              </button>
            )}
          </div>
        </div>

        <div className="flex items-start gap-2">
          {indicesToRender.map((group, gIdx) => (
            <div
              key={`${sec.key}-g-${gIdx}`}
              className={`flex items-start gap-1 ${
                group.roundBanner
                  ? "rounded border border-[var(--border-subtle)] bg-[var(--surface)]/60 px-1.5 py-1"
                  : ""
              }`}
            >
              {group.roundBanner && (
                <span className="mr-0.5 self-center rounded bg-[var(--surface-subtle)] px-1 py-0.5 font-display-num text-[10px] font-bold text-[var(--ink-muted)]">
                  {group.roundBanner}
                </span>
              )}
              {group.indices.map((pIdx) => {
                const cue = cueByProgramIdx.get(pIdx);
                if (!cue) return null;
                return (
                  <CueOrbButton
                    key={`cue-${pIdx}`}
                    cue={cue}
                    isSelected={selectedProgramIndex === pIdx}
                    isPlayingActive={playback.activePlayStepIndex === pIdx}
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
                );
              })}
            </div>
          ))}
        </div>
      </div>
    );
  };

  return (
    <section
      ref={trackContainerRef}
      data-tour="combat-horizontal-axis"
      className="rounded-md border border-[var(--border)] bg-[var(--surface)] p-2.5 md:p-3"
    >
      {/* Top Bar: Parallel Three-Tier Tabs + Custom Rotation Controls + Action Buttons */}
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-2">
        <div className="flex flex-wrap items-center gap-1.5">
          {(["easy", "standard", "limit"] as const).map((tierKey) => {
            const tierSol = tiers.find((t) => t.tier === tierKey);
            const active = !isCustom && activeTier === tierKey;
            return (
              <button
                key={tierKey}
                type="button"
                onClick={() => onSelectTier(tierKey)}
                className={`inline-flex h-8 items-center gap-1.5 rounded border px-2.5 text-xs transition-colors ${
                  active
                    ? "border-[var(--accent)] bg-[var(--accent-bg)] font-bold text-[var(--ink)]"
                    : "border-[var(--border)] bg-[var(--surface-subtle)] font-medium text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
                }`}
              >
                <span>{TIER_LABELS[tierKey]}</span>
                {tierSol && (
                  <span className="font-display-num text-[11px] font-bold tabular-nums text-[var(--ink)]">
                    {formatWan(tierSol.elapsedDps)}/s
                  </span>
                )}
                {tierSol && (
                  <span className="hidden text-[10px] text-[var(--ink-muted)] sm:inline">
                    ({tierSol.buttonPressCount}键)
                  </span>
                )}
              </button>
            );
          })}

          {isCustom && (
            <>
              <span className="inline-flex h-8 items-center gap-1 rounded border border-[var(--accent)] bg-[var(--accent-bg)] px-2.5 text-xs font-bold text-[var(--ink)]">
                <span>手排自定义轴</span>
                {activeSolution && (
                  <span className="font-display-num tabular-nums">
                    {formatWan(activeSolution.elapsedDps)}/s
                  </span>
                )}
              </span>
              <button
                type="button"
                onClick={onOptimizeGearForCustomProgram}
                title="锁定当前手排按键顺序，为未锁定的装备槽位重新寻优配装与充能阈值"
                className="inline-flex h-8 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-xs font-semibold text-[var(--ink)] hover:border-[var(--accent)]"
              >
                <Sparkles className="h-3 w-3 text-[var(--accent)]" />
                <span>按此手排轴配装</span>
              </button>
              <button
                type="button"
                onClick={onResetToRecommended}
                className="inline-flex h-8 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-xs font-medium text-[var(--ink-secondary)] hover:text-[var(--ink)]"
              >
                <RotateCcw className="h-3 w-3" />
                <span>恢复推荐轴</span>
              </button>
            </>
          )}

          {!isCustom && hasUnlockedGearDiff && (
            <button
              type="button"
              onClick={onApplyMatchedGearToCards}
              title="将此档位自动求解的武器/散件固化写入上方干员卡片"
              className="inline-flex h-8 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-xs font-medium text-[var(--ink-secondary)] hover:border-[var(--accent)] hover:text-[var(--ink)]"
            >
              <Check className="h-3 w-3 text-[var(--ok)]" />
              <span>固化此档配装</span>
            </button>
          )}
        </div>

        {/* Right Controls: Live Player, Multi-Lane Timeline, Derived Constraints, Edit Palette, Import/Export */}
        <div className="flex flex-wrap items-center gap-1.5">
          <button
            type="button"
            onClick={playback.handleTogglePlay}
            className={`inline-flex h-7 items-center gap-1 rounded border px-2 text-xs font-bold transition-colors ${
              playback.isPlayerOpen
                ? "border-[var(--accent)] bg-[var(--accent-bright)] text-[var(--accent-ink)]"
                : "border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink)] hover:border-[var(--border-strong)]"
            }`}
          >
            {playback.isPlaying ? (
              <>
                <Pause className="h-3 w-3 fill-current" />
                <span>暂停实机</span>
              </>
            ) : (
              <>
                <Play className="h-3 w-3 fill-current" />
                <span>实机播放</span>
              </>
            )}
          </button>

          <button
            type="button"
            aria-pressed={showMultiLane}
            onClick={() => setShowMultiLane((v) => !v)}
            className={`inline-flex h-7 items-center gap-1 rounded border px-2 text-xs font-semibold transition-colors ${
              showMultiLane
                ? "border-[var(--accent)] bg-[var(--accent-bg)] text-[var(--ink)]"
                : "border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink-secondary)] hover:text-[var(--ink)]"
            }`}
          >
            <GanttChartSquare className="h-3.5 w-3.5" />
            <span>多轨时间轴</span>
          </button>

          {derivedPoliciesMeta.length > 0 && (
            <button
              type="button"
              aria-expanded={showPolicyPopover}
              aria-controls="combat-derived-policy-drawer"
              onClick={() => setShowPolicyPopover((v) => !v)}
              className={`inline-flex h-7 items-center gap-1 rounded border px-2 text-xs font-medium transition-colors ${
                showPolicyPopover || activePolicyOverrideCount > 0
                  ? "border-[var(--accent)] bg-[var(--accent-bg)] font-semibold text-[var(--ink)]"
                  : "border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink-secondary)] hover:text-[var(--ink)]"
              }`}
            >
              <Sliders className="h-3 w-3" />
              <span>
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
            aria-pressed={showPalette}
            onClick={() => setShowPalette((v) => !v)}
            className={`inline-flex h-7 items-center gap-1 rounded border px-2 text-xs font-medium transition-colors ${
              showPalette
                ? "border-[var(--accent)] bg-[var(--accent-bg)] font-semibold text-[var(--ink)]"
                : "border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink-secondary)] hover:text-[var(--ink)]"
            }`}
          >
            <Plus className="h-3.5 w-3.5" />
            <span>手排按键</span>
          </button>

          <button
            type="button"
            onClick={onOpenImportModal}
            className="inline-flex h-7 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-xs font-medium text-[var(--ink-secondary)] hover:text-[var(--ink)]"
          >
            <ClipboardPaste className="h-3.5 w-3.5" />
            <span>口令导入/导出</span>
          </button>
        </div>
      </div>

      {/* Concise Sub-bar: Cycle Badge + Timing Summary */}
      {activeSolution && (
        <div className="mt-1.5 flex flex-wrap items-center justify-between gap-2 text-[11px] text-[var(--ink-secondary)]">
          <div className="flex flex-wrap items-center gap-2">
            <span className="rounded bg-[var(--surface-subtle)] px-1.5 py-0.5 font-semibold text-[var(--ink)]">
              {activeSolution.cycleBadge}
            </span>
            <span>
              驻场主控：
              <strong className="font-bold text-[var(--ink)]">
                {activeSolution.mainControlOperator}
              </strong>{" "}
              (全程持续普攻重击底轨，仅需按下方 {activeSolution.buttonPressCount}{" "}
              次技能拍点)
            </span>
          </div>
          <span className="tabular-nums text-[var(--ink-muted)]">
            {activeSolution.timingNote}
            {activeSolution.tightestSlackMs > 0 &&
              activeSolution.tightestSlackMs < 9000 && (
                <> / 最紧增益余量 {activeSolution.tightestSlackMs}ms</>
              )}
          </span>
        </div>
      )}

      {/* Optional Derived Policy Inline Disclosure Drawer (Mobile & Desktop Safe) */}
      {showPolicyPopover && derivedPoliciesMeta.length > 0 && (
        <div
          id="combat-derived-policy-drawer"
          className="mt-2 space-y-2 rounded border border-[var(--border)] bg-[var(--surface-subtle)]/65 p-2.5"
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
        <div className="mt-2 rounded border border-[var(--border)] bg-[var(--surface-subtle)]/65 p-2">
          <SkillPaletteRows
            squadNames={squadNames}
            paletteBySlot={paletteBySlot}
            mainControlOp={activeSolution.mainControlOperator}
            onInsertMove={onInsertMove}
            onInsertHold={onInsertHold}
          />
        </div>
      )}

      {/* Horizontal Player Cue Track */}
      {activeSolution && activeSolution.sections.length > 0 ? (
        <div
          data-round-scroller
          className="mt-2 flex items-stretch gap-2.5 overflow-x-auto pb-1"
        >
          {activeSolution.sections.map(renderSection)}
        </div>
      ) : (
        <div className="mt-2 rounded border border-dashed border-[var(--border)] py-6 text-center text-xs text-[var(--ink-muted)]">
          {activeSolution?.infeasibleReason ?? "正在生成排轴拍点..."}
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
    </section>
  );
}
