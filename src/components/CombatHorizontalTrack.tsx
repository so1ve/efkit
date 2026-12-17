import { useEffect, useMemo, useRef, useState } from "react";
import {
  AlertCircle,
  Check,
  ClipboardPaste,
  Clock,
  Copy,
  CopyPlus,
  Eraser,
  Flame,
  Package,
  Play,
  Plus,
  RotateCcw,
  Trash2,
  X,
  Zap,
} from "lucide-react";
import {
  COMBAT_CATALOG,
  formatRotationBlueprint,
  formatSpBars,
  interpolatePlaybackFrame,
  resolveOfficialSubNoteIcon,
  resolvePlaybackWindow,
  resolveStepSkillIcon,
  type CombatElement,
  type OperatorCombatLoadout,
  type PlaybackSpeed,
  type RotationAuditReport,
  type RotationAxis,
  type RotationErgonomicsReport,
  type RotationPhase,
  type RotationStepSpec,
  type SimulatedTimelineStep,
  type SingleModeSimulationResult,
  type StartMode,
  type TimelineActionKind,
} from "../lib/combat";
import {
  clearEfkitDrag,
  computeLinearDropPosition,
  readEfkitDrag,
  startEfkitDrag,
  type CombatStepDragPayload,
} from "../lib/dnd";
import { CATALOG_BY_NAME } from "../lib/game-data";
import { CombatPlaybackHud } from "./CombatPlaybackBar";
import { CombatStepInspector } from "./CombatStepInspector";
import { OperatorAvatar } from "./OperatorAvatar";
import { formatWan, SegmentedControl, SlashDivider } from "./OperatorControls";

export type AxisFilter = "all" | "charge" | "burst";

export interface TrackDropTarget {
  roundKey: string;
  roundLabel: string;
  axis: RotationAxis;
  anchorIndex: number;
  position: "before" | "after";
}

export interface InsertionCursor {
  roundKey: string;
  roundLabel: string;
  axis: RotationAxis;
  afterIndex: number;
  /** When set, inserts immediately BEFORE this step index (e.g. before #1) */
  beforeIndex?: number;
}

const ORB_ELEM_GLOW_HEX: Record<CombatElement, string> = {
  Physical: "#94a3b8",
  Fire: "#ff5e36",
  Pulse: "#f2c61f",
  Cryst: "#22c7dc",
  Natural: "#92dc2e",
};

function resolveOrbOperatorPortrait(name: string): string {
  if (name === "管理员") {
    return "/images/operators/portrait_chr_0002_endminm.png";
  }
  return CATALOG_BY_NAME.get(name)?.portrait ?? "";
}

function resolveOrbBackgroundStyle(
  kind: TimelineActionKind,
  operatorName: string
): React.CSSProperties | undefined {
  const elem = COMBAT_CATALOG.operators[operatorName]?.element ?? "Physical";
  const glowHex = ORB_ELEM_GLOW_HEX[elem];
  if (kind === "ultimate_skill" || kind === "ultimate_p2") {
    return {
      background: `radial-gradient(circle at 50% 78%, ${glowHex}a8 0%, #1d2129 74%)`,
    };
  }
  if (kind === "battle_skill") {
    return {
      background: `linear-gradient(180deg, #1d222b 46%, ${glowHex}85 100%)`,
    };
  }
  if (
    kind === "plunging_attack" ||
    kind === "liino_toggle" ||
    kind === "stance_cancel" ||
    kind === "field_pickup"
  ) {
    return {
      background: "linear-gradient(180deg, #222024 45%, #a8521dcc 100%)",
    };
  }
  if (kind === "attack_chain") {
    return {
      background: "linear-gradient(180deg, #262930 50%, #3b3f49 100%)",
    };
  }
  return undefined;
}

function orbVisualMeta(kind: TimelineActionKind): {
  shortKind: string;
  sphereCls: string;
  paletteChipCls: string;
  kindTextCls: string;
} {
  if (kind === "ultimate_skill" || kind === "ultimate_p2") {
    return {
      shortKind: kind === "ultimate_p2" ? "二段" : "终结",
      sphereCls:
        "border-[#f2ca27] bg-[#1d2129] text-white ring-1 ring-inset ring-white/25 shadow-[0_0_0_1px_rgba(242,202,39,0.4)]",
      paletteChipCls:
        "border-[#d4ab17] bg-[#1f2229] text-[#f8db53] shadow-2xs",
      kindTextCls: "text-[var(--ink)]",
    };
  }
  if (kind === "combo_skill") {
    return {
      shortKind: "连携",
      sphereCls:
        "border-[#2ebd85] bg-[#192228] text-white ring-1 ring-inset ring-white/30",
      paletteChipCls: "border-[#1b6b4c] bg-[#194d39] text-white",
      kindTextCls: "text-[var(--ok)]",
    };
  }
  if (kind === "battle_skill") {
    return {
      shortKind: "战技",
      sphereCls:
        "border-[#4d7bb0] bg-[#1d222b] text-white ring-1 ring-inset ring-white/22",
      paletteChipCls: "border-[#2a5483] bg-[#213a57] text-white",
      kindTextCls: "text-[var(--cat-op)]",
    };
  }
  if (kind === "plunging_attack") {
    return {
      shortKind: "下落",
      sphereCls:
        "border-[#c7672c] bg-[#251f1e] text-white ring-1 ring-inset ring-white/20",
      paletteChipCls: "border-[#8a4519] bg-[#5c3016] text-white",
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
      sphereCls:
        "border-[#c7672c] bg-[#251f1e] text-white ring-1 ring-inset ring-white/20",
      paletteChipCls: "border-[#8a4519] bg-[#5c3016] text-white",
      kindTextCls: "text-[var(--warn)]",
    };
  }
  if (kind === "wait_sp") {
    return {
      shortKind: "攒技",
      sphereCls: "border-dashed border-[#706c63] bg-[#7c776d] text-white",
      paletteChipCls: "border-dashed border-[#706c63] bg-[#7c776d] text-white",
      kindTextCls: "text-[var(--ink-muted)]",
    };
  }
  return {
    shortKind: "重击",
    sphereCls:
      "border-[#555963] bg-[#282b32] text-white ring-1 ring-inset ring-white/18",
    paletteChipCls: "border-[#454850] bg-[#30333b] text-white",
    kindTextCls: "text-[var(--ink-secondary)]",
  };
}

function buildOperatorPaletteActions(
  operatorName: string,
  isMainControl: boolean,
  hasTangInSquad: boolean
): Array<{ kind: TimelineActionKind; label: string }> {
  const list: Array<{ kind: TimelineActionKind; label: string }> = [
    { kind: "attack_chain", label: "重击" },
    { kind: "battle_skill", label: "战技" },
    { kind: "combo_skill", label: "连携" },
    { kind: "ultimate_skill", label: "终结" },
  ];
  if (operatorName === "诀") {
    list.push({ kind: "ultimate_p2", label: "二段" });
  } else if (operatorName === "祀") {
    list.push({ kind: "stance_cancel", label: "收笔" });
  } else if (operatorName === "梨诺") {
    list.push({ kind: "liino_toggle", label: "开关" });
  } else if (operatorName === "小刻") {
    list.push({ kind: "field_pickup", label: "拾取" });
  } else if (operatorName === "米米诺") {
    list.push({ kind: "stance_cancel", label: "肃清" });
  }
  if (isMainControl && hasTangInSquad) {
    list.push({ kind: "plunging_attack", label: "下落" });
  }
  return list;
}

function normalizeKindForOperator(
  kind: TimelineActionKind,
  nextOperator: string,
  mainControlOp: string,
  hasTangInSquad: boolean
): TimelineActionKind {
  if (kind === "wait_sp") return "wait_sp";
  const allowed = buildOperatorPaletteActions(
    nextOperator,
    nextOperator === mainControlOp,
    hasTangInSquad
  );
  if (allowed.some((a) => a.kind === kind)) return kind;
  if (kind === "ultimate_p2") return "ultimate_skill";
  if (kind === "liino_toggle" || kind === "stance_cancel") {
    return "battle_skill";
  }
  return "attack_chain";
}

