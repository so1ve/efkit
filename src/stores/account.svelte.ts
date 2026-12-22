import { goto } from "$app/navigation";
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
} from "#lib/account-store";
import { COMBAT_SQUAD_PRESETS, type CombatPlannerState } from "#lib/combat";
import { ESSENCE_CATALOG, type EssencePlannerState } from "#lib/essence-data";
import {
  applyHistoryUpdate,
  createHistoryState,
  redoHistory,
  undoHistory,
  type HistoryState,
  type MutationMeta,
} from "#lib/history";
import { OPERATOR_META, resolveOperatorId } from "#lib/operators.gen";
import {
  computePlannerSummary,
  type PlannerState,
  type UpgradeGoal,
} from "#lib/planner-data";
import type { OperatorProfileEntry } from "#lib/profile";
import { downloadJson } from "#lib/storage";
import { hasSeenTour, startOnboardingTour, type TourPage } from "#lib/tour";
import type { GrowAllocation, MfgKind, RosterEntry, WorkspaceConfig } from "#lib/types";
import { dijiangSolver } from "./dijiang-solver.svelte";

function readInitialDark(): boolean {
  if (typeof window === "undefined") return false;
  try {
    const saved =
      localStorage.getItem("efkit:theme") ??
      localStorage.getItem("dijiang:theme");
    return saved === "dark";
  } catch {
    return false;
  }
}

class AccountStore {
  history = $state<HistoryState<AppSnapshot>>(
    createHistoryState(loadInitialSnapshot())
  );
  errorMsg = $state<string | null>(null);
  notice = $state<string | null>(null);
  dark = $state<boolean>(readInitialDark());
  tourVersion = $state(0);

  snapshot = $derived(this.history.present);
  profileRoster = $derived(this.snapshot.profileRoster);
  sharedInventory = $derived(this.snapshot.sharedInventory);
  plannerState = $derived(this.snapshot.plannerState);
  essenceState = $derived(this.snapshot.essenceState);
  combatState = $derived(this.snapshot.combatState);
  config = $derived(this.snapshot.config);

  canUndo = $derived(this.history.past.length > 0);
  canRedo = $derived(this.history.future.length > 0);
  lastUndoLabel = $derived(
    this.history.past.length > 0
      ? this.history.past[this.history.past.length - 1].label
      : null
  );
  nextRedoLabel = $derived(
    this.history.future.length > 0
      ? this.history.future[this.history.future.length - 1].label
      : null
  );

  plannerSummary = $derived.by(() => {
    const useBase = this.plannerState.includeBaseOutput !== false;
    const baseOpExpDaily = useBase
      ? (dijiangSolver.result?.production.op_exp_daily ?? 0)
      : 0;
    const baseWpExpDaily = useBase
      ? (dijiangSolver.result?.production.wp_exp_daily ?? 0)
      : 0;
    const growDailyEqHoursTotal = (
      dijiangSolver.result?.production.grow_items ?? []
    ).reduce((sum, item) => sum + item.eq_hours, 0);
    return computePlannerSummary(
      { ...this.plannerState, inventory: this.sharedInventory },
      baseOpExpDaily,
      baseWpExpDaily,
      this.config.mfg,
      this.config.grow,
      Math.max(3, this.config.levels.grow * 3),
      growDailyEqHoursTotal
    );
  });

  demandByItem = $derived(selectDemandByItem(this.plannerSummary));
  plannedGoalsByOperator = $derived(
    selectPlannedGoalsByOperator(this.plannerState.goals)
  );
  plannedOperatorNames = $derived(
    new Set(this.plannerState.goals.map((g) => g.operatorName))
  );
  operatorsByItem = $derived(selectOperatorsByItem(this.plannerState.goals));
  plannerWeaponIds = $derived(selectPlannerWeaponIds(this.plannerState.goals));
  rosterWeaponIds = $derived(selectRosterWeaponIds(this.profileRoster));
  totalOwnedRoster = $derived(
    Object.values(this.profileRoster).filter((e) => e.owned).length
  );

