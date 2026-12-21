import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  BookOpen,
  Building2,
  Compass,
  Crosshair,
  Download,
  Moon,
  MoreHorizontal,
  Package,
  Redo2,
  RotateCcw,
  Sun,
  Swords,
  TrendingUp,
  Undo2,
  Upload,
  Users,
  X,
} from "lucide-react";
import { CombatPlannerPage } from "./components/CombatPlannerPage";
import { DijiangPage, type DijiangTab } from "./components/DijiangPage";
import { EssenceRecommenderPage } from "./components/EssenceRecommenderPage";
import { InventoryPage } from "./components/InventoryPage";
import { OperatorAtlasPage } from "./components/OperatorAtlasPage";
import { ResponsivePopover } from "./components/FloatingOverlay";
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
import { COMBAT_SQUAD_PRESETS, type CombatPlannerState } from "./lib/combat";
import { ALL_ATLAS_OPERATOR_IDS } from "./lib/operator-atlas";
import {
  OPERATOR_META,
  resolveOperatorId,
  type OperatorId,
} from "./lib/operators.gen";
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
  | "operators"
  | "roster"
  | "inventory";

function readInitialRoute(): { tool: ActiveTool; operatorId: OperatorId } {
  const defaultOp = ALL_ATLAS_OPERATOR_IDS[0] ?? "chr_9000_endmin";
  if (typeof window !== "undefined") {
    const h = window.location.hash;
    if (h === "#planner") return { tool: "planner", operatorId: defaultOp };
    if (h === "#essence") return { tool: "essence", operatorId: defaultOp };
    if (h === "#combat") return { tool: "combat", operatorId: defaultOp };
    if (h === "#roster") return { tool: "roster", operatorId: defaultOp };
    if (h === "#inventory") return { tool: "inventory", operatorId: defaultOp };
    if (h === "#operators" || h === "#operator") {
      return { tool: "operators", operatorId: defaultOp };
    }
    if (h.startsWith("#operators/") || h.startsWith("#operator/")) {
      const slug = decodeURIComponent(h.split("/")[1] ?? "").trim();
      const resolved = resolveOperatorId(slug);
      return { tool: "operators", operatorId: resolved ?? defaultOp };
    }
  }
  return { tool: "dijiang", operatorId: defaultOp };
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
    readInitialRoute().tool
  );
  const [selectedAtlasOperatorId, setSelectedAtlasOperatorId] =
    useState<OperatorId>(() => readInitialRoute().operatorId);
  const [rosterFocusOperator, setRosterFocusOperator] = useState<string | null>(
    null
  );
  const [essenceFocusWeaponId, setEssenceFocusWeaponId] = useState<
    string | null
  >(null);
  const [activeDijiangTab, setActiveDijiangTab] =
    useState<DijiangTab>("schedule");
  const [mobileConfigOpen, setMobileConfigOpen] = useState(false);
  const [mobileMoreOpen, setMobileMoreOpen] = useState(false);
  const [tourVersion, setTourVersion] = useState(0);
  const mobileMoreRef = useRef<HTMLButtonElement | null>(null);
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
    const atlasMeta = OPERATOR_META[selectedAtlasOperatorId];
    const titles: Record<ActiveTool, string> = {
      dijiang: "帝江号排班 — efkit 终末地工具箱",
      planner: "养成规划 — efkit 终末地工具箱",
      essence: "武器基质联刷 — efkit 终末地工具箱",
      combat: "连携排轴与伤害计算 — efkit 终末地工具箱",
      operators: `${atlasMeta?.name ?? "干员"} 图鉴 — efkit 终末地工具箱`,
      roster: "干员名册 — efkit 终末地工具箱",
      inventory: "材料仓库 — efkit 终末地工具箱",
    };
    document.title = titles[activeTool];
    if (typeof window !== "undefined") {
      const targetHash =
        activeTool === "operators" && atlasMeta
          ? `#operators/${atlasMeta.slug}`
          : `#${activeTool}`;
      if (
        window.location.hash !== targetHash &&
        (window.location.hash || activeTool !== "dijiang")
      ) {
        window.history.replaceState(null, "", targetHash);
      }
    }
  }, [activeTool, selectedAtlasOperatorId]);

  useEffect(() => {
    const onHashChange = () => {
      const next = readInitialRoute();
      setActiveTool(next.tool);
      if (next.tool === "operators") {
        setSelectedAtlasOperatorId(next.operatorId);
      }
    };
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

  const handleInspectOperator = useCallback((idOrName: string) => {
    const id = resolveOperatorId(idOrName);
    if (!id) return;
    setSelectedAtlasOperatorId(id);
    setActiveTool("operators");
    window.scrollTo({ top: 0, behavior: "instant" as ScrollBehavior });
  }, []);

  const handleOpenCombatWithPreset = useCallback(
    (presetId: string) => {
      const preset = COMBAT_SQUAD_PRESETS.find((p) => p.id === presetId);
      if (!preset) return;
      setCombatState(
        (prev) => ({
          ...prev,
          presetId: preset.id,
          pinnedMainControl: preset.pinnedMainControl,
          squad: preset.buildSquad(
            prev.progressionSource === "roster" ? profileRoster : undefined
          ),
          derivedPolicies: {},
          customProgram: null,
        }),
        { label: `切换预设「${preset.name}」` }
      );
      setActiveTool("combat");
      window.scrollTo({ top: 0, behavior: "instant" as ScrollBehavior });
    },
    [profileRoster, setCombatState]
  );

  const handleOpenCombatWithOperator = useCallback(
    (operatorName: string) => {
      const inCurrentSquad = combatState.squad.some(
        (s) => s.operatorName === operatorName
      );
      if (inCurrentSquad) {
        setActiveTool("combat");
        window.scrollTo({ top: 0, behavior: "instant" as ScrollBehavior });
        return;
      }
      const id = resolveOperatorId(operatorName);
      const candidates = COMBAT_SQUAD_PRESETS.filter((p) =>
        p.members.some((m) => (id ? m.operatorId === id : m.name === operatorName))
      ).sort((a, b) => {
        const aMain = a.pinnedMainControl === operatorName ? 1 : 0;
        const bMain = b.pinnedMainControl === operatorName ? 1 : 0;
        if (aMain !== bMain) return bMain - aMain;
        if (a.featured !== b.featured) return a.featured ? -1 : 1;
        return 0;
      });
      if (candidates[0]) {
        handleOpenCombatWithPreset(candidates[0].id);
      } else {
        setActiveTool("combat");
      }
    },
    [combatState.squad, handleOpenCombatWithPreset]
  );

  const handleOpenPlannerForOperator = useCallback(
    (operatorName: string) => {
      if (!plannedOperatorNames.has(operatorName)) {
        handleTogglePlanOperator(operatorName);
      }
      setActiveTool("planner");
      window.scrollTo({ top: 0, behavior: "instant" as ScrollBehavior });
    },
    [handleTogglePlanOperator, plannedOperatorNames]
  );

  const handleOpenRosterForOperator = useCallback((operatorName: string) => {
    setRosterFocusOperator(operatorName);
    setActiveTool("roster");
    window.scrollTo({ top: 0, behavior: "instant" as ScrollBehavior });
  }, []);

  const handleOpenEssenceForWeapon = useCallback(
    (weaponId: string) => {
      if (!essenceState.selectedWeaponIds.includes(weaponId)) {
        handleToggleWeaponInEssenceList(weaponId);
      }
      setEssenceFocusWeaponId(weaponId);
      setActiveTool("essence");
      window.scrollTo({ top: 0, behavior: "instant" as ScrollBehavior });
    },
    [essenceState.selectedWeaponIds, handleToggleWeaponInEssenceList]
  );

  const activeToolShortTitle: Record<ActiveTool, string> = {
    dijiang: "帝江号排班",
    planner: "养成规划",
    essence: "基质联刷",
    combat: "连携排轴",
    operators: "干员图鉴",
    roster: "干员名册",
    inventory: "材料仓库",
  };

  return (
    <div className="flex min-h-screen flex-col pb-[calc(3.6rem+env(safe-area-inset-bottom))] md:pb-0 ef-canvas text-[var(--ink)]">
      <input
        ref={fileInputRef}
        type="file"
        accept=".json,application/json"
        className="hidden"
        onChange={handleFileImport}
      />

      {/* Top Action Bar (Single-Row Compact on Mobile; Full Inline Nav on Desktop) */}
      <header className="sticky top-0 z-30 border-b border-[var(--border)] bg-[var(--surface)]/92 backdrop-blur-md">
        <div className="mx-auto flex h-11 max-w-[1440px] items-center justify-between gap-2 px-3 sm:h-auto sm:px-6 sm:py-2.5">
          <a
            href={`#${activeTool}`}
            onClick={(e) => {
              e.preventDefault();
              window.scrollTo({ top: 0, behavior: "smooth" });
            }}
            className="flex min-w-0 shrink-0 items-center gap-2 rounded focus-visible:outline-1 focus-visible:outline-[var(--accent)]"
          >
            <EfkitBrandMark className="h-5 w-5 sm:h-[22px] sm:w-[22px]" />
            <span className="text-[16px] font-extrabold leading-none tracking-[-0.03em] text-[var(--ink)] sm:text-[16.5px]">
              efkit
            </span>
            <span className="truncate rounded bg-[var(--surface-subtle)] px-1.5 py-0.5 text-[11px] font-bold text-[var(--ink-secondary)] md:hidden">
              {activeToolShortTitle[activeTool]}
            </span>
          </a>

          {/* Desktop Inline Tool Navigation (md and up) */}
          <nav
            data-tour="nav-architecture"
            aria-label="efkit 功能切换"
            className="mr-auto ml-1 hidden items-center gap-2 md:flex"
          >
            <div className="inline-flex items-center rounded-md border border-[var(--border)] bg-[var(--surface-subtle)] p-0.5">
              {(
                [
                  ["dijiang", "帝江号排班", null],
                  [
                    "planner",
                    "养成规划",
                    plannerSummary.activeGoalCount > 0
                      ? plannerSummary.activeGoalCount
                      : null,
                  ],
                  ["essence", "基质联刷", null],
                  ["combat", "连携排轴", null],
                ] as const
              ).map(([toolId, desktopLabel, badge]) => {
                const isActive = activeTool === toolId;
                return (
                  <button
                    key={toolId}
                    type="button"
                    aria-current={isActive ? "page" : undefined}
                    onClick={() => setActiveTool(toolId)}
                    className={`inline-flex h-7 shrink-0 items-center gap-1 whitespace-nowrap rounded-[4px] px-2.5 text-xs transition-colors ${
                      isActive
                        ? "bg-[var(--surface)] font-semibold text-[var(--ink)] shadow-2xs ring-1 ring-[var(--border)]/70"
                        : "font-medium text-[var(--ink-muted)] hover:text-[var(--ink)]"
                    }`}
                  >
                    <span>{desktopLabel}</span>
                    {badge != null && (
                      <span className="rounded-xs bg-[var(--accent-bg)] px-1 text-[10px] font-bold tabular-nums text-[var(--ink)]">
                        {badge}
                      </span>
                    )}
                  </button>
                );
              })}
            </div>

            <div className="inline-flex items-center rounded-md border border-[var(--border)] bg-[var(--surface-subtle)] p-0.5">
              {(
                [
                  ["operators", "干员图鉴", null],
                  ["roster", "干员名册", totalOwnedRoster],
                  ["inventory", "材料仓库", null],
                ] as const
              ).map(([toolId, desktopLabel, badge]) => {
                const isActive = activeTool === toolId;
                return (
                  <button
                    key={toolId}
                    type="button"
                    aria-current={isActive ? "page" : undefined}
                    onClick={() => setActiveTool(toolId)}
                    className={`inline-flex h-7 shrink-0 items-center gap-1 whitespace-nowrap rounded-[4px] px-2.5 text-xs transition-colors ${
                      isActive
                        ? "bg-[var(--surface)] font-semibold text-[var(--ink)] shadow-2xs ring-1 ring-[var(--border)]/70"
                        : "font-medium text-[var(--ink-muted)] hover:text-[var(--ink)]"
                    }`}
                  >
                    <span>{desktopLabel}</span>
                    {badge != null && (
                      <span
                        className={`rounded-xs px-1 text-[10px] font-semibold tabular-nums ${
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

          <div className="flex shrink-0 items-center gap-1 sm:gap-1.5">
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
                className="inline-flex h-full w-8 items-center justify-center text-xs font-medium text-[var(--ink-secondary)] transition-colors hover:bg-[var(--surface-subtle)] hover:text-[var(--ink)] disabled:pointer-events-none disabled:opacity-35 sm:w-7"
              >
                <Redo2 className="h-3.5 w-3.5" />
              </button>
            </div>

            {/* Page-Aware Interactive Guide */}
            <button
              type="button"
              onClick={handleStartTour}
              aria-label="功能导引"
              className="relative inline-flex h-8 items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--surface)] px-2 sm:px-2.5 text-xs font-medium text-[var(--ink-secondary)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
            >
              <Compass className="h-3.5 w-3.5 text-[var(--cat-clue)]" />
              <span className="hidden xs:inline sm:inline">导引</span>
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
              className="hidden h-8 w-8 items-center justify-center rounded-md border border-[var(--border)] bg-[var(--surface)] text-[var(--ink-muted)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--ink)] sm:flex"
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

            {/* Mobile Archive & More Menu (exposes Import / Export / GitHub on phones!) */}
            <div className="sm:hidden">
              <button
                ref={mobileMoreRef}
                type="button"
                aria-label="档案导入导出与更多"
                aria-expanded={mobileMoreOpen}
                onClick={() => setMobileMoreOpen((v) => !v)}
                className="flex h-8 w-8 items-center justify-center rounded-md border border-[var(--border)] bg-[var(--surface)] text-[var(--ink-secondary)] hover:text-[var(--ink)]"
              >
                <MoreHorizontal className="h-4 w-4" />
              </button>
              <ResponsivePopover
                open={mobileMoreOpen}
                title="档案管理与更多"
                anchorRef={mobileMoreRef}
                align="end"
                role="menu"
                onClose={() => setMobileMoreOpen(false)}
                panelClassName="w-48 p-1"
              >
                <div className="space-y-1">
                  <button
                    type="button"
                    onClick={() => {
                      setMobileMoreOpen(false);
                      fileInputRef.current?.click();
                    }}
                    className="flex min-h-10 w-full items-center gap-2.5 rounded px-3 py-2 text-left text-xs font-semibold text-[var(--ink)] hover:bg-[var(--surface-subtle)]"
                  >
                    <Download className="h-4 w-4 text-[var(--ink-secondary)]" />
                    <span>导入本地档案 (JSON)</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      setMobileMoreOpen(false);
                      handleExportArchive();
                    }}
                    className="flex min-h-10 w-full items-center gap-2.5 rounded px-3 py-2 text-left text-xs font-semibold text-[var(--ink)] hover:bg-[var(--surface-subtle)]"
                  >
                    <Upload className="h-4 w-4 text-[var(--ink-secondary)]" />
                    <span>导出本地档案 (JSON)</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      setMobileMoreOpen(false);
                      handleStartTour();
                    }}
                    className="flex min-h-10 w-full items-center gap-2.5 rounded px-3 py-2 text-left text-xs font-semibold text-[var(--ink)] hover:bg-[var(--surface-subtle)]"
                  >
                    <Compass className="h-4 w-4 text-[var(--cat-clue)]" />
                    <span>当前页面交互导引</span>
                  </button>
                  <a
                    href="https://github.com/so1ve/efkit"
                    target="_blank"
                    rel="noopener noreferrer"
                    onClick={() => setMobileMoreOpen(false)}
                    className="flex min-h-10 w-full items-center gap-2.5 rounded px-3 py-2 text-left text-xs font-semibold text-[var(--ink)] hover:bg-[var(--surface-subtle)]"
                  >
                    <GitHubMark className="h-4 w-4 text-[var(--ink-secondary)]" />
                    <span>GitHub 开源仓库</span>
                  </a>
                </div>
              </ResponsivePopover>
            </div>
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
            onInspectOperator={handleInspectOperator}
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
            onInspectOperator={handleInspectOperator}
            initialFocusWeaponId={essenceFocusWeaponId}
            onClearInitialFocusWeapon={() => setEssenceFocusWeaponId(null)}
          />
        ) : activeTool === "combat" ? (
          <CombatPlannerPage
            state={combatState}
            roster={profileRoster}
            onChangeState={setCombatState}
            onInspectOperator={handleInspectOperator}
          />
        ) : activeTool === "operators" ? (
          <OperatorAtlasPage
            selectedOperatorId={selectedAtlasOperatorId}
            roster={profileRoster}
            essenceState={essenceState}
            plannedGoalsByOperator={plannedGoalsByOperator}
            onSelectOperator={(id) => {
              setSelectedAtlasOperatorId(id);
              window.scrollTo({ top: 0, behavior: "smooth" });
            }}
            onTogglePlanOperator={handleTogglePlanOperator}
            onToggleWeaponEssenceGraduated={handleToggleWeaponEssenceGraduated}
            onToggleWeaponInEssenceList={handleToggleWeaponInEssenceList}
            onOpenCombatWithPreset={handleOpenCombatWithPreset}
            onOpenCombatWithOperator={handleOpenCombatWithOperator}
            onOpenRoster={handleOpenRosterForOperator}
            onOpenPlanner={handleOpenPlannerForOperator}
            onOpenEssenceForWeapon={handleOpenEssenceForWeapon}
            onOpenDijiang={() => {
              setActiveTool("dijiang");
              window.scrollTo({ top: 0, behavior: "instant" as ScrollBehavior });
            }}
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
            onInspectOperator={handleInspectOperator}
            initialSearchOperator={rosterFocusOperator}
            onClearInitialSearch={() => setRosterFocusOperator(null)}
          />
        ) : activeTool === "inventory" ? (
          <InventoryPage
            inventory={sharedInventory}
            onChangeInventory={setSharedInventory}
            demandByItem={demandByItem}
            operatorsByItem={operatorsByItem}
            onInspectOperator={handleInspectOperator}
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
            onInspectOperator={handleInspectOperator}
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

      {/* Fixed Thumb-Reachable 6-Tool Bottom Tab Bar on Mobile (< md) */}
      <nav
        data-tour="nav-architecture"
        data-testid="mobile-bottom-nav"
        aria-label="efkit 底部功能导航"
        className="fixed inset-x-0 bottom-0 z-40 border-t border-[var(--border-strong)] bg-[var(--surface)]/96 pb-[env(safe-area-inset-bottom)] backdrop-blur-md md:hidden"
      >
        <div className="grid h-[52px] grid-cols-7">
          {(
            [
              ["dijiang", "排班", Building2, null],
              [
                "planner",
                "养成",
                TrendingUp,
                plannerSummary.activeGoalCount > 0
                  ? plannerSummary.activeGoalCount
                  : null,
              ],
              ["essence", "基质", Crosshair, null],
              ["combat", "排轴", Swords, null],
              ["operators", "图鉴", BookOpen, null],
              ["roster", "名册", Users, null],
              ["inventory", "仓库", Package, null],
            ] as const
          ).map(([toolId, label, Icon, badge]) => {
            const isActive = activeTool === toolId;
            return (
              <button
                key={toolId}
                type="button"
                aria-current={isActive ? "page" : undefined}
                onClick={() => {
                  setActiveTool(toolId);
                  window.scrollTo({ top: 0, behavior: "instant" as ScrollBehavior });
                }}
                className={`relative flex flex-col items-center justify-center gap-0.5 transition-colors ${
                  isActive
                    ? "font-bold text-[var(--ink)]"
                    : "font-medium text-[var(--ink-muted)] active:text-[var(--ink)]"
                }`}
              >
                {isActive && (
                  <span
                    aria-hidden="true"
                    className="absolute inset-x-3 top-0 h-[2.5px] rounded-b-full bg-[var(--accent-bright)]"
                  />
                )}
                <span className="relative inline-flex items-center justify-center">
                  <Icon
                    className={`h-[17px] w-[17px] ${
                      isActive ? "stroke-[2.3]" : "stroke-[1.9]"
                    }`}
                  />
                  {badge != null && (
                    <span className="absolute -top-1.5 -right-3 rounded-full bg-[var(--accent-bright)] px-1 font-display-num text-[9.5px] leading-[13px] font-extrabold tabular-nums text-[var(--accent-ink)]">
                      {badge}
                    </span>
                  )}
                </span>
                <span className="text-[10.5px] leading-none">{label}</span>
              </button>
            );
          })}
        </div>
      </nav>
    </div>
  );
}
