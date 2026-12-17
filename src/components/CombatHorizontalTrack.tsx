import { useMemo, useState } from "react";
import {
  AlertCircle,
  AlertTriangle,
  ArrowLeft,
  ArrowRight,
  Check,
  ClipboardPaste,
  Clock,
  Copy,
  CopyPlus,
  Eraser,
  Flame,
  Minus,
  Package,
  Plus,
  RotateCcw,
  Scissors,
  Trash2,
  X,
  Zap,
} from "lucide-react";
import {
  formatRotationBlueprint,
  resolveStepSkillIcon,
  type OperatorCombatLoadout,
  type RotationAuditReport,
  type RotationAxis,
  type RotationPhase,
  type RotationStepSpec,
  type SimulatedTimelineStep,
  type SingleModeSimulationResult,
  type StartMode,
  type TimelineActionKind,
} from "../lib/combat";
import {
  clearActiveCombatDrag,
  readActiveCombatDrag,
  setActiveCombatDrag,
  type CombatDragPayload,
} from "./combat-dnd";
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
            className="inline-flex items-center gap-1"
          >
            <span className="inline-flex items-center gap-1 pr-0.5 text-xs font-bold text-[var(--ink)]">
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
                          setActiveCombatDrag(
                            e,
                            {
                              type: "new",
                              operatorName: opName,
                              kind: act.kind,
                            },
                            act.kind
                          )
                      : undefined
                  }
                  onDragEnd={allowDrag ? clearActiveCombatDrag : undefined}
                  onClick={() => onInsertSkill(opName, act.kind)}
                  title={`${opName} ${act.label}`}
                  aria-label={`插入 ${opName} ${act.label}`}
                  className={`inline-flex h-7 select-none items-center gap-1 rounded-full border px-2 text-[11px] font-bold transition-transform hover:brightness-110 active:scale-95 ${
                    allowDrag
                      ? "cursor-grab active:cursor-grabbing"
                      : "cursor-pointer"
                  } ${meta.sphereCls}`}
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
                    setActiveCombatDrag(
                      e,
                      {
                        type: "new",
                        operatorName: "祀",
                        kind: "wait_sp",
                        waitSeconds: 0,
                      },
                      "wait_sp"
                    )
                : undefined
            }
            onDragEnd={allowDrag ? clearActiveCombatDrag : undefined}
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
                  setActiveCombatDrag(
                    e,
                    {
                      type: "new",
                      operatorName: mainControlOp,
                      kind: "wait_sp",
                      waitSeconds: 1.5,
                    },
                    "wait_sp"
                  )
              : undefined
          }
          onDragEnd={allowDrag ? clearActiveCombatDrag : undefined}
          onClick={() => onInsertSkill(mainControlOp, "wait_sp", 1.5)}
          className={`inline-flex h-7 select-none items-center gap-1 rounded-full border border-dashed border-[var(--border-strong)] bg-[var(--surface)] px-2 text-[11px] font-medium text-[var(--ink-secondary)] hover:text-[var(--ink)] ${
            allowDrag ? "cursor-grab active:cursor-grabbing" : "cursor-pointer"
          }`}
        >
          <Clock className="h-3 w-3" />
          <span>+走位</span>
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
  onClearScratch: () => void;
  onDropOnTrack: (payload: CombatDragPayload, target: TrackDropTarget) => void;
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
      { kind: "wait_sp" as const, label: "走位" },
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

  const commitDrop = (e: React.DragEvent, target: TrackDropTarget) => {
    e.preventDefault();
    e.stopPropagation();
    const payload = readActiveCombatDrag(e);
    setDropTarget(null);
    clearActiveCombatDrag();
    if (!payload) return;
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
                : "bg-[var(--accent-bg)] text-[var(--ink)]"
            }`}
          >
            {isCustom ? "自定义" : "推荐轴"}
          </span>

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

      {/* Top Draggable & Clickable Skill Dock */}
      <div className="mt-2.5 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/65 px-2.5 py-1.5">
        <SkillPaletteRows
          squadNames={squadNames}
          mainControlOp={mainControlOp}
          hasTangInSquad={hasTangInSquad}
          hasJsspsiInSquad={hasJsspsiInSquad}
          allowDrag
          showAddChargeRound={startMode === "cold"}
          onInsertSkill={onQuickInsertSkill}
          onInsertInkWait={onQuickInsertInkWait}
          onAddChargeRound={onAddChargeRound}
        />
      </div>

      {/* Multi-Round Orb Tracks with In-Place Insert & In-Place Step Editing */}
      <div
        className="mt-2.5 space-y-2"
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
          const showSelectedEditorHere =
            selectedSimStep != null &&
            selectedSpec != null &&
            selectedStepIndex != null &&
            selectedSimStep.roundKey === group.roundKey;

          return (
            <div
              key={`${group.roundKey}-${gIdx}`}
              data-rotation-round-row={group.roundKey}
              className={`rounded border transition-colors ${
                isBurst
                  ? "border-[var(--accent)] bg-[var(--accent-bg)]/25"
                  : "border-[var(--border)] bg-[var(--surface-subtle)]/40"
              }`}
            >
              <div
                onDragOver={(e) => {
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
                  className={`flex shrink-0 cursor-pointer items-center justify-between gap-2 border-b px-3 py-2 sm:w-40 sm:flex-col sm:items-start sm:justify-center sm:gap-1 sm:border-r sm:border-b-0 ${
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
                  className="min-w-0 flex-1 overflow-x-auto px-2 py-2"
                  onDragOver={(e) => {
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
                  <div className="inline-flex min-w-max items-stretch">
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
                        className="group/gap flex w-3.5 shrink-0 cursor-pointer items-center justify-center focus:outline-none"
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
                      const sev = audit.stepSeverityByIndex[step.index];
                      const isInkSettlementWait =
                        step.kind === "wait_sp" && step.orbHint === "笔意结算";
                      const subNote =
                        step.orbHint ?? `${step.timeStart.toFixed(1)}s`;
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

                      const tileFrameCls = isSelected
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
                        e.preventDefault();
                        e.stopPropagation();
                        const rect = e.currentTarget.getBoundingClientRect();
                        const pos: "before" | "after" =
                          e.clientX < rect.left + rect.width / 2
                            ? "before"
                            : "after";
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
                          onSelectStep(step.index - 1);
                        } else if (
                          e.key === "ArrowRight" &&
                          step.index < simResult.steps.length - 1
                        ) {
                          e.preventDefault();
                          onSelectStep(step.index + 1);
                        }
                      };

                      return (
                        <div
                          key={`orb-${step.index}`}
                          className="flex items-stretch"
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
                                isSelected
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
                                  setActiveCombatDrag(
                                    e,
                                    {
                                      type: "move",
                                      fromIndex: step.index,
                                    },
                                    "wait_sp"
                                  )
                                }
                                onDragEnd={() => {
                                  clearActiveCombatDrag();
                                  setDropTarget(null);
                                }}
                                onClick={() => {
                                  setInlineInsertRoundKey(null);
                                  onSelectStep(isSelected ? null : step.index);
                                }}
                                onKeyDown={handleOrbKeyDown}
                                aria-label={`第 ${step.index + 1} 步 ${step.actionLabel}`}
                                title={`#${step.index + 1} (${step.timeStart.toFixed(1)}s–${step.timeEnd.toFixed(1)}s) ${step.actionLabel}`}
                                className={`flex cursor-grab select-none flex-col items-center rounded border px-2 py-1.5 text-center transition-colors focus:outline-none active:cursor-grabbing ${
                                  isInkSettlementWait
                                    ? "border-[var(--cat-op)] bg-[var(--surface)] text-[var(--ink)]"
                                    : "border-dashed border-[var(--border-strong)] bg-[var(--surface)] text-[var(--ink-secondary)]"
                                }`}
                              >
                                <span className="inline-flex items-center gap-1 text-[10px] font-bold tabular-nums">
                                  {isInkSettlementWait ? (
                                    <OperatorAvatar
                                      name="祀"
                                      size="xs"
                                      className="!h-3.5 !w-3.5 !rounded-full"
                                    />
                                  ) : (
                                    <Clock className="h-3 w-3 shrink-0 text-[var(--ink-muted)]" />
                                  )}
                                  <span>
                                    {Math.max(
                                      0.1,
                                      step.timeEnd - step.timeStart
                                    ).toFixed(1)}
                                    s
                                  </span>
                                </span>
                                <span
                                  className={`mt-0.5 text-[10px] leading-none font-bold ${
                                    isInkSettlementWait
                                      ? "text-[var(--cat-op)]"
                                      : "font-normal text-[var(--ink-muted)]"
                                  }`}
                                >
                                  {isInkSettlementWait
                                    ? `笔意结算 ${step.totalDamage > 0 ? formatWan(step.totalDamage) : ""}`
                                    : (step.orbHint ?? "走位")}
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
                              className={`group/orb relative flex w-[62px] shrink-0 select-none flex-col items-center rounded-md border px-1 py-1.5 transition-colors ${tileFrameCls}`}
                            >
                              <button
                                type="button"
                                onClick={() => {
                                  setInlineInsertRoundKey(null);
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
                                    setActiveCombatDrag(
                                      e,
                                      {
                                        type: "move",
                                        fromIndex: step.index,
                                      },
                                      step.kind
                                    )
                                  }
                                  onDragEnd={() => {
                                    clearActiveCombatDrag();
                                    setDropTarget(null);
                                  }}
                                  className={`relative flex h-11 w-11 cursor-grab items-center justify-center rounded-full border-2 transition-transform active:cursor-grabbing ${meta.sphereCls} ${
                                    isSelected
                                      ? "scale-105"
                                      : "group-hover/orb:scale-103"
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

                                  <span
                                    className={`pointer-events-none absolute -top-1 -left-1 inline-flex h-4 min-w-4 items-center justify-center rounded-full border px-0.5 font-display-num text-[9px] font-bold tabular-nums ${
                                      isSelected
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

                                  <span className="pointer-events-none absolute -right-1.5 -bottom-1 inline-flex h-5 w-5 items-center justify-center overflow-hidden rounded-full bg-[var(--surface)] ring-2 ring-[var(--surface)] shadow-xs">
                                    <OperatorAvatar
                                      name={step.operatorName}
                                      size="sm"
                                      className="!h-5 !w-5 !rounded-full"
                                    />
                                  </span>
                                </span>

                                <span
                                  className={`mt-1.5 select-none text-[11px] leading-tight font-bold ${
                                    sev === "error"
                                      ? "text-[var(--danger)]"
                                      : sev === "warn"
                                        ? "text-[var(--warn)]"
                                        : isSelected
                                          ? "text-[var(--ink)]"
                                          : meta.kindTextCls
                                  }`}
                                >
                                  {step.kind === "stance_cancel" &&
                                  step.operatorName === "祀"
                                    ? "收笔"
                                    : meta.shortKind}
                                </span>
                                <span
                                  className={`mt-0.5 h-3.5 w-full select-none truncate text-[10px] leading-tight tabular-nums ${
                                    sev === "error"
                                      ? "font-semibold text-[var(--danger)]"
                                      : sev === "warn"
                                        ? "font-semibold text-[var(--warn)]"
                                        : "text-[var(--ink-muted)]"
                                  }`}
                                >
                                  {sev === "error"
                                    ? "无法触发"
                                    : sev === "warn"
                                      ? "有亏损"
                                      : subNote}
                                </span>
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
                            className="group/gap flex w-4 shrink-0 cursor-pointer items-center justify-center focus:outline-none"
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

              {/* In-Place Single-Step Editor Directly Below This Round */}
              {showSelectedEditorHere &&
                selectedSimStep &&
                selectedSpec &&
                selectedStepIndex != null && (
                  <div className="border-t border-[var(--ink)]/25 bg-[var(--surface)] p-2.5 text-xs">
                    <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-2">
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="rounded bg-[var(--ink)] px-1.5 py-0.5 font-display-num text-[11px] font-bold text-[var(--surface)]">
                          #{selectedSimStep.index + 1}
                        </span>
                        <span className="font-display-num font-semibold tabular-nums text-[var(--ink-secondary)]">
                          {selectedSimStep.timeStart.toFixed(1)}s–
                          {selectedSimStep.timeEnd.toFixed(1)}s
                        </span>
                        <span className="font-bold text-[var(--ink)]">
                          {selectedSimStep.operatorName}{" "}
                          {selectedSimStep.actionLabel}
                        </span>
                        {selectedSimStep.totalDamage > 0 && (
                          <span className="rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-1.5 py-0.5 font-display-num font-bold tabular-nums text-[var(--ink)]">
                            {formatWan(selectedSimStep.totalDamage)}
                          </span>
                        )}
                        <span className="text-[11px] tabular-nums text-[var(--ink-muted)]">
                          技力 {selectedSimStep.spBefore} →{" "}
                          {selectedSimStep.spAfter}
                        </span>
                      </div>

                      <div className="flex flex-wrap items-center gap-1">
                        <button
                          type="button"
                          onClick={() =>
                            openInlineInserter({
                              roundKey: group.roundKey,
                              roundLabel: group.roundLabel,
                              axis: group.axis,
                              afterIndex: -1,
                              beforeIndex: selectedStepIndex,
                            })
                          }
                          className="inline-flex h-6 items-center gap-0.5 rounded border border-[var(--accent)]/65 bg-[var(--accent-bg)] px-2 text-[11px] font-semibold text-[var(--ink)] hover:border-[var(--accent)]"
                        >
                          <Plus className="h-3 w-3" />
                          <span>前插</span>
                        </button>
                        <button
                          type="button"
                          onClick={() =>
                            openInlineInserter({
                              roundKey: group.roundKey,
                              roundLabel: group.roundLabel,
                              axis: group.axis,
                              afterIndex: selectedStepIndex,
                            })
                          }
                          className="inline-flex h-6 items-center gap-0.5 rounded border border-[var(--accent)]/65 bg-[var(--accent-bg)] px-2 text-[11px] font-semibold text-[var(--ink)] hover:border-[var(--accent)]"
                        >
                          <Plus className="h-3 w-3" />
                          <span>后插</span>
                        </button>
                        <button
                          type="button"
                          disabled={selectedStepIndex === 0}
                          onClick={() => onMoveStep(selectedStepIndex, -1)}
                          className="inline-flex h-6 items-center gap-0.5 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-1.5 text-[11px] font-medium text-[var(--ink-secondary)] hover:text-[var(--ink)] disabled:opacity-35"
                        >
                          <ArrowLeft className="h-3 w-3" />
                          <span>左移</span>
                        </button>
                        <button
                          type="button"
                          disabled={
                            selectedStepIndex >= simResult.steps.length - 1
                          }
                          onClick={() => onMoveStep(selectedStepIndex, 1)}
                          className="inline-flex h-6 items-center gap-0.5 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-1.5 text-[11px] font-medium text-[var(--ink-secondary)] hover:text-[var(--ink)] disabled:opacity-35"
                        >
                          <span>右移</span>
                          <ArrowRight className="h-3 w-3" />
                        </button>
                        <button
                          type="button"
                          onClick={() => onDuplicateStep(selectedStepIndex)}
                          className="inline-flex h-6 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-[11px] font-medium text-[var(--ink-secondary)] hover:text-[var(--ink)]"
                        >
                          <CopyPlus className="h-3 w-3" />
                          <span>复制</span>
                        </button>
                        {selectedSimStep.axis === "charge" && (
                          <>
                            <button
                              type="button"
                              onClick={() =>
                                onSplitNewRoundFromStep(
                                  selectedStepIndex,
                                  false
                                )
                              }
                              className="inline-flex h-6 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-[11px] font-medium text-[var(--ink-secondary)] hover:text-[var(--ink)]"
                            >
                              <Scissors className="h-3 w-3" />
                              <span>拆新轮</span>
                            </button>
                            <button
                              type="button"
                              onClick={() =>
                                onSplitNewRoundFromStep(selectedStepIndex, true)
                              }
                              className="inline-flex h-6 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-[11px] font-medium text-[var(--ink-secondary)] hover:text-[var(--ink)]"
                            >
                              <Flame className="h-3 w-3 text-[var(--accent)]" />
                              <span>划入爆发</span>
                            </button>
                          </>
                        )}
                        <button
                          type="button"
                          onClick={() => onDeleteStep(selectedStepIndex)}
                          className="inline-flex h-6 items-center gap-1 rounded border border-[var(--danger)]/40 bg-[var(--danger-bg)] px-2 text-[11px] font-semibold text-[var(--danger)] hover:brightness-95"
                        >
                          <Trash2 className="h-3 w-3" />
                          <span>删除</span>
                        </button>
                        <button
                          type="button"
                          onClick={() => onSelectStep(null)}
                          aria-label="关闭单步修改"
                          className="inline-flex h-6 w-6 items-center justify-center rounded border border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink-muted)] hover:text-[var(--ink)]"
                        >
                          <X className="h-3 w-3" />
                        </button>
                      </div>
                    </div>

                    {selectedIssues.length > 0 && (
                      <div className="mt-2 space-y-1">
                        {selectedIssues.map((iss) => (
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

                    <div className="mt-2 flex flex-wrap items-center gap-x-4 gap-y-1.5">
                      {selectedSpec.kind !== "wait_sp" && (
                        <div className="flex flex-wrap items-center gap-1">
                          <span className="text-[11px] font-semibold text-[var(--ink-muted)]">
                            换干员
                          </span>
                          {squadNames.map((nm) => {
                            const active = selectedSpec.operatorName === nm;
                            return (
                              <button
                                key={nm}
                                type="button"
                                onClick={() => {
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
                          const active = selectedSpec.kind === item.kind;
                          return (
                            <button
                              key={item.kind}
                              type="button"
                              onClick={() =>
                                onMutateStep(selectedStepIndex, {
                                  kind: item.kind,
                                  ...(item.kind === "wait_sp"
                                    ? {
                                        waitSeconds:
                                          selectedSpec.waitSeconds ?? 1.5,
                                      }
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

                      {selectedSpec.kind === "wait_sp" && (
                        <div className="flex flex-wrap items-center gap-1">
                          <span className="text-[11px] font-semibold text-[var(--ink-muted)]">
                            时长
                          </span>
                          <button
                            type="button"
                            onClick={() =>
                              onMutateStep(selectedStepIndex, {
                                waitSeconds: Math.max(
                                  0.5,
                                  Math.round(
                                    ((selectedSpec.waitSeconds ?? 1.5) - 0.5) *
                                      10
                                  ) / 10
                                ),
                              })
                            }
                            className="inline-flex h-6 w-6 items-center justify-center rounded border border-[var(--border)] bg-[var(--surface-subtle)]"
                          >
                            <Minus className="h-3 w-3" />
                          </button>
                          <span className="w-10 text-center font-display-num font-bold tabular-nums">
                            {(selectedSpec.waitSeconds ?? 1.5).toFixed(1)}s
                          </span>
                          <button
                            type="button"
                            onClick={() =>
                              onMutateStep(selectedStepIndex, {
                                waitSeconds: Math.min(
                                  12,
                                  Math.round(
                                    ((selectedSpec.waitSeconds ?? 1.5) + 0.5) *
                                      10
                                  ) / 10
                                ),
                              })
                            }
                            className="inline-flex h-6 w-6 items-center justify-center rounded border border-[var(--border)] bg-[var(--surface-subtle)]"
                          >
                            <Plus className="h-3 w-3" />
                          </button>
                          {selectedStepIndex > 0 &&
                            simResult.steps[selectedStepIndex - 1]
                              ?.inkRemainingSec != null && (
                              <button
                                type="button"
                                onClick={() =>
                                  onMutateStep(selectedStepIndex, {
                                    waitSeconds:
                                      simResult.steps[selectedStepIndex - 1]
                                        .inkRemainingSec,
                                  })
                                }
                                className="inline-flex h-6 items-center rounded border border-[var(--accent)]/60 bg-[var(--accent-bg)] px-2 text-[11px] font-semibold text-[var(--ink)] hover:border-[var(--accent)]"
                              >
                                对齐笔意到期 (
                                {simResult.steps[
                                  selectedStepIndex - 1
                                ].inkRemainingSec!.toFixed(1)}
                                s)
                              </button>
                            )}
                        </div>
                      )}

                      <div className="flex flex-wrap items-center gap-1">
                        <span className="text-[11px] font-semibold text-[var(--ink-muted)]">
                          归属轮次
                        </span>
                        {availableRoundButtons.map((rb) => {
                          const active =
                            selectedSimStep.roundKey === rb.roundKey;
                          return (
                            <button
                              key={rb.roundKey}
                              type="button"
                              onClick={() =>
                                onMutateStep(selectedStepIndex, {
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
                )}
            </div>
          );
        })}
      </div>
    </section>
  );
}