  constructor() {
    dijiangSolver.setErrorHandler((msg) => {
      this.errorMsg = msg;
    });
  }

  private getPlainSnapshot(): AppSnapshot {
    return $state.snapshot(this.history.present) as AppSnapshot;
  }

  persistNow() {
    persistSnapshot(this.getPlainSnapshot());
  }

  commitMutation(
    updater: (prev: AppSnapshot) => AppSnapshot,
    meta?: MutationMeta
  ) {
    const plainHistory = $state.snapshot(this.history) as HistoryState<AppSnapshot>;
    this.history = applyHistoryUpdate(
      plainHistory,
      updater,
      meta?.label ?? "修改配置",
      meta?.coalesceKey
    );
    if (meta?.undoNotice) {
      this.notice = meta.undoNotice;
    }
  }

  setConfig(
    nextOrFn: WorkspaceConfig | ((prev: WorkspaceConfig) => WorkspaceConfig),
    meta?: MutationMeta
  ) {
    this.commitMutation(
      (prev) => ({
        ...prev,
        config: typeof nextOrFn === "function" ? nextOrFn(prev.config) : nextOrFn,
      }),
      { label: "修改帝江号配置", ...meta }
    );
  }

  setPlannerState(
    updater: (prev: PlannerState) => PlannerState,
    meta?: MutationMeta
  ) {
    this.commitMutation(
      (prev) => ({ ...prev, plannerState: updater(prev.plannerState) }),
      { label: "修改养成规划", ...meta }
    );
  }

  setSharedInventory(next: Record<string, number>, meta?: MutationMeta) {
    this.commitMutation(
      (prev) => ({ ...prev, sharedInventory: next }),
      { label: "修改材料库存", ...meta }
    );
  }

  setEssenceState(
    updater: (prev: EssencePlannerState) => EssencePlannerState,
    meta?: MutationMeta
  ) {
    this.commitMutation(
      (prev) => ({ ...prev, essenceState: updater(prev.essenceState) }),
      { label: "修改基质联刷", ...meta }
    );
  }

  setCombatState(
    updater: (prev: CombatPlannerState) => CombatPlannerState,
    meta?: MutationMeta
  ) {
    this.commitMutation(
      (prev) => ({ ...prev, combatState: updater(prev.combatState) }),
      { label: "修改连携排轴", ...meta }
    );
  }

  replaceCombatStateSilent(
    updater: (prev: CombatPlannerState) => CombatPlannerState
  ) {
    const cur = this.getPlainSnapshot();
    const nextCombat = updater(cur.combatState);
    if (nextCombat === cur.combatState) return;
    this.history = {
      ...this.history,
      present: { ...cur, combatState: nextCombat },
    };
  }

  updateRoster(
    nextRoster: Record<string, OperatorProfileEntry>,
    meta?: MutationMeta
  ) {
    this.commitMutation(
      (prev) => applyRosterUpdate(prev, nextRoster),
      { label: "修改干员名册", ...meta }
    );
  }

  updateSolverOperators(operators: RosterEntry[]) {
    this.commitMutation(
      (prev) => applySolverOperatorsUpdate(prev, operators),
      { label: "修改排班干员选择", coalesceKey: "roster-drawer" }
    );
  }

  applyMaxedAll() {
    const { snapshot, label, undoNotice } = applyMaxedAllPreset(
      this.getPlainSnapshot()
    );
    this.commitMutation(() => snapshot, { label, undoNotice });
    dijiangSolver.runSolve(snapshot.config);
  }

  togglePlanOperator(operatorName: string, preferredWeaponId?: string) {
    const { snapshot, added } = applyTogglePlanOperator(
      this.getPlainSnapshot(),
      operatorName,
      preferredWeaponId
    );
    this.commitMutation(() => snapshot, {
      label: added
        ? `将「${operatorName}」加入养成规划`
        : `移出养成规划「${operatorName}」`,
      undoNotice: added
        ? `已将「${operatorName}」加入养成规划队列`
        : `已将「${operatorName}」移出养成规划队列`,
    });
  }

