import { snapshotClone } from "#lib/utils/snapshot.svelte";
import { PersistedState } from "runed";
import { toast } from "svelte-sonner";
import { createSafeLocalStorageWindow } from "#lib/domains/archive";
import { OPERATOR_META, type OperatorId } from "#lib/domains/operators/operators.gen";
import {
  getPlannerCatalog,
  hasPlannerWeapon,
  isPlannerCatalogLoaded,
} from "#lib/domains/planner/catalog";
import type { GoalPresetId } from "#lib/domains/planner/constants";
import {
  computeGoalCost,
  expToBooks,
  resolveGraduatedSpaceshipSkillNodes,
  selectOperatorsByItem,
  type ItemOperatorDemand,
} from "#lib/domains/planner/cost";
import {
  applyGoalPreset,
  createGoalForOperator,
  defaultPlannerState,
  resolveGoalWithRoster,
  sanitizeGoal,
  sanitizePlannerState,
  type PlannerState,
  type UpgradeGoal,
} from "#lib/domains/planner/goal";
import {
  computePlannerSummary,
  selectDemandByItem,
  type PlannerSummary,
} from "#lib/domains/planner/summary";
import {
  sanitizeProfileEntry,
  type OperatorProfileEntry,
} from "#lib/domains/roster/profile";
import type { CombatSquadPreset } from "#lib/domains/combat/presets";
import { createMemoizedJsonSerializer } from "#lib/utils/storage";
import { dijiangStore } from "./dijiang.svelte";
import { inventoryStore } from "./inventory.svelte";
import { rosterStore } from "./roster.svelte";

const HISTORY_CAPACITY = 40;

interface PlannerHistoryEntry {
  beforePlanner: PlannerState;
  afterPlanner: PlannerState;
  roster?: {
    operatorId: OperatorId;
    before: OperatorProfileEntry;
    after: OperatorProfileEntry;
  };
  inventory?: {
    before: Record<string, number>;
    after: Record<string, number>;
  };
}

class PlannerStore {
  private readonly storage = createSafeLocalStorageWindow({
    onStorageUnavailable: () => {
      if (typeof window !== "undefined") {
        toast.warning("本地存储不可用，养成规划已切换为仅内存模式（刷新后不保留）", {
          id: "efkit-storage-unavailable",
        });
      }
    },
  });

  private readonly persisted = new PersistedState<PlannerState>(
    "efkit:planner",
    defaultPlannerState(),
    {
      window: this.storage.window,
      serializer: createMemoizedJsonSerializer<PlannerState>({
        label: "养成规划",
        fallback: defaultPlannerState,
        sanitize: sanitizePlannerState,
      }),
    },
  );

  private undoStack = $state.raw<PlannerHistoryEntry[]>([]);
  private redoStack = $state.raw<PlannerHistoryEntry[]>([]);

  get isMemoryFallback(): boolean {
    return this.storage.state.memoryFallback;
  }

  get lastPersistError(): unknown {
    return this.storage.state.lastWriteError;
  }

  clearLastPersistError(): void {
    this.storage.state.clearLastWriteError();
  }

  get state(): PlannerState {
    return this.persisted.current;
  }

  get goals(): readonly UpgradeGoal[] {
    return this.persisted.current.goals;
  }

  get activeGoalCount(): number {
    return this.persisted.current.goals.filter((g) => g.enabled).length;
  }

  get plannedOperatorIds(): ReadonlySet<OperatorId> {
    return new Set(this.persisted.current.goals.map((g) => g.operatorId));
  }

  get plannedGoalsByOperator(): ReadonlyMap<OperatorId, UpgradeGoal> {
    const map = new Map<OperatorId, UpgradeGoal>();
    for (const g of this.persisted.current.goals) {
      map.set(g.operatorId, g);
    }
    return map;
  }

  get weaponIds(): string[] {
    const out: string[] = [];
    for (const g of this.persisted.current.goals) {
      if (!g.enabled || !g.includeWeapon) continue;
      const resolved = resolveGoalWithRoster(g, rosterStore.roster[g.operatorId]);
      if (resolved.weaponId) out.push(resolved.weaponId);
    }
    return out;
  }

