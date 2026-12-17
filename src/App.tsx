import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  Compass,
  Download,
  Moon,
  Play,
  Redo2,
  RotateCcw,
  SlidersHorizontal,
  Sparkles,
  Sun,
  Undo2,
  Upload,
  X,
} from "lucide-react";
import { CombatPlannerPage } from "./components/CombatPlannerPage";
import {
  countActiveRoomLocks,
  DijiangPage,
  type DijiangTab,
} from "./components/DijiangPage";
import { EssenceRecommenderPage } from "./components/EssenceRecommenderPage";
import { InventoryPage } from "./components/InventoryPage";
import { RosterPage } from "./components/RosterPage";
import { UpgradePlanner } from "./components/UpgradePlanner";
import {
  applyGoalGraduation,
  applyMaxedAllPreset,
  applyMergeEssenceSelected,
  applyRosterUpdate,
  applySolverOperatorsUpdate,
  applyToggleEssenceGraduated,
  applyToggleEssenceSelected,
  applyTogglePlanOperator,
  buildEfkitArchive,
  loadInitialSnapshot,
  parseImportedArchiveOrWorkspace,
  persistSnapshot,
  selectDemandByItem,
  selectOperatorsByItem,
  selectPlannedGoalsByOperator,
  selectPlannerWeaponIds,
  selectRosterWeaponIds,
  type AppSnapshot,
} from "./lib/account-store";
import type { CombatPlannerState } from "./lib/combat-data";
import {
  ESSENCE_CATALOG,
  type EssencePlannerState,
} from "./lib/essence-data";
import { CATALOG, resolveOperatorForSolver } from "./lib/game-data";
import {
  applyHistoryUpdate,
  createHistoryState,
  redoHistory,
  undoHistory,
  type HistoryState,
  type MutationMeta,
} from "./lib/history";
import {
  computePlannerSummary,
  type PlannerState,
  type UpgradeGoal,
} from "./lib/planner-data";
import type { OperatorProfileEntry } from "./lib/profile";
import { downloadJson } from "./lib/storage";
import { hasSeenTour, startOnboardingTour } from "./lib/tour";
import type {
  GrowAllocation,
  MfgKind,
  OperatorInput,
  RosterEntry,
  WorkspaceConfig,
} from "./lib/types";
import { useSolverWorker } from "./lib/use-solver-worker";

type ActiveTool =
  | "dijiang"
  | "planner"
  | "essence"
  | "combat"
  | "roster"
  | "inventory";

function readInitialTool(): ActiveTool {
  if (typeof window !== "undefined") {
    const h = window.location.hash;
    if (h === "#planner") return "planner";
    if (h === "#essence") return "essence";
    if (h === "#combat") return "combat";
    if (h === "#roster") return "roster";
    if (h === "#inventory") return "inventory";
  }
  return "dijiang";
}