  toggleWeaponEssenceGraduated(weaponId: string) {
    const wName = ESSENCE_CATALOG.weapons[weaponId]?.name ?? weaponId;
    const { snapshot, nowGraduated } = applyToggleEssenceGraduated(
      this.getPlainSnapshot(),
      weaponId
    );
    this.commitMutation(() => snapshot, {
      label: nowGraduated
        ? `将「${wName}」标为基质已毕业`
        : `取消「${wName}」基质毕业`,
    });
  }

  toggleWeaponInEssenceList(weaponId: string) {
    const wName = ESSENCE_CATALOG.weapons[weaponId]?.name ?? weaponId;
    const { snapshot, nowInList } = applyToggleEssenceSelected(
      this.getPlainSnapshot(),
      weaponId
    );
    this.commitMutation(() => snapshot, {
      label: nowInList
        ? `将「${wName}」并入基质联刷`
        : `将「${wName}」移出基质联刷`,
    });
  }

  mergeWeaponsToEssenceList(weaponIds: string[]) {
    const { snapshot, addedCount } = applyMergeEssenceSelected(
      this.getPlainSnapshot(),
      weaponIds
    );
    if (addedCount === 0) return;
    this.commitMutation(() => snapshot, {
      label: "批量并入专武基质联刷",
      undoNotice: `已将 ${addedCount} 把专武并入「基质联刷」（保留原有武器）`,
    });
  }

  graduateGoal(goal: UpgradeGoal) {
    const plainGoal = $state.snapshot(goal) as UpgradeGoal;
    this.commitMutation((prev) => applyGoalGraduation(prev, plainGoal), {
      label: `达成「${plainGoal.operatorName}」养成目标`,
      undoNotice: `「${plainGoal.operatorName}」已达成目标，已同步至干员名册并扣减仓库库存`,
    });
  }

  applyRecommendedMfg(nextMfg: [MfgKind, MfgKind]) {
    const cur = this.getPlainSnapshot().config;
    const nextCfg: WorkspaceConfig = { ...cur, mfg: [...nextMfg] as [MfgKind, MfgKind] };
    const label =
      nextMfg[0] === nextMfg[1]
        ? nextMfg[0] === "op_exp"
          ? "双干员经验"
          : "双武器经验"
        : "干员经验 + 武器经验";
    this.setConfig(nextCfg, {
      label: `将制造舱调为「${label}」`,
      undoNotice: `已将帝江号制造舱切换为「${label}」并后台重算排班`,
    });
    dijiangSolver.runSolve(nextCfg);
  }

  applyRecommendedGrow(nextGrow: GrowAllocation) {
    const cur = this.getPlainSnapshot().config;
    const neededPlots = nextGrow.crystal + nextGrow.fungus + nextGrow.mineral;
    const minLevel = Math.min(
      3,
      Math.max(cur.levels.grow, Math.ceil(neededPlots / 3))
    );
    const nextLevels =
      minLevel !== cur.levels.grow
        ? { ...cur.levels, grow: minLevel, center: Math.max(cur.levels.center, 5) }
        : cur.levels;
    const nextCfg: WorkspaceConfig = {
      ...cur,
      levels: nextLevels,
      grow: { ...nextGrow },
    };
    this.setConfig(nextCfg, {
      label: "按养成缺口调配培养舱",
      undoNotice: `已按养成缺口将培养舱调整为「晶植 ${nextGrow.crystal} / 菌类 ${nextGrow.fungus} / 矿物 ${nextGrow.mineral}」并后台重算排班`,
    });
    dijiangSolver.runSolve(nextCfg);
  }