  get canUndo(): boolean {
    return this.undoStack.length > 0;
  }

  get canRedo(): boolean {
    return this.redoStack.length > 0;
  }

  private pushHistory(entry: PlannerHistoryEntry): void {
    const next = [...this.undoStack, entry];
    this.undoStack =
      next.length > HISTORY_CAPACITY
        ? next.slice(next.length - HISTORY_CAPACITY)
        : next;
    this.redoStack = [];
  }

  undo(): void {
    if (this.undoStack.length === 0) return;
    const entry = this.undoStack[this.undoStack.length - 1];
    this.undoStack = this.undoStack.slice(0, -1);
    this.redoStack = [...this.redoStack, entry];
    if (entry.roster) {
      rosterStore.restoreEntry(entry.roster.operatorId, entry.roster.before);
    }
    if (entry.inventory) {
      inventoryStore.patchCounts(entry.inventory.before);
    }
    this.persisted.current = sanitizePlannerState(entry.beforePlanner);
  }

  redo(): void {
    if (this.redoStack.length === 0) return;
    const entry = this.redoStack[this.redoStack.length - 1];
    this.redoStack = this.redoStack.slice(0, -1);
    this.undoStack = [...this.undoStack, entry];
    if (entry.roster) {
      rosterStore.restoreEntry(entry.roster.operatorId, entry.roster.after);
    }
    if (entry.inventory) {
      inventoryStore.patchCounts(entry.inventory.after);
    }
    this.persisted.current = sanitizePlannerState(entry.afterPlanner);
  }

  /**
   * Hydrates goals created prior to planner catalog load (whose `weaponId` was `""`)
   * without creating a spurious undo history entry.
   */
  hydrateMissingWeaponIds(): void {
    if (!isPlannerCatalogLoaded()) return;
    const catalog = getPlannerCatalog();
    const cur = snapshotClone(this.persisted.current);
    let changed = false;
    const nextGoals = cur.goals.map((g) => {
      if (g.weaponId && hasPlannerWeapon(catalog, g.weaponId)) return g;
      const resolved = resolveGoalWithRoster(g, rosterStore.roster[g.operatorId]);
      if (resolved.weaponId && resolved.weaponId !== g.weaponId) {
        changed = true;
        return sanitizeGoal({ ...g, weaponId: resolved.weaponId });
      }
      return g;
    });
    if (changed) {
      this.persisted.current = sanitizePlannerState({ ...cur, goals: nextGoals });
    }
  }

  /**
   * Computes full planner summary on demand (only call on routes that have loaded planner-catalog.json).
   * Only consumes verified, non-stale Dijiang output.
   */
  computeSummary(): PlannerSummary | null {
    if (!isPlannerCatalogLoaded()) return null;
    const pl = this.persisted.current;
    const cfg = dijiangStore.config;
    const verified = dijiangStore.verifiedDailyOutput;
    return computePlannerSummary(pl, rosterStore.roster, inventoryStore.items, {
      baseOpExpDaily: verified?.opExpDaily ?? 0,
      baseWpExpDaily: verified?.wpExpDaily ?? 0,
      currentMfg: cfg.mfg,
      currentGrow: cfg.grow,
      growLevel: cfg.levels.grow,
      maxGrowPlots: cfg.levels.grow * 3,
      growDailyEqHoursByKind: verified ? verified.growDailyEqHoursByKind : null,
    });
  }

  computeDemandByItem(): Record<string, number> {
    const summary = this.computeSummary();
    return summary ? selectDemandByItem(summary) : {};
  }

  computeOperatorsByItem(): Record<string, ItemOperatorDemand[]> {
    if (!isPlannerCatalogLoaded()) return {};
    return selectOperatorsByItem(this.persisted.current.goals, rosterStore.roster);
  }

  private mutate(updater: (prev: PlannerState) => PlannerState): void {
    const before = snapshotClone(this.persisted.current);
    const after = sanitizePlannerState(updater(snapshotClone(before)));
    this.persisted.current = after;
    this.pushHistory({ beforePlanner: before, afterPlanner: after });
  }

