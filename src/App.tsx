import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  Compass,
  Download,
  Moon,
  Redo2,
  RotateCcw,
  Sun,
  Undo2,
  Upload,
  X,
} from "lucide-react";
import { CombatPlannerPage } from "./components/CombatPlannerPage";
import { DijiangPage, type DijiangTab } from "./components/DijiangPage";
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
import type { CombatPlannerState } from "./lib/combat";
import {
  ESSENCE_CATALOG,
  type EssencePlannerState,
} from "./lib/essence-data";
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

function EfkitBrandMark({ className = "h-[22px] w-[22px]" }: { className?: string }) {
  return (
    <svg
      viewBox="0 0 24 24"
      fill="none"
      aria-hidden="true"
      className={`shrink-0 text-[var(--ink)] ${className}`}
    >
      <path
        d="M11.48 2.48Q12.00 2.18 12.52 2.48L19.62 6.58Q20.14 6.88 19.62 7.18L12.52 11.28Q12.00 11.58 11.48 11.28L4.38 7.18Q3.86 6.88 4.38 6.58Z"
        fill="var(--accent)"
      />
      <path
        d="M3.86 9.15Q3.86 8.55 4.38 8.85L10.76 12.53Q11.28 12.83 11.28 13.43L11.28 20.80Q11.28 21.40 10.76 21.10L4.38 17.42Q3.86 17.12 3.86 16.52Z"
        fill="currentColor"
      />
      <path
        d="M12.72 13.35Q12.72 12.83 13.17 12.57L19.69 8.81Q20.14 8.55 20.14 9.07L20.14 11.48Q20.14 12.00 19.69 12.26L13.17 16.02Q12.72 16.28 12.72 15.76Z"
        fill="currentColor"
      />
      <path
        d="M12.72 18.47Q12.72 17.95 13.17 17.69L19.69 13.92Q20.14 13.66 20.14 14.18L20.14 16.60Q20.14 17.12 19.69 17.38L13.17 21.14Q12.72 21.40 12.72 20.88Z"
        fill="currentColor"
      />
    </svg>
  );
}

