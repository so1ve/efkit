import { useCallback, useEffect, useMemo, useRef, useState } from "react";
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
  Moon,
  Play,
  PieChart,
  Redo2,
  RotateCcw,
  SlidersHorizontal,
  Sparkles,
  Sun,
  Table2,
  Undo2,
  Upload,
  Users,
  X,
} from "lucide-react";
import { ClueDistributionPanel } from "./components/ClueDistributionPanel";
import { EssenceRecommenderPage } from "./components/EssenceRecommenderPage";
import { HelpTip } from "./components/HelpPopover";
import { InventoryPage } from "./components/InventoryPage";
import { MoodTimelineView } from "./components/MoodTimelineView";
import { OperatorAvatar } from "./components/OperatorAvatar";
import { QuickTweakBar } from "./components/QuickTweakBar";
import { RosterDrawer } from "./components/RosterDrawer";
import { RosterPage } from "./components/RosterPage";
import { ScheduleBoard } from "./components/ScheduleBoard";
import { UpgradePlanner } from "./components/UpgradePlanner";
import {
  ESSENCE_CATALOG,
  loadEssenceState,
  saveEssenceState,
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
  CATALOG,
  CATEGORY_LABELS,
  createMaxedRoster,
  resolveOperatorForSolver,
} from "./lib/game-data";
import {
  computeGoalCost,
  computePlannerSummary,
  loadPlannerState,
  sanitizeGoal,
  savePlannerState,
  type PlannerState,
  type UpgradeGoal,
} from "./lib/planner-data";
import {
  createDefaultProfileRoster,
  createGoalFromRosterEntry,
  loadProfileRoster,
  loadSharedInventory,
  mergeSolverEntriesIntoProfile,
  profileRosterToSolverEntries,
  sanitizeProfileEntry,
  saveProfileRoster,
  saveSharedInventory,
  type OperatorProfileEntry,
} from "./lib/profile";
import {
  downloadJson,
  loadWorkspace,
  parseImportedJson,
  saveWorkspace,
} from "./lib/storage";
import { hasSeenTour, startOnboardingTour } from "./lib/tour";
import type {
  Category,
  ClueSnipeMode,
  EvaluateInput,
  GrowAllocation,
  ManualRoomAssignment,
  MfgKind,
  OperatorInput,
  RoomLock,
  SolveInput,
  SolveOutput,
  WorkspaceConfig,
} from "./lib/types";

type ActiveTool = "dijiang" | "planner" | "essence" | "roster" | "inventory";
type ActiveTab = "schedule" | "mood" | "clues";

function readInitialTool(): ActiveTool {
  if (typeof window !== "undefined") {
    const h = window.location.hash;
    if (h === "#planner") return "planner";
    if (h === "#essence") return "essence";
    if (h === "#roster") return "roster";
    if (h === "#inventory") return "inventory";
  }
  return "dijiang";
}

const CAT_COLOR_VAR: Record<Category, string> = {
  clue: "var(--cat-clue)",
  op_exp: "var(--cat-op)",
  wp_exp: "var(--cat-wp)",
  grow: "var(--cat-grow)",
};

const CATALOG_RARITY = new Map(CATALOG.map((op) => [op.name, op.rarity]));

interface AppSnapshot {
  profileRoster: Record<string, OperatorProfileEntry>;
  sharedInventory: Record<string, number>;
  plannerState: PlannerState;
  essenceState: EssencePlannerState;
  config: WorkspaceConfig;
}