  undo() {
    if (this.history.past.length === 0) return;
    const plain = $state.snapshot(this.history) as HistoryState<AppSnapshot>;
    const prevCfgJson = JSON.stringify(plain.present.config);
    const nextStore = undoHistory(plain);
    const configChanged = JSON.stringify(nextStore.present.config) !== prevCfgJson;
    this.history = nextStore;
    this.notice = null;
    if (configChanged) {
      dijiangSolver.runSolve(nextStore.present.config);
    }
  }

  redo() {
    if (this.history.future.length === 0) return;
    const plain = $state.snapshot(this.history) as HistoryState<AppSnapshot>;
    const prevCfgJson = JSON.stringify(plain.present.config);
    const nextStore = redoHistory(plain);
    const configChanged = JSON.stringify(nextStore.present.config) !== prevCfgJson;
    this.history = nextStore;
    this.notice = null;
    if (configChanged) {
      dijiangSolver.runSolve(nextStore.present.config);
    }
  }

  exportArchive() {
    downloadJson("efkit-profile.json", buildEfkitArchive(this.getPlainSnapshot()));
  }

  async importArchiveFile(file: File) {
    try {
      const text = await file.text();
      const { snapshot, label, summary } = parseImportedArchiveOrWorkspace(
        text,
        this.getPlainSnapshot()
      );
      this.commitMutation(() => snapshot, { label, undoNotice: summary });
      this.errorMsg = null;
      dijiangSolver.runSolve(snapshot.config);
    } catch (err) {
      this.errorMsg = err instanceof Error ? err.message : "JSON 导入失败";
    }
  }

  toggleDark() {
    this.dark = !this.dark;
  }

  hasSeenTourFor(page: TourPage): boolean {
    void this.tourVersion;
    return hasSeenTour(page);
  }

  startTour(page: TourPage) {
    const launch = () =>
      startOnboardingTour({
        page,
        setMobileConfigOpen: (open) => {
          dijiangSolver.mobileConfigOpen = open;
        },
        onComplete: () => {
          this.tourVersion += 1;
        },
      });
    if (page === "dijiang" && dijiangSolver.activeTab !== "schedule") {
      dijiangSolver.activeTab = "schedule";
      requestAnimationFrame(() => requestAnimationFrame(launch));
    } else {
      launch();
    }
  }

  inspectOperator(idOrName: string) {
    const id = resolveOperatorId(idOrName);
    if (!id) return;
    const meta = OPERATOR_META[id];
    void goto(`/operators/${meta.slug}`);
  }

  openCombatWithPreset(presetId: string) {
    const preset = COMBAT_SQUAD_PRESETS.find((p) => p.id === presetId);
    if (!preset) return;
    const roster = this.getPlainSnapshot().profileRoster;
    this.setCombatState(
      (prev) => ({
        ...prev,
        presetId: preset.id,
        pinnedMainControl: preset.pinnedMainControl,
        squad: preset.buildSquad(
          prev.progressionSource === "roster" ? roster : undefined
        ),
        derivedPolicies: {},
        customProgram: null,
      }),
      { label: `切换预设「${preset.name}」` }
    );
    void goto("/combat");
  }

  openCombatWithOperator(operatorName: string) {
    const inCurrentSquad = this.combatState.squad.some(
      (s) => s.operatorName === operatorName
    );
    if (inCurrentSquad) {
      void goto("/combat");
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
      this.openCombatWithPreset(candidates[0].id);
    } else {
      void goto("/combat");
    }
  }

  openPlannerForOperator(operatorName: string) {
    if (!this.plannedOperatorNames.has(operatorName)) {
      this.togglePlanOperator(operatorName);
    }
    void goto("/planner");
  }

  openRosterForOperator(operatorName: string) {
    void goto(`/roster?q=${encodeURIComponent(operatorName)}`);
  }

  openEssenceForWeapon(weaponId: string) {
    if (!this.essenceState.selectedWeaponIds.includes(weaponId)) {
      this.toggleWeaponInEssenceList(weaponId);
    }
    void goto(`/essence?focus=${encodeURIComponent(weaponId)}`);
  }

  openDijiang() {
    void goto("/");
  }
}

export const account = new AccountStore();