export function App() {
  const [history, setHistory] = useState<HistoryState<AppSnapshot>>(() =>
    createHistoryState(loadInitialSnapshot())
  );
  const {
    profileRoster,
    sharedInventory,
    plannerState,
    essenceState,
    combatState,
    config,
  } = history.present;

  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [activeTool, setActiveTool] = useState<ActiveTool>(() =>
    readInitialTool()
  );
  const [activeDijiangTab, setActiveDijiangTab] =
    useState<DijiangTab>("schedule");
  const [mobileConfigOpen, setMobileConfigOpen] = useState(false);
  const [tourVersion, setTourVersion] = useState(0);
  const [dark, setDark] = useState<boolean>(() => {
    try {
      return localStorage.getItem("dijiang:theme") === "dark";
    } catch {
      return false;
    }
  });

  const fileInputRef = useRef<HTMLInputElement | null>(null);

  const {
    result,
    baseline,
    solving,
    keepOtherRooms,
    runSolve,
    runManualEvaluate,
    runQuickSnipe,
  } = useSolverWorker(config, setErrorMsg);

  useEffect(() => {
    document.documentElement.classList.toggle("dark", dark);
    try {
      localStorage.setItem("dijiang:theme", dark ? "dark" : "light");
    } catch {
      // ignore
    }
  }, [dark]);

  useEffect(() => {
    const titles: Record<ActiveTool, string> = {
      dijiang: "efkit - 帝江号排班",
      planner: "efkit - 养成规划",
      essence: "efkit - 武器基质联刷",
      combat: "efkit - 连携排轴与伤害计算",
      roster: "efkit - 干员名册",
      inventory: "efkit - 材料仓库",
    };
    document.title = titles[activeTool];
    if (typeof window !== "undefined") {
      const targetHash = `#${activeTool}`;
      if (
        window.location.hash !== targetHash &&
        (window.location.hash || activeTool !== "dijiang")
      ) {
        window.history.replaceState(null, "", targetHash);
      }
    }
  }, [activeTool]);

  useEffect(() => {
    const onHashChange = () => setActiveTool(readInitialTool());
    window.addEventListener("hashchange", onHashChange);
    return () => window.removeEventListener("hashchange", onHashChange);
  }, []);

  useEffect(() => {
    persistSnapshot(history.present);
  }, [history.present]);

  const commitMutation = useCallback(
    (updater: (prev: AppSnapshot) => AppSnapshot, meta?: MutationMeta) => {
      setHistory((store) =>
        applyHistoryUpdate(
          store,
          updater,
          meta?.label ?? "修改配置",
          meta?.coalesceKey
        )
      );
      if (meta?.undoNotice) {
        setNotice(meta.undoNotice);
      }
    },
    []
  );

  const setConfig = useCallback(
    (
      nextOrFn: WorkspaceConfig | ((prev: WorkspaceConfig) => WorkspaceConfig),
      meta?: MutationMeta
    ) => {
      commitMutation(
        (prev) => ({
          ...prev,
          config:
            typeof nextOrFn === "function" ? nextOrFn(prev.config) : nextOrFn,
        }),
        { label: "修改帝江号配置", ...meta }
      );
    },
    [commitMutation]
  );

  const setPlannerState = useCallback(
    (updater: (prev: PlannerState) => PlannerState, meta?: MutationMeta) => {
      commitMutation(
        (prev) => ({ ...prev, plannerState: updater(prev.plannerState) }),
        { label: "修改养成规划", ...meta }
      );
    },
    [commitMutation]
  );

  const setSharedInventory = useCallback(
    (next: Record<string, number>, meta?: MutationMeta) => {
      commitMutation(
        (prev) => ({ ...prev, sharedInventory: next }),
        { label: "修改材料库存", ...meta }
      );
    },
    [commitMutation]
  );

  const setEssenceState = useCallback(
    (
      updater: (prev: EssencePlannerState) => EssencePlannerState,
      meta?: MutationMeta
    ) => {
      commitMutation(
        (prev) => ({ ...prev, essenceState: updater(prev.essenceState) }),
        { label: "修改基质联刷", ...meta }
      );
    },
    [commitMutation]
  );

  const setCombatState = useCallback(
    (
      updater: (prev: CombatPlannerState) => CombatPlannerState,
      meta?: MutationMeta
    ) => {
      commitMutation(
        (prev) => ({ ...prev, combatState: updater(prev.combatState) }),
        { label: "修改连携排轴", ...meta }
      );
    },
    [commitMutation]
  );

  const handleChangeRoster = useCallback(
    (
      nextRoster: Record<string, OperatorProfileEntry>,
      meta?: MutationMeta
    ) => {
      commitMutation((prev) => applyRosterUpdate(prev, nextRoster), {
        label: "修改干员名册",
        ...meta,
      });
    },
    [commitMutation]
  );

  const handleChangeSolverOperators = useCallback(
    (operators: RosterEntry[]) => {
      commitMutation((prev) => applySolverOperatorsUpdate(prev, operators), {
        label: "修改排班干员选择",
        coalesceKey: "roster-drawer",
      });
    },
    [commitMutation]
  );

  const handleApplyMaxedAll = useCallback(() => {
    const { snapshot, label, undoNotice } = applyMaxedAllPreset(
      history.present
    );
    commitMutation(() => snapshot, { label, undoNotice });
    runSolve(snapshot.config);
  }, [commitMutation, history.present, runSolve]);

  const handleTogglePlanOperator = useCallback(
    (operatorName: string, preferredWeaponId?: string) => {
      const { snapshot, added } = applyTogglePlanOperator(
        history.present,
        operatorName,
        preferredWeaponId
      );
      commitMutation(() => snapshot, {
        label: added
          ? `将「${operatorName}」加入养成规划`
          : `移出养成规划「${operatorName}」`,
        undoNotice: added
          ? `已将「${operatorName}」加入养成规划队列`
          : `已将「${operatorName}」移出养成规划队列`,
      });
    },
    [commitMutation, history.present]
  );

  const handleToggleWeaponEssenceGraduated = useCallback(
    (weaponId: string) => {
      const wName = ESSENCE_CATALOG.weapons[weaponId]?.name ?? weaponId;
      const { snapshot, nowGraduated } = applyToggleEssenceGraduated(
        history.present,
        weaponId
      );
      commitMutation(() => snapshot, {
        label: nowGraduated
          ? `将「${wName}」标为基质已毕业`
          : `取消「${wName}」基质毕业`,
      });
    },
    [commitMutation, history.present]
  );

  const handleToggleWeaponInEssenceList = useCallback(
    (weaponId: string) => {
      const wName = ESSENCE_CATALOG.weapons[weaponId]?.name ?? weaponId;
      const { snapshot, nowInList } = applyToggleEssenceSelected(
        history.present,
        weaponId
      );
      commitMutation(() => snapshot, {
        label: nowInList
          ? `将「${wName}」并入基质联刷`
          : `将「${wName}」移出基质联刷`,
      });
    },
    [commitMutation, history.present]
  );

  const handleMergeWeaponsToEssenceList = useCallback(
    (weaponIds: string[]) => {
      const { snapshot, addedCount } = applyMergeEssenceSelected(
        history.present,
        weaponIds
      );
      if (addedCount === 0) return;
      commitMutation(() => snapshot, {
        label: "批量并入专武基质联刷",
        undoNotice: `已将 ${addedCount} 把专武并入「基质联刷」（保留原有武器）`,
      });
    },
    [commitMutation, history.present]
  );

  const handleGraduateGoal = useCallback(
    (goal: UpgradeGoal) => {
      commitMutation((prev) => applyGoalGraduation(prev, goal), {
        label: `达成「${goal.operatorName}」养成目标`,
        undoNotice: `「${goal.operatorName}」已达成目标，已同步至干员名册并扣减仓库库存`,
      });
    },
    [commitMutation]
  );

  const handleApplyRecommendedMfg = useCallback(
    (nextMfg: [MfgKind, MfgKind]) => {
      const nextCfg: WorkspaceConfig = { ...config, mfg: nextMfg };
      const label =
        nextMfg[0] === nextMfg[1]
          ? nextMfg[0] === "op_exp"
            ? "双干员经验"
            : "双武器经验"
          : "干员经验 + 武器经验";
      setConfig(nextCfg, {
        label: `将制造舱调为「${label}」`,
        undoNotice: `已将帝江号制造舱切换为「${label}」并后台重算排班`,
      });
      runSolve(nextCfg);
    },
    [config, runSolve, setConfig]
  );

  const handleApplyRecommendedGrow = useCallback(
    (nextGrow: GrowAllocation) => {
      const neededPlots =
        nextGrow.crystal + nextGrow.fungus + nextGrow.mineral;
      const minLevel = Math.min(
        3,
        Math.max(config.levels.grow, Math.ceil(neededPlots / 3))
      );
      const nextLevels =
        minLevel !== config.levels.grow
          ? {
              ...config.levels,
              grow: minLevel,
              center: Math.max(config.levels.center, 5),
            }
          : config.levels;
      const nextCfg: WorkspaceConfig = {
        ...config,
        levels: nextLevels,
        grow: nextGrow,
      };
      setConfig(nextCfg, {
        label: "按养成缺口调配培养舱",
        undoNotice: `已按养成缺口将培养舱调整为「晶植 ${nextGrow.crystal} / 菌类 ${nextGrow.fungus} / 矿物 ${nextGrow.mineral}」并后台重算排班`,
      });
      runSolve(nextCfg);
    },
    [config, runSolve, setConfig]
  );

  const canUndo = history.past.length > 0;
  const canRedo = history.future.length > 0;
  const lastUndoLabel = canUndo
    ? history.past[history.past.length - 1].label
    : null;
  const nextRedoLabel = canRedo
    ? history.future[history.future.length - 1].label
    : null;

  const handleUndo = useCallback(() => {
    if (history.past.length === 0) return;
    const nextStore = undoHistory(history);
    const configChanged = nextStore.present.config !== history.present.config;
    setHistory(nextStore);
    setNotice(null);
    if (configChanged) {
      runSolve(nextStore.present.config);
    }
  }, [history, runSolve]);

  const handleRedo = useCallback(() => {
    if (history.future.length === 0) return;
    const nextStore = redoHistory(history);
    const configChanged = nextStore.present.config !== history.present.config;
    setHistory(nextStore);
    setNotice(null);
    if (configChanged) {
      runSolve(nextStore.present.config);
    }
  }, [history, runSolve]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
      const el = e.target as HTMLElement | null;
      if (
        el &&
        (el.tagName === "TEXTAREA" ||
          el.isContentEditable ||
          (el.tagName === "INPUT" &&
            (el as HTMLInputElement).type === "text"))
      ) {
        return;
      }
      const key = e.key.toLowerCase();
      if (key === "z" && !e.shiftKey) {
        if (canUndo) {
          e.preventDefault();
          handleUndo();
        }
      } else if ((key === "z" && e.shiftKey) || key === "y") {
        if (canRedo) {
          e.preventDefault();
          handleRedo();
        }
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [canUndo, canRedo, handleUndo, handleRedo]);

  const handleExportArchive = useCallback(() => {
    downloadJson("efkit-profile.json", buildEfkitArchive(history.present));
  }, [history.present]);

  const handleFileImport = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = "";
    if (!file) return;
    try {
      const text = await file.text();
      const { snapshot, label, summary } = parseImportedArchiveOrWorkspace(
        text,
        history.present
      );
      commitMutation(() => snapshot, { label, undoNotice: summary });
      setErrorMsg(null);
      runSolve(snapshot.config);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : "JSON 导入失败");
    }
  };

  const handleStartTour = () => {
    const launch = () =>
      startOnboardingTour({
        page: activeTool,
        setMobileConfigOpen,
        onComplete: () => setTourVersion((v) => v + 1),
      });

    if (activeTool === "dijiang" && activeDijiangTab !== "schedule") {
      setActiveDijiangTab("schedule");
      requestAnimationFrame(() => requestAnimationFrame(launch));
    } else {
      launch();
    }
  };

  const tourSeenForActive = useMemo(() => {
    void tourVersion;
    return hasSeenTour(activeTool);
  }, [activeTool, tourVersion]);

  const plannerSummary = useMemo(() => {
    const useBase = plannerState.includeBaseOutput !== false;
    const baseOpExpDaily = useBase
      ? (result?.production.op_exp_daily ?? 0)
      : 0;
    const baseWpExpDaily = useBase
      ? (result?.production.wp_exp_daily ?? 0)
      : 0;
    const growDailyEqHoursTotal = (result?.production.grow_items ?? []).reduce(
      (sum, item) => sum + item.eq_hours,
      0
    );
    return computePlannerSummary(
      { ...plannerState, inventory: sharedInventory },
      baseOpExpDaily,
      baseWpExpDaily,
      config.mfg,
      config.grow,
      Math.max(3, config.levels.grow * 3),
      growDailyEqHoursTotal
    );
  }, [
    plannerState,
    sharedInventory,
    result,
    config.mfg,
    config.grow,
    config.levels.grow,
  ]);

  const demandByItem = useMemo(
    () => selectDemandByItem(plannerSummary),
    [plannerSummary]
  );
  const plannedGoalsByOperator = useMemo(
    () => selectPlannedGoalsByOperator(plannerState.goals),
    [plannerState.goals]
  );
  const plannedOperatorNames = useMemo(
    () => new Set(plannerState.goals.map((g) => g.operatorName)),
    [plannerState.goals]
  );
  const operatorsByItem = useMemo(
    () => selectOperatorsByItem(plannerState.goals),
    [plannerState.goals]
  );
  const plannerWeaponIds = useMemo(
    () => selectPlannerWeaponIds(plannerState.goals),
    [plannerState.goals]
  );
  const rosterWeaponIds = useMemo(
    () => selectRosterWeaponIds(profileRoster),
    [profileRoster]
  );
  const resolvedOperatorCount = useMemo(
    () =>
      config.operators
        .map(resolveOperatorForSolver)
        .filter((x): x is OperatorInput => x !== null).length,
    [config.operators]
  );
  const totalOwnedRoster = useMemo(
    () => Object.values(profileRoster).filter((e) => e.owned).length,
    [profileRoster]
  );
  const activeLockCount = countActiveRoomLocks(config.locks);

  return (
    <div className="flex min-h-screen flex-col ef-canvas text-[var(--ink)]">
      <input
        ref={fileInputRef}
        type="file"
        accept=".json,application/json"
        className="hidden"
        onChange={handleFileImport}
      />

      {/* Top Action Bar */}
      <header className="sticky top-0 z-30 border-b border-[var(--border)] bg-[var(--surface)]/92 backdrop-blur-md">
        <div className="mx-auto flex max-w-[1440px] flex-wrap items-center justify-between gap-x-2.5 gap-y-1.5 px-3 py-2 sm:px-6 sm:py-2.5 md:flex-nowrap">
          <div className="order-1 flex shrink-0 items-center gap-2 sm:gap-2.5">
            <span
              className="h-5 w-1.5 shrink-0 bg-[var(--accent-bright)]"
              aria-hidden="true"
            />
            <span className="font-display-num text-lg font-bold tracking-wide text-[var(--ink)]">
              efkit
            </span>
            <span
              className="hidden h-3.5 w-px shrink-0 bg-[var(--border)] md:inline-block"
              aria-hidden="true"
            />
          </div>

          <nav
            data-tour="nav-architecture"
            aria-label="efkit 功能切换"
            className="order-3 flex w-full items-center gap-1.5 overflow-x-auto border-t border-[var(--border-subtle)] pt-1.5 no-scrollbar sm:gap-2 md:order-2 md:mr-auto md:w-auto md:overflow-visible md:border-t-0 md:pt-0"
          >
            {/* Group 1: Planning & Solver Tools */}
            <div className="inline-flex items-center rounded-md border border-[var(--border)] bg-[var(--surface-subtle)] p-0.5">
              {(
                [
                  ["dijiang", "帝江号排班", "排班", null],
                  [
                    "planner",
                    "养成规划",
                    "养成",
                    plannerSummary.activeGoalCount > 0
                      ? plannerSummary.activeGoalCount
                      : null,
                  ],
                  ["essence", "基质联刷", "基质", null],
                  ["combat", "连携排轴", "排轴", null],
                ] as const
              ).map(([toolId, desktopLabel, mobileLabel, badge]) => {
                const isActive = activeTool === toolId;
                return (
                  <button
                    key={toolId}
                    type="button"
                    aria-current={isActive ? "page" : undefined}
                    onClick={() => setActiveTool(toolId)}
                    className={`inline-flex shrink-0 items-center gap-1 whitespace-nowrap rounded-[4px] px-1.5 py-1 sm:px-2.5 text-xs transition-colors ${
                      isActive
                        ? "bg-[var(--surface)] font-semibold text-[var(--ink)] shadow-2xs"
                        : "font-medium text-[var(--ink-muted)] hover:text-[var(--ink)]"
                    }`}
                  >
                    <span className="hidden sm:inline">{desktopLabel}</span>
                    <span className="sm:hidden">{mobileLabel}</span>
                    {badge != null && (
                      <span className="rounded-xs bg-[var(--accent-bg)] px-1 text-[10px] font-bold tabular-nums text-[var(--ink)]">
                        {badge}
                      </span>
                    )}
                  </button>
                );
              })}
            </div>

            <span
              className="hidden h-3.5 w-px shrink-0 bg-[var(--border)] md:inline-block"
              aria-hidden="true"
            />

            {/* Group 2: Account Data Base Tables */}
            <div className="inline-flex items-center rounded-md border border-[var(--border)] bg-[var(--surface-subtle)] p-0.5">
              <span className="hidden px-1.5 text-[10px] font-semibold text-[var(--ink-muted)] lg:inline">
                底表
              </span>
              {(
                [
                  ["roster", "干员名册", "名册", totalOwnedRoster],
                  ["inventory", "材料仓库", "仓库", null],
                ] as const
              ).map(([toolId, desktopLabel, mobileLabel, badge]) => {
                const isActive = activeTool === toolId;
                return (
                  <button
                    key={toolId}
                    type="button"
                    aria-current={isActive ? "page" : undefined}
                    onClick={() => setActiveTool(toolId)}
                    className={`inline-flex shrink-0 items-center gap-1 whitespace-nowrap rounded-[4px] px-1.5 py-1 sm:px-2.5 text-xs transition-colors ${
                      isActive
                        ? "bg-[var(--surface)] font-semibold text-[var(--ink)] shadow-2xs"
                        : "font-medium text-[var(--ink-muted)] hover:text-[var(--ink)]"
                    }`}
                  >
                    <span className="hidden sm:inline">{desktopLabel}</span>
                    <span className="sm:hidden">{mobileLabel}</span>
                    {badge != null && (
                      <span className="hidden rounded-xs bg-[var(--surface)] px-1 text-[10px] font-semibold tabular-nums text-[var(--ink-muted)] sm:inline">
                        {badge}
                      </span>
                    )}
                  </button>
                );
              })}
            </div>

            {activeTool === "dijiang" && (
              <>
                <span
                  className="hidden h-3.5 w-px bg-[var(--border)] xl:inline-block"
                  aria-hidden="true"
                />
                <span className="hidden text-xs tabular-nums text-[var(--ink-muted)] xl:inline">
                  {resolvedOperatorCount} / {CATALOG.length} 名干员
                  <span
                    className="mx-2 inline-block h-3 w-px bg-[var(--border)] align-middle"
                    aria-hidden="true"
                  />
                  总控中枢 Lv.{config.levels.center}
                </span>
              </>
            )}
          </nav>

          <div className="order-2 flex shrink-0 items-center gap-1 sm:gap-1.5 md:order-3">
            {activeTool === "dijiang" && (
              <>
                <button
                  type="button"
                  onClick={handleApplyMaxedAll}
                  className="hidden xl:inline-flex items-center gap-1.5 rounded-md border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1.5 text-xs font-medium text-[var(--ink-secondary)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
                >
                  <Sparkles className="h-3.5 w-3.5 text-[var(--accent)]" />
                  全干员精四满级
                </button>

                <button
                  type="button"
                  data-tour="mobile-config"
                  onClick={() => setMobileConfigOpen(true)}
                  className="inline-flex lg:hidden h-8 items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--surface)] px-2 text-xs font-medium text-[var(--ink)] transition-colors hover:border-[var(--border-strong)]"
                >
                  <SlidersHorizontal className="h-3.5 w-3.5 text-[var(--ink-muted)]" />
                  <span>配置</span>
                  {activeLockCount > 0 && (
                    <span className="rounded-xs bg-[var(--accent-bright)] px-1 text-[10px] font-bold tabular-nums text-[var(--accent-ink)]">
                      {activeLockCount}
                    </span>
                  )}
                </button>
              </>
            )}

            {/* Global Undo / Redo */}
            <div
              role="group"
              aria-label="撤销与重做"
              className="inline-flex h-8 items-center divide-x divide-[var(--border)] overflow-hidden rounded-md border border-[var(--border)] bg-[var(--surface)]"
            >
              <button
                type="button"
                disabled={!canUndo}
                onClick={handleUndo}
                title={
                  lastUndoLabel
                    ? `撤销：${lastUndoLabel} (Ctrl+Z)`
                    : "暂无可撤销操作 (Ctrl+Z)"
                }
                aria-label={
                  lastUndoLabel ? `撤销：${lastUndoLabel}` : "撤销"
                }
                className="inline-flex h-full items-center gap-1 px-2 text-xs font-medium text-[var(--ink-secondary)] transition-colors hover:bg-[var(--surface-subtle)] hover:text-[var(--ink)] disabled:pointer-events-none disabled:opacity-35"
              >
                <Undo2 className="h-3.5 w-3.5" />
                <span className="hidden sm:inline">撤销</span>
              </button>
              <button
                type="button"
                disabled={!canRedo}
                onClick={handleRedo}
                title={
                  nextRedoLabel
                    ? `重做：${nextRedoLabel} (Ctrl+Shift+Z)`
                    : "暂无可重做操作 (Ctrl+Shift+Z)"
                }
                aria-label={
                  nextRedoLabel ? `重做：${nextRedoLabel}` : "重做"
                }
                className="inline-flex h-full w-7 items-center justify-center text-xs font-medium text-[var(--ink-secondary)] transition-colors hover:bg-[var(--surface-subtle)] hover:text-[var(--ink)] disabled:pointer-events-none disabled:opacity-35"
              >
                <Redo2 className="h-3.5 w-3.5" />
              </button>
            </div>

            {/* Page-Aware Interactive Guide */}
            <button
              type="button"
              onClick={handleStartTour}
              className="inline-flex relative h-8 items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--surface)] px-2 sm:px-2.5 text-xs font-medium text-[var(--ink-secondary)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
            >
              <Compass className="h-3.5 w-3.5 text-[var(--cat-clue)]" />
              <span>导引</span>
              {!tourSeenForActive && (
                <span
                  aria-hidden="true"
                  className="h-1.5 w-1.5 rounded-full bg-[var(--accent-bright)]"
                />
              )}
            </button>

            <button
              type="button"
              onClick={() => fileInputRef.current?.click()}
              className="hidden sm:inline-flex items-center gap-1.5 rounded-md border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1.5 text-xs font-medium text-[var(--ink-secondary)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
            >
              <Download className="h-3.5 w-3.5" />
              导入
            </button>
            <button
              type="button"
              onClick={handleExportArchive}
              className="hidden sm:inline-flex items-center gap-1.5 rounded-md border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1.5 text-xs font-medium text-[var(--ink-secondary)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
            >
              <Upload className="h-3.5 w-3.5" />
              导出
            </button>

            <button
              type="button"
              onClick={() => setDark((d) => !d)}
              aria-label="切换深浅色主题"
              className="flex h-8 w-8 items-center justify-center rounded-md border border-[var(--border)] bg-[var(--surface)] text-[var(--ink-muted)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
            >
              {dark ? <Sun className="h-4 w-4" /> : <Moon className="h-4 w-4" />}
            </button>

            {activeTool === "dijiang" && (
              <button
                type="button"
                data-tour="generate"
                disabled={solving || resolvedOperatorCount === 0}
                onClick={() => runSolve(config)}
                className="inline-flex h-8 items-center gap-1.5 rounded-md bg-[var(--accent-bright)] px-3 sm:px-3.5 text-xs font-bold text-[var(--accent-ink)] shadow-[inset_0_-1px_0_rgba(0,0,0,0.12)] transition-all hover:brightness-95 disabled:opacity-45"
              >
                <Play className="h-3.5 w-3.5 fill-current" />
                {solving ? "计算中..." : "生成排班"}
              </button>
            )}
          </div>
        </div>
      </header>

      {/* Main Content */}
      <main className="mx-auto w-full max-w-[1440px] flex-1 px-3 py-3.5 sm:px-6 sm:py-5">
        {errorMsg && (
          <div className="mb-4 flex items-center justify-between rounded-md border border-[var(--danger)]/35 bg-[var(--danger-bg)] px-3.5 py-2 text-xs font-medium text-[var(--danger)]">
            <span>{errorMsg}</span>
            <button
              type="button"
              onClick={() => setErrorMsg(null)}
              aria-label="关闭错误提示"
            >
              <X className="h-3.5 w-3.5" />
            </button>
          </div>
        )}
        {notice && (
          <div className="mb-4 flex flex-wrap items-center justify-between gap-2 rounded-md border border-[var(--ok)]/35 bg-[var(--ok-bg)] px-3.5 py-2 text-xs font-medium text-[var(--ok)]">
            <span>{notice}</span>
            <div className="flex items-center gap-2">
              {canUndo && (
                <button
                  type="button"
                  onClick={handleUndo}
                  className="inline-flex h-6 items-center gap-1 rounded border border-[var(--ok)]/40 bg-[var(--surface)] px-2 text-xs font-semibold text-[var(--ink)] transition-colors hover:border-[var(--border-strong)]"
                >
                  <RotateCcw className="h-3 w-3" />
                  撤销
                </button>
              )}
              <button
                type="button"
                onClick={() => setNotice(null)}
                aria-label="关闭通知"
              >
                <X className="h-3.5 w-3.5" />
              </button>
            </div>
          </div>
        )}

        {activeTool === "planner" ? (
          <UpgradePlanner
            state={plannerState}
            summary={plannerSummary}
            inventory={sharedInventory}
            roster={profileRoster}
            currentGrow={config.grow}
            essenceState={essenceState}
            onChangeState={setPlannerState}
            onChangeInventory={setSharedInventory}
            onGraduateGoal={handleGraduateGoal}
            onToggleWeaponEssenceGraduated={handleToggleWeaponEssenceGraduated}
            onToggleWeaponInEssenceList={handleToggleWeaponInEssenceList}
            onMergeWeaponsToEssenceList={handleMergeWeaponsToEssenceList}
            onApplyRecommendedGrow={handleApplyRecommendedGrow}
            onApplyRecommendedMfg={handleApplyRecommendedMfg}
          />
        ) : activeTool === "essence" ? (
          <EssenceRecommenderPage
            state={essenceState}
            onChangeState={setEssenceState}
            plannerWeaponIds={plannerWeaponIds}
            rosterWeaponIds={rosterWeaponIds}
            roster={profileRoster}
            plannedOperatorNames={plannedOperatorNames}
            onTogglePlanOperator={handleTogglePlanOperator}
          />
        ) : activeTool === "combat" ? (
          <CombatPlannerPage
            state={combatState}
            roster={profileRoster}
            onChangeState={setCombatState}
          />
        ) : activeTool === "roster" ? (
          <RosterPage
            roster={profileRoster}
            essenceState={essenceState}
            onChangeRoster={handleChangeRoster}
            plannedGoalsByOperator={plannedGoalsByOperator}
            onTogglePlanOperator={handleTogglePlanOperator}
            onToggleWeaponEssenceGraduated={handleToggleWeaponEssenceGraduated}
            onToggleWeaponInEssenceList={handleToggleWeaponInEssenceList}
          />
        ) : activeTool === "inventory" ? (
          <InventoryPage
            inventory={sharedInventory}
            onChangeInventory={setSharedInventory}
            demandByItem={demandByItem}
            operatorsByItem={operatorsByItem}
          />
        ) : (
          <DijiangPage
            config={config}
            onChangeConfig={setConfig}
            onChangeSolverOperators={handleChangeSolverOperators}
            onApplyMaxedAll={handleApplyMaxedAll}
            onOpenRosterPage={() => setActiveTool("roster")}
            onStartTour={handleStartTour}
            onTriggerImport={() => fileInputRef.current?.click()}
            onExportArchive={handleExportArchive}
            recommendedMfg={plannerSummary.recommendedMfg}
            recommendedGrow={plannerSummary.recommendedGrow}
            onApplyRecommendedMfg={handleApplyRecommendedMfg}
            onApplyRecommendedGrow={handleApplyRecommendedGrow}
            result={result}
            baseline={baseline}
            solving={solving}
            keepOtherRooms={keepOtherRooms}
            onRunSolve={runSolve}
            onRunManualEvaluate={runManualEvaluate}
            onRunQuickSnipe={runQuickSnipe}
            activeTab={activeDijiangTab}
            onChangeTab={setActiveDijiangTab}
            mobileConfigOpen={mobileConfigOpen}
            onChangeMobileConfigOpen={setMobileConfigOpen}
          />
        )}
      </main>

      {/* Site Footer */}
      <footer className="mt-10 border-t border-[var(--border)] bg-[var(--surface)]/75 backdrop-blur-xs">
        <div className="mx-auto flex max-w-[1440px] items-center justify-between gap-4 px-4 py-4 text-xs text-[var(--ink-muted)] sm:px-6">
          <div className="flex items-center gap-2 text-[var(--ink)]">
            <span
              aria-hidden="true"
              className="h-3 w-1 shrink-0 bg-[var(--accent-bright)]"
            />
            <span className="font-display-num text-sm font-bold tracking-wide">
              efkit
            </span>
          </div>
          <span>
            by{" "}
            <a
              href="https://github.com/so1ve"
              target="_blank"
              rel="noopener noreferrer"
              className="font-medium text-[var(--ink-secondary)] underline-offset-4 transition-colors hover:text-[var(--ink)] hover:underline"
            >
              Ray
            </a>
          </span>
        </div>
      </footer>
    </div>
  );
}
