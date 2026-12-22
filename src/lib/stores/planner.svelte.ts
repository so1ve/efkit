import { browser } from "$app/env";
import { snapshotClone } from "#lib/utils/snapshot.svelte";
import { PersistedState, StateHistory } from "runed";
import { toast } from "svelte-sonner";
import { OPERATOR_META, type OperatorId } from "#lib/domains/operators/operators.gen";
import { isPlannerCatalogLoaded } from "#lib/domains/planner/catalog";
import type { GoalPresetId } from "#lib/domains/planner/constants";
import {
  computeGoalCost,
  selectOperatorsByItem,
  type ItemOperatorDemand,
} from "#lib/domains/planner/cost";
import {
  applyGoalPreset,
  createGoalForOperator,
  defaultPlannerState,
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
import type { CombatSquadPreset } from "#lib/domains/combat/presets";
import { createMemoizedJsonSerializer } from "#lib/utils/storage";
import { dijiangStore } from "./dijiang.svelte";
import { inventoryStore } from "./inventory.svelte";
import { rosterStore } from "./roster.svelte";

class PlannerStore {
  private readonly persisted = new PersistedState<PlannerState>(
    "efkit:planner",
    defaultPlannerState(),
    {
      serializer: createMemoizedJsonSerializer<PlannerState>({
        label: "养成规划",
        fallback: defaultPlannerState,
        sanitize: sanitizePlannerState,
      }),
    },
  );

  private history: StateHistory<PlannerState> | null = null;
  private disposeHistoryRoot: (() => void) | null = null;

  constructor() {
    if (!browser) return;
    this.disposeHistoryRoot = $effect.root(() => {
      this.history = new StateHistory<PlannerState>(
        () => snapshotClone(this.persisted.current),
        (restored) => {
          this.persisted.current = sanitizePlannerState(restored);
        },
        { capacity: 40 },
      );
    });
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
    return this.persisted.current.goals
      .filter((g) => g.enabled && g.includeWeapon && g.weaponId)
      .map((g) => g.weaponId);
  }

  get canUndo(): boolean {
    return this.history?.canUndo ?? false;
  }

  get canRedo(): boolean {
    return this.history?.canRedo ?? false;
  }

  undo(): void {
    if (!this.canUndo) return;
    this.history?.undo();
  }

  redo(): void {
    if (!this.canRedo) return;
    this.history?.redo();
  }

  /**
   * Computes full planner summary on demand (only call on routes that have loaded planner-catalog.json).
   */
  computeSummary(): PlannerSummary | null {
    if (!isPlannerCatalogLoaded()) return null;
    const pl = this.persisted.current;
    const cfg = dijiangStore.config;
    const prod = dijiangStore.result?.production;
    const growDailyEqHoursTotal = (prod?.grow_items ?? []).reduce(
      (sum, item) => sum + item.eq_hours,
      0,
    );
    return computePlannerSummary(pl, rosterStore.roster, inventoryStore.items, {
      baseOpExpDaily: prod?.op_exp_daily ?? 0,
      baseWpExpDaily: prod?.wp_exp_daily ?? 0,
      currentMfg: cfg.mfg,
      currentGrow: cfg.grow,
      maxGrowPlots: Math.max(3, cfg.levels.grow * 3),
      growDailyEqHoursTotal,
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
    const prev = snapshotClone(this.persisted.current);
    this.persisted.current = sanitizePlannerState(updater(prev));
  }

  replaceState(next: PlannerState): void {
    this.persisted.current = sanitizePlannerState(next);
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
    const plainGoal = snapshotClone(goal);
    const prevEntry = rosterStore.roster[operatorId];
    const cost = computeGoalCost(plainGoal, prevEntry);

    rosterStore.updateEntry(operatorId, {
      owned: true,
      elite: Math.max(prevEntry?.elite ?? 0, plainGoal.targetElite),
      level: Math.max(prevEntry?.level ?? 1, plainGoal.targetLevel),
      skills: [
        Math.max(prevEntry?.skills[0] ?? 1, plainGoal.targetSkills[0]),
        Math.max(prevEntry?.skills[1] ?? 1, plainGoal.targetSkills[1]),
        Math.max(prevEntry?.skills[2] ?? 1, plainGoal.targetSkills[2]),
        Math.max(prevEntry?.skills[3] ?? 1, plainGoal.targetSkills[3]),
      ],
      ...(plainGoal.includeWeapon && plainGoal.weaponId
        ? {
            weaponId: plainGoal.weaponId,
            weaponBreak: Math.max(prevEntry?.weaponBreak ?? 0, plainGoal.targetWeaponBreak),
            weaponLevel: Math.max(prevEntry?.weaponLevel ?? 1, plainGoal.targetWeaponLevel),
          }
        : {}),
    });

    const deductions: Record<string, number> = {
      item_expcard_stage1_high: Math.ceil(cost.combatExp / 10_000),
      item_expcard_stage2_high: Math.ceil(cost.cognitiveExp / 10_000),
      item_weapon_expcard_high: Math.ceil(cost.weaponExp / 10_000),
      item_gold: Math.round((cost.tcreds / 10_000) * 10) / 10,
      ...cost.items,
    };
    inventoryStore.deductItems(deductions);
    this.removeGoal(operatorId);
    toast.success(`「${OPERATOR_META[operatorId].name}」已达成目标，名册已更新并扣减库存`);
  }

  dispose(): void {
    this.disposeHistoryRoot?.();
    this.disposeHistoryRoot = null;
  }
}

export const plannerStore = new PlannerStore();

if (import.meta.hot) {
  import.meta.hot.dispose(() => {
    plannerStore.dispose();
  });
}
