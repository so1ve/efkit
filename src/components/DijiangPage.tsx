import { useEffect, useMemo, useState } from "react";
import {
  Activity,
  ArrowDown,
  ArrowUp,
  CheckCircle2,
  ChevronDown,
  ChevronUp,
  Compass,
  Download,
  Lock,
  PieChart,
  Play,
  SlidersHorizontal,
  Sparkles,
  Table2,
  Upload,
  Users,
  X,
} from "lucide-react";
import {
  CATALOG,
  CATEGORY_LABELS,
  resolveOperatorForSolver,
} from "../lib/game-data";
import type { MutationMeta } from "../lib/history";
import { OPERATOR_ID, resolveOperatorId } from "../lib/operators.gen";
import type {
  Category,
  ClueSnipeMode,
  GrowAllocation,
  ManualRoomAssignment,
  MfgKind,
  OperatorInput,
  RoomLock,
  RosterEntry,
  SolveOutput,
  WorkspaceConfig,
} from "../lib/types";
import { ClueDistributionPanel } from "./ClueDistributionPanel";
import { HelpTip } from "./HelpPopover";
import { MoodTimelineView } from "./MoodTimelineView";
import { OperatorAvatar } from "./OperatorAvatar";
import { SegmentedControl, SlashDivider, SwitchToggle } from "./OperatorControls";
import { QuickTweakBar } from "./QuickTweakBar";
import { RosterDrawer } from "./RosterDrawer";
import { ScheduleBoard } from "./ScheduleBoard";

export type DijiangTab = "schedule" | "mood" | "clues";

const CAT_COLOR_VAR: Record<Category, string> = {
  clue: "var(--cat-clue)",
  op_exp: "var(--cat-op)",
  wp_exp: "var(--cat-wp)",
  grow: "var(--cat-grow)",
};

const CATALOG_RARITY = new Map(CATALOG.map((op) => [op.name, op.rarity]));

const MFG_RECIPE_OPTIONS: readonly { value: MfgKind; label: string }[] = [
  { value: "op_exp", label: "干员经验" },
  { value: "wp_exp", label: "武器经验" },
];

const OBJECTIVE_OPTIONS = [
  { value: "lexicographic", label: "按优先级排序" },
  { value: "weighted", label: "自定义权重" },
] as const;

const CLUE_PRESET_OPTIONS = [
  { value: "balanced16", label: "1–6 均衡（避 7）" },
  { value: "balanced17", label: "1–7 均衡" },
] as const;

function clampGrowPlots(
  g: WorkspaceConfig["grow"],
  maxPlots: number
): WorkspaceConfig["grow"] {
  const crystal = Math.min(g.crystal, maxPlots);
  const fungus = Math.min(g.fungus, maxPlots - crystal);
  const mineral = Math.min(g.mineral, maxPlots - crystal - fungus);
  return { crystal, fungus, mineral };
}

export function countActiveRoomLocks(locks: readonly RoomLock[]): number {
  return locks.reduce(
    (sum, l) =>
      sum + l.locked_a.length + l.locked_b.length + (l.hour != null ? 1 : 0),
    0
  );
}

function FacilityLevelGroup({
  value,
  levels,
  ariaLabel,
  formatLabel,
  onChange,
}: {
  value: number;
  levels: readonly number[];
  ariaLabel: string;
  formatLabel: (lv: number) => string;
  onChange: (lv: number) => void;
}) {
  return (
    <div
      role="group"
      aria-label={ariaLabel}
      className="inline-flex items-center rounded-sm border border-[var(--border)] bg-[var(--surface-subtle)] p-0.5"
    >
      {levels.map((lv) => (
        <button
          key={lv}
          type="button"
          onClick={() => onChange(lv)}
          className={`min-w-[32px] sm:min-w-[28px] rounded-[2px] px-1.5 py-1 sm:py-0.5 text-[11px] font-semibold tabular-nums transition-colors ${
            value === lv
              ? "bg-[var(--ink)] text-[var(--surface)]"
              : "text-[var(--ink-muted)] hover:text-[var(--ink)]"
          }`}
        >
          {formatLabel(lv)}
        </button>
      ))}
    </div>
  );
}

interface DijiangPageProps {
  config: WorkspaceConfig;
  onChangeConfig: (
    nextOrFn: WorkspaceConfig | ((prev: WorkspaceConfig) => WorkspaceConfig),
    meta?: MutationMeta
  ) => void;
  onChangeSolverOperators: (operators: RosterEntry[]) => void;
  onApplyMaxedAll: () => void;
  onOpenRosterPage: () => void;
  onStartTour: () => void;
  onTriggerImport: () => void;
  onExportArchive: () => void;
  recommendedMfg: [MfgKind, MfgKind] | null;
  recommendedGrow: GrowAllocation | null;
  onApplyRecommendedMfg: (mfg: [MfgKind, MfgKind]) => void;
  onApplyRecommendedGrow: (grow: GrowAllocation) => void;
  result: SolveOutput | null;
  baseline: SolveOutput | null;
  solving: boolean;
  keepOtherRooms: boolean;
  onRunSolve: (cfg: WorkspaceConfig) => void;
  onRunManualEvaluate: (
    cfg: WorkspaceConfig,
    assignments: ManualRoomAssignment[]
  ) => void;
  onRunQuickSnipe: (nextCfg: WorkspaceConfig, nextKeep: boolean) => void;
  activeTab: DijiangTab;
  onChangeTab: (tab: DijiangTab) => void;
  mobileConfigOpen: boolean;
  onChangeMobileConfigOpen: (open: boolean) => void;
  onInspectOperator?: (operatorIdOrName: string) => void;
}