function GitHubMark({ className = "h-4 w-4" }: { className?: string }) {
  return (
    <svg
      viewBox="0 0 24 24"
      fill="currentColor"
      aria-hidden="true"
      className={`shrink-0 ${className}`}
    >
      <path d="M12 .5a12 12 0 0 0-3.79 23.39c.6.11.82-.26.82-.58v-2.04c-3.34.73-4.04-1.61-4.04-1.61-.55-1.39-1.34-1.76-1.34-1.76-1.09-.75.08-.73.08-.73 1.21.08 1.85 1.24 1.85 1.24 1.07 1.84 2.81 1.31 3.5 1 .11-.78.42-1.31.76-1.61-2.67-.3-5.47-1.33-5.47-5.93 0-1.31.47-2.38 1.24-3.22-.13-.3-.54-1.52.12-3.18 0 0 1.01-.32 3.3 1.23a11.5 11.5 0 0 1 6.02 0c2.29-1.55 3.3-1.23 3.3-1.23.66 1.66.25 2.88.12 3.18.77.84 1.24 1.91 1.24 3.22 0 4.61-2.81 5.63-5.48 5.92.43.37.81 1.1.81 2.22v3.29c0 .32.22.7.83.58A12 12 0 0 0 12 .5Z" />
    </svg>
  );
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
      const saved =
        localStorage.getItem("efkit:theme") ??
        localStorage.getItem("dijiang:theme");
      return saved === "dark";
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
      localStorage.setItem("efkit:theme", dark ? "dark" : "light");
    } catch {
      // ignore
    }
  }, [dark]);

  useEffect(() => {
    const titles: Record<ActiveTool, string> = {
      dijiang: "帝江号排班 — efkit 终末地工具箱",
      planner: "养成规划 — efkit 终末地工具箱",
      essence: "武器基质联刷 — efkit 终末地工具箱",
      combat: "连携排轴与伤害计算 — efkit 终末地工具箱",
      roster: "干员名册 — efkit 终末地工具箱",
      inventory: "材料仓库 — efkit 终末地工具箱",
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
  const totalOwnedRoster = useMemo(
    () => Object.values(profileRoster).filter((e) => e.owned).length,
    [profileRoster]
  );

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
        <div className="mx-auto flex max-w-[1440px] flex-wrap items-center justify-between gap-x-3 gap-y-1.5 px-3 py-2 sm:px-6 sm:py-2.5 md:flex-nowrap">
          <a
            href={`#${activeTool}`}
            onClick={(e) => {
              e.preventDefault();
              window.scrollTo({ top: 0, behavior: "smooth" });
            }}
            className="order-1 flex shrink-0 items-center gap-2 rounded focus-visible:outline-1 focus-visible:outline-[var(--accent)]"
          >
            <EfkitBrandMark className="h-[22px] w-[22px]" />
            <span className="text-[16.5px] font-extrabold leading-none tracking-[-0.03em] text-[var(--ink)]">
              efkit
            </span>
          </a>

          <nav
            data-tour="nav-architecture"
            aria-label="efkit 功能切换"
            className="order-3 flex w-full items-center gap-1.5 overflow-x-auto border-t border-[var(--border-subtle)] pt-1.5 no-scrollbar sm:gap-2 md:order-2 md:mr-auto md:ml-1 md:w-auto md:overflow-visible md:border-t-0 md:pt-0"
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
                    className={`inline-flex h-7 shrink-0 items-center gap-1 whitespace-nowrap rounded-[4px] px-2 sm:px-2.5 text-xs transition-colors ${
                      isActive
                        ? "bg-[var(--surface)] font-semibold text-[var(--ink)] shadow-2xs ring-1 ring-[var(--border)]/70"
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

            {/* Group 2: Account Data Base Tables */}
            <div className="inline-flex items-center rounded-md border border-[var(--border)] bg-[var(--surface-subtle)] p-0.5">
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
                    className={`inline-flex h-7 shrink-0 items-center gap-1 whitespace-nowrap rounded-[4px] px-2 sm:px-2.5 text-xs transition-colors ${
                      isActive
                        ? "bg-[var(--surface)] font-semibold text-[var(--ink)] shadow-2xs ring-1 ring-[var(--border)]/70"
                        : "font-medium text-[var(--ink-muted)] hover:text-[var(--ink)]"
                    }`}
                  >
                    <span className="hidden sm:inline">{desktopLabel}</span>
                    <span className="sm:hidden">{mobileLabel}</span>
                    {badge != null && (
                      <span
                        className={`hidden rounded-xs px-1 text-[10px] font-semibold tabular-nums sm:inline ${
                          isActive
                            ? "bg-[var(--surface-subtle)] text-[var(--ink-secondary)]"
                            : "bg-[var(--surface)]/80 text-[var(--ink-muted)]"
                        }`}
                      >
                        {badge}
                      </span>
                    )}
                  </button>
                );
              })}
            </div>
          </nav>

          <div className="order-2 flex shrink-0 items-center gap-1 sm:gap-1.5 md:order-3">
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
              className="relative inline-flex h-8 items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--surface)] px-2 sm:px-2.5 text-xs font-medium text-[var(--ink-secondary)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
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
              className="hidden h-8 items-center gap-1.5 rounded-md border border-[var(--border)] bg-[var(--surface)] px-2.5 text-xs font-medium text-[var(--ink-secondary)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--ink)] sm:inline-flex"
            >
              <Download className="h-3.5 w-3.5" />
              <span>导入</span>
            </button>
            <button
              type="button"
              onClick={handleExportArchive}
              className="hidden h-8 items-center gap-1.5 rounded-md border border-[var(--border)] bg-[var(--surface)] px-2.5 text-xs font-medium text-[var(--ink-secondary)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--ink)] sm:inline-flex"
            >
              <Upload className="h-3.5 w-3.5" />
              <span>导出</span>
            </button>

            <a
              href="https://github.com/so1ve/efkit"
              target="_blank"
              rel="noopener noreferrer"
              aria-label="GitHub 开源仓库"
              title="GitHub 开源仓库 (so1ve/efkit)"
              className="flex h-8 w-8 items-center justify-center rounded-md border border-[var(--border)] bg-[var(--surface)] text-[var(--ink-muted)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
            >
              <GitHubMark className="h-4 w-4" />
            </a>

            <button
              type="button"
              onClick={() => setDark((d) => !d)}
              aria-label="切换深浅色主题"
              title={dark ? "切换为浅色主题" : "切换为深色主题"}
              className="flex h-8 w-8 items-center justify-center rounded-md border border-[var(--border)] bg-[var(--surface)] text-[var(--ink-muted)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
            >
              {dark ? <Sun className="h-4 w-4" /> : <Moon className="h-4 w-4" />}
            </button>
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
      <footer className="mt-10 border-t border-[var(--border)] bg-[var(--surface)]/85 backdrop-blur-xs">
        <div className="mx-auto flex max-w-[1440px] flex-col gap-3 px-4 py-5 text-xs text-[var(--ink-muted)] sm:px-6 md:flex-row md:items-center md:justify-between">
          <div className="space-y-1.5">
            <div className="flex flex-wrap items-center gap-2">
              <EfkitBrandMark className="h-5 w-5" />
              <span className="text-sm font-extrabold tracking-[-0.02em] text-[var(--ink)]">
                efkit
              </span>
              <span className="text-xs font-medium text-[var(--ink-secondary)]">
                明日方舟：终末地非官方工具箱
              </span>
            </div>
            <p className="max-w-3xl text-[11px] leading-relaxed text-[var(--ink-muted)]">
              非官方玩家同人工具，与鹰角网络（Hypergryph）、峘形山（Mountain Contour）及 Gryphline 无任何关联。游戏内干员图像、图标与数值文本等素材版权归原权利人所有；所有配置与档案仅保存在当前浏览器本地。
            </p>
            <p className="max-w-3xl text-[11px] leading-relaxed text-[var(--ink-muted)]">
              Credits / 致谢：部分实战配队构筑与循环排轴思路参考自 Bilibili 攻略创作者{" "}
              <a
                href="https://search.bilibili.com/all?keyword=YZ-%E6%9C%88%E5%92%92+%E7%BB%88%E6%9C%AB%E5%9C%B0"
                target="_blank"
                rel="noopener noreferrer"
                className="font-medium text-[var(--ink-secondary)] underline-offset-4 transition-colors hover:text-[var(--ink)] hover:underline"
              >
                @YZ-月咒
              </a>{" "}
              及终末地玩家社区测试整理。
            </p>
          </div>

          <div className="flex flex-wrap items-center gap-x-4 gap-y-1.5 text-xs md:shrink-0">
            <a
              href="https://github.com/so1ve/efkit"
              target="_blank"
              rel="noopener noreferrer"
              className="inline-flex items-center gap-1.5 font-medium text-[var(--ink-secondary)] underline-offset-4 transition-colors hover:text-[var(--ink)] hover:underline"
            >
              <GitHubMark className="h-3.5 w-3.5" />
              <span>GitHub 仓库</span>
            </a>
            <a
              href="https://github.com/so1ve/efkit/issues"
              target="_blank"
              rel="noopener noreferrer"
              className="font-medium text-[var(--ink-secondary)] underline-offset-4 transition-colors hover:text-[var(--ink)] hover:underline"
            >
              问题反馈
            </a>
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
        </div>
      </footer>
    </div>
  );
}