export function App() {
  const [history, setHistory] = useState<HistoryState<AppSnapshot>>(() => {
    const initRoster = loadProfileRoster();
    const initInv = loadSharedInventory();
    const initPlanner = loadPlannerState();
    const ws = loadWorkspace();
    const initConfig: WorkspaceConfig = {
      ...ws,
      operators: profileRosterToSolverEntries(initRoster),
    };
    const plWeapons = initPlanner.goals
      .filter((g) => g.enabled && g.includeWeapon && g.weaponId)
      .map((g) => g.weaponId);
    const rosWeapons = Object.values(initRoster)
      .filter((e) => e.owned && e.weaponId)
      .map((e) => e.weaponId);
    const fallbackBase =
      plWeapons.length > 0 ? plWeapons : rosWeapons.slice(0, 5);
    const fallbackUniq = [...new Set(fallbackBase)].filter(
      (id) => ESSENCE_CATALOG.weapons[id]
    );
    const initEssence = loadEssenceState(
      fallbackUniq.length > 0
        ? fallbackUniq
        : ["wpn_lance_0017", "wpn_sword_0006", "wpn_sword_0021"]
    );
    return createHistoryState({
      profileRoster: initRoster,
      sharedInventory: initInv,
      plannerState: initPlanner,
      essenceState: initEssence,
      config: initConfig,
    });
  });

  const { profileRoster, sharedInventory, plannerState, essenceState, config } =
    history.present;
  const [result, setResult] = useState<SolveOutput | null>(null);
  const [baseline, setBaseline] = useState<SolveOutput | null>(null);
  const [keepOtherRooms, setKeepOtherRooms] = useState(false);
  const [solving, setSolving] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [activeTool, setActiveTool] = useState<ActiveTool>(() => readInitialTool());
  const [activeTab, setActiveTab] = useState<ActiveTab>("schedule");
  const [selectedCurveRoom, setSelectedCurveRoom] = useState<string>("guest");
  const [rosterOpen, setRosterOpen] = useState(false);
  const [mobileConfigOpen, setMobileConfigOpen] = useState(false);
  const [advancedStrategyOpen, setAdvancedStrategyOpen] = useState<boolean>(
    () =>
      config.objective === "weighted" || config.cluePolicy.mode !== "balanced16"
  );
  const [tourVersion, setTourVersion] = useState(0);
  const tourSeenForActive = useMemo(() => {
    void tourVersion;
    return hasSeenTour(activeTool);
  }, [activeTool, tourVersion]);
  const [dark, setDark] = useState<boolean>(() => {
    try {
      return localStorage.getItem("dijiang:theme") === "dark";
    } catch {
      return false;
    }
  });

  const workerRef = useRef<Worker | null>(null);
  const workerBusyRef = useRef(false);
  const debounceTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const reqIdRef = useRef(0);
  const fileInputRef = useRef<HTMLInputElement | null>(null);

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
    const onHashChange = () => {
      setActiveTool(readInitialTool());
    };
    window.addEventListener("hashchange", onHashChange);
    return () => window.removeEventListener("hashchange", onHashChange);
  }, []);

  useEffect(() => {
    saveWorkspace(config);
  }, [config]);

  useEffect(() => {
    saveProfileRoster(profileRoster);
  }, [profileRoster]);

  useEffect(() => {
    saveSharedInventory(sharedInventory);
  }, [sharedInventory]);

  useEffect(() => {
    savePlannerState({ ...plannerState, inventory: sharedInventory });
  }, [plannerState, sharedInventory]);

  useEffect(() => {
    saveEssenceState(essenceState);
  }, [essenceState]);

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

  const updateProfileRosterAndSync = useCallback(
    (
      nextRoster: Record<string, OperatorProfileEntry>,
      meta?: MutationMeta
    ) => {
      commitMutation(
        (prev) => {
          const syncedGoals = prev.plannerState.goals.map((g) => {
            const nextEntry = nextRoster[g.operatorName];
            const prevEntry = prev.profileRoster[g.operatorName];
            if (
              !nextEntry?.owned ||
              JSON.stringify(nextEntry) === JSON.stringify(prevEntry)
            ) {
              return g;
            }
            return sanitizeGoal({
              ...g,
              curElite: nextEntry.elite,
              curLevel: nextEntry.level,
              curSkills: [...nextEntry.skills] as [
                number,
                number,
                number,
                number,
              ],
              ...(g.weaponId === nextEntry.weaponId
                ? {
                    curWeaponBreak: nextEntry.weaponBreak,
                    curWeaponLevel: nextEntry.weaponLevel,
                  }
                : {}),
              targetElite: Math.max(g.targetElite, nextEntry.elite),
              targetLevel: Math.max(g.targetLevel, nextEntry.level),
              targetSkills: [
                Math.max(g.targetSkills[0], nextEntry.skills[0]),
                Math.max(g.targetSkills[1], nextEntry.skills[1]),
                Math.max(g.targetSkills[2], nextEntry.skills[2]),
                Math.max(g.targetSkills[3], nextEntry.skills[3]),
              ],
              ...(g.weaponId === nextEntry.weaponId
                ? {
                    targetWeaponBreak: Math.max(
                      g.targetWeaponBreak,
                      nextEntry.weaponBreak
                    ),
                    targetWeaponLevel: Math.max(
                      g.targetWeaponLevel,
                      nextEntry.weaponLevel
                    ),
                  }
                : {}),
            });
          });

          return {
            ...prev,
            profileRoster: nextRoster,
            plannerState: {
              ...prev.plannerState,
              goals: syncedGoals,
            },
            config: {
              ...prev.config,
              operators: profileRosterToSolverEntries(nextRoster),
            },
          };
        },
        { label: "修改干员名册", ...meta }
      );
    },
    [commitMutation]
  );

  const plannerSummary = useMemo(() => {
    const useBase = plannerState.includeBaseOutput !== false;
    const baseOpExpDaily = useBase ? (result?.production.op_exp_daily ?? 0) : 0;
    const baseWpExpDaily = useBase ? (result?.production.wp_exp_daily ?? 0) : 0;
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
  }, [plannerState, sharedInventory, result, config.mfg, config.grow, config.levels.grow]);

  const demandByItem = useMemo(() => {
    const map: Record<string, number> = {};
    for (const row of [
      ...plannerSummary.materials.currencyExp,
      ...plannerSummary.materials.growCabin,
      ...plannerSummary.materials.dungeon,
      ...plannerSummary.materials.rare,
    ]) {
      if (row.gross > 0) map[row.item.id] = row.gross;
    }
    return map;
  }, [plannerSummary.materials]);

  const plannedGoalsByOperator = useMemo(() => {
    const map = new Map<string, UpgradeGoal>();
    for (const g of plannerState.goals) {
      if (!map.has(g.operatorName)) map.set(g.operatorName, g);
    }
    return map;
  }, [plannerState.goals]);

  const plannedOperatorNames = useMemo(
    () => new Set(plannerState.goals.map((g) => g.operatorName)),
    [plannerState.goals]
  );

  const operatorsByItem = useMemo(() => {
    const map: Record<string, Array<{ name: string; count: number }>> = {};
    const add = (itemId: string, name: string, rawCount: number) => {
      const count = Math.round(rawCount * 10) / 10;
      if (count <= 0) return;
      if (!map[itemId]) map[itemId] = [];
      const existing = map[itemId].find((x) => x.name === name);
      if (existing) {
        existing.count = Math.round((existing.count + count) * 10) / 10;
      } else {
        map[itemId].push({ name, count });
      }
    };
    for (const g of plannerState.goals) {
      if (!g.enabled) continue;
      const cost = computeGoalCost(g);
      add("item_gold", g.operatorName, cost.tcreds / 10_000);
      add("item_expcard_stage1_high", g.operatorName, Math.ceil(cost.combatExp / 10_000));
      add("item_expcard_stage2_high", g.operatorName, Math.ceil(cost.cognitiveExp / 10_000));
      if (g.includeWeapon) {
        add("item_weapon_expcard_high", g.operatorName, Math.ceil(cost.weaponExp / 10_000));
      }
      for (const [iid, cnt] of Object.entries(cost.items)) {
        add(iid, g.operatorName, cnt);
      }
    }
    for (const list of Object.values(map)) {
      list.sort((a, b) => b.count - a.count);
    }
    return map;
  }, [plannerState.goals]);

  const plannerWeaponIds = useMemo(
    () =>
      plannerState.goals
        .filter((g) => g.enabled && g.includeWeapon && g.weaponId)
        .map((g) => g.weaponId),
    [plannerState.goals]
  );

  const rosterWeaponIds = useMemo(
    () =>
      Object.values(profileRoster)
        .filter((e) => e.owned && e.weaponId)
        .map((e) => e.weaponId),
    [profileRoster]
  );

  const handleTogglePlanOperator = useCallback(
    (operatorName: string, preferredWeaponId?: string) => {
      const exists = plannerState.goals.some(
        (g) => g.operatorName === operatorName
      );
      if (exists) {
        setPlannerState(
          (prev) => ({
            ...prev,
            goals: prev.goals.filter((g) => g.operatorName !== operatorName),
          }),
          {
            label: `移出养成规划「${operatorName}」`,
            undoNotice: `已将「${operatorName}」移出养成规划队列`,
          }
        );
        return;
      }
      const entry = profileRoster[operatorName];
      const preset = entry && entry.elite >= 4 ? "grad_90" : "core_m3";
      const baseGoal = createGoalFromRosterEntry(operatorName, preset, entry);
      const goal =
        preferredWeaponId && baseGoal.weaponId !== preferredWeaponId
          ? sanitizeGoal({
              ...baseGoal,
              includeWeapon: true,
              weaponId: preferredWeaponId,
            })
          : baseGoal;
      setPlannerState(
        (prev) => ({
          ...prev,
          goals: [goal, ...prev.goals],
        }),
        {
          label: `将「${operatorName}」加入养成规划`,
          undoNotice: `已将「${operatorName}」加入养成规划队列`,
        }
      );
    },
    [plannerState.goals, profileRoster, setPlannerState]
  );

  const handleToggleWeaponEssenceGraduated = useCallback(
    (weaponId: string) => {
      const wName = ESSENCE_CATALOG.weapons[weaponId]?.name ?? weaponId;
      const isGrad = essenceState.graduatedWeaponIds.includes(weaponId);
      setEssenceState(
        (prev) => ({
          ...prev,
          graduatedWeaponIds: prev.graduatedWeaponIds.includes(weaponId)
            ? prev.graduatedWeaponIds.filter((id) => id !== weaponId)
            : [...prev.graduatedWeaponIds, weaponId],
          initialized: true,
        }),
        {
          label: isGrad
            ? `取消「${wName}」基质毕业`
            : `将「${wName}」标为基质已毕业`,
        }
      );
    },
    [essenceState.graduatedWeaponIds, setEssenceState]
  );

  const handleToggleWeaponInEssenceList = useCallback(
    (weaponId: string) => {
      const wName = ESSENCE_CATALOG.weapons[weaponId]?.name ?? weaponId;
      const inList = essenceState.selectedWeaponIds.includes(weaponId);
      setEssenceState(
        (prev) => ({
          ...prev,
          selectedWeaponIds: prev.selectedWeaponIds.includes(weaponId)
            ? prev.selectedWeaponIds.filter((id) => id !== weaponId)
            : [weaponId, ...prev.selectedWeaponIds],
          initialized: true,
        }),
        {
          label: inList
            ? `将「${wName}」移出基质联刷`
            : `将「${wName}」并入基质联刷`,
        }
      );
    },
    [essenceState.selectedWeaponIds, setEssenceState]
  );

  const handleMergeWeaponsToEssenceList = useCallback(
    (weaponIds: string[]) => {
      const missing = weaponIds.filter(
        (id) =>
          ESSENCE_CATALOG.weapons[id] &&
          !essenceState.selectedWeaponIds.includes(id)
      );
      if (missing.length === 0) return;
      setEssenceState(
        (prev) => ({
          ...prev,
          selectedWeaponIds: [
            ...new Set([...missing, ...prev.selectedWeaponIds]),
          ],
          initialized: true,
        }),
        {
          label: "批量并入专武基质联刷",
          undoNotice: `已将 ${missing.length} 把专武并入「基质联刷」（保留原有武器）`,
        }
      );
    },
    [essenceState.selectedWeaponIds, setEssenceState]
  );

  const handleGraduateGoal = useCallback(
    (goal: UpgradeGoal) => {
      const cost = computeGoalCost(goal);
      commitMutation(
        (prev) => {
          const prevEntry = prev.profileRoster[goal.operatorName];
          const nextEntry = sanitizeProfileEntry({
            ...prevEntry,
            name: goal.operatorName,
            owned: true,
            elite: Math.max(prevEntry?.elite ?? 0, goal.targetElite),
            level: Math.max(prevEntry?.level ?? 1, goal.targetLevel),
            skills: [
              Math.max(prevEntry?.skills[0] ?? 1, goal.targetSkills[0]),
              Math.max(prevEntry?.skills[1] ?? 1, goal.targetSkills[1]),
              Math.max(prevEntry?.skills[2] ?? 1, goal.targetSkills[2]),
              Math.max(prevEntry?.skills[3] ?? 1, goal.targetSkills[3]),
            ],
            ...(goal.includeWeapon
              ? {
                  weaponId: goal.weaponId,
                  weaponBreak: Math.max(
                    prevEntry?.weaponBreak ?? 0,
                    goal.targetWeaponBreak
                  ),
                  weaponLevel: Math.max(
                    prevEntry?.weaponLevel ?? 1,
                    goal.targetWeaponLevel
                  ),
                }
              : {}),
          });
          const nextRoster = {
            ...prev.profileRoster,
            [goal.operatorName]: nextEntry,
          };

          const nextInv = { ...prev.sharedInventory };
          const deduct = (itemId: string, amount: number) => {
            if (amount <= 0) return;
            const rem = Math.max(
              0,
              Math.round(((nextInv[itemId] ?? 0) - amount) * 10) / 10
            );
            if (rem <= 0) delete nextInv[itemId];
            else nextInv[itemId] = rem;
          };
          deduct("item_expcard_stage1_high", Math.ceil(cost.combatExp / 10_000));
          deduct("item_expcard_stage2_high", Math.ceil(cost.cognitiveExp / 10_000));
          deduct("item_weapon_expcard_high", Math.ceil(cost.weaponExp / 10_000));
          deduct("item_gold", Math.round((cost.tcreds / 10_000) * 10) / 10);
          for (const [iid, cnt] of Object.entries(cost.items)) {
            deduct(iid, cnt);
          }

          return {
            ...prev,
            profileRoster: nextRoster,
            sharedInventory: nextInv,
            plannerState: {
              ...prev.plannerState,
              goals: prev.plannerState.goals.filter((g) => g.id !== goal.id),
            },
            config: {
              ...prev.config,
              operators: profileRosterToSolverEntries(nextRoster),
            },
          };
        },
        {
          label: `达成「${goal.operatorName}」养成目标`,
          undoNotice: `「${goal.operatorName}」已达成目标，已同步至干员名册并扣减仓库库存`,
        }
      );
    },
    [commitMutation]
  );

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
        if (a === "米米诺") return -1;
        if (b === "米米诺") return 1;
        if (a === "小刻") return -1;
        if (b === "小刻") return 1;
        return (CATALOG_RARITY.get(b) ?? 4) - (CATALOG_RARITY.get(a) ?? 4);
      })
      .slice(0, 6);
  }, [ownedNames]);

  const ensureWorker = useCallback((cancelBusy = false) => {
    if (cancelBusy && workerBusyRef.current && workerRef.current) {
      workerRef.current.terminate();
      workerRef.current = null;
      workerBusyRef.current = false;
    }
    if (!workerRef.current) {
      workerRef.current = new Worker(
        new URL("./worker/solver.worker.ts", import.meta.url),
        { type: "module" }
      );
    }
    return workerRef.current;
  }, []);

  const buildKeepOtherLocks = useCallback((base: SolveOutput | null): RoomLock[] => {
    if (!base?.center) return [];
    const locks: RoomLock[] = [
      {
        room_key: "center",
        hour: base.center.hour,
        locked_a: [...base.center.a],
        locked_b: [...base.center.b],
      },
    ];
    for (const r of base.rooms) {
      if (r.room_key === "guest") continue;
      locks.push({
        room_key: r.room_key,
        hour: r.hour,
        locked_a: [...r.a],
        locked_b: [...r.b],
      });
    }
    return locks;
  }, []);

  const runSolve = useCallback(
    (cfg: WorkspaceConfig, overrideLocks?: RoomLock[]) => {
      const ops = cfg.operators
        .map(resolveOperatorForSolver)
        .filter((x): x is OperatorInput => x !== null);
      if (!ops.length) {
        setErrorMsg("当前干员名单为空，请先选择干员或点击「全员精四」");
        return;
      }
      const worker = ensureWorker(true);
      const id = ++reqIdRef.current;
      workerBusyRef.current = true;
      setSolving(true);
      setErrorMsg(null);

      const payload: SolveInput = {
        operators: ops,
        levels: cfg.levels,
        mfg: cfg.mfg,
        grow: cfg.grow,
        priority: cfg.priority,
        objective: cfg.objective,
        weights: cfg.weights,
        assist: cfg.assist,
        clue_policy: cfg.cluePolicy,
        locks: overrideLocks ?? cfg.locks,
        max_nodes: 2_000_000,
      };

      const isDailyBaseline = cfg.cluePolicy.snipe_clues.length === 0 && !overrideLocks;

      worker.onmessage = (event: MessageEvent<{ id: number; ok: boolean; result?: SolveOutput; error?: string }>) => {
        if (event.data.id !== reqIdRef.current) return;
        workerBusyRef.current = false;
        setSolving(false);
        if (!event.data.ok || !event.data.result) {
          setErrorMsg(event.data.error ?? "排班计算失败，请稍后重试");
          return;
        }
        if (!event.data.result.ok) {
          setErrorMsg(event.data.result.error ?? "未找到可行方案");
          return;
        }
        setResult(event.data.result);
        if (isDailyBaseline) {
          setBaseline(event.data.result);
        }
      };
      worker.onerror = () => {
        workerBusyRef.current = false;
        setSolving(false);
        setErrorMsg("排班计算遇到异常，请刷新页面重试");
      };
      worker.postMessage({ id, type: "solve", payload });
    },
    [ensureWorker]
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

  const runManualEvaluate = useCallback(
    (cfg: WorkspaceConfig, assignments: ManualRoomAssignment[]) => {
      const ops = cfg.operators
        .map(resolveOperatorForSolver)
        .filter((x): x is OperatorInput => x !== null);
      const worker = ensureWorker();
      const id = ++reqIdRef.current;
      setErrorMsg(null);

      const payload: EvaluateInput = {
        operators: ops,
        levels: cfg.levels,
        mfg: cfg.mfg,
        grow: cfg.grow,
        priority: cfg.priority,
        assist: cfg.assist,
        clue_policy: cfg.cluePolicy,
        assignments,
      };

      worker.onmessage = (event: MessageEvent<{ id: number; ok: boolean; result?: SolveOutput; error?: string }>) => {
        if (event.data.id !== reqIdRef.current) return;
        if (!event.data.ok || !event.data.result) {
          setErrorMsg(event.data.error ?? "实时评估失败");
          return;
        }
        if (!event.data.result.ok) {
          setErrorMsg(event.data.result.error ?? "方案不合法");
          return;
        }
        setResult(event.data.result);
      };
      worker.postMessage({ id, type: "evaluate", payload });
    },
    [ensureWorker]
  );

  // Auto-solve on mount and cleanly terminate the worker on unmount (React StrictMode safe).
  const initialConfigRef = useRef(config);
  useEffect(() => {
    runSolve(initialConfigRef.current);
    return () => {
      if (debounceTimerRef.current) clearTimeout(debounceTimerRef.current);
      reqIdRef.current += 1;
      workerBusyRef.current = false;
      workerRef.current?.terminate();
      workerRef.current = null;
      setSolving(false);
    };
  }, [runSolve]);

  // Facility level helpers obeying exact Endfield unlock ceilings
  const updateCenterLevel = (level: number) => {
    const maxMfg = level >= 4 ? 3 : level >= 2 ? 2 : 1;
    const maxGrow = level >= 5 ? 3 : level >= 3 ? 2 : level >= 2 ? 1 : 0;
    const maxGuest = level >= 5 ? 3 : level >= 4 ? 2 : level >= 3 ? 1 : 0;
    const nextGrowLv = Math.min(config.levels.grow, maxGrow);
    const maxPlots = nextGrowLv * 3;
    const grow = clampGrowPlots(config.grow, maxPlots);
    setConfig((prev) => ({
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

  const clampGrowPlots = (
    g: WorkspaceConfig["grow"],
    maxPlots: number
  ): WorkspaceConfig["grow"] => {
    let crystal = Math.min(g.crystal, maxPlots);
    let fungus = Math.min(g.fungus, maxPlots - crystal);
    let mineral = Math.min(g.mineral, maxPlots - crystal - fungus);
    return { crystal, fungus, mineral };
  };

  const maxMfgLv = config.levels.center >= 4 ? 3 : config.levels.center >= 2 ? 2 : 1;
  const maxGrowLv =
    config.levels.center >= 5 ? 3 : config.levels.center >= 3 ? 2 : config.levels.center >= 2 ? 1 : 0;
  const maxGuestLv =
    config.levels.center >= 5 ? 3 : config.levels.center >= 4 ? 2 : config.levels.center >= 3 ? 1 : 0;
  const maxPlots = config.levels.grow * 3;
  const usedPlots = config.grow.crystal + config.grow.fungus + config.grow.mineral;

  const movePriority = (idx: number, dir: -1 | 1) => {
    const target = idx + dir;
    if (target < 0 || target >= config.priority.length) return;
    const next = [...config.priority];
    [next[idx], next[target]] = [next[target], next[idx]];
    setConfig((prev) => ({ ...prev, priority: next }));
  };

  const handleExportArchive = () => {
    downloadJson("efkit-profile.json", {
      kind: "efkit-archive",
      version: 1,
      dijiang: config,
      roster: profileRoster,
      inventory: sharedInventory,
      planner: {
        goals: plannerState.goals,
        dailySanity: plannerState.dailySanity,
        includeBaseOutput: plannerState.includeBaseOutput,
      },
      essence: essenceState,
    });
  };

  const handleFileImport = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = "";
    if (!file) return;
    try {
      const text = await file.text();
      const raw = JSON.parse(text) as Record<string, unknown>;
      if (raw && typeof raw === "object" && raw.kind === "efkit-archive") {
        let nextCfg = config;
        if (raw.dijiang && typeof raw.dijiang === "object") {
          nextCfg = parseImportedJson(JSON.stringify(raw.dijiang), config).config;
        }
        let nextRoster = profileRoster;
        if (raw.roster && typeof raw.roster === "object") {
          nextRoster = createDefaultProfileRoster("maxed");
          for (const [name, val] of Object.entries(
            raw.roster as Record<string, Partial<OperatorProfileEntry>>
          )) {
            if (nextRoster[name]) {
              nextRoster[name] = sanitizeProfileEntry({ ...val, name });
            }
          }
          nextCfg = {
            ...nextCfg,
            operators: profileRosterToSolverEntries(nextRoster),
          };
        }
        const nextInv =
          raw.inventory && typeof raw.inventory === "object"
            ? (raw.inventory as Record<string, number>)
            : sharedInventory;
        let nextPlanner = plannerState;
        if (raw.planner && typeof raw.planner === "object") {
          const pl = raw.planner as Partial<PlannerState>;
          nextPlanner = {
            ...plannerState,
            goals: Array.isArray(pl.goals) ? pl.goals : plannerState.goals,
            dailySanity: Number(pl.dailySanity) || plannerState.dailySanity,
            includeBaseOutput: pl.includeBaseOutput !== false,
          };
        }
        let nextEssence = essenceState;
        if (raw.essence && typeof raw.essence === "object") {
          const es = raw.essence as Partial<EssencePlannerState>;
          if (Array.isArray(es.selectedWeaponIds)) {
            nextEssence = {
              selectedWeaponIds: es.selectedWeaponIds.filter(
                (id) => ESSENCE_CATALOG.weapons[id]
              ),
              graduatedWeaponIds: Array.isArray(es.graduatedWeaponIds)
                ? es.graduatedWeaponIds
                : [],
              mode: es.mode === "raw" ? "raw" : "engrave",
              initialized: true,
            };
          }
        }
        commitMutation(
          () => ({
            profileRoster: nextRoster,
            sharedInventory: nextInv,
            plannerState: nextPlanner,
            essenceState: nextEssence,
            config: nextCfg,
          }),
          {
            label: "导入 efkit 档案",
            undoNotice: "已导入 efkit 完整档案（名册、材料仓库、养成规划、基质与基建配置）",
          }
        );
        setErrorMsg(null);
        runSolve(nextCfg);
        return;
      }

      const { config: imported, summary } = parseImportedJson(text, config);
      commitMutation(
        (prev) => ({
          ...prev,
          profileRoster: mergeSolverEntriesIntoProfile(
            prev.profileRoster,
            imported.operators
          ),
          config: imported,
        }),
        { label: "导入排班配置", undoNotice: summary }
      );
      setErrorMsg(null);
      runSolve(imported);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : "JSON 导入失败");
    }
  };

  const handleToggleOperatorLock = (
    roomKey: RoomLock["room_key"],
    shift: "A" | "B",
    operatorName: string
  ) => {
    setConfig((prev) => {
      // Remove operator from any existing lock first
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
            (l) => l.hour != null || l.locked_a.length > 0 || l.locked_b.length > 0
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

  const handleToggleHourLock = (roomKey: RoomLock["room_key"], hour: number) => {
    setConfig((prev) => {
      const existing = prev.locks.find((l) => l.room_key === roomKey);
      if (existing) {
        const nextLocks = prev.locks
          .map((l) =>
            l.room_key === roomKey
              ? { ...l, hour: l.hour != null ? null : hour }
              : l
          )
          .filter(
            (l) => l.hour != null || l.locked_a.length > 0 || l.locked_b.length > 0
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
    if (assignments.length) runManualEvaluate(config, assignments);
  };

  const handleSwapOperator = (
    roomKey: string,
    shift: "A" | "B",
    oldName: string,
    newName: string
  ) => {
    if (oldName === newName) return;
    const assignments = buildCurrentAssignments();
    // If newName is currently in another slot, cleanly swap the two operators!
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
    runManualEvaluate(config, assignments);
  };

  const runQuickSnipe = (nextPolicy: WorkspaceConfig["cluePolicy"], nextKeep: boolean) => {
    const nextCfg: WorkspaceConfig = { ...config, cluePolicy: nextPolicy };
    setConfig(nextCfg);
    setKeepOtherRooms(nextKeep);
    if (debounceTimerRef.current) {
      clearTimeout(debounceTimerRef.current);
      debounceTimerRef.current = null;
    }
    if (nextPolicy.snipe_clues.length === 0) {
      // Cancel any in-flight snipe solve and restore baseline immediately!
      if (workerBusyRef.current && workerRef.current) {
        reqIdRef.current += 1;
        workerRef.current.terminate();
        workerRef.current = null;
        workerBusyRef.current = false;
        setSolving(false);
      }
      if (baseline) {
        setResult(baseline);
      } else {
        runSolve(nextCfg);
      }
      return;
    }
    const baseForLock = baseline ?? result;
    if (!baseline && result) {
      setBaseline(result);
    }
    const locksToUse = nextKeep ? buildKeepOtherLocks(baseForLock) : undefined;
    // Short 120ms debounce so rapid multi-clicks (e.g. 缺1 + 缺2 + 强捞) coalesce cleanly with zero UI lock!
    debounceTimerRef.current = setTimeout(() => {
      debounceTimerRef.current = null;
      runSolve(nextCfg, locksToUse);
    }, 120);
  };

  const handleToggleSnipeClue = (clueNum: number) => {
    const cur = config.cluePolicy.snipe_clues;
    const nextSnipe = cur.includes(clueNum)
      ? cur.filter((x) => x !== clueNum)
      : [...cur, clueNum].sort((a, b) => a - b);
    runQuickSnipe(
      { ...config.cluePolicy, snipe_clues: nextSnipe },
      nextSnipe.length === 0 ? false : keepOtherRooms
    );
  };

  const handleClearSnipe = () => {
    runQuickSnipe({ ...config.cluePolicy, snipe_clues: [] }, false);
  };

  const handleChangeSnipeMode = (mode: ClueSnipeMode) => {
    runQuickSnipe({ ...config.cluePolicy, snipe_mode: mode }, keepOtherRooms);
  };

  const handleToggleKeepOtherRooms = (keep: boolean) => {
    runQuickSnipe(config.cluePolicy, keep);
  };

  const activeLockCount = config.locks.reduce(
    (sum, l) => sum + l.locked_a.length + l.locked_b.length + (l.hour != null ? 1 : 0),
    0
  );

  useEffect(() => {
    if (!mobileConfigOpen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setMobileConfigOpen(false);
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [mobileConfigOpen]);

  const handleApplyRecommendedMfg = (nextMfg: [MfgKind, MfgKind]) => {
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
  };

  const handleApplyRecommendedGrow = (nextGrow: GrowAllocation) => {
    const neededPlots = nextGrow.crystal + nextGrow.fungus + nextGrow.mineral;
    const minLevel = Math.min(3, Math.max(config.levels.grow, Math.ceil(neededPlots / 3)));
    const nextLevels =
      minLevel !== config.levels.grow
        ? { ...config.levels, grow: minLevel, center: Math.max(config.levels.center, 5) }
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
  };

  const handleStartTour = () => {
    const launch = () =>
      startOnboardingTour({
        page: activeTool,
        setMobileConfigOpen,
        onComplete: () => setTourVersion((v) => v + 1),
      });

    if (activeTool === "dijiang" && activeTab !== "schedule") {
      setActiveTab("schedule");
      requestAnimationFrame(() => requestAnimationFrame(launch));
    } else {
      launch();
    }
  };

  const totalOwnedRoster = useMemo(
    () => Object.values(profileRoster).filter((e) => e.owned).length,
    [profileRoster]
  );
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
            onClick={() => setActiveTool("roster")}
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
          {plannerSummary.recommendedMfg && (
            <button
              type="button"
              onClick={() => handleApplyRecommendedMfg(plannerSummary.recommendedMfg!)}
              className="text-[11px] font-medium text-[var(--ink-secondary)] underline decoration-[var(--border-strong)] underline-offset-2 hover:text-[var(--ink)]"
            >
              按养成缺口设制造舱
            </button>
          )}
        </div>

        {/* Center Level */}
        <div className="flex items-center justify-between gap-2 text-xs">
          <span className="font-medium text-[var(--ink)]">总控中枢</span>
          <div
            role="group"
            aria-label="总控中枢等级"
            className="inline-flex items-center rounded-sm border border-[var(--border)] bg-[var(--surface-subtle)] p-0.5"
          >
            {[1, 2, 3, 4, 5].map((lv) => (
              <button
                key={lv}
                type="button"
                onClick={() => updateCenterLevel(lv)}
                className={`min-w-[30px] sm:min-w-[26px] rounded-[2px] px-1.5 py-1 sm:py-0.5 text-[11px] font-semibold tabular-nums transition-colors ${
                  config.levels.center === lv
                    ? "bg-[var(--ink)] text-[var(--surface)]"
                    : "text-[var(--ink-muted)] hover:text-[var(--ink)]"
                }`}
              >
                {lv}
              </button>
            ))}
          </div>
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
          <div
            role="group"
            aria-label="会客室等级"
            className="inline-flex items-center rounded-sm border border-[var(--border)] bg-[var(--surface-subtle)] p-0.5"
          >
            {Array.from({ length: maxGuestLv + 1 }, (_, lv) => (
              <button
                key={lv}
                type="button"
                onClick={() =>
                  setConfig((prev) => ({
                    ...prev,
                    levels: { ...prev.levels, guest: lv },
                  }))
                }
                className={`min-w-[32px] sm:min-w-[28px] rounded-[2px] px-1.5 py-1 sm:py-0.5 text-[11px] font-semibold tabular-nums transition-colors ${
                  config.levels.guest === lv
                    ? "bg-[var(--ink)] text-[var(--surface)]"
                    : "text-[var(--ink-muted)] hover:text-[var(--ink)]"
                }`}
              >
                {lv === 0 ? "关" : `Lv.${lv}`}
              </button>
            ))}
          </div>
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
              <div
                role="group"
                aria-label={`${label}等级`}
                className="inline-flex items-center rounded-sm border border-[var(--border)] bg-[var(--surface-subtle)] p-0.5"
              >
                {Array.from({ length: maxMfgLv }, (_, i) => i + 1).map((lv) => (
                  <button
                    key={lv}
                    type="button"
                    onClick={() =>
                      setConfig((prev) => ({
                        ...prev,
                        levels: { ...prev.levels, [key]: lv },
                      }))
                    }
                    className={`min-w-[34px] sm:min-w-[30px] rounded-[2px] px-1.5 py-1 sm:py-0.5 text-[11px] font-semibold tabular-nums transition-colors ${
                      config.levels[key] === lv
                        ? "bg-[var(--ink)] text-[var(--surface)]"
                        : "text-[var(--ink-muted)] hover:text-[var(--ink)]"
                    }`}
                  >
                    Lv.{lv}
                  </button>
                ))}
              </div>
            </div>
            <div className="grid grid-cols-2 rounded-sm border border-[var(--border)] bg-[var(--surface-subtle)] p-0.5">
              {(
                [
                  ["op_exp", "干员经验"],
                  ["wp_exp", "武器经验"],
                ] as [MfgKind, string][]
              ).map(([kind, text]) => (
                <button
                  key={kind}
                  type="button"
                  onClick={() =>
                    setConfig((prev) => {
                      const nextMfg: [MfgKind, MfgKind] = [...prev.mfg];
                      nextMfg[idx] = kind;
                      return { ...prev, mfg: nextMfg };
                    })
                  }
                  className={`rounded-[2px] py-1.5 sm:py-1 text-xs font-medium transition-colors ${
                    config.mfg[idx] === kind
                      ? "bg-[var(--surface)] text-[var(--ink)] font-semibold shadow-2xs"
                      : "text-[var(--ink-muted)] hover:text-[var(--ink)]"
                  }`}
                >
                  {text}
                </button>
              ))}
            </div>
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
            <div
              role="group"
              aria-label="培养舱等级"
              className="inline-flex items-center rounded-sm border border-[var(--border)] bg-[var(--surface-subtle)] p-0.5"
            >
              {Array.from({ length: maxGrowLv + 1 }, (_, lv) => (
                <button
                  key={lv}
                  type="button"
                  onClick={() =>
                    setConfig((prev) => ({
                      ...prev,
                      levels: { ...prev.levels, grow: lv },
                      grow: clampGrowPlots(prev.grow, lv * 3),
                    }))
                  }
                  className={`min-w-[32px] sm:min-w-[28px] rounded-[2px] px-1.5 py-1 sm:py-0.5 text-[11px] font-semibold tabular-nums transition-colors ${
                    config.levels.grow === lv
                      ? "bg-[var(--ink)] text-[var(--surface)]"
                      : "text-[var(--ink-muted)] hover:text-[var(--ink)]"
                  }`}
                >
                  {lv === 0 ? "关" : `Lv.${lv}`}
                </button>
              ))}
            </div>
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
                    <span className="text-[var(--ink-muted)]">{label}培养位</span>
                    <div className="inline-flex items-center rounded-sm border border-[var(--border)] bg-[var(--surface-subtle)]">
                      <button
                        type="button"
                        aria-label={`减少${label}培养位`}
                        disabled={val <= 0}
                        onClick={() =>
                          setConfig((prev) => ({
                            ...prev,
                            grow: { ...prev.grow, [field]: Math.max(0, val - 1) },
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
                          setConfig((prev) => ({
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
                  {plannerSummary.recommendedGrow && (
                    <button
                      type="button"
                      onClick={() =>
                        handleApplyRecommendedGrow(plannerSummary.recommendedGrow!)
                      }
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
          <h2 className="text-xs font-semibold text-[var(--ink)]">
            排班偏好
          </h2>
          <HelpTip title="排班目标怎么选">
            <p>
              <strong className="text-[var(--ink)]">按优先级排序</strong>：严格先把排第 1 的产出拉到最高，再在同等上限下依次拉满第 2、3、4 项。
            </p>
            <p>
              <strong className="text-[var(--ink)]">自定义权重</strong>：在下方「进阶策略微调」中按滑块比例综合平衡各项产出。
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
          <button
            type="button"
            role="switch"
            aria-label="启用好友助力"
            aria-checked={config.assist}
            onClick={() =>
              setConfig((prev) => ({ ...prev, assist: !prev.assist }))
            }
            className={`relative inline-flex h-5 w-9 shrink-0 items-center rounded-full transition-colors ${
              config.assist
                ? "bg-[var(--accent-bright)]"
                : "bg-[var(--border-strong)]/60"
            }`}
          >
            <span
              className={`inline-block h-3.5 w-3.5 rounded-full bg-[var(--surface)] shadow-xs transition-transform ${
                config.assist ? "translate-x-[18px]" : "translate-x-[3px]"
              }`}
            />
          </button>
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
              {/* Objective Mode */}
              <div className="grid grid-cols-2 rounded-sm border border-[var(--border)] bg-[var(--surface-subtle)] p-0.5">
                {(
                  [
                    ["lexicographic", "按优先级排序"],
                    ["weighted", "自定义权重"],
                  ] as const
                ).map(([mode, label]) => (
                  <button
                    key={mode}
                    type="button"
                    onClick={() =>
                      setConfig((prev) => ({ ...prev, objective: mode }))
                    }
                    className={`rounded-[2px] py-1.5 sm:py-1 text-xs font-medium transition-colors ${
                      config.objective === mode
                        ? "bg-[var(--surface)] text-[var(--ink)] font-semibold shadow-2xs"
                        : "text-[var(--ink-muted)] hover:text-[var(--ink)]"
                    }`}
                  >
                    {label}
                  </button>
                ))}
              </div>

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
                          setConfig((prev) => ({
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
                      setMobileConfigOpen(false);
                      setActiveTab("clues");
                    }}
                    className="text-[11px] font-medium text-[var(--ink-muted)] hover:text-[var(--ink)] hover:underline"
                  >
                    详细权重
                  </button>
                </div>
                <div className="grid grid-cols-2 rounded-sm border border-[var(--border)] bg-[var(--surface-subtle)] p-0.5">
                  <button
                    type="button"
                    onClick={() =>
                      setConfig((prev) => ({
                        ...prev,
                        cluePolicy: {
                          ...prev.cluePolicy,
                          mode: "balanced16",
                          weights: [1, 1, 1, 1, 1, 1, 0],
                        },
                      }))
                    }
                    className={`rounded-[2px] py-1.5 sm:py-1 text-xs font-medium transition-colors ${
                      config.cluePolicy.mode === "balanced16"
                        ? "bg-[var(--surface)] text-[var(--ink)] font-semibold shadow-2xs"
                        : "text-[var(--ink-muted)] hover:text-[var(--ink)]"
                    }`}
                  >
                    1–6 均衡（避 7）
                  </button>
                  <button
                    type="button"
                    onClick={() =>
                      setConfig((prev) => ({
                        ...prev,
                        cluePolicy: {
                          ...prev.cluePolicy,
                          mode: "balanced17",
                          weights: [1, 1, 1, 1, 1, 1, 1],
                        },
                      }))
                    }
                    className={`rounded-[2px] py-1.5 sm:py-1 text-xs font-medium transition-colors ${
                      config.cluePolicy.mode === "balanced17"
                        ? "bg-[var(--surface)] text-[var(--ink)] font-semibold shadow-2xs"
                        : "text-[var(--ink-muted)] hover:text-[var(--ink)]"
                    }`}
                  >
                    1–7 均衡
                  </button>
                </div>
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
                setConfig(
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
                  {resolvedOperators.length} / {CATALOG.length} 名干员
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
                {/* Desktop secondary actions */}
                <button
                  type="button"
                  onClick={() => {
                    const maxed = createDefaultProfileRoster("maxed");
                    const next: WorkspaceConfig = {
                      ...config,
                      operators: createMaxedRoster(),
                      levels: { center: 5, mfg1: 3, mfg2: 3, grow: 3, guest: 3 },
                    };
                    commitMutation(
                      (prev) => ({
                        ...prev,
                        profileRoster: maxed,
                        config: next,
                      }),
                      {
                        label: "全干员精四满级",
                        undoNotice: `已切换全 ${CATALOG.length} 名干员（含米米诺、小刻）精四满技能 + 全设施满级`,
                      }
                    );
                    runSolve(next);
                  }}
                  className="hidden xl:inline-flex items-center gap-1.5 rounded-md border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1.5 text-xs font-medium text-[var(--ink-secondary)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
                >
                  <Sparkles className="h-3.5 w-3.5 text-[var(--accent)]" />
                  全干员精四满级
                </button>

                {/* Mobile / Tablet Config Drawer Trigger */}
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

            {/* Global Undo / Redo — available on ALL 5 pages */}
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

            {/* Page-Aware Interactive Guide — available on ALL 5 pages */}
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
                disabled={solving || resolvedOperators.length === 0}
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

      {/* Main 2-Column Workbench */}
      <main className="mx-auto w-full max-w-[1440px] flex-1 px-3 py-3.5 sm:px-6 sm:py-5">
        {errorMsg && (
          <div className="mb-4 flex items-center justify-between rounded-md border border-[var(--danger)]/35 bg-[var(--danger-bg)] px-3.5 py-2 text-xs font-medium text-[var(--danger)]">
            <span>{errorMsg}</span>
            <button type="button" onClick={() => setErrorMsg(null)} aria-label="关闭错误提示">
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
        ) : activeTool === "roster" ? (
          <RosterPage
            roster={profileRoster}
            essenceState={essenceState}
            onChangeRoster={updateProfileRosterAndSync}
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
        <div className="grid grid-cols-1 gap-4 lg:gap-5 lg:grid-cols-12">
          {/* Desktop Left Configuration Rail */}
          <aside className="hidden lg:block lg:col-span-4 xl:col-span-3">
            <div className="rounded-md border border-[var(--border)] bg-[var(--surface)]">
              {configSections}
            </div>
          </aside>

          {/* Right Main Workspace */}
          <div className="space-y-3.5 sm:space-y-4 lg:col-span-8 xl:col-span-9">
            {/* Quick Temporary Clue Tweak Bar */}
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
                    <span className="mx-1.5 text-[var(--border-strong)]">/</span>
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
                        1–6 均衡 {result.clue_distribution.balance_score_1_6.toFixed(1)}%
                        <span className="mx-1.5 text-[var(--border-strong)]">/</span>
                        {result.clue_distribution.clue7_boosted ? "含7加成" : "已避7"}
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
                        <span key={g.kind} className="inline-flex items-baseline gap-0.5">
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
              <nav className="flex items-center gap-4 sm:gap-6" aria-label="视图切换">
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
                      onClick={() => setActiveTab(tab)}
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
                  <span className="mx-1.5 text-[var(--border-strong)]">/</span>
                  悬停右下角可锁定位置
                </span>
              )}
            </div>

            {/* Active View Content */}
            {!result || !result.center ? (
              <div className="rounded-md border border-[var(--border)] bg-[var(--surface)] p-10 text-center text-sm text-[var(--ink-muted)]">
                {solving ? "正在计算最优排班方案..." : "点击右上角「生成排班」查看推荐方案。"}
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
                  setActiveTab("mood");
                }}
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
                  setConfig(next);
                  runSolve(next);
                }}
              />
            )}
          </div>
        </div>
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
            <span className="font-display-num text-sm font-bold tracking-wide">efkit</span>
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

      {/* Mobile / Tablet Configuration Sheet */}
      {mobileConfigOpen && (
        <div
          className="fixed inset-0 z-40 flex items-end justify-center bg-black/50 backdrop-blur-[2px] sm:items-stretch sm:justify-end sm:p-3 lg:hidden"
          role="dialog"
          aria-modal="true"
          aria-label="排班配置"
          onClick={() => setMobileConfigOpen(false)}
        >
          <div
            onClick={(e) => e.stopPropagation()}
            className="flex max-h-[84dvh] w-full flex-col overflow-hidden rounded-t-2xl border-t border-[var(--border-strong)] bg-[var(--surface)] shadow-2xl sm:h-full sm:max-h-none sm:max-w-[380px] sm:rounded-lg sm:border"
          >
            {/* Mobile drag handle */}
            <div className="flex justify-center bg-[var(--surface-raised)] pt-2 pb-0.5 sm:hidden">
              <span
                aria-hidden="true"
                className="h-1 w-10 rounded-full bg-[var(--border-strong)]"
              />
            </div>

            <header className="flex items-center justify-between border-b border-[var(--border-subtle)] bg-[var(--surface-raised)] px-4 py-2.5 sm:py-3">
              <div className="flex items-center gap-2">
                <span
                  aria-hidden="true"
                  className="h-4 w-1 bg-[var(--accent-bright)]"
                />
                <span className="text-sm font-bold text-[var(--ink)]">排班配置</span>
              </div>
              <button
                type="button"
                aria-label="关闭配置抽屉"
                onClick={() => setMobileConfigOpen(false)}
                className="flex h-8 w-8 items-center justify-center rounded text-[var(--ink-muted)] hover:bg-[var(--surface-subtle)] hover:text-[var(--ink)]"
              >
                <X className="h-4 w-4" />
              </button>
            </header>

            <div className="flex-1 overflow-y-auto overscroll-contain">
              {/* Quick Tools Row inside Mobile Drawer */}
              <div className="grid grid-cols-2 gap-2 border-b border-[var(--border-subtle)] bg-[var(--surface-raised)]/60 p-3">
                <button
                  type="button"
                  onClick={() => {
                    const maxed = createDefaultProfileRoster("maxed");
                    const next: WorkspaceConfig = {
                      ...config,
                      operators: createMaxedRoster(),
                      levels: { center: 5, mfg1: 3, mfg2: 3, grow: 3, guest: 3 },
                    };
                    commitMutation(
                      (prev) => ({
                        ...prev,
                        profileRoster: maxed,
                        config: next,
                      }),
                      {
                        label: "全干员精四满级",
                        undoNotice: `已切换全 ${CATALOG.length} 名干员（含米米诺、小刻）精四满技能 + 全设施满级`,
                      }
                    );
                    setMobileConfigOpen(false);
                    runSolve(next);
                  }}
                  className="inline-flex h-9 items-center justify-center gap-1.5 rounded-md border border-[var(--border)] bg-[var(--surface)] px-2 text-xs font-medium text-[var(--ink)]"
                >
                  <Sparkles className="h-3.5 w-3.5 text-[var(--accent)]" />
                  全干员满级
                </button>
                <button
                  type="button"
                  onClick={handleStartTour}
                  className="inline-flex h-9 items-center justify-center gap-1.5 rounded-md border border-[var(--border)] bg-[var(--surface)] px-2 text-xs font-medium text-[var(--ink)]"
                >
                  <Compass className="h-3.5 w-3.5 text-[var(--cat-clue)]" />
                  新手引导
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setMobileConfigOpen(false);
                    fileInputRef.current?.click();
                  }}
                  className="inline-flex h-9 items-center justify-center gap-1.5 rounded-md border border-[var(--border)] bg-[var(--surface)] px-2 text-xs font-medium text-[var(--ink)]"
                >
                  <Download className="h-3.5 w-3.5" />
                  导入 JSON
                </button>
                <button
                  type="button"
                  onClick={handleExportArchive}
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
                  setMobileConfigOpen(false);
                  runSolve(config);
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
        onChangeOperators={(operators) => {
          commitMutation(
            (prev) => ({
              ...prev,
              profileRoster: mergeSolverEntriesIntoProfile(
                prev.profileRoster,
                operators
              ),
              config: { ...prev.config, operators },
            }),
            { label: "修改排班干员选择", coalesceKey: "roster-drawer" }
          );
        }}
        onTriggerImport={() => fileInputRef.current?.click()}
      />
    </div>
  );
}