export function DijiangPage({
  config,
  onChangeConfig,
  onChangeSolverOperators,
  onApplyMaxedAll,
  onOpenRosterPage,
  onStartTour,
  onTriggerImport,
  onExportArchive,
  recommendedMfg,
  recommendedGrow,
  onApplyRecommendedMfg,
  onApplyRecommendedGrow,
  result,
  baseline,
  solving,
  keepOtherRooms,
  onRunSolve,
  onRunManualEvaluate,
  onRunQuickSnipe,
  activeTab,
  onChangeTab,
  mobileConfigOpen,
  onChangeMobileConfigOpen,
  onInspectOperator,
}: DijiangPageProps) {
  const [selectedCurveRoom, setSelectedCurveRoom] = useState<string>("guest");
  const [rosterOpen, setRosterOpen] = useState(false);
  const [advancedStrategyOpen, setAdvancedStrategyOpen] = useState<boolean>(
    () =>
      config.objective === "weighted" || config.cluePolicy.mode !== "balanced16"
  );

  useEffect(() => {
    if (!mobileConfigOpen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onChangeMobileConfigOpen(false);
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [mobileConfigOpen, onChangeMobileConfigOpen]);

  const resolvedOperators = useMemo<OperatorInput[]>(() => {
    return config.operators
      .map(resolveOperatorForSolver)
      .filter((x): x is OperatorInput => x !== null);
  }, [config.operators]);

  const ownedNames = useMemo(
    () => config.operators.map((o) => o.name),
    [config.operators]
  );

  const previewRosterNames = useMemo(() => {
    return [...ownedNames]
      .sort((a, b) => {
        const aId = resolveOperatorId(a);
        const bId = resolveOperatorId(b);
        if (aId === OPERATOR_ID.mimino) return -1;
        if (bId === OPERATOR_ID.mimino) return 1;
        if (aId === OPERATOR_ID.kay) return -1;
        if (bId === OPERATOR_ID.kay) return 1;
        return (CATALOG_RARITY.get(b) ?? 4) - (CATALOG_RARITY.get(a) ?? 4);
      })
      .slice(0, 6);
  }, [ownedNames]);

  const updateCenterLevel = (level: number) => {
    const maxMfg = level >= 4 ? 3 : level >= 2 ? 2 : 1;
    const maxGrow = level >= 5 ? 3 : level >= 3 ? 2 : level >= 2 ? 1 : 0;
    const maxGuest = level >= 5 ? 3 : level >= 4 ? 2 : level >= 3 ? 1 : 0;
    const nextGrowLv = Math.min(config.levels.grow, maxGrow);
    const maxPlots = nextGrowLv * 3;
    const grow = clampGrowPlots(config.grow, maxPlots);
    onChangeConfig((prev) => ({
      ...prev,
      levels: {
        center: level,
        mfg1: Math.min(prev.levels.mfg1, maxMfg),
        mfg2: Math.min(prev.levels.mfg2, maxMfg),
        grow: nextGrowLv,
        guest: Math.min(prev.levels.guest, maxGuest),
      },
      grow,
    }));
  };

  const maxMfgLv =
    config.levels.center >= 4 ? 3 : config.levels.center >= 2 ? 2 : 1;
  const maxGrowLv =
    config.levels.center >= 5
      ? 3
      : config.levels.center >= 3
        ? 2
        : config.levels.center >= 2
          ? 1
          : 0;
  const maxGuestLv =
    config.levels.center >= 5
      ? 3
      : config.levels.center >= 4
        ? 2
        : config.levels.center >= 3
          ? 1
          : 0;
  const maxPlots = config.levels.grow * 3;
  const usedPlots =
    config.grow.crystal + config.grow.fungus + config.grow.mineral;

  const movePriority = (idx: number, dir: -1 | 1) => {
    const target = idx + dir;
    if (target < 0 || target >= config.priority.length) return;
    const next = [...config.priority];
    [next[idx], next[target]] = [next[target], next[idx]];
    onChangeConfig((prev) => ({ ...prev, priority: next }));
  };

  const handleToggleOperatorLock = (
    roomKey: RoomLock["room_key"],
    shift: "A" | "B",
    operatorName: string
  ) => {
    onChangeConfig((prev) => {
      const cleaned = prev.locks.map((l) => ({
        ...l,
        locked_a: l.locked_a.filter((n) => n !== operatorName),
        locked_b: l.locked_b.filter((n) => n !== operatorName),
      }));
      const wasLockedHere = prev.locks.some(
        (l) =>
          l.room_key === roomKey &&
          (shift === "A"
            ? l.locked_a.includes(operatorName)
            : l.locked_b.includes(operatorName))
      );
      if (wasLockedHere) {
        return {
          ...prev,
          locks: cleaned.filter(
            (l) =>
              l.hour != null || l.locked_a.length > 0 || l.locked_b.length > 0
          ),
        };
      }
      const existing = cleaned.find((l) => l.room_key === roomKey);
      if (existing) {
        if (shift === "A") existing.locked_a.push(operatorName);
        else existing.locked_b.push(operatorName);
        return { ...prev, locks: cleaned };
      }
      return {
        ...prev,
        locks: [
          ...cleaned,
          {
            room_key: roomKey,
            hour: null,
            locked_a: shift === "A" ? [operatorName] : [],
            locked_b: shift === "B" ? [operatorName] : [],
          },
        ],
      };
    });
  };

  const handleToggleHourLock = (
    roomKey: RoomLock["room_key"],
    hour: number
  ) => {
    onChangeConfig((prev) => {
      const existing = prev.locks.find((l) => l.room_key === roomKey);
      if (existing) {
        const nextLocks = prev.locks
          .map((l) =>
            l.room_key === roomKey
              ? { ...l, hour: l.hour != null ? null : hour }
              : l
          )
          .filter(
            (l) =>
              l.hour != null || l.locked_a.length > 0 || l.locked_b.length > 0
          );
        return { ...prev, locks: nextLocks };
      }
      return {
        ...prev,
        locks: [
          ...prev.locks,
          { room_key: roomKey, hour, locked_a: [], locked_b: [] },
        ],
      };
    });
  };

  const buildCurrentAssignments = (): ManualRoomAssignment[] => {
    if (!result?.center) return [];
    return [
      {
        room_key: "center",
        hour: result.center.hour,
        a: [...result.center.a],
        b: [...result.center.b],
      },
      ...result.rooms.map((r) => ({
        room_key: r.room_key,
        hour: r.hour,
        a: [...r.a],
        b: [...r.b],
        assist: r.assist,
      })),
    ];
  };

  const handleChangeHour = (roomKey: string, nextHour: number) => {
    const assignments = buildCurrentAssignments().map((a) =>
      a.room_key === roomKey ? { ...a, hour: nextHour } : a
    );
    if (assignments.length) onRunManualEvaluate(config, assignments);
  };

  const handleSwapOperator = (
    roomKey: string,
    shift: "A" | "B",
    oldName: string,
    newName: string
  ) => {
    if (oldName === newName) return;
    const assignments = buildCurrentAssignments();
    let otherRoom: ManualRoomAssignment | undefined;
    let otherShift: "a" | "b" | undefined;
    let otherIdx = -1;
    for (const a of assignments) {
      const ia = a.a.indexOf(newName);
      if (ia >= 0) {
        otherRoom = a;
        otherShift = "a";
        otherIdx = ia;
        break;
      }
      const ib = a.b.indexOf(newName);
      if (ib >= 0) {
        otherRoom = a;
        otherShift = "b";
        otherIdx = ib;
        break;
      }
    }
    const target = assignments.find((a) => a.room_key === roomKey);
    if (!target) return;
    const list = shift === "A" ? target.a : target.b;
    const pos = list.indexOf(oldName);
    if (pos < 0) return;
    list[pos] = newName;
    if (otherRoom && otherShift && otherIdx >= 0) {
      otherRoom[otherShift][otherIdx] = oldName;
    }
    onRunManualEvaluate(config, assignments);
  };

  const applySnipePolicy = (
    nextPolicy: WorkspaceConfig["cluePolicy"],
    nextKeep: boolean
  ) => {
    const nextCfg: WorkspaceConfig = { ...config, cluePolicy: nextPolicy };
    onChangeConfig(nextCfg);
    onRunQuickSnipe(nextCfg, nextKeep);
  };

  const handleToggleSnipeClue = (clueNum: number) => {
    const cur = config.cluePolicy.snipe_clues;
    const nextSnipe = cur.includes(clueNum)
      ? cur.filter((x) => x !== clueNum)
      : [...cur, clueNum].sort((a, b) => a - b);
    applySnipePolicy(
      { ...config.cluePolicy, snipe_clues: nextSnipe },
      nextSnipe.length === 0 ? false : keepOtherRooms
    );
  };

  const handleClearSnipe = () => {
    applySnipePolicy({ ...config.cluePolicy, snipe_clues: [] }, false);
  };

  const handleChangeSnipeMode = (mode: ClueSnipeMode) => {
    applySnipePolicy(
      { ...config.cluePolicy, snipe_mode: mode },
      keepOtherRooms
    );
  };

  const handleToggleKeepOtherRooms = (keep: boolean) => {
    applySnipePolicy(config.cluePolicy, keep);
  };

  const activeLockCount = countActiveRoomLocks(config.locks);
  const hasNonDefaultAdvanced =
    config.objective === "weighted" || config.cluePolicy.mode !== "balanced16";

  const configSections = (
    <div className="divide-y divide-[var(--border-subtle)]">
      {/* Step 1: Roster Section */}
      <section data-tour="roster" className="p-4">
        <div className="flex items-center justify-between">
          <div className="flex items-center gap-2">
            <span className="inline-flex h-4.5 w-4.5 items-center justify-center rounded-full bg-[var(--ink)] text-[10px] font-bold tabular-nums text-[var(--surface)]">
              1
            </span>
            <h2 className="text-xs font-semibold text-[var(--ink)]">
              可用干员
            </h2>
          </div>
          <span className="font-display-num text-sm font-semibold text-[var(--ink)]">
            {resolvedOperators.length} / {CATALOG.length}
          </span>
        </div>

        {previewRosterNames.length > 0 && (
          <div className="mt-2.5 flex items-center gap-1.5">
            {previewRosterNames.map((name) => (
              <OperatorAvatar key={name} name={name} size="sm" />
            ))}
            {resolvedOperators.length > previewRosterNames.length && (
              <span className="flex h-7 items-center rounded-sm bg-[var(--surface-subtle)] px-1.5 text-[11px] font-medium tabular-nums text-[var(--ink-muted)]">
                +{resolvedOperators.length - previewRosterNames.length}
              </span>
            )}
          </div>
        )}

        <div className="mt-3 grid grid-cols-2 gap-1.5">
          <button
            type="button"
            onClick={onOpenRosterPage}
            className="flex items-center justify-center gap-1.5 rounded-md border border-[var(--border)] bg-[var(--surface-subtle)] px-2.5 py-2 text-xs font-semibold text-[var(--ink)] transition-colors hover:border-[var(--border-strong)] hover:bg-[var(--bg)] sm:py-1.5"
          >
            <Users className="h-3.5 w-3.5 text-[var(--ink-muted)]" />
            打开名册页
          </button>
          <button
            type="button"
            onClick={() => setRosterOpen(true)}
            className="flex items-center justify-center gap-1.5 rounded-md border border-[var(--border)] bg-[var(--surface-subtle)] px-2.5 py-2 text-xs font-medium text-[var(--ink-secondary)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--ink)] sm:py-1.5"
          >
            快速抽屉
          </button>
        </div>
      </section>

      {/* Step 2: Facilities & Production Section */}
      <section data-tour="facilities" className="p-4 space-y-3.5">
        <div className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <span className="inline-flex h-4.5 w-4.5 items-center justify-center rounded-full bg-[var(--ink)] text-[10px] font-bold tabular-nums text-[var(--surface)]">
              2
            </span>
            <h2 className="text-xs font-semibold text-[var(--ink)]">
              舱室等级与配方
            </h2>
          </div>
          {recommendedMfg && (
            <button
              type="button"
              onClick={() => onApplyRecommendedMfg(recommendedMfg)}
              className="text-[11px] font-medium text-[var(--ink-secondary)] underline decoration-[var(--border-strong)] underline-offset-2 hover:text-[var(--ink)]"
            >
              按养成缺口设制造舱
            </button>
          )}
        </div>

        {/* Center Level */}
        <div className="flex items-center justify-between gap-2 text-xs">
          <span className="font-medium text-[var(--ink)]">总控中枢</span>
          <FacilityLevelGroup
            value={config.levels.center}
            levels={[1, 2, 3, 4, 5]}
            ariaLabel="总控中枢等级"
            formatLabel={(lv) => String(lv)}
            onChange={updateCenterLevel}
          />
        </div>

        {/* Reception */}
        <div className="flex items-center justify-between gap-2 text-xs">
          <span className="inline-flex items-center gap-1.5 font-medium text-[var(--ink)]">
            <span
              className="h-1.5 w-1.5 rounded-full"
              style={{ backgroundColor: "var(--cat-clue)" }}
            />
            会客室
          </span>
          <FacilityLevelGroup
            value={config.levels.guest}
            levels={Array.from({ length: maxGuestLv + 1 }, (_, lv) => lv)}
            ariaLabel="会客室等级"
            formatLabel={(lv) => (lv === 0 ? "关" : `Lv.${lv}`)}
            onChange={(lv) =>
              onChangeConfig((prev) => ({
                ...prev,
                levels: { ...prev.levels, guest: lv },
              }))
            }
          />
        </div>

        {/* Manufacturing 1 & 2 */}
        {(
          [
            ["mfg1", "制造舱 Ⅰ", 0],
            ["mfg2", "制造舱 Ⅱ", 1],
          ] as const
        ).map(([key, label, idx]) => (
          <div
            key={key}
            className="space-y-2 border-t border-[var(--border-subtle)] pt-3"
          >
            <div className="flex items-center justify-between gap-2 text-xs">
              <span className="inline-flex items-center gap-1.5 font-medium text-[var(--ink)]">
                <span
                  className="h-1.5 w-1.5 rounded-full"
                  style={{
                    backgroundColor:
                      config.mfg[idx] === "op_exp"
                        ? "var(--cat-op)"
                        : "var(--cat-wp)",
                  }}
                />
                {label}
              </span>
              <FacilityLevelGroup
                value={config.levels[key]}
                levels={Array.from({ length: maxMfgLv }, (_, i) => i + 1)}
                ariaLabel={`${label}等级`}
                formatLabel={(lv) => `Lv.${lv}`}
                onChange={(lv) =>
                  onChangeConfig((prev) => ({
                    ...prev,
                    levels: { ...prev.levels, [key]: lv },
                  }))
                }
              />
            </div>

            <SegmentedControl
              fullWidth
              value={config.mfg[idx]}
              options={MFG_RECIPE_OPTIONS}
              ariaLabel={`${label}配方`}
              onChange={(kind) =>
                onChangeConfig((prev) => {
                  const nextMfg: [MfgKind, MfgKind] = [...prev.mfg];
                  nextMfg[idx] = kind;
                  return { ...prev, mfg: nextMfg };
                })
              }
            />
          </div>
        ))}

        {/* Growth Cabin */}
        <div className="space-y-2 border-t border-[var(--border-subtle)] pt-3">
          <div className="flex items-center justify-between gap-2 text-xs">
            <span className="inline-flex items-center gap-1.5 font-medium text-[var(--ink)]">
              <span
                className="h-1.5 w-1.5 rounded-full"
                style={{ backgroundColor: "var(--cat-grow)" }}
              />
              培养舱
            </span>
            <FacilityLevelGroup
              value={config.levels.grow}
              levels={Array.from({ length: maxGrowLv + 1 }, (_, lv) => lv)}
              ariaLabel="培养舱等级"
              formatLabel={(lv) => (lv === 0 ? "关" : `Lv.${lv}`)}
              onChange={(lv) =>
                onChangeConfig((prev) => ({
                  ...prev,
                  levels: { ...prev.levels, grow: lv },
                  grow: clampGrowPlots(prev.grow, lv * 3),
                }))
              }
            />
          </div>

          {maxPlots > 0 && (
            <div className="space-y-1.5 pt-0.5">
              {(
                [
                  ["crystal", "晶植"],
                  ["fungus", "菌类"],
                  ["mineral", "矿物"],
                ] as const
              ).map(([field, label]) => {
                const val = config.grow[field];
                const canInc = usedPlots < maxPlots;
                return (
                  <div
                    key={field}
                    className="flex items-center justify-between text-xs"
                  >
                    <span className="text-[var(--ink-muted)]">
                      {label}培养位
                    </span>
                    <div className="inline-flex items-center rounded-sm border border-[var(--border)] bg-[var(--surface-subtle)]">
                      <button
                        type="button"
                        aria-label={`减少${label}培养位`}
                        disabled={val <= 0}
                        onClick={() =>
                          onChangeConfig((prev) => ({
                            ...prev,
                            grow: {
                              ...prev.grow,
                              [field]: Math.max(0, val - 1),
                            },
                          }))
                        }
                        className="flex h-7 w-7 sm:h-6 sm:w-6 items-center justify-center font-medium text-[var(--ink)] transition-colors hover:bg-[var(--surface)] disabled:opacity-40"
                      >
                        -
                      </button>
                      <span className="w-7 sm:w-6 text-center text-xs font-semibold tabular-nums text-[var(--ink)]">
                        {val}
                      </span>
                      <button
                        type="button"
                        aria-label={`增加${label}培养位`}
                        disabled={!canInc}
                        onClick={() =>
                          onChangeConfig((prev) => ({
                            ...prev,
                            grow: { ...prev.grow, [field]: val + 1 },
                          }))
                        }
                        className="flex h-7 w-7 sm:h-6 sm:w-6 items-center justify-center font-medium text-[var(--ink)] transition-colors hover:bg-[var(--surface)] disabled:opacity-40"
                      >
                        +
                      </button>
                    </div>
                  </div>
                );
              })}
              <div className="flex items-center justify-between pt-0.5 text-[11px] tabular-nums text-[var(--ink-muted)]">
                <span>已分配培养位</span>
                <div className="flex items-center gap-2">
                  {recommendedGrow && (
                    <button
                      type="button"
                      onClick={() => onApplyRecommendedGrow(recommendedGrow)}
                      className="font-medium text-[var(--ink-secondary)] underline decoration-[var(--border-strong)] underline-offset-2 hover:text-[var(--ink)]"
                    >
                      按养成缺口填配比
                    </button>
                  )}
                  <span>
                    {usedPlots} / {maxPlots}
                  </span>
                </div>
              </div>
            </div>
          )}
        </div>
      </section>

      {/* Step 3: Solver Strategy Section */}
      <section data-tour="strategy" className="p-4 space-y-3">
        <div className="flex items-center gap-2">
          <span className="inline-flex h-4.5 w-4.5 items-center justify-center rounded-full bg-[var(--ink)] text-[10px] font-bold tabular-nums text-[var(--surface)]">
            3
          </span>
          <h2 className="text-xs font-semibold text-[var(--ink)]">排班偏好</h2>
          <HelpTip title="排班目标怎么选">
            <p>
              <strong className="text-[var(--ink)]">按优先级排序</strong>
              ：严格先把排第 1 的产出拉到最高，再在同等上限下依次拉满第 2、3、4 项。
            </p>
            <p>
              <strong className="text-[var(--ink)]">自定义权重</strong>
              ：在下方「进阶策略微调」中按滑块比例综合平衡各项产出。
            </p>
          </HelpTip>
        </div>

        {/* Friend Assist Toggle Switch */}
        <div className="flex w-full items-center justify-between gap-2 rounded-md border border-[var(--border)] bg-[var(--surface-subtle)]/75 px-3 py-2 text-xs">
          <div className="min-w-0">
            <div className="flex items-center gap-1.5 font-medium text-[var(--ink)]">
              <span>启用好友助力</span>
              <HelpTip title="什么是好友助力？">
                <p>
                  游戏里每天可通过好友拜访为心情 ≤70% 的在岗干员补 2 次心情（每次 +30%）。
                </p>
                <p>
                  开启后，排班器会自动挑出最值得补心情的舱室并给出多日轮转名单（例如 D1 / D2 / D3 每天点哪位干员），以换取更高产出。平时不习惯每天点助力保持关闭即可。
                </p>
              </HelpTip>
            </div>
            <div className="mt-0.5 text-[11px] text-[var(--ink-muted)]">
              每日 2 次助力（心情 ≤70% 时 +30%）
            </div>
          </div>
          <SwitchToggle
            checked={config.assist}
            ariaLabel="启用好友助力"
            onChange={(checked) =>
              onChangeConfig((prev) => ({ ...prev, assist: checked }))
            }
          />
        </div>

        {config.objective === "lexicographic" && (
          <div className="divide-y divide-[var(--border-subtle)] rounded-md border border-[var(--border)] bg-[var(--surface-raised)]">
            {config.priority.map((cat, idx) => (
              <div
                key={cat}
                className="flex items-center justify-between px-2.5 py-2 sm:py-1.5 text-xs"
              >
                <span className="inline-flex items-center gap-2 font-medium text-[var(--ink)]">
                  <span
                    className="h-3.5 w-[3px] rounded-full"
                    style={{ backgroundColor: CAT_COLOR_VAR[cat] }}
                  />
                  <span className="font-display-num w-3 text-xs font-semibold text-[var(--ink-muted)]">
                    {idx + 1}
                  </span>
                  <span>{CATEGORY_LABELS[cat]}</span>
                </span>
                <div className="flex items-center gap-1 sm:gap-0.5">
                  <button
                    type="button"
                    disabled={idx === 0}
                    onClick={() => movePriority(idx, -1)}
                    aria-label={`提高 ${CATEGORY_LABELS[cat]} 优先级`}
                    className="rounded p-1.5 sm:p-1 text-[var(--ink-muted)] transition-colors hover:bg-[var(--surface-subtle)] hover:text-[var(--ink)] disabled:opacity-25"
                  >
                    <ArrowUp className="h-3.5 w-3.5" />
                  </button>
                  <button
                    type="button"
                    disabled={idx === config.priority.length - 1}
                    onClick={() => movePriority(idx, 1)}
                    aria-label={`降低 ${CATEGORY_LABELS[cat]} 优先级`}
                    className="rounded p-1.5 sm:p-1 text-[var(--ink-muted)] transition-colors hover:bg-[var(--surface-subtle)] hover:text-[var(--ink)] disabled:opacity-25"
                  >
                    <ArrowDown className="h-3.5 w-3.5" />
                  </button>
                </div>
              </div>
            ))}
          </div>
        )}

        {/* Progressive Disclosure: Advanced Weights & Clue Preference */}
        <div className="border-t border-[var(--border-subtle)] pt-2.5">
          <button
            type="button"
            onClick={() => setAdvancedStrategyOpen((v) => !v)}
            className="flex w-full items-center justify-between rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/65 px-2.5 py-1.5 text-xs font-medium text-[var(--ink-secondary)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
          >
            <span className="inline-flex items-center gap-1.5">
              <span>进阶策略微调</span>
              {hasNonDefaultAdvanced && (
                <span className="rounded-xs bg-[var(--accent-bg)] px-1 py-0.5 text-[10px] font-semibold text-[var(--ink)]">
                  已自定义
                </span>
              )}
            </span>
            {advancedStrategyOpen ? (
              <ChevronUp className="h-3.5 w-3.5 text-[var(--ink-muted)]" />
            ) : (
              <ChevronDown className="h-3.5 w-3.5 text-[var(--ink-muted)]" />
            )}
          </button>

          {advancedStrategyOpen && (
            <div className="mt-2.5 space-y-3">
              <SegmentedControl
                fullWidth
                value={config.objective}
                options={OBJECTIVE_OPTIONS}
                ariaLabel="排班目标模式"
                onChange={(mode) =>
                  onChangeConfig((prev) => ({ ...prev, objective: mode }))
                }
              />

              {config.objective === "weighted" && (
                <div className="space-y-2 text-xs">
                  {(
                    [
                      ["clue", "线索权重"],
                      ["op_exp", "干员经验权重"],
                      ["wp_exp", "武器经验权重"],
                      ["grow", "培养权重"],
                    ] as [Category, string][]
                  ).map(([cat, label]) => (
                    <div key={cat} className="space-y-1">
                      <div className="flex justify-between">
                        <span className="text-[var(--ink-muted)]">{label}</span>
                        <span className="font-semibold tabular-nums">
                          {config.weights[cat].toFixed(1)}
                        </span>
                      </div>
                      <input
                        type="range"
                        min={0}
                        max={3}
                        step={0.1}
                        value={config.weights[cat]}
                        onChange={(e) =>
                          onChangeConfig((prev) => ({
                            ...prev,
                            weights: {
                              ...prev.weights,
                              [cat]: Number(e.target.value),
                            },
                          }))
                        }
                        className="w-full accent-[var(--accent)]"
                      />
                    </div>
                  ))}
                </div>
              )}

              {/* Quick Clue Preset */}
              <div className="space-y-1.5">
                <div className="flex items-center justify-between text-xs">
                  <span className="inline-flex items-center gap-1.5 font-medium text-[var(--ink)]">
                    <span>线索偏好</span>
                    <HelpTip title="为什么要避开线索 7？">
                      <p>
                        线索 7（塞什卡）在日常收集中更容易溢出。选「1–6 均衡（避 7）」会在保证总产速的同时尽量让线索 1–6 产出更平均，并避开带线索 7 概率加成的干员。
                      </p>
                    </HelpTip>
                  </span>
                  <button
                    type="button"
                    onClick={() => {
                      onChangeMobileConfigOpen(false);
                      onChangeTab("clues");
                    }}
                    className="text-[11px] font-medium text-[var(--ink-muted)] hover:text-[var(--ink)] hover:underline"
                  >
                    详细权重
                  </button>
                </div>

                <SegmentedControl
                  fullWidth
                  value={
                    config.cluePolicy.mode === "balanced17"
                      ? "balanced17"
                      : "balanced16"
                  }
                  options={CLUE_PRESET_OPTIONS}
                  ariaLabel="线索均衡模式"
                  onChange={(mode) =>
                    onChangeConfig((prev) => ({
                      ...prev,
                      cluePolicy: {
                        ...prev.cluePolicy,
                        mode,
                        weights:
                          mode === "balanced16"
                            ? [1, 1, 1, 1, 1, 1, 0]
                            : [1, 1, 1, 1, 1, 1, 1],
                      },
                    }))
                  }
                />
              </div>
            </div>
          )}
        </div>

        {/* Active Locks Summary */}
        {activeLockCount > 0 && (
          <div className="flex items-center justify-between rounded-md border border-[var(--accent)]/40 bg-[var(--accent-bg)] px-2.5 py-2 text-xs">
            <span className="inline-flex items-center gap-1.5 font-medium text-[var(--ink)]">
              <Lock className="h-3.5 w-3.5 text-[var(--accent)]" />
              已锁定 {activeLockCount} 项约束
            </span>
            <button
              type="button"
              onClick={() =>
                onChangeConfig(
                  (prev) => ({ ...prev, locks: [] }),
                  {
                    label: "清除全部舱室锁定",
                    undoNotice: "已清除全部舱室干员与班次锁定",
                  }
                )
              }
              className="text-xs font-medium text-[var(--danger)] hover:underline"
            >
              全部清除
            </button>
          </div>
        )}
      </section>
    </div>
  );

  return (
    <>
      <div className="grid grid-cols-1 gap-4 lg:gap-5 lg:grid-cols-12">
        {/* Desktop Left Configuration Rail */}
        <aside className="hidden lg:block lg:col-span-4 xl:col-span-3">
          <div className="rounded-md border border-[var(--border)] bg-[var(--surface)]">
            {configSections}
          </div>
        </aside>

        {/* Right Main Workspace */}
        <div className="space-y-3.5 sm:space-y-4 lg:col-span-8 xl:col-span-9">
          {/* Dijiang Solver Action Strip */}
          <section className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-[var(--border)] bg-[var(--surface)] px-3.5 py-2.5 sm:px-4">
            <div className="flex flex-wrap items-center gap-2 text-xs">
              <h1 className="text-sm font-bold text-[var(--ink)]">
                帝江号基建排班
              </h1>
              <span className="rounded bg-[var(--surface-subtle)] px-2 py-0.5 text-[11px] font-semibold tabular-nums text-[var(--ink-secondary)]">
                可用干员 {resolvedOperators.length} / {CATALOG.length}
              </span>
              <span className="hidden rounded bg-[var(--surface-subtle)] px-2 py-0.5 text-[11px] tabular-nums text-[var(--ink-muted)] sm:inline">
                总控中枢 Lv.{config.levels.center}
              </span>
            </div>

            <div className="flex items-center gap-1.5">
              <button
                type="button"
                data-tour="mobile-config"
                onClick={() => onChangeMobileConfigOpen(true)}
                className="inline-flex h-8 items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--surface-subtle)] px-2.5 text-xs font-medium text-[var(--ink)] transition-colors hover:border-[var(--border-strong)] lg:hidden"
              >
                <SlidersHorizontal className="h-3.5 w-3.5 text-[var(--ink-muted)]" />
                <span>配置</span>
                {activeLockCount > 0 && (
                  <span className="rounded-xs bg-[var(--accent-bright)] px-1 text-[10px] font-bold tabular-nums text-[var(--accent-ink)]">
                    {activeLockCount}
                  </span>
                )}
              </button>

              <button
                type="button"
                onClick={onApplyMaxedAll}
                className="hidden h-8 items-center gap-1.5 rounded-md border border-[var(--border)] bg-[var(--surface-subtle)] px-2.5 text-xs font-medium text-[var(--ink-secondary)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--ink)] sm:inline-flex"
              >
                <Sparkles className="h-3.5 w-3.5 text-[var(--accent)]" />
                <span>全员精四满级</span>
              </button>

              <button
                type="button"
                data-tour="generate"
                disabled={solving || resolvedOperators.length === 0}
                onClick={() => onRunSolve(config)}
                className="inline-flex h-8 items-center gap-1.5 rounded-md bg-[var(--accent-bright)] px-3 sm:px-3.5 text-xs font-bold text-[var(--accent-ink)] shadow-[inset_0_-1px_0_rgba(0,0,0,0.12)] transition-all hover:brightness-95 disabled:opacity-45"
              >
                <Play className="h-3.5 w-3.5 fill-current" />
                <span>{solving ? "计算中..." : "生成排班"}</span>
              </button>
            </div>
          </section>

          <QuickTweakBar
            policy={config.cluePolicy}
            keepOtherRooms={keepOtherRooms}
            baseline={baseline}
            current={result}
            solving={solving}
            onToggleSnipeClue={handleToggleSnipeClue}
            onClearSnipe={handleClearSnipe}
            onChangeSnipeMode={handleChangeSnipeMode}
            onToggleKeepOtherRooms={handleToggleKeepOtherRooms}
          />

          {/* Editorial KPI Metric Strip */}
          {result && (
            <section className="grid grid-cols-2 divide-y divide-[var(--border-subtle)] rounded-md border border-[var(--border)] bg-[var(--surface)] [&>*:nth-child(odd)]:border-r [&>*:nth-child(odd)]:border-[var(--border-subtle)] sm:grid-cols-4 sm:divide-x sm:divide-y-0 sm:[&>*:nth-child(odd)]:border-r-0">
              <div className="px-3.5 py-3 sm:px-5 sm:py-4">
                <div className="flex items-center gap-1.5 text-[11px] font-medium text-[var(--ink-muted)]">
                  <span
                    className="h-1.5 w-1.5 rounded-full"
                    style={{ backgroundColor: "var(--cat-op)" }}
                  />
                  制造日均等效理智
                </div>
                <div className="font-display-num mt-1.5 sm:mt-2 text-[24px] sm:text-[28px] font-semibold leading-none text-[var(--ink)]">
                  {result.production.total_exp_sanity.toFixed(2)}
                </div>
                <div className="mt-1 sm:mt-1.5 text-[11px] tabular-nums text-[var(--ink-muted)]">
                  干员 {result.production.op_exp_sanity.toFixed(1)}
                  <SlashDivider />
                  武器 {result.production.wp_exp_sanity.toFixed(1)}
                </div>
              </div>

              <div className="px-3.5 py-3 sm:px-5 sm:py-4">
                <div className="flex items-center gap-1.5 text-[11px] font-medium text-[var(--ink-muted)]">
                  <span
                    className="h-1.5 w-1.5 rounded-full"
                    style={{ backgroundColor: "var(--cat-wp)" }}
                  />
                  干员 / 武器经验
                </div>
                <div className="mt-1.5 sm:mt-2 flex items-baseline gap-1 leading-none text-[var(--ink)]">
                  <span className="font-display-num text-[24px] sm:text-[28px] font-semibold">
                    {(result.production.op_exp_daily / 10000).toFixed(2)}
                  </span>
                  <span className="text-xs font-semibold text-[var(--ink-secondary)]">
                    万
                  </span>
                </div>
                <div className="mt-1 sm:mt-1.5 text-[11px] tabular-nums text-[var(--ink-muted)]">
                  武器 {(result.production.wp_exp_daily / 10000).toFixed(2)}万 / 日
                </div>
              </div>

              <div className="px-3.5 py-3 sm:px-5 sm:py-4">
                <div className="flex items-center gap-1.5 text-[11px] font-medium text-[var(--ink-muted)]">
                  <span
                    className="h-1.5 w-1.5 rounded-full"
                    style={{ backgroundColor: "var(--cat-clue)" }}
                  />
                  日均线索产出
                </div>
                <div className="mt-1.5 sm:mt-2 flex items-baseline gap-1 leading-none text-[var(--ink)]">
                  <span className="font-display-num text-[24px] sm:text-[28px] font-semibold">
                    {result.production.clue_daily.toFixed(3)}
                  </span>
                  <span className="text-xs font-semibold text-[var(--ink-secondary)]">
                    条
                  </span>
                </div>
                <div className="mt-1 sm:mt-1.5 text-[11px] tabular-nums text-[var(--ink-muted)]">
                  {result.clue_distribution ? (
                    <>
                      1–6 均衡{" "}
                      {result.clue_distribution.balance_score_1_6.toFixed(1)}%
                      <SlashDivider />
                      {result.clue_distribution.clue7_boosted
                        ? "含7加成"
                        : "已避7"}
                    </>
                  ) : (
                    "会客室未启用"
                  )}
                </div>
              </div>

              <div className="px-3.5 py-3 sm:px-5 sm:py-4">
                <div className="flex items-center gap-1.5 text-[11px] font-medium text-[var(--ink-muted)]">
                  <span
                    className="h-1.5 w-1.5 rounded-full"
                    style={{ backgroundColor: "var(--cat-grow)" }}
                  />
                  培养舱日均产出
                </div>
                <div className="mt-1.5 sm:mt-2 flex flex-wrap items-baseline gap-x-2 gap-y-0.5 leading-none text-[var(--ink)]">
                  {result.production.grow_items.length > 0 ? (
                    result.production.grow_items.map((g) => (
                      <span
                        key={g.kind}
                        className="inline-flex items-baseline gap-0.5"
                      >
                        <span className="font-display-num text-[22px] sm:text-[26px] font-semibold">
                          {g.daily_units.toFixed(1)}
                        </span>
                        <span className="text-xs font-medium text-[var(--ink-secondary)]">
                          {g.kind}
                        </span>
                      </span>
                    ))
                  ) : (
                    <span className="text-base font-semibold text-[var(--ink-muted)]">
                      未启用
                    </span>
                  )}
                </div>
                <div className="mt-1 sm:mt-1.5 flex items-center gap-1 text-[11px] tabular-nums text-[var(--ok)]">
                  <CheckCircle2 className="h-3 w-3 shrink-0" />
                  <span className="truncate">
                    {result.verified ? "全舱稳态，无重复上岗" : "存在待核查项"}
                  </span>
                </div>
              </div>
            </section>
          )}

          {/* Endfield Underline Navigation Tabs */}
          <div
            data-tour="tabs"
            className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border)]"
          >
            <nav
              className="flex items-center gap-4 sm:gap-6"
              aria-label="视图切换"
            >
              {(
                [
                  ["schedule", "排班总览与微调", Table2],
                  ["mood", "24h 心情曲线", Activity],
                  ["clues", "线索 1–7 分布", PieChart],
                ] as const
              ).map(([tab, label, Icon]) => {
                const isActive = activeTab === tab;
                return (
                  <button
                    key={tab}
                    type="button"
                    onClick={() => onChangeTab(tab)}
                    className={`-mb-px inline-flex shrink-0 items-center gap-1.5 border-b-2 px-0.5 pb-2.5 pt-1 text-xs transition-colors ${
                      isActive
                        ? "border-[var(--accent-bright)] font-semibold text-[var(--ink)]"
                        : "border-transparent font-medium text-[var(--ink-muted)] hover:text-[var(--ink)]"
                    }`}
                  >
                    <Icon className="h-3.5 w-3.5" />
                    {label}
                  </button>
                );
              })}
            </nav>
            {activeTab === "schedule" && (
              <span className="hidden pb-2 text-[11px] text-[var(--ink-muted)] sm:inline">
                点击干员可手动替换
                <SlashDivider />
                悬停右下角可锁定位置
              </span>
            )}
          </div>

          {/* Active View Content */}
          {!result || !result.center ? (
            <div className="rounded-md border border-[var(--border)] bg-[var(--surface)] p-10 text-center text-sm text-[var(--ink-muted)]">
              {solving
                ? "正在计算最优排班方案..."
                : "点击上方「生成排班」查看推荐方案。"}
            </div>
          ) : activeTab === "schedule" ? (
            <ScheduleBoard
              center={result.center}
              rooms={result.rooms}
              baseline={config.cluePolicy.snipe_clues.length > 0 ? baseline : null}
              locks={config.locks}
              ownedNames={ownedNames}
              onToggleOperatorLock={handleToggleOperatorLock}
              onToggleHourLock={handleToggleHourLock}
              onChangeHour={handleChangeHour}
              onSwapOperator={handleSwapOperator}
              onInspectRoomCurve={(roomKey) => {
                setSelectedCurveRoom(roomKey);
                onChangeTab("mood");
              }}
              onInspectOperator={onInspectOperator}
            />
          ) : activeTab === "mood" ? (
            <MoodTimelineView
              center={result.center}
              rooms={result.rooms}
              selectedRoomKey={selectedCurveRoom}
              onSelectRoomKey={setSelectedCurveRoom}
            />
          ) : (
            <ClueDistributionPanel
              distribution={result.clue_distribution}
              policy={config.cluePolicy}
              onChangePolicy={(cluePolicy) => {
                const next = { ...config, cluePolicy };
                onChangeConfig(next);
                onRunSolve(next);
              }}
            />
          )}
        </div>
      </div>

      {/* Mobile / Tablet Configuration Sheet */}
      {mobileConfigOpen && (
        <div
          className="fixed inset-0 z-50 flex items-end justify-center bg-black/50 backdrop-blur-[2px] sm:items-stretch sm:justify-end sm:p-3 lg:hidden"
          role="dialog"
          aria-modal="true"
          aria-label="排班配置"
          onClick={() => onChangeMobileConfigOpen(false)}
        >
          <div
            onClick={(e) => e.stopPropagation()}
            className="flex max-h-[84dvh] w-full flex-col overflow-hidden rounded-t-2xl border-t border-[var(--border-strong)] bg-[var(--surface)] shadow-2xl sm:h-full sm:max-h-none sm:max-w-[380px] sm:rounded-lg sm:border"
          >
            <div className="flex justify-center bg-[var(--surface-raised)] pt-2 pb-0.5 sm:hidden">
              <span
                aria-hidden="true"
                className="h-1 w-10 rounded-full bg-[var(--border-strong)]"
              />
            </div>

            <header className="flex items-center justify-between border-b border-[var(--border-subtle)] bg-[var(--surface-raised)] px-4 py-2.5 sm:py-3">
              <span className="text-sm font-bold text-[var(--ink)]">
                排班配置
              </span>
              <button
                type="button"
                aria-label="关闭配置抽屉"
                onClick={() => onChangeMobileConfigOpen(false)}
                className="flex h-8 w-8 items-center justify-center rounded text-[var(--ink-muted)] hover:bg-[var(--surface-subtle)] hover:text-[var(--ink)]"
              >
                <X className="h-4 w-4" />
              </button>
            </header>

            <div className="flex-1 overflow-y-auto overscroll-contain">
              <div className="grid grid-cols-2 gap-2 border-b border-[var(--border-subtle)] bg-[var(--surface-raised)]/60 p-3">
                <button
                  type="button"
                  onClick={() => {
                    onApplyMaxedAll();
                    onChangeMobileConfigOpen(false);
                  }}
                  className="inline-flex h-9 items-center justify-center gap-1.5 rounded-md border border-[var(--border)] bg-[var(--surface)] px-2 text-xs font-medium text-[var(--ink)]"
                >
                  <Sparkles className="h-3.5 w-3.5 text-[var(--accent)]" />
                  全干员满级
                </button>
                <button
                  type="button"
                  onClick={onStartTour}
                  className="inline-flex h-9 items-center justify-center gap-1.5 rounded-md border border-[var(--border)] bg-[var(--surface)] px-2 text-xs font-medium text-[var(--ink)]"
                >
                  <Compass className="h-3.5 w-3.5 text-[var(--cat-clue)]" />
                  新手引导
                </button>
                <button
                  type="button"
                  onClick={() => {
                    onChangeMobileConfigOpen(false);
                    onTriggerImport();
                  }}
                  className="inline-flex h-9 items-center justify-center gap-1.5 rounded-md border border-[var(--border)] bg-[var(--surface)] px-2 text-xs font-medium text-[var(--ink)]"
                >
                  <Download className="h-3.5 w-3.5" />
                  导入 JSON
                </button>
                <button
                  type="button"
                  onClick={onExportArchive}
                  className="inline-flex h-9 items-center justify-center gap-1.5 rounded-md border border-[var(--border)] bg-[var(--surface)] px-2 text-xs font-medium text-[var(--ink)]"
                >
                  <Upload className="h-3.5 w-3.5" />
                  导出档案
                </button>
              </div>

              {configSections}
            </div>

            <footer className="border-t border-[var(--border)] bg-[var(--surface-raised)] p-3 pb-[max(0.75rem,env(safe-area-inset-bottom))]">
              <button
                type="button"
                disabled={solving || resolvedOperators.length === 0}
                onClick={() => {
                  onChangeMobileConfigOpen(false);
                  onRunSolve(config);
                }}
                className="flex h-10 w-full items-center justify-center gap-1.5 rounded-md bg-[var(--accent-bright)] text-xs font-bold text-[var(--accent-ink)] shadow-[inset_0_-1px_0_rgba(0,0,0,0.12)] disabled:opacity-45"
              >
                <Play className="h-3.5 w-3.5 fill-current" />
                {solving ? "计算中..." : "应用并生成排班"}
              </button>
            </footer>
          </div>
        </div>
      )}

      {/* Roster Slide-Over Drawer */}
      <RosterDrawer
        open={rosterOpen}
        onClose={() => setRosterOpen(false)}
        operators={config.operators}
        onChangeOperators={onChangeSolverOperators}
        onTriggerImport={onTriggerImport}
      />
    </>
  );
}