function SkillPaletteRows({
  squadNames,
  mainControlOp,
  hasTangInSquad,
  hasJsspsiInSquad,
  allowDrag,
  showAddChargeRound,
  onInsertSkill,
  onInsertInkWait,
  onAddChargeRound,
}: {
  squadNames: readonly string[];
  mainControlOp: string;
  hasTangInSquad: boolean;
  hasJsspsiInSquad: boolean;
  allowDrag: boolean;
  showAddChargeRound: boolean;
  onInsertSkill: (
    operatorName: string,
    kind: TimelineActionKind,
    waitSeconds?: number
  ) => void;
  onInsertInkWait: () => void;
  onAddChargeRound?: () => void;
}) {
  return (
    <div className="flex flex-wrap items-center gap-x-3 gap-y-1.5">
      {squadNames.map((opName) => {
        const actions = buildOperatorPaletteActions(
          opName,
          opName === mainControlOp,
          hasTangInSquad
        );
        return (
          <div
            key={`palette-${opName}`}
            className="inline-flex flex-wrap items-center gap-1"
          >
            <span className="inline-flex shrink-0 items-center gap-1 pr-0.5 text-xs font-bold text-[var(--ink)]">
              <OperatorAvatar name={opName} size="xs" />
              <span>{opName}</span>
            </span>
            {actions.map((act) => {
              const meta = orbVisualMeta(act.kind);
              const iconSrc = resolveStepSkillIcon(opName, act.kind, act.label);
              return (
                <button
                  key={`${opName}-${act.kind}`}
                  type="button"
                  draggable={allowDrag}
                  onDragStart={
                    allowDrag
                      ? (e) =>
                          startEfkitDrag(
                            e,
                            {
                              channel: "combat-step",
                              mode: "new",
                              operatorName: opName,
                              kind: act.kind,
                            },
                            { kind: "orb", actionKind: act.kind }
                          )
                      : undefined
                  }
                  onDragEnd={allowDrag ? clearEfkitDrag : undefined}
                  onClick={() => onInsertSkill(opName, act.kind)}
                  title={`${opName} ${act.label}`}
                  aria-label={`插入 ${opName} ${act.label}`}
                  className={`inline-flex h-7 shrink-0 select-none items-center gap-1 whitespace-nowrap rounded-full border px-2 text-[11px] font-bold transition-transform hover:brightness-110 active:scale-95 ${
                    allowDrag
                      ? "cursor-grab active:cursor-grabbing"
                      : "cursor-pointer"
                  } ${meta.paletteChipCls}`}
                >
                  {act.kind === "field_pickup" ? (
                    <Package className="h-3.5 w-3.5" />
                  ) : (
                    <img
                      src={iconSrc}
                      alt=""
                      loading="lazy"
                      draggable={false}
                      className="h-4 w-4 select-none object-contain"
                    />
                  )}
                  <span>{act.label}</span>
                </button>
              );
            })}
          </div>
        );
      })}

      <div className="ml-auto flex items-center gap-1.5">
        {hasJsspsiInSquad && (
          <button
            type="button"
            draggable={allowDrag}
            onDragStart={
              allowDrag
                ? (e) =>
                    startEfkitDrag(
                      e,
                      {
                        channel: "combat-step",
                        mode: "new",
                        operatorName: "祀",
                        kind: "wait_sp",
                        waitSeconds: 0,
                      },
                      { kind: "orb", actionKind: "wait_sp" }
                    )
                : undefined
            }
            onDragEnd={allowDrag ? clearEfkitDrag : undefined}
            onClick={onInsertInkWait}
            title="等待当前笔意 20s 到期结算"
            className={`inline-flex h-7 select-none items-center gap-1 rounded-full border border-[var(--cat-op)]/65 bg-[var(--surface)] px-2 text-[11px] font-semibold text-[var(--ink)] hover:border-[var(--cat-op)] ${
              allowDrag
                ? "cursor-grab active:cursor-grabbing"
                : "cursor-pointer"
            }`}
          >
            <Clock className="h-3 w-3 text-[var(--cat-op)]" />
            <span>等笔意</span>
          </button>
        )}

        <button
          type="button"
          draggable={allowDrag}
          onDragStart={
            allowDrag
              ? (e) =>
                  startEfkitDrag(
                    e,
                    {
                      channel: "combat-step",
                      mode: "new",
                      operatorName: mainControlOp,
                      kind: "wait_sp",
                      waitSeconds: 1.5,
                    },
                    { kind: "orb", actionKind: "wait_sp" }
                  )
              : undefined
          }
          onDragEnd={allowDrag ? clearEfkitDrag : undefined}
          onClick={() => onInsertSkill(mainControlOp, "wait_sp", 1.5)}
          className={`inline-flex h-7 select-none items-center gap-1 rounded-full border border-dashed border-[var(--border-strong)] bg-[var(--surface)] px-2 text-[11px] font-medium text-[var(--ink-secondary)] hover:text-[var(--ink)] ${
            allowDrag ? "cursor-grab active:cursor-grabbing" : "cursor-pointer"
          }`}
        >
          <Clock className="h-3 w-3" />
          <span>+攒技/走位</span>
        </button>

        {showAddChargeRound && onAddChargeRound && (
          <button
            type="button"
            onClick={onAddChargeRound}
            className="inline-flex h-7 items-center gap-1 rounded-full border border-[var(--border)] bg-[var(--surface)] px-2 text-[11px] font-medium text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
          >
            <Plus className="h-3 w-3" />
            <span>+充能轮</span>
          </button>
        )}
      </div>
    </div>
  );
}