  replaceState(next: PlannerState, options?: { recordHistory?: boolean }): void {
    const sanitized = sanitizePlannerState(next);
    if (options?.recordHistory) {
      const before = snapshotClone(this.persisted.current);
      this.persisted.current = sanitized;
      this.pushHistory({ beforePlanner: before, afterPlanner: sanitized });
      return;
    }
    this.persisted.current = sanitized;
    this.undoStack = [];
    this.redoStack = [];
  }

  setDailySanity(dailySanity: number): void {
    this.mutate((prev) => ({ ...prev, dailySanity }));
  }

  setIncludeBaseOutput(includeBaseOutput: boolean): void {
    this.mutate((prev) => ({ ...prev, includeBaseOutput }));
  }

  toggleOperator(operatorId: OperatorId, preferredWeaponId?: string): boolean {
    const name = OPERATOR_META[operatorId].name;
    const exists = this.persisted.current.goals.some((g) => g.operatorId === operatorId);
    if (exists) {
      this.mutate((prev) => ({
        ...prev,
        goals: prev.goals.filter((g) => g.operatorId !== operatorId),
      }));
      toast.info(`已将「${name}」移出养成规划队列`);
      return false;
    }

    const entry = rosterStore.roster[operatorId];
    const preset: GoalPresetId = entry && entry.owned && entry.elite >= 4 ? "grad_90" : "core_m3";
    const baseGoal = createGoalForOperator(operatorId, preset, entry);
    const goal =
      preferredWeaponId && baseGoal.weaponId !== preferredWeaponId
        ? sanitizeGoal({ ...baseGoal, includeWeapon: true, weaponId: preferredWeaponId })
        : baseGoal;

    this.mutate((prev) => ({ ...prev, goals: [goal, ...prev.goals] }));
    toast.success(`已将「${name}」加入养成规划队列`);
    return true;
  }

  addOperator(operatorId: OperatorId, preset: GoalPresetId = "core_m3", preferredWeaponId?: string): void {
    if (this.persisted.current.goals.some((g) => g.operatorId === operatorId)) return;
    const entry = rosterStore.roster[operatorId];
    const baseGoal = createGoalForOperator(operatorId, preset, entry);
    const goal =
      preferredWeaponId && baseGoal.weaponId !== preferredWeaponId
        ? sanitizeGoal({ ...baseGoal, includeWeapon: true, weaponId: preferredWeaponId })
        : baseGoal;
    this.mutate((prev) => ({ ...prev, goals: [goal, ...prev.goals] }));
  }

  importPresetSquad(preset: CombatSquadPreset): number {
    const existing = this.plannedOperatorIds;
    const toAdd: UpgradeGoal[] = [];
    for (const m of preset.members) {
      if (existing.has(m.operatorId)) continue;
      const entry = rosterStore.roster[m.operatorId];
      const goalPreset: GoalPresetId =
        entry && entry.owned && entry.elite >= 4 ? "grad_90" : "core_m3";
      const baseGoal = createGoalForOperator(m.operatorId, goalPreset, entry);
      toAdd.push(
        m.weaponId
          ? sanitizeGoal({ ...baseGoal, includeWeapon: true, weaponId: m.weaponId })
          : baseGoal,
      );
    }
    if (toAdd.length === 0) {
      toast.info(`「${preset.name}」成员均已在养成队列中`);
      return 0;
    }
    this.mutate((prev) => ({ ...prev, goals: [...toAdd, ...prev.goals] }));
    toast.success(`已从「${preset.name}」并入 ${toAdd.length} 名干员到养成队列`);
    return toAdd.length;
  }

  updateGoal(operatorId: OperatorId, patch: Partial<UpgradeGoal>): void {
    this.mutate((prev) => ({
      ...prev,
      goals: prev.goals.map((g) =>
        g.operatorId === operatorId ? sanitizeGoal({ ...g, ...patch, operatorId }) : g,
      ),
    }));
  }

  applyPresetToGoal(operatorId: OperatorId, preset: GoalPresetId): void {
    const entry = rosterStore.roster[operatorId];
    this.mutate((prev) => ({
      ...prev,
      goals: prev.goals.map((g) =>
        g.operatorId === operatorId ? applyGoalPreset(g, preset, entry) : g,
      ),
    }));
  }