export function CombatHorizontalTrack({
  squad,
  mainControlOp,
  startMode,
  tolerancePct = 0,
  ergonomics,
  ceilingErgonomics,
  enemyId,
  enemyName,
  enemyLevel,
  simResult,
  audit,
  editableTimeline,
  axisFilter,
  selectedStepIndex,
  insertCursor,
  isCustom,
  onChangeAxisFilter,
  onSelectStep,
  onChangeInsertCursor,
  onOpenImportModal,
  onResetRecommended,
  onOptimizeGearForTolerance,
  onClearScratch,
  onDropOnTrack,
  onQuickInsertSkill,
  onQuickInsertInkWait,
  onMutateStep,
  onMoveStep,
  onDuplicateStep,
  onDeleteStep,
  onSplitNewRoundFromStep,
  onAddChargeRound,
  onDuplicateRound,
  onDeleteRound,
}: {
  squad: readonly OperatorCombatLoadout[];
  mainControlOp: string;
  startMode: StartMode;
  tolerancePct?: number;
  ergonomics?: RotationErgonomicsReport;
  ceilingErgonomics?: RotationErgonomicsReport;
  enemyId: string;
  enemyName: string;
  enemyLevel: number;
  simResult: SingleModeSimulationResult;
  audit: RotationAuditReport;
  editableTimeline: readonly RotationStepSpec[];
  axisFilter: AxisFilter;
  selectedStepIndex: number | null;
  insertCursor: InsertionCursor | null;
  isCustom: boolean;
  onChangeAxisFilter: (next: AxisFilter) => void;
  onSelectStep: (stepIndex: number | null) => void;
  onChangeInsertCursor: (cursor: InsertionCursor | null) => void;
  onOpenImportModal: () => void;
  onResetRecommended: () => void;
  onOptimizeGearForTolerance?: () => void;
  onClearScratch: () => void;
  onDropOnTrack: (
    payload: CombatStepDragPayload,
    target: TrackDropTarget
  ) => void;
  onQuickInsertSkill: (
    operatorName: string,
    kind: TimelineActionKind,
    waitSeconds?: number
  ) => void;
  onQuickInsertInkWait: () => void;
  onMutateStep: (
    stepIndex: number,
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
  onMoveStep: (stepIndex: number, delta: -1 | 1) => void;
  onDuplicateStep: (stepIndex: number) => void;
  onDeleteStep: (stepIndex: number) => void;
  onSplitNewRoundFromStep: (stepIndex: number, toBurst: boolean) => void;
  onAddChargeRound: () => void;
  onDuplicateRound: (roundKey: string) => void;
  onDeleteRound: (roundKey: string) => void;
}) {
  const [dropTarget, setDropTarget] = useState<TrackDropTarget | null>(null);
  const [copiedBlueprint, setCopiedBlueprint] = useState(false);
  const [inlineInsertRoundKey, setInlineInsertRoundKey] = useState<
    string | null
  >(null);

  // Live Rotation Playback State & Bidirectional Step Inspector Linkage
  const [isPlayerOpen, setIsPlayerOpen] = useState(false);
  const [isPlaying, setIsPlaying] = useState(false);
  const [playTimeSec, setPlayTimeSec] = useState(0);
  const [playSpeed, setPlaySpeed] = useState<PlaybackSpeed>(1);
  const [playLoop, setPlayLoop] = useState(false);
  const [followInspect, setFollowInspect] = useState(true);
  const playTimeRef = useRef(0);
  playTimeRef.current = playTimeSec;
  const trackContainerRef = useRef<HTMLDivElement>(null);

  const postStepPlaybackTime = (st: SimulatedTimelineStep): number => {
    const targetT = Math.max(st.timeStart, st.timeEnd - 0.01);
    return Math.max(
      playbackWindow.startSec,
      Math.min(playbackWindow.endSec, targetT)
    );
  };

  const playbackWindow = useMemo(
    () => resolvePlaybackWindow(simResult, axisFilter),
    [simResult, axisFilter]
  );

  const playbackFrame = useMemo(
    () =>
      interpolatePlaybackFrame(
        simResult,
        playbackWindow,
        squad,
        startMode,
        mainControlOp,
        playTimeSec
      ),
    [simResult, playbackWindow, squad, startMode, mainControlOp, playTimeSec]
  );

  const isAtPlaybackEnd =
    playbackWindow.steps.length > 0 &&
    playTimeSec >= playbackWindow.endSec - 0.02;

  useEffect(() => {
    if (playbackWindow.steps.length === 0) {
      setIsPlaying(false);
      setPlayTimeSec(0);
      return;
    }
    setPlayTimeSec((prev) =>
      Math.max(playbackWindow.startSec, Math.min(playbackWindow.endSec, prev))
    );
  }, [
    playbackWindow.steps.length,
    playbackWindow.startSec,
    playbackWindow.endSec,
  ]);

  useEffect(() => {
    if (!isPlaying || playbackWindow.steps.length === 0) return;
    let rafId = 0;
    let lastTs: number | null = null;
    const tick = (ts: number) => {
      if (lastTs == null) {
        lastTs = ts;
      }
      const dtSec = Math.min(0.1, Math.max(0, (ts - lastTs) / 1000));
      lastTs = ts;
      const next = playTimeRef.current + dtSec * playSpeed;
      if (next >= playbackWindow.endSec) {
        if (playLoop) {
          const wrapped =
            playbackWindow.startSec +
            ((next - playbackWindow.startSec) %
              Math.max(0.05, playbackWindow.durationSec));
          playTimeRef.current = wrapped;
          setPlayTimeSec(wrapped);
          rafId = window.requestAnimationFrame(tick);
        } else {
          playTimeRef.current = playbackWindow.endSec;
          setPlayTimeSec(playbackWindow.endSec);
          setIsPlaying(false);
        }
        return;
      }
      playTimeRef.current = next;
      setPlayTimeSec(next);
      rafId = window.requestAnimationFrame(tick);
    };
    rafId = window.requestAnimationFrame(tick);
    return () => window.cancelAnimationFrame(rafId);
  }, [isPlaying, playSpeed, playLoop, playbackWindow]);

  const activePlayStepIndex = isPlayerOpen
    ? (playbackFrame.activeStep?.index ?? null)
    : null;

  // Live playback -> Step State Inspector linkage (strictly while actively playing & activePlayStepIndex transitions)
  const prevPlayStepRef = useRef<number | null>(activePlayStepIndex);
  useEffect(() => {
    if (prevPlayStepRef.current === activePlayStepIndex) return;
    prevPlayStepRef.current = activePlayStepIndex;
    if (!isPlayerOpen || !isPlaying || !followInspect || activePlayStepIndex == null) {
      return;
    }
    onSelectStep(activePlayStepIndex);
  }, [isPlayerOpen, isPlaying, followInspect, activePlayStepIndex, onSelectStep]);

  // External step selection (e.g. from Audit or Multiplier Table) -> one-shot sync paused player stage
  const prevSelectedStepRef = useRef<number | null>(selectedStepIndex);
  useEffect(() => {
    if (prevSelectedStepRef.current === selectedStepIndex) return;
    prevSelectedStepRef.current = selectedStepIndex;
    if (!isPlayerOpen || isPlaying || selectedStepIndex == null) return;
    const inWindow = playbackWindow.steps.find(
      (s) => s.index === selectedStepIndex
    );
    if (!inWindow) return;
    const targetT = Math.max(
      playbackWindow.startSec,
      Math.min(
        playbackWindow.endSec,
        Math.max(inWindow.timeStart, inWindow.timeEnd - 0.01)
      )
    );
    playTimeRef.current = targetT;
    setPlayTimeSec(targetT);
  }, [
    isPlayerOpen,
    isPlaying,
    selectedStepIndex,
    playbackWindow.steps,
    playbackWindow.startSec,
    playbackWindow.endSec,
  ]);

  // Keep currently playing orb horizontally visible inside its round row without scrolling the page vertically
  useEffect(() => {
    if (!isPlayerOpen || activePlayStepIndex == null) return;
    const root = trackContainerRef.current;
    if (!root) return;
    const orbEl = root.querySelector<HTMLElement>(
      `[data-playback-orb="${activePlayStepIndex}"]`
    );
    const scroller = orbEl?.closest<HTMLElement>("[data-round-scroller]");
    if (!orbEl || !scroller) return;
    const scrollerRect = scroller.getBoundingClientRect();
    const orbRect = orbEl.getBoundingClientRect();
    const pad = 28;
    if (orbRect.right > scrollerRect.right - pad) {
      scroller.scrollTo({
        left:
          scroller.scrollLeft + (orbRect.right - scrollerRect.right) + pad * 2,
        behavior: "smooth",
      });
    } else if (orbRect.left < scrollerRect.left + pad) {
      scroller.scrollTo({
        left: Math.max(
          0,
          scroller.scrollLeft - (scrollerRect.left - orbRect.left) - pad * 2
        ),
        behavior: "smooth",
      });
    }
  }, [isPlayerOpen, activePlayStepIndex]);

  const handleTogglePlay = () => {
    if (playbackWindow.steps.length === 0) return;
    setInlineInsertRoundKey(null);
    if (!isPlayerOpen) {
      const startFrom =
        selectedStepIndex != null && simResult.steps[selectedStepIndex]
          ? Math.max(
              playbackWindow.startSec,
              Math.min(
                playbackWindow.endSec - 0.05,
                simResult.steps[selectedStepIndex].timeStart
              )
            )
          : playbackWindow.startSec;
      if (selectedStepIndex != null) {
        setFollowInspect(true);
      }
      playTimeRef.current = startFrom;
      setPlayTimeSec(startFrom);
      setIsPlayerOpen(true);
      setIsPlaying(true);
      return;
    }
    if (isPlaying) {
      setIsPlaying(false);
      if (followInspect && playbackFrame.activeStep) {
        onSelectStep(playbackFrame.activeStep.index);
      }
      return;
    }
    if (isAtPlaybackEnd) {
      playTimeRef.current = playbackWindow.startSec;
      setPlayTimeSec(playbackWindow.startSec);
    }
    setIsPlaying(true);
  };

  const handleStepJump = (delta: -1 | 1) => {
    if (playbackWindow.steps.length === 0) return;
    setIsPlaying(false);
    const curGlobalIdx =
      selectedStepIndex ?? playbackFrame.activeStep?.index ?? 0;
    const localPos = playbackWindow.steps.findIndex(
      (s) => s.index === curGlobalIdx
    );
    const basePos = localPos >= 0 ? localPos : 0;
    const targetStep =
      playbackWindow.steps[
        Math.max(0, Math.min(playbackWindow.steps.length - 1, basePos + delta))
      ];
    if (targetStep) {
      const postT = postStepPlaybackTime(targetStep);
      playTimeRef.current = postT;
      setPlayTimeSec(postT);
      onSelectStep(targetStep.index);
    }
  };

  const handleSelectAndSyncStep = (nextStepIndex: number | null) => {
    setInlineInsertRoundKey(null);
    onSelectStep(nextStepIndex);
    if (nextStepIndex != null && isPlayerOpen && !isPlaying) {
      const st = simResult.steps[nextStepIndex];
      if (st) {
        const postT = postStepPlaybackTime(st);
        playTimeRef.current = postT;
        setPlayTimeSec(postT);
      }
    }
  };

  const handleSyncStagePostStep = (st: SimulatedTimelineStep) => {
    setInlineInsertRoundKey(null);
    setIsPlaying(false);
    const postT = postStepPlaybackTime(st);
    playTimeRef.current = postT;
    setPlayTimeSec(postT);
    setIsPlayerOpen(true);
    onSelectStep(st.index);
  };

  const handlePlayFromStep = (st: SimulatedTimelineStep) => {
    setInlineInsertRoundKey(null);
    const startT = Math.max(
      playbackWindow.startSec,
      Math.min(playbackWindow.endSec - 0.05, st.timeStart)
    );
    playTimeRef.current = startT;
    setPlayTimeSec(startT);
    setFollowInspect(true);
    setIsPlayerOpen(true);
    setIsPlaying(true);
  };

  useEffect(() => {
    if (!isPlayerOpen) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.code !== "Space" || e.altKey || e.ctrlKey || e.metaKey) return;
      const tag = (e.target as HTMLElement | null)?.tagName;
      if (
        tag === "INPUT" ||
        tag === "TEXTAREA" ||
        tag === "SELECT" ||
        tag === "BUTTON"
      ) {
        return;
      }
      e.preventDefault();
      if (isPlaying) {
        setIsPlaying(false);
      } else {
        if (playTimeRef.current >= playbackWindow.endSec - 0.02) {
          playTimeRef.current = playbackWindow.startSec;
          setPlayTimeSec(playbackWindow.startSec);
        }
        setIsPlaying(true);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [isPlayerOpen, isPlaying, playbackWindow.startSec, playbackWindow.endSec]);

  const squadNames = useMemo(
    () => squad.map((s) => s.operatorName).filter(Boolean),
    [squad]
  );
  const hasTangInSquad = squadNames.includes("汤汤");
  const hasJsspsiInSquad = squadNames.includes("祀");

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
    if (groups.length === 0 && simResult.steps.length === 0) {
      if (startMode === "cold" && axisFilter !== "burst") {
        groups.push({
          roundKey: "charge-1",
          roundLabel: "充能第 1 轮",
          axis: "charge",
          startTime: 0,
          endTime: 0,
          totalDamage: 0,
          steps: [],
        });
      }
      if (axisFilter !== "charge") {
        groups.push({
          roundKey: "burst",
          roundLabel: "爆发轴",
          axis: "burst",
          startTime: 0,
          endTime: 0,
          totalDamage: 0,
          steps: [],
        });
      }
    }
    return groups;
  }, [visibleSteps, simResult.steps.length, startMode, axisFilter]);

  const actionStepCount = useMemo(
    () => simResult.steps.filter((s) => s.kind !== "wait_sp").length,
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
          label: `全部 (${actionStepCount})`,
        },
        {
          value: "charge" as const,
          label:
            chargeRoundCount > 0
              ? `充能 (${chargeRoundCount}轮)`
              : "充能 (0)",
        },
        {
          value: "burst" as const,
          label: `爆发 (${burstActionCount})`,
        },
      ] as const,
    [chargeRoundCount, actionStepCount, burstActionCount]
  );

  const selectedSimStep =
    selectedStepIndex != null ? simResult.steps[selectedStepIndex] : undefined;
  const selectedSpec =
    selectedStepIndex != null
      ? editableTimeline[selectedStepIndex]
      : undefined;
  const selectedIssues =
    selectedStepIndex != null
      ? (audit.stepIssuesByIndex[selectedStepIndex] ?? [])
      : [];

  const validKindsForSelectedOp = useMemo(() => {
    if (!selectedSpec) return [];
    return [
      ...buildOperatorPaletteActions(
        selectedSpec.operatorName,
        selectedSpec.operatorName === mainControlOp,
        hasTangInSquad
      ),
      { kind: "wait_sp" as const, label: "攒技/走位" },
    ];
  }, [selectedSpec, mainControlOp, hasTangInSquad]);

  const availableRoundButtons = useMemo(() => {
    const maxCharge = Math.max(
      1,
      ...simResult.rounds
        .map((r) => {
          const m = /^charge-(\d+)$/.exec(r.roundKey);
          return m ? Number(m[1]) : 0;
        })
        .filter((n) => n > 0)
    );
    const opts: Array<{
      roundKey: string;
      roundLabel: string;
      phase: RotationPhase;
    }> = [];
    for (let i = 1; i <= maxCharge; i++) {
      opts.push({
        roundKey: `charge-${i}`,
        roundLabel: `充能${i}轮`,
        phase: "charge",
      });
    }
    opts.push({
      roundKey: "burst",
      roundLabel: "爆发轴",
      phase: "burst",
    });
    return opts;
  }, [simResult.rounds]);

  const problemStepIndices = useMemo(
    () =>
      simResult.steps
        .filter((s) => {
          const sev = audit.stepSeverityByIndex[s.index];
          return sev === "error" || sev === "warn";
        })
        .map((s) => s.index),
    [simResult.steps, audit.stepSeverityByIndex]
  );

  const handleCycleProblemStep = () => {
    if (problemStepIndices.length === 0) return;
    setInlineInsertRoundKey(null);
    if (selectedStepIndex == null) {
      onSelectStep(problemStepIndices[0]);
      return;
    }
    const pos = problemStepIndices.indexOf(selectedStepIndex);
    const nextIdx =
      pos >= 0
        ? problemStepIndices[(pos + 1) % problemStepIndices.length]
        : problemStepIndices[0];
    onSelectStep(nextIdx);
  };

  const activeInsertAfterIndex = useMemo(() => {
    if (selectedStepIndex != null) return selectedStepIndex;
    if (
      insertCursor &&
      insertCursor.beforeIndex == null &&
      insertCursor.afterIndex >= 0
    ) {
      return insertCursor.afterIndex;
    }
    return null;
  }, [selectedStepIndex, insertCursor]);

  const activeInsertBeforeIndex = useMemo(() => {
    if (selectedStepIndex == null && insertCursor?.beforeIndex != null) {
      return insertCursor.beforeIndex;
    }
    return null;
  }, [selectedStepIndex, insertCursor]);

  const openInlineInserter = (cursor: InsertionCursor) => {
    setIsPlaying(false);
    onSelectStep(null);
    onChangeInsertCursor(cursor);
    setInlineInsertRoundKey(cursor.roundKey);
  };

  const handleCopyBlueprint = async () => {
    const text = formatRotationBlueprint(
      editableTimeline,
      squad,
      mainControlOp,
      startMode
    );
    try {
      await navigator.clipboard.writeText(text);
      setCopiedBlueprint(true);
      setTimeout(() => setCopiedBlueprint(false), 1800);
    } catch {
      onOpenImportModal();
    }
  };

  const isStepDrag = (e?: React.DragEvent): boolean => {
    const p = readEfkitDrag(e);
    return p?.channel === "combat-step";
  };

  const commitDrop = (e: React.DragEvent, target: TrackDropTarget) => {
    const payload = readEfkitDrag(e);
    if (!payload || payload.channel !== "combat-step") return;
    e.preventDefault();
    e.stopPropagation();
    setDropTarget(null);
    clearEfkitDrag();
    setIsPlaying(false);
    setInlineInsertRoundKey(null);
    onDropOnTrack(payload, target);
  };

  const insertionTargetText = useMemo(() => {
    if (selectedStepIndex != null) {
      return `#${selectedStepIndex + 1} 后`;
    }
    if (insertCursor) {
      if (insertCursor.beforeIndex != null) {
        return `${insertCursor.roundLabel} #${insertCursor.beforeIndex + 1} 前`;
      }
      if (insertCursor.afterIndex >= 0) {
        return `${insertCursor.roundLabel} #${insertCursor.afterIndex + 1} 后`;
      }
      return `${insertCursor.roundLabel}末尾`;
    }
    return "末尾";
  }, [selectedStepIndex, insertCursor]);

  return (
    <section
      data-tour="combat-horizontal-axis"
      className="rounded-md border border-[var(--border)] bg-[var(--surface)] p-3.5"
    >
      {/* Header */}
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-2.5">
        <div className="flex flex-wrap items-center gap-2">
          <h2 className="text-sm font-bold text-[var(--ink)]">排轴</h2>
          <span
            className={`rounded px-2 py-0.5 text-[11px] font-semibold ${
              isCustom
                ? "bg-[var(--warn-bg)] text-[var(--warn)]"
                : tolerancePct > 0
                  ? "bg-[var(--ok-bg)] text-[var(--ok)]"
                  : "bg-[var(--accent-bg)] text-[var(--ink)]"
            }`}
          >
            {isCustom
              ? "自定义"
              : tolerancePct > 0 && ergonomics
                ? `${ergonomics.profileTag} (${tolerancePct}%容错)`
                : "推荐轴"}
          </span>

          {ergonomics && (
            <span
              data-testid="combat-ergonomics-strip"
              className="inline-flex flex-wrap items-center gap-1.5 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)] px-2 py-0.5 text-[11px] tabular-nums text-[var(--ink-secondary)]"
            >
              {ergonomics.dpsLossPct >= 0.1 ? (
                <span title="相对 0% 极限理论上限轴的秒伤保留比例">
                  输出{" "}
                  <strong className="font-semibold text-[var(--ink)]">
                    -{ergonomics.dpsLossPct.toFixed(1)}%
                  </strong>
                </span>
              ) : (
                <span>
                  输出{" "}
                  <strong className="font-semibold text-[var(--ink)]">
                    100%上限
                  </strong>
                </span>
              )}
              <SlashDivider />
              <span>
                重击{" "}
                <strong className="font-semibold text-[var(--ink)]">
                  {ceilingErgonomics &&
                  !isCustom &&
                  ceilingErgonomics.heavyChainCount !==
                    ergonomics.heavyChainCount
                    ? `${ceilingErgonomics.heavyChainCount}→${ergonomics.heavyChainCount}`
                    : ergonomics.heavyChainCount}
                </strong>
                次
              </span>
              {ceilingErgonomics &&
                !isCustom &&
                ceilingErgonomics.microStepCount > ergonomics.microStepCount && (
                  <>
                    <SlashDivider />
                    <span>
                      微操{" "}
                      <strong className="font-semibold text-[var(--ok)]">
                        {ceilingErgonomics.microStepCount}→
                        {ergonomics.microStepCount}
                      </strong>
                    </span>
                  </>
                )}
              {startMode === "cold" && chargeRoundCount >= 2 && (
                <>
                  <SlashDivider />
                  <span title="各轮充能按键序列的重复规整程度（100% 代表每轮操作顺序完全一致）">
                    规整{" "}
                    <strong
                      className={`font-semibold ${
                        ergonomics.roundRegularityPct >= 90
                          ? "text-[var(--ok)]"
                          : "text-[var(--ink)]"
                      }`}
                    >
                      {ergonomics.roundRegularityPct}%
                    </strong>
                  </span>
                </>
              )}
              {startMode === "cold" && (
                <>
                  <SlashDivider />
                  <span title="全队开大干员的最低充能溢出余量">
                    充能余量{" "}
                    <strong
                      className={`font-semibold ${
                        ergonomics.minChargeSurplusPct < -0.05
                          ? "text-[var(--danger)]"
                          : tolerancePct > 0 && !ergonomics.meetsTolerantCharge
                            ? "text-[var(--warn)]"
                            : "text-[var(--ok)]"
                      }`}
                    >
                      {ergonomics.minChargeSurplusPct >= 0 ? "+" : ""}
                      {ergonomics.minChargeSurplusPct.toFixed(1)}%
                    </strong>
                  </span>
                </>
              )}
            </span>
          )}

          {startMode === "cold" &&
            tolerancePct > 0 &&
            ergonomics &&
            !ergonomics.meetsTolerantCharge &&
            onOptimizeGearForTolerance && (
              <button
                type="button"
                onClick={onOptimizeGearForTolerance}
                title={`当前配装处于卡线状态，点击在 ${tolerancePct}% 输出让渡内自动换上防乱轴充能散件`}
                className="inline-flex h-6 items-center gap-1 rounded border border-[var(--warn)]/55 bg-[var(--warn-bg)] px-2 text-[11px] font-bold text-[var(--warn)] hover:brightness-95"
              >
                <span>配装补容错</span>
              </button>
            )}

          {!isPlayerOpen ? (
            <button
              type="button"
              disabled={playbackWindow.steps.length === 0}
              onClick={handleTogglePlay}
              className="inline-flex h-7 items-center gap-1 rounded border border-transparent bg-[var(--accent-bright)] px-2.5 text-xs font-bold text-[var(--accent-ink)] transition-all hover:brightness-95 disabled:opacity-45"
            >
              <Play className="h-3.5 w-3.5 fill-current" />
              <span>播放轴</span>
            </button>
          ) : (
            <button
              type="button"
              onClick={() => {
                setIsPlaying(false);
                setIsPlayerOpen(false);
              }}
              className="inline-flex h-7 items-center gap-1 rounded border border-[var(--accent)] bg-[var(--accent-bg)] px-2 text-xs font-bold text-[var(--ink)] transition-colors hover:brightness-95"
            >
              <X className="h-3 w-3" />
              <span>收起播放</span>
            </button>
          )}

          {problemStepIndices.length > 0 && (
            <button
              type="button"
              onClick={handleCycleProblemStep}
              className={`inline-flex items-center gap-1 rounded border px-2 py-0.5 text-[11px] font-bold transition-colors ${
                audit.errorCount > 0
                  ? "border-[var(--danger)]/50 bg-[var(--danger-bg)] text-[var(--danger)] hover:border-[var(--danger)]"
                  : "border-[var(--warn)]/55 bg-[var(--warn-bg)] text-[var(--warn)] hover:border-[var(--warn)]"
              }`}
            >
              <AlertCircle className="h-3 w-3" />
              <span>{problemStepIndices.length} 处问题</span>
            </button>
          )}

          <span className="text-[11px] text-[var(--ink-muted)]">
            插入位置：
            <strong className="font-semibold text-[var(--ink-secondary)]">
              {insertionTargetText}
            </strong>
          </span>
        </div>

        <div className="flex flex-wrap items-center gap-1.5">
          <button
            type="button"
            onClick={onOpenImportModal}
            className="inline-flex h-7 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2.5 text-xs font-semibold text-[var(--ink)] transition-colors hover:border-[var(--border-strong)]"
          >
            <ClipboardPaste className="h-3.5 w-3.5 text-[var(--accent)]" />
            <span>导入</span>
          </button>

          <button
            type="button"
            onClick={handleCopyBlueprint}
            className="inline-flex h-7 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-xs font-medium text-[var(--ink-secondary)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
          >
            {copiedBlueprint ? (
              <>
                <Check className="h-3.5 w-3.5 text-[var(--ok)]" />
                <span className="text-[var(--ok)]">已复制</span>
              </>
            ) : (
              <>
                <Copy className="h-3.5 w-3.5" />
                <span>复制口令</span>
              </>
            )}
          </button>

          <button
            type="button"
            onClick={() => {
              setIsPlaying(false);
              setInlineInsertRoundKey(null);
              onClearScratch();
            }}
            className="inline-flex h-7 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-xs font-medium text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
          >
            <Eraser className="h-3 w-3" />
            <span>清空</span>
          </button>

          {isCustom && (
            <button
              type="button"
              onClick={() => {
                setIsPlaying(false);
                setInlineInsertRoundKey(null);
                onResetRecommended();
              }}
              className="inline-flex h-7 items-center gap-1 rounded border border-[var(--accent)] bg-[var(--accent-bg)] px-2 text-xs font-bold text-[var(--ink)] hover:brightness-95"
            >
              <RotateCcw className="h-3 w-3" />
              <span>恢复推荐轴</span>
            </button>
          )}

          <SegmentedControl
            value={axisFilter}
            options={axisFilterOptions}
            ariaLabel="切换排轴阶段视图"
            onChange={onChangeAxisFilter}
          />
        </div>
      </div>

      {/* Top Draggable & Clickable Skill Dock (Placed above player so Playback Stage sits directly adjacent to Rotation Orbs!) */}
      <div className="mt-2 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/65 px-2.5 py-1.5">
        <SkillPaletteRows
          squadNames={squadNames}
          mainControlOp={mainControlOp}
          hasTangInSquad={hasTangInSquad}
          hasJsspsiInSquad={hasJsspsiInSquad}
          allowDrag
          showAddChargeRound={startMode === "cold"}
          onInsertSkill={(op, kind, waitSec) => {
            setIsPlaying(false);
            onQuickInsertSkill(op, kind, waitSec);
          }}
          onInsertInkWait={() => {
            setIsPlaying(false);
            onQuickInsertInkWait();
          }}
          onAddChargeRound={() => {
            setIsPlaying(false);
            onAddChargeRound();
          }}
        />
      </div>

      {/* Live Rotation Playback HUD & Stage — Positioned directly above the Rotation Orbs Track */}
      {isPlayerOpen && (
        <CombatPlaybackHud
          squad={squad}
          mainControlOp={mainControlOp}
          enemyId={enemyId}
          enemyName={enemyName}
          enemyLevel={enemyLevel}
          window={playbackWindow}
          frame={playbackFrame}
          isPlaying={isPlaying}
          isAtEnd={isAtPlaybackEnd}
          speed={playSpeed}
          loop={playLoop}
          followInspect={followInspect}
          isInspectingActiveStep={
            playbackFrame.activeStep != null &&
            selectedStepIndex === playbackFrame.activeStep.index
          }
          onTogglePlay={handleTogglePlay}
          onRestart={() => {
            playTimeRef.current = playbackWindow.startSec;
            setPlayTimeSec(playbackWindow.startSec);
          }}
          onStepPrev={() => handleStepJump(-1)}
          onStepNext={() => handleStepJump(1)}
          onSeekTime={(t) => {
            playTimeRef.current = t;
            setPlayTimeSec(t);
            if (followInspect && playbackWindow.steps.length > 0) {
              let matched = playbackWindow.steps[0];
              for (const st of playbackWindow.steps) {
                if (st.timeStart <= t + 1e-5) {
                  matched = st;
                } else {
                  break;
                }
              }
              prevSelectedStepRef.current = matched.index;
              onSelectStep(matched.index);
            }
          }}
          onChangeSpeed={setPlaySpeed}
          onToggleLoop={() => setPlayLoop((v) => !v)}
          onToggleFollowInspect={() => {
            setFollowInspect((prev) => {
              const next = !prev;
              if (next && playbackFrame.activeStep) {
                onSelectStep(playbackFrame.activeStep.index);
              }
              return next;
            });
          }}
          onInspectActiveStep={() => {
            setIsPlaying(false);
            if (playbackFrame.activeStep) {
              handleSyncStagePostStep(playbackFrame.activeStep);
            }
          }}
          onClose={() => {
            setIsPlaying(false);
            setIsPlayerOpen(false);
          }}
        />
      )}

      {/* Multi-Round Orb Tracks with In-Place Insert & In-Place Step Editing */}
      <div
        ref={trackContainerRef}
        className="mt-2 space-y-1.5"
        onDragLeave={(e) => {
          if (!e.currentTarget.contains(e.relatedTarget as Node | null)) {
            setDropTarget(null);
          }
        }}
      >
        {groupedRounds.map((group, gIdx) => {
          const isBurst = group.axis === "burst";
          const firstStepInGroup = group.steps[0];
          const lastStepInGroup =
            group.steps.length > 0
              ? group.steps[group.steps.length - 1]
              : undefined;
          const isRoundCursorEnd =
            selectedStepIndex == null &&
            insertCursor?.roundKey === group.roundKey &&
            insertCursor.beforeIndex == null &&
            insertCursor.afterIndex === (lastStepInGroup?.index ?? -1);
          const isDropAtRoundEnd =
            dropTarget?.roundKey === group.roundKey &&
            dropTarget.position === "after" &&
            dropTarget.anchorIndex === (lastStepInGroup?.index ?? -1);
          const showInlineInsertHere =
            inlineInsertRoundKey === group.roundKey &&
            selectedStepIndex == null;
          const isPlayingThisRound =
            isPlayerOpen &&
            playbackFrame.activeStep?.roundKey === group.roundKey;

          return (
            <div
              key={`${group.roundKey}-${gIdx}`}
              data-rotation-round-row={group.roundKey}
              className={`rounded border transition-colors ${
                isPlayingThisRound
                  ? "border-[var(--accent)] bg-[var(--accent-bg)]/30 ring-1 ring-[var(--accent)]/60"
                  : isBurst
                    ? "border-[var(--accent)] bg-[var(--accent-bg)]/25"
                    : "border-[var(--border)] bg-[var(--surface-subtle)]/40"
              }`}
            >
              <div
                onDragOver={(e) => {
                  if (!isStepDrag(e)) return;
                  e.preventDefault();
                  if (e.target === e.currentTarget) {
                    setDropTarget({
                      roundKey: group.roundKey,
                      roundLabel: group.roundLabel,
                      axis: group.axis,
                      anchorIndex: lastStepInGroup?.index ?? -1,
                      position: "after",
                    });
                  }
                }}
                onDrop={(e) =>
                  commitDrop(
                    e,
                    dropTarget && dropTarget.roundKey === group.roundKey
                      ? dropTarget
                      : {
                          roundKey: group.roundKey,
                          roundLabel: group.roundLabel,
                          axis: group.axis,
                          anchorIndex: lastStepInGroup?.index ?? -1,
                          position: "after",
                        }
                  )
                }
                className="flex flex-col sm:flex-row sm:items-stretch"
              >
                {/* Left Round Header Rail */}
                <div
                  onClick={() =>
                    openInlineInserter({
                      roundKey: group.roundKey,
                      roundLabel: group.roundLabel,
                      axis: group.axis,
                      afterIndex: lastStepInGroup?.index ?? -1,
                    })
                  }
                  role="button"
                  tabIndex={0}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      openInlineInserter({
                        roundKey: group.roundKey,
                        roundLabel: group.roundLabel,
                        axis: group.axis,
                        afterIndex: lastStepInGroup?.index ?? -1,
                      });
                    }
                  }}
                  className={`flex shrink-0 cursor-pointer items-center justify-between gap-2 border-b px-2.5 py-1.5 sm:w-32 sm:flex-col sm:items-start sm:justify-center sm:gap-0.5 sm:border-r sm:border-b-0 ${
                    isBurst
                      ? "border-[var(--accent)]/45 bg-[var(--accent-bg)]/45"
                      : "border-[var(--border-subtle)] bg-[var(--surface)]"
                  }`}
                >
                  <div className="flex w-full items-center justify-between gap-1">
                    <span className="inline-flex items-center gap-1.5 whitespace-nowrap text-xs font-bold text-[var(--ink)]">
                      {isBurst ? (
                        <Flame className="h-3.5 w-3.5 shrink-0 text-[var(--accent)]" />
                      ) : (
                        <Zap className="h-3.5 w-3.5 shrink-0 text-[var(--cat-op)]" />
                      )}
                      <span>{group.roundLabel}</span>
                    </span>

                    <span
                      className="inline-flex items-center gap-0.5"
                      onClick={(e) => e.stopPropagation()}
                    >
                      {!isBurst && group.steps.length > 0 && (
                        <button
                          type="button"
                          onClick={() => onDuplicateRound(group.roundKey)}
                          title="复制本轮"
                          aria-label={`复制${group.roundLabel}`}
                          className="inline-flex h-5 w-5 items-center justify-center rounded text-[var(--ink-muted)] hover:bg-[var(--surface-subtle)] hover:text-[var(--ink)]"
                        >
                          <CopyPlus className="h-3 w-3" />
                        </button>
                      )}
                      {group.steps.length > 0 && simResult.rounds.length > 1 && (
                        <button
                          type="button"
                          onClick={() => onDeleteRound(group.roundKey)}
                          title="删除本轮"
                          aria-label={`删除${group.roundLabel}`}
                          className="inline-flex h-5 w-5 items-center justify-center rounded text-[var(--ink-muted)] hover:bg-[var(--danger-bg)] hover:text-[var(--danger)]"
                        >
                          <Trash2 className="h-3 w-3" />
                        </button>
                      )}
                    </span>
                  </div>

                  <div className="flex items-center gap-1 text-[11px] tabular-nums text-[var(--ink-muted)] sm:flex-col sm:items-start sm:gap-0.5">
                    <span>
                      {group.startTime.toFixed(1)}s–{group.endTime.toFixed(1)}s
                    </span>
                    <span className="font-medium text-[var(--ink-secondary)]">
                      {group.steps.filter((s) => s.kind !== "wait_sp").length}步
                      <SlashDivider />
                      {formatWan(group.totalDamage)}
                    </span>
                  </div>
                </div>

                {/* Right Orb Sequence */}
                <div
                  data-round-scroller={group.roundKey}
                  className="min-w-0 flex-1 overflow-x-auto px-1.5 py-1.5"
                  onDragOver={(e) => {
                    if (!isStepDrag(e)) return;
                    e.preventDefault();
                    if (e.target === e.currentTarget) {
                      setDropTarget({
                        roundKey: group.roundKey,
                        roundLabel: group.roundLabel,
                        axis: group.axis,
                        anchorIndex: lastStepInGroup?.index ?? -1,
                        position: "after",
                      });
                    }
                  }}
                >
                  <div className="relative inline-flex min-w-max items-stretch">
                      {/* Continuous Horizontal Connecting Timeline Hairline Behind Orbs */}
                    {group.steps.length > 1 && (
                      <span
                        aria-hidden="true"
                        className="pointer-events-none absolute top-[26px] right-10 left-3 h-px bg-[var(--border-strong)]/70"
                      />
                    )}

                    {/* Leading Gap Before First Orb in Round */}
                    {firstStepInGroup && (
                      <button
                        type="button"
                        tabIndex={-1}
                        title={`在 #${firstStepInGroup.index + 1} 前插入`}
                        onClick={(e) => {
                          e.stopPropagation();
                          openInlineInserter({
                            roundKey: group.roundKey,
                            roundLabel: group.roundLabel,
                            axis: group.axis,
                            afterIndex: -1,
                            beforeIndex: firstStepInGroup.index,
                          });
                        }}
                        className="group/gap relative z-10 -mx-0.5 flex w-2.5 shrink-0 cursor-pointer items-center justify-center focus:outline-none"
                      >
                        {activeInsertBeforeIndex === firstStepInGroup.index ? (
                          <span className="h-14 w-1.5 rounded-full bg-[var(--accent-bright)] ring-1 ring-[var(--ink)]/40" />
                        ) : (
                          <span className="hidden h-4 w-4 items-center justify-center rounded-full border border-[var(--border-strong)] bg-[var(--surface)] text-[10px] font-bold text-[var(--ink)] shadow-2xs group-hover/gap:inline-flex">
                            +
                          </span>
                        )}
                      </button>
                    )}

                    {group.steps.map((step) => {
                      const meta = orbVisualMeta(step.kind);
                      const isSelected = selectedStepIndex === step.index;
                      const isPlayActive = activePlayStepIndex === step.index;
                      const isPlayPast =
                        activePlayStepIndex != null &&
                        step.index < activePlayStepIndex;
                      const sev = audit.stepSeverityByIndex[step.index];
                      const isInkSettlementWait =
                        step.kind === "wait_sp" && step.orbHint === "笔意结算";
                      const subNote = step.orbHint ?? "衔接动作";
                      const iconSrc = resolveStepSkillIcon(
                        step.operatorName,
                        step.kind,
                        step.actionLabel
                      );
                      const showDropBefore =
                        dropTarget?.roundKey === group.roundKey &&
                        dropTarget.anchorIndex === step.index &&
                        dropTarget.position === "before";
                      const showDropAfter =
                        dropTarget?.roundKey === group.roundKey &&
                        dropTarget.anchorIndex === step.index &&
                        dropTarget.position === "after";
                      const showCursorAfter =
                        dropTarget == null &&
                        activeInsertAfterIndex === step.index;

                      const tileFrameCls = isPlayActive
                        ? "border-[var(--accent-bright)] bg-[var(--accent-bg)] shadow-[0_0_0_1.5px_var(--accent)]"
                        : isSelected
                          ? sev === "error"
                            ? "border-[var(--danger)] bg-[var(--danger-bg)] shadow-[0_0_0_2px_var(--ink)]"
                            : sev === "warn"
                              ? "border-[var(--warn)] bg-[var(--warn-bg)] shadow-[0_0_0_2px_var(--ink)]"
                              : "border-[var(--ink)] bg-[var(--accent-bg)] shadow-[0_0_0_1px_var(--ink)]"
                          : sev === "error"
                            ? "border-[var(--danger)] bg-[var(--danger-bg)]/80"
                            : sev === "warn"
                              ? "border-[var(--warn)] bg-[var(--warn-bg)]/85"
                              : "border-transparent hover:border-[var(--border)] hover:bg-[var(--surface)]/75";

                      const handleOrbDragOver = (e: React.DragEvent) => {
                        if (!isStepDrag(e)) return;
                        e.preventDefault();
                        e.stopPropagation();
                        const pos = computeLinearDropPosition(e, "x");
                        setDropTarget({
                          roundKey: group.roundKey,
                          roundLabel: group.roundLabel,
                          axis: group.axis,
                          anchorIndex: step.index,
                          position: pos,
                        });
                      };

                      const handleOrbKeyDown = (e: React.KeyboardEvent) => {
                        if (e.altKey && e.key === "ArrowLeft") {
                          e.preventDefault();
                          onMoveStep(step.index, -1);
                        } else if (e.altKey && e.key === "ArrowRight") {
                          e.preventDefault();
                          onMoveStep(step.index, 1);
                        } else if (
                          e.key === "Delete" ||
                          e.key === "Backspace"
                        ) {
                          e.preventDefault();
                          onDeleteStep(step.index);
                        } else if (e.key === "ArrowLeft" && step.index > 0) {
                          e.preventDefault();
                          handleSelectAndSyncStep(step.index - 1);
                        } else if (
                          e.key === "ArrowRight" &&
                          step.index < simResult.steps.length - 1
                        ) {
                          e.preventDefault();
                          handleSelectAndSyncStep(step.index + 1);
                        }
                      };

                      return (
                        <div
                          key={`orb-${step.index}`}
                          data-playback-orb={step.index}
                          className={`flex items-stretch transition-opacity motion-reduce:transition-none ${
                            isPlayPast
                              ? isPlaying
                                ? "opacity-55"
                                : "opacity-80"
                              : "opacity-100"
                          }`}
                          onDragOver={handleOrbDragOver}
                          onDrop={(e) =>
                            commitDrop(e, {
                              roundKey: group.roundKey,
                              roundLabel: group.roundLabel,
                              axis: group.axis,
                              anchorIndex: step.index,
                              position:
                                dropTarget?.anchorIndex === step.index
                                  ? dropTarget.position
                                  : "after",
                            })
                          }
                        >
                          {showDropBefore && (
                            <span
                              aria-hidden="true"
                              className="mx-0.5 my-1 w-1.5 shrink-0 rounded-full bg-[var(--accent-bright)] shadow-xs"
                            />
                          )}

                          {step.kind === "wait_sp" ? (
                            <div
                              className={`group/orb relative flex shrink-0 select-none items-center rounded-md border px-1.5 py-1 transition-colors ${
                                isPlayActive
                                  ? "border-[var(--accent-bright)] bg-[var(--accent-bg)] shadow-[0_0_0_1.5px_var(--accent)]"
                                  : isSelected
                                    ? "border-[var(--ink)] bg-[var(--accent-bg)] shadow-[0_0_0_1px_var(--ink)]"
                                    : isInkSettlementWait
                                      ? "border-[var(--cat-op)]/65 bg-[var(--cat-op)]/12 hover:border-[var(--cat-op)]"
                                      : "border-transparent hover:border-[var(--border)] hover:bg-[var(--surface)]/75"
                              }`}
                            >
                              <button
                                type="button"
                                draggable
                                onDragStart={(e) =>
                                  startEfkitDrag(
                                    e,
                                    {
                                      channel: "combat-step",
                                      mode: "move",
                                      fromIndex: step.index,
                                      visualKind: "wait_sp",
                                    },
                                    { kind: "orb", actionKind: "wait_sp" }
                                  )
                                }
                                onDragEnd={() => {
                                  clearEfkitDrag();
                                  setDropTarget(null);
                                }}
                                onClick={() => {
                                  setInlineInsertRoundKey(null);
                                  if (isPlaying) {
                                    playTimeRef.current = step.timeStart;
                                    setPlayTimeSec(step.timeStart);
                                    onSelectStep(step.index);
                                    return;
                                  }
                                  if (isPlayerOpen) {
                                    const postT = postStepPlaybackTime(step);
                                    playTimeRef.current = postT;
                                    setPlayTimeSec(postT);
                                    onSelectStep(step.index);
                                    return;
                                  }
                                  onSelectStep(isSelected ? null : step.index);
                                }}
                                onKeyDown={handleOrbKeyDown}
                                aria-label={`第 ${step.index + 1} 步 ${step.actionLabel}`}
                                title={`#${step.index + 1} (${step.timeStart.toFixed(1)}s–${step.timeEnd.toFixed(1)}s) ${step.actionLabel}`}
                                className={`relative flex cursor-grab select-none flex-col items-center overflow-hidden rounded border px-2.5 py-1.5 text-center transition-colors focus:outline-none active:cursor-grabbing ${
                                  isInkSettlementWait
                                    ? "border-[var(--cat-op)] bg-[var(--surface)] text-[var(--ink)]"
                                    : "border-dashed border-[var(--border-strong)] bg-[var(--surface)] text-[var(--ink)]"
                                }`}
                              >
                                {isPlayActive && (
                                  <span
                                    aria-hidden="true"
                                    style={{
                                      width: `${playbackFrame.stepProgress * 100}%`,
                                    }}
                                    className="pointer-events-none absolute inset-y-0 left-0 bg-[var(--accent-bright)]/25"
                                  />
                                )}
                                <span className="relative inline-flex items-center gap-1 text-[11px] leading-tight font-bold">
                                  {isInkSettlementWait ? (
                                    <OperatorAvatar
                                      name="祀"
                                      size="xs"
                                      className="!h-3.5 !w-3.5 !rounded-full"
                                    />
                                  ) : (
                                    <Zap className="h-3 w-3 shrink-0 text-[var(--accent)]" />
                                  )}
                                  <span
                                    className={
                                      isInkSettlementWait
                                        ? "text-[var(--cat-op)]"
                                        : "text-[var(--ink)]"
                                    }
                                  >
                                    {isInkSettlementWait
                                      ? "等笔意炸"
                                      : (step.orbHint ??
                                        `攒至${formatSpBars(step.spAfter)}`)}
                                  </span>
                                </span>
                                <span className="relative mt-0.5 text-[10px] leading-none tabular-nums text-[var(--ink-muted)]">
                                  {isPlayActive
                                    ? `还剩 ${playbackFrame.stepRemainingSec.toFixed(1)}s`
                                    : isInkSettlementWait &&
                                        step.totalDamage > 0
                                      ? `${formatWan(step.totalDamage)} (${Math.max(
                                          0.1,
                                          step.timeEnd - step.timeStart
                                        ).toFixed(1)}s)`
                                      : `约 ${Math.max(
                                          0.1,
                                          step.timeEnd - step.timeStart
                                        ).toFixed(1)}s`}
                                </span>
                              </button>
                              <button
                                type="button"
                                onClick={(e) => {
                                  e.stopPropagation();
                                  onDeleteStep(step.index);
                                }}
                                aria-label={`删除第 ${step.index + 1} 步`}
                                className="absolute -top-1 right-0.5 hidden h-4 w-4 items-center justify-center rounded-full bg-[var(--ink)] text-[var(--surface)] shadow-xs group-hover/orb:inline-flex hover:bg-[var(--danger)]"
                              >
                                <X className="h-2.5 w-2.5" />
                              </button>
                            </div>
                          ) : (
                            <div
                              className={`group/orb relative z-[1] flex w-[60px] shrink-0 select-none flex-col items-center rounded-md border px-0.5 py-1 transition-colors ${tileFrameCls}`}
                            >
                              {/* Active Playback Top Pointer Chevron (matches official rotation demo overlay) */}
                              {isPlayActive && (
                                <span
                                  aria-hidden="true"
                                  className="pointer-events-none absolute -top-1.5 left-1/2 z-20 -translate-x-1/2 text-[11px] leading-none font-black text-[var(--ink)]"
                                >
                                  ⌄
                                </span>
                              )}

                              <button
                                type="button"
                                onClick={() => {
                                  setInlineInsertRoundKey(null);
                                  if (isPlaying) {
                                    playTimeRef.current = step.timeStart;
                                    setPlayTimeSec(step.timeStart);
                                    onSelectStep(step.index);
                                    return;
                                  }
                                  if (isPlayerOpen) {
                                    const postT = postStepPlaybackTime(step);
                                    playTimeRef.current = postT;
                                    setPlayTimeSec(postT);
                                    onSelectStep(step.index);
                                    return;
                                  }
                                  onSelectStep(isSelected ? null : step.index);
                                }}
                                onKeyDown={handleOrbKeyDown}
                                aria-label={`第 ${step.index + 1} 步 ${step.operatorName} ${step.actionLabel}`}
                                title={`#${step.index + 1} (${step.timeStart.toFixed(1)}s) ${step.operatorName} ${step.actionLabel}${
                                  step.warning ? ` | ${step.warning}` : ""
                                }`}
                                className="flex w-full cursor-pointer select-none flex-col items-center text-center focus:outline-none"
                              >
                                <span
                                  draggable
                                  onDragStart={(e) =>
                                    startEfkitDrag(
                                      e,
                                      {
                                        channel: "combat-step",
                                        mode: "move",
                                        fromIndex: step.index,
                                        visualKind: step.kind,
                                      },
                                      { kind: "orb", actionKind: step.kind }
                                    )
                                  }
                                  onDragEnd={() => {
                                    clearEfkitDrag();
                                    setDropTarget(null);
                                  }}
                                  style={resolveOrbBackgroundStyle(
                                    step.kind,
                                    step.operatorName
                                  )}
                                  className={`relative flex h-10.5 w-10.5 cursor-grab items-center justify-center rounded-full border-2 transition-transform motion-reduce:transition-none active:cursor-grabbing ${meta.sphereCls} ${
                                    isPlayActive
                                      ? "scale-108 !border-white ring-2 ring-[var(--accent-bright)] motion-reduce:scale-100"
                                      : isSelected
                                        ? "scale-105"
                                        : "group-hover/orb:scale-103"
                                  }`}
                                >
                                  {step.kind === "combo_skill" ? (
                                    <>
                                      {/* Official Rotation Demo Style for Combo Skill: Large Circular Operator Portrait + Top Chain-Link Diamond + Corner Dark Combo Icon */}
                                      <span className="pointer-events-none relative h-full w-full overflow-hidden rounded-full">
                                        <img
                                          src={resolveOrbOperatorPortrait(
                                            step.operatorName
                                          )}
                                          alt=""
                                          loading="lazy"
                                          draggable={false}
                                          data-combo-main-portrait="true"
                                          className="h-full w-full select-none object-cover"
                                        />
                                        <span
                                          aria-hidden="true"
                                          style={{
                                            background: `linear-gradient(180deg, transparent 52%, ${
                                              ORB_ELEM_GLOW_HEX[
                                                COMBAT_CATALOG.operators[
                                                  step.operatorName
                                                ]?.element ?? "Physical"
                                              ]
                                            }66 100%)`,
                                          }}
                                          className="absolute inset-0"
                                        />
                                      </span>

                                      {/* Top 12 o'clock Tactical Chain-Link Diamond Mark */}
                                      <span
                                        aria-hidden="true"
                                        className="pointer-events-none absolute -top-1.5 left-1/2 inline-flex h-3 w-3 -translate-x-1/2 rotate-45 items-center justify-center rounded-[2px] border border-white/75 bg-[#172126] shadow-2xs"
                                      >
                                        <span className="h-1 w-1 rounded-[1px] bg-[#4ade80]" />
                                      </span>
                                    </>
                                  ) : step.kind === "field_pickup" ? (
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
                                      className="h-7 w-7 select-none object-contain drop-shadow-[0_1px_2px_rgba(0,0,0,0.6)]"
                                    />
                                  )}

                                  {/* Top-Left Step Order Badge */}
                                  <span
                                    className={`pointer-events-none absolute -top-1 -left-1 inline-flex h-4 min-w-4 items-center justify-center rounded-full border px-0.5 font-display-num text-[9px] font-bold tabular-nums shadow-2xs ${
                                      isPlayActive
                                        ? "border-[var(--ink)] bg-[var(--accent-bright)] text-[var(--accent-ink)]"
                                        : isSelected
                                          ? "border-[var(--ink)] bg-[var(--ink)] text-[var(--surface)]"
                                          : "border-[var(--border)] bg-[var(--surface)] text-[var(--ink-secondary)]"
                                    }`}
                                  >
                                    {step.index + 1}
                                  </span>

                                  {(sev === "error" || sev === "warn") && (
                                    <span
                                      className={`pointer-events-none absolute -top-1.5 -right-1.5 inline-flex h-4.5 w-4.5 items-center justify-center rounded-full text-[10px] font-extrabold text-white ring-2 ring-[var(--surface)] shadow-xs group-hover/orb:hidden ${
                                        sev === "error"
                                          ? "bg-[var(--danger)]"
                                          : "bg-[var(--warn)]"
                                      }`}
                                    >
                                      !
                                    </span>
                                  )}

                                  {/* Bottom-Right Corner Badge: Dark Official Combo Skill Icon on `combo_skill`, Operator Portrait on all other orbs */}
                                  {step.kind === "combo_skill" ? (
                                    <span className="pointer-events-none absolute -right-1.5 -bottom-1 inline-flex h-5.5 w-5.5 items-center justify-center rounded-full border border-white/80 bg-[#171b22] shadow-sm">
                                      <img
                                        src={iconSrc}
                                        alt=""
                                        loading="lazy"
                                        draggable={false}
                                        className="h-3.5 w-3.5 select-none object-contain"
                                      />
                                    </span>
                                  ) : (
                                    <span className="pointer-events-none absolute -right-1.5 -bottom-1 inline-flex h-5 w-5 items-center justify-center overflow-hidden rounded-full bg-[var(--surface)] ring-1.5 ring-white/85 shadow-xs">
                                      <OperatorAvatar
                                        name={step.operatorName}
                                        size="sm"
                                        className="!h-5 !w-5 !rounded-full"
                                      />
                                    </span>
                                  )}
                                </span>

                                <span
                                  className={`mt-1.5 select-none text-[11px] leading-tight font-bold ${
                                    sev === "error"
                                      ? "text-[var(--danger)]"
                                      : sev === "warn"
                                        ? "text-[var(--warn)]"
                                        : isPlayActive || isSelected
                                          ? "text-[var(--ink)]"
                                          : meta.kindTextCls
                                  }`}
                                >
                                  {isPlayActive &&
                                  step.kind === "attack_chain" &&
                                  playbackFrame.activeBeat
                                    ? playbackFrame.activeBeat.isHeavyFinal
                                      ? "重击!"
                                      : playbackFrame.activeBeat.motion ===
                                          "heavy_windup"
                                        ? "蓄势"
                                        : playbackFrame.activeBeat.label
                                    : isPlayActive &&
                                        step.kind === "plunging_attack" &&
                                        playbackFrame.activeBeat
                                      ? playbackFrame.activeBeat.motion ===
                                        "jump_rise"
                                        ? "起跳"
                                        : "下落!"
                                      : isPlayActive &&
                                          step.kind === "combo_skill"
                                        ? "[E]连携"
                                        : isPlayActive &&
                                            step.kind === "battle_skill" &&
                                            playbackFrame.operation
                                          ? `[${playbackFrame.operation.slotNumber}]战技`
                                          : step.kind === "stance_cancel" &&
                                              step.operatorName === "祀"
                                            ? "收笔"
                                            : meta.shortKind}
                                </span>

                                {/* Sub-note with Official Endfield Status / Infliction Mini-Icon when applicable */}
                                {(() => {
                                  const statusMiniIcon =
                                    sev === "error" || sev === "warn"
                                      ? null
                                      : resolveOfficialSubNoteIcon(subNote);
                                  return (
                                    <span
                                      className={`mt-0.5 -mx-0.5 inline-flex h-3.5 w-[calc(100%+4px)] select-none items-center justify-center gap-0.5 overflow-hidden text-[10px] leading-tight tabular-nums ${
                                        sev === "error"
                                          ? "font-semibold text-[var(--danger)]"
                                          : sev === "warn"
                                            ? "font-semibold text-[var(--warn)]"
                                            : "text-[var(--ink-muted)]"
                                      }`}
                                    >
                                      {statusMiniIcon && (
                                        <img
                                          src={statusMiniIcon}
                                          alt=""
                                          loading="lazy"
                                          draggable={false}
                                          className="h-3 w-3 shrink-0 object-contain"
                                        />
                                      )}
                                      <span className="truncate">
                                        {sev === "error"
                                          ? "无法触发"
                                          : sev === "warn"
                                            ? "有亏损"
                                            : subNote}
                                      </span>
                                    </span>
                                  );
                                })()}
                                {isPlayActive &&
                                step.kind === "attack_chain" &&
                                playbackFrame.operation &&
                                playbackFrame.operation.beats.length > 1 ? (
                                  <span
                                    aria-hidden="true"
                                    className="pointer-events-none absolute inset-x-1 bottom-0.5 flex h-1 gap-0.5"
                                  >
                                    {playbackFrame.operation.beats
                                      .filter((b) => b.motion !== "heavy_windup")
                                      .map((b) => {
                                        const hit =
                                          playbackFrame.stepProgress >=
                                          b.startFrac;
                                        return (
                                          <span
                                            key={`orb-beat-${b.index}`}
                                            className={`h-full flex-1 rounded-full ${
                                              b.isHeavyFinal
                                                ? hit
                                                  ? "bg-[var(--accent-bright)]"
                                                  : "bg-[var(--border)]"
                                                : hit
                                                  ? "bg-[var(--ink)]"
                                                  : "bg-[var(--border)]"
                                            }`}
                                          />
                                        );
                                      })}
                                  </span>
                                ) : isPlayActive ? (
                                  <span
                                    aria-hidden="true"
                                    className="pointer-events-none absolute inset-x-1 bottom-0.5 h-1 overflow-hidden rounded-full bg-[var(--border)]"
                                  >
                                    <span
                                      style={{
                                        width: `${playbackFrame.stepProgress * 100}%`,
                                      }}
                                      className="block h-full bg-[var(--accent-bright)]"
                                    />
                                  </span>
                                ) : null}
                              </button>

                              <button
                                type="button"
                                onClick={(e) => {
                                  e.stopPropagation();
                                  onDeleteStep(step.index);
                                }}
                                aria-label={`删除第 ${step.index + 1} 步 ${step.operatorName}`}
                                className="absolute -top-1 right-0.5 z-10 hidden h-4 w-4 items-center justify-center rounded-full bg-[var(--ink)] text-[var(--surface)] shadow-xs group-hover/orb:inline-flex hover:bg-[var(--danger)]"
                              >
                                <X className="h-2.5 w-2.5" />
                              </button>
                            </div>
                          )}

                          {/* Interactive Inter-Orb Insertion Gap (`+` on hover, Gold Cursor when active) */}
                          <button
                            type="button"
                            tabIndex={-1}
                            title={`在 #${step.index + 1} 后插入`}
                            onClick={(e) => {
                              e.stopPropagation();
                              openInlineInserter({
                                roundKey: group.roundKey,
                                roundLabel: group.roundLabel,
                                axis: group.axis,
                                afterIndex: step.index,
                              });
                            }}
                            className="group/gap relative z-10 -mx-0.5 flex w-2.5 shrink-0 cursor-pointer items-center justify-center focus:outline-none"
                          >
                            {showDropAfter ? (
                              <span className="h-14 w-1.5 rounded-full bg-[var(--accent-bright)] shadow-xs" />
                            ) : showCursorAfter ? (
                              <span className="h-14 w-1.5 rounded-full bg-[var(--accent-bright)] ring-1 ring-[var(--ink)]/40" />
                            ) : (
                              <span className="hidden h-4 w-4 items-center justify-center rounded-full border border-[var(--border-strong)] bg-[var(--surface)] text-[10px] font-bold text-[var(--ink)] shadow-2xs group-hover/gap:inline-flex">
                                +
                              </span>
                            )}
                          </button>
                        </div>
                      );
                    })}

                    {/* End-of-Round `+` Button -> Opens In-Place Insert Tray Immediately */}
                    <div
                      onDragOver={(e) => {
                        if (!isStepDrag(e)) return;
                        e.preventDefault();
                        e.stopPropagation();
                        setDropTarget({
                          roundKey: group.roundKey,
                          roundLabel: group.roundLabel,
                          axis: group.axis,
                          anchorIndex: lastStepInGroup?.index ?? -1,
                          position: "after",
                        });
                      }}
                      onDrop={(e) =>
                        commitDrop(e, {
                          roundKey: group.roundKey,
                          roundLabel: group.roundLabel,
                          axis: group.axis,
                          anchorIndex: lastStepInGroup?.index ?? -1,
                          position: "after",
                        })
                      }
                      className="flex items-center gap-1 pl-0.5"
                    >
                      {isDropAtRoundEnd && group.steps.length === 0 && (
                        <span
                          aria-hidden="true"
                          className="my-1 h-12 w-1.5 shrink-0 rounded-full bg-[var(--accent-bright)] shadow-xs"
                        />
                      )}
                      <button
                        type="button"
                        aria-label={`在${group.roundLabel}末尾插入动作`}
                        onClick={() => {
                          if (
                            showInlineInsertHere &&
                            isRoundCursorEnd
                          ) {
                            setInlineInsertRoundKey(null);
                          } else {
                            openInlineInserter({
                              roundKey: group.roundKey,
                              roundLabel: group.roundLabel,
                              axis: group.axis,
                              afterIndex: lastStepInGroup?.index ?? -1,
                            });
                          }
                        }}
                        className={`my-auto flex h-10 min-w-10 items-center justify-center gap-1 rounded-full border border-dashed px-2.5 text-[11px] font-semibold transition-colors ${
                          (showInlineInsertHere && isRoundCursorEnd) ||
                          isDropAtRoundEnd
                            ? "border-[var(--accent)] bg-[var(--accent-bg)] text-[var(--ink)] shadow-[0_0_0_1px_var(--accent)]"
                            : "border-[var(--border-strong)] bg-[var(--surface)]/80 text-[var(--ink-muted)] hover:border-[var(--ink)] hover:text-[var(--ink)]"
                        }`}
                      >
                        <Plus className="h-3.5 w-3.5" />
                        {group.steps.length === 0 && <span>添加动作</span>}
                      </button>
                    </div>
                  </div>
                </div>
              </div>

              {/* In-Place Insert Tray Directly Inside This Round */}
              {showInlineInsertHere && (
                <div className="border-t border-[var(--accent)]/45 bg-[var(--accent-bg)]/35 px-3 py-2">
                  <div className="mb-1.5 flex items-center justify-between gap-2 text-xs">
                    <span className="font-bold text-[var(--ink)]">
                      点选动作直接插入至 {insertionTargetText}
                    </span>
                    <button
                      type="button"
                      onClick={() => setInlineInsertRoundKey(null)}
                      className="inline-flex h-6 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface)] px-2 text-[11px] font-medium text-[var(--ink-secondary)] hover:text-[var(--ink)]"
                    >
                      <X className="h-3 w-3" />
                      <span>完成插入</span>
                    </button>
                  </div>
                  <SkillPaletteRows
                    squadNames={squadNames}
                    mainControlOp={mainControlOp}
                    hasTangInSquad={hasTangInSquad}
                    hasJsspsiInSquad={hasJsspsiInSquad}
                    allowDrag={false}
                    showAddChargeRound={false}
                    onInsertSkill={onQuickInsertSkill}
                    onInsertInkWait={onQuickInsertInkWait}
                  />
                </div>
              )}

            </div>
          );
        })}
      </div>

      {/* Docked Post-Operation State Inspector & Step Editor (Zero Vertical Jump Across Rounds!) */}
      {selectedSimStep && selectedSpec && selectedStepIndex != null && (
        <CombatStepInspector
          squad={squad}
          mainControlOp={mainControlOp}
          startMode={startMode}
          enemyId={enemyId}
          enemyName={enemyName}
          enemyLevel={enemyLevel}
          simResult={simResult}
          step={selectedSimStep}
          spec={selectedSpec}
          issues={selectedIssues}
          validKindsForSelectedOp={validKindsForSelectedOp}
          availableRoundButtons={availableRoundButtons}
          isPlayerOpen={isPlayerOpen}
          isPlayerSyncedPostStep={
            isPlayerOpen &&
            !isPlaying &&
            playbackFrame.activeStep?.index === selectedStepIndex
          }
          onSelectStep={handleSelectAndSyncStep}
          onSyncStagePostStep={handleSyncStagePostStep}
          onPlayFromStep={handlePlayFromStep}
          onInsertBefore={() =>
            openInlineInserter({
              roundKey: selectedSimStep.roundKey,
              roundLabel: selectedSimStep.roundLabel,
              axis: selectedSimStep.axis,
              afterIndex: -1,
              beforeIndex: selectedStepIndex,
            })
          }
          onInsertAfter={() =>
            openInlineInserter({
              roundKey: selectedSimStep.roundKey,
              roundLabel: selectedSimStep.roundLabel,
              axis: selectedSimStep.axis,
              afterIndex: selectedStepIndex,
            })
          }
          onMoveStep={(delta) => onMoveStep(selectedStepIndex, delta)}
          onDuplicateStep={() => onDuplicateStep(selectedStepIndex)}
          onDeleteStep={() => onDeleteStep(selectedStepIndex)}
          onSplitNewRoundFromStep={(toBurst) =>
            onSplitNewRoundFromStep(selectedStepIndex, toBurst)
          }
          onMutateStep={(patch) => onMutateStep(selectedStepIndex, patch)}
          onChangeOperator={(nm) => {
            const nextKind = normalizeKindForOperator(
              selectedSpec.kind,
              nm,
              mainControlOp,
              hasTangInSquad
            );
            onMutateStep(selectedStepIndex, {
              operatorName: nm,
              kind: nextKind,
            });
          }}
        />
      )}
    </section>
  );
}