  removeGoal(operatorId: OperatorId): void {
    this.mutate((prev) => ({
      ...prev,
      goals: prev.goals.filter((g) => g.operatorId !== operatorId),
    }));
  }

  reorderGoals(nextGoals: UpgradeGoal[]): void {
    this.mutate((prev) => ({ ...prev, goals: nextGoals }));
  }

  graduateGoal(operatorId: OperatorId): void {
    const goal = this.persisted.current.goals.find((g) => g.operatorId === operatorId);
    if (!goal) return;

    const beforePlanner = snapshotClone(this.persisted.current);
    const plainGoal = snapshotClone(goal);
    const prevEntry = snapshotClone(rosterStore.roster[operatorId]);
    const resolved = resolveGoalWithRoster(plainGoal, prevEntry);
    const cost = computeGoalCost(resolved, prevEntry);

    const nextSpaceshipNodes = resolveGraduatedSpaceshipSkillNodes(
      operatorId,
      resolved.targetElite,
      resolved.includeBaseSkills,
      prevEntry,
    );

    const nextEntry = sanitizeProfileEntry({
      ...prevEntry,
      id: operatorId,
      owned: true,
      elite: Math.max(prevEntry?.elite ?? 0, resolved.targetElite),
      level: Math.max(prevEntry?.level ?? 1, resolved.targetLevel),
      skills: [
        Math.max(prevEntry?.skills[0] ?? 1, resolved.targetSkills[0]),
        Math.max(prevEntry?.skills[1] ?? 1, resolved.targetSkills[1]),
        Math.max(prevEntry?.skills[2] ?? 1, resolved.targetSkills[2]),
        Math.max(prevEntry?.skills[3] ?? 1, resolved.targetSkills[3]),
      ],
      ...(resolved.includeWeapon && resolved.weaponId
        ? {
            weaponId: resolved.weaponId,
            weaponBreak: resolved.targetWeaponBreak,
            weaponLevel: resolved.targetWeaponLevel,
          }
        : {}),
      ...(nextSpaceshipNodes !== undefined
        ? { latestSpaceshipSkillNodes: nextSpaceshipNodes }
        : {}),
    });

    const deductions: Record<string, number> = {
      item_expcard_stage1_high: expToBooks(cost.combatExp),
      item_expcard_stage2_high: expToBooks(cost.cognitiveExp),
      item_weapon_expcard_high: expToBooks(cost.weaponExp),
      item_gold: Math.round((cost.tcreds / 10_000) * 10) / 10,
      ...cost.items,
    };

    const currentInv = snapshotClone(inventoryStore.items);
    const beforeInv: Record<string, number> = {};
    const afterInv: Record<string, number> = {};
    for (const [itemId, amount] of Object.entries(deductions)) {
      if (amount <= 0) continue;
      const prevCount = currentInv[itemId] ?? 0;
      const nextCount = Math.max(0, Math.round((prevCount - amount) * 10) / 10);
      if (prevCount !== nextCount) {
        beforeInv[itemId] = prevCount;
        afterInv[itemId] = nextCount;
      }
    }

    rosterStore.restoreEntry(operatorId, nextEntry);
    if (Object.keys(afterInv).length > 0) {
      inventoryStore.patchCounts(afterInv);
    }

    const afterPlanner = sanitizePlannerState({
      ...beforePlanner,
      goals: beforePlanner.goals.filter((g) => g.operatorId !== operatorId),
    });
    this.persisted.current = afterPlanner;

    this.pushHistory({
      beforePlanner,
      afterPlanner,
      roster: {
        operatorId,
        before: prevEntry,
        after: nextEntry,
      },
      ...(Object.keys(beforeInv).length > 0
        ? { inventory: { before: beforeInv, after: afterInv } }
        : {}),
    });

    toast.success(`「${OPERATOR_META[operatorId].name}」已达成目标，名册已更新并扣减库存`);
  }

  dispose(): void {
    this.undoStack = [];
    this.redoStack = [];
  }
}

export const plannerStore = new PlannerStore();

if (import.meta.hot) {
  import.meta.hot.dispose(() => {
    plannerStore.dispose();
  });
}
