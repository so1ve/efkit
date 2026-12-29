import { toast } from "svelte-sonner";
import type { CombatSquadPreset } from "#lib/domains/combat/presets";
import { OPERATOR_META, type OperatorId } from "#lib/domains/operators/operators.gen";
import {
  getForesightOperator,
  getPlannerCatalog,
  hasPlannerWeapon,
  isPlannerCatalogLoaded,
} from "#lib/domains/planner/catalog";
import type { ForesightStageId, GoalPresetId } from "#lib/domains/planner/constants";
import {
  computeGoalCost,
  goalCostToItemAmounts,
  resolveGraduatedSpaceshipSkillNodes,
  selectOperatorsByItem,
  type ItemOperatorDemand,
} from "#lib/domains/planner/cost";
import {
  applyGoalPreset,
  createForesightGoal,
  createGoalForOperator,
  defaultPlannerState,
  resolveGoalWithRoster,
  sanitizeForesightGoal,
  sanitizeGoal,
  sanitizePlannerState,
  type ForesightGoal,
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
import {
  resolveWeaponProgress,
  sanitizeWeaponProgressEntry,
  type WeaponProgressEntry,
} from "#lib/domains/roster/weapons";
import { snapshotClone } from "#lib/utils/snapshot.svelte";
import { createPersistedSlice } from "#lib/utils/storage";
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
  weapon?: {
    weaponId: string;
    before: WeaponProgressEntry | undefined;
    after: WeaponProgressEntry;
  };
  inventory?: {
    before: Record<string, number>;
    after: Record<string, number>;
  };
}

class PlannerStore {
  private readonly persisted = createPersistedSlice<PlannerState>({
    key: "efkit:planner",
    label: "养成规划",
    fallback: defaultPlannerState,
    sanitize: sanitizePlannerState,
  });

  private undoStack = $state.raw<PlannerHistoryEntry[]>([]);
  private redoStack = $state.raw<PlannerHistoryEntry[]>([]);

  readonly activeGoalCount = $derived.by(() => {
    let count = 0;
    for (const g of this.persisted.current.goals) {
      if (g.enabled) count++;
    }
    for (const fg of this.persisted.current.foresightGoals) {
      if (fg.enabled) count++;
    }
    return count;
  });

  readonly plannedOperatorIds: ReadonlySet<OperatorId> = $derived(
    new Set(this.persisted.current.goals.map((g) => g.operatorId)),
  );

  readonly plannedForesightIds: ReadonlySet<string> = $derived(
    new Set(this.persisted.current.foresightGoals.map((g) => g.charId)),
  );

  readonly plannedGoalsByOperator: ReadonlyMap<OperatorId, UpgradeGoal> = $derived.by(() => {
    const map = new Map<OperatorId, UpgradeGoal>();
    for (const g of this.persisted.current.goals) {
      map.set(g.operatorId, g);
    }
    return map;
  });

  readonly weaponIds = $derived.by(() => {
    const out: string[] = [];
    for (const g of this.persisted.current.goals) {
      if (!g.enabled || !g.includeWeapon) continue;
      const resolved = resolveGoalWithRoster(
        g,
        rosterStore.roster[g.operatorId],
        rosterStore.weapons,
      );
      if (resolved.weaponId) out.push(resolved.weaponId);
    }
    for (const fg of this.persisted.current.foresightGoals) {
      if (!fg.enabled || !fg.includeWeapon || !fg.weaponId) continue;
      out.push(fg.weaponId);
    }
    return out;
  });

  get isMemoryFallback(): boolean {
    return this.persisted.isMemoryFallback;
  }

  get lastPersistError(): unknown {
    return this.persisted.lastPersistError;
  }

  clearLastPersistError(): void {
    this.persisted.clearLastPersistError();
  }

  get state(): PlannerState {
    return this.persisted.current;
  }

  get goals(): readonly UpgradeGoal[] {
    return this.persisted.current.goals;
  }

  get foresightGoals(): readonly ForesightGoal[] {
    return this.persisted.current.foresightGoals;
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
    if (entry.weapon) {
      rosterStore.restoreWeapon(entry.weapon.weaponId, entry.weapon.before);
    }
    if (entry.inventory) {
      inventoryStore.patchCounts(entry.inventory.before);
    }
    this.persisted.current = sanitizePlannerState(entry.beforePlanner);
    if (entry.roster) {
      void dijiangStore.refreshIfStale();
    }
  }

  redo(): void {
    if (this.redoStack.length === 0) return;
    const entry = this.redoStack[this.redoStack.length - 1];
    this.redoStack = this.redoStack.slice(0, -1);
    this.undoStack = [...this.undoStack, entry];
    if (entry.roster) {
      rosterStore.restoreEntry(entry.roster.operatorId, entry.roster.after);
    }
    if (entry.weapon) {
      rosterStore.restoreWeapon(entry.weapon.weaponId, entry.weapon.after);
    }
    if (entry.inventory) {
      inventoryStore.patchCounts(entry.inventory.after);
    }
    this.persisted.current = sanitizePlannerState(entry.afterPlanner);
    if (entry.roster) {
      void dijiangStore.refreshIfStale();
    }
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
      const resolved = resolveGoalWithRoster(
        g,
        rosterStore.roster[g.operatorId],
        rosterStore.weapons,
      );
      if (resolved.weaponId && resolved.weaponId !== g.weaponId) {
        changed = true;
        return sanitizeGoal({ ...g, weaponId: resolved.weaponId });
      }
      return g;
    });
    const nextForesight: ForesightGoal[] = [];
    for (const fg of cur.foresightGoals) {
      const clean = sanitizeForesightGoal(fg);
      if (!clean) {
        changed = true;
        continue;
      }
      if (
        clean.weaponId !== fg.weaponId ||
        clean.includeWeapon !== fg.includeWeapon ||
        clean.stage !== fg.stage
      ) {
        changed = true;
      }
      nextForesight.push(clean);
    }
    if (changed) {
      this.persisted.current = sanitizePlannerState({
        ...cur,
        goals: nextGoals,
        foresightGoals: nextForesight,
      });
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
    return computePlannerSummary(
      pl,
      rosterStore.roster,
      inventoryStore.items,
      {
        baseOpExpDaily: verified?.opExpDaily ?? 0,
        baseWpExpDaily: verified?.wpExpDaily ?? 0,
        currentMfg: cfg.mfg,
        currentGrow: cfg.grow,
        growLevel: cfg.levels.grow,
        maxGrowPlots: cfg.levels.grow * 3,
        growDailyEqHoursByKind: verified ? verified.growDailyEqHoursByKind : null,
      },
      rosterStore.weapons,
    );
  }

  computeDemandByItem(): Record<string, number> {
    const summary = this.computeSummary();
    return summary ? selectDemandByItem(summary) : {};
  }

  computeOperatorsByItem(): Record<string, ItemOperatorDemand[]> {
    if (!isPlannerCatalogLoaded()) return {};
    return selectOperatorsByItem(
      this.persisted.current.goals,
      rosterStore.roster,
      rosterStore.weapons,
      this.persisted.current.foresightGoals,
    );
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
    const baseGoal = createGoalForOperator(operatorId, preset, entry, rosterStore.weapons);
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
    const baseGoal = createGoalForOperator(operatorId, preset, entry, rosterStore.weapons);
    const goal =
      preferredWeaponId && baseGoal.weaponId !== preferredWeaponId
        ? sanitizeGoal({ ...baseGoal, includeWeapon: true, weaponId: preferredWeaponId })
        : baseGoal;
    this.mutate((prev) => ({ ...prev, goals: [goal, ...prev.goals] }));
  }

  importSquadMembers(
    members: readonly { operatorId: OperatorId; weaponId?: string | null }[],
    sourceLabel: string,
  ): number {
    const existing = this.plannedOperatorIds;
    const seen = new Set<OperatorId>();
    const toAdd: UpgradeGoal[] = [];
    for (const m of members) {
      if (existing.has(m.operatorId) || seen.has(m.operatorId)) continue;
      seen.add(m.operatorId);
      const entry = rosterStore.roster[m.operatorId];
      const goalPreset: GoalPresetId =
        entry && entry.owned && entry.elite >= 4 ? "grad_90" : "core_m3";
      const baseGoal = createGoalForOperator(
        m.operatorId,
        goalPreset,
        entry,
        rosterStore.weapons,
      );
      toAdd.push(
        m.weaponId
          ? sanitizeGoal({ ...baseGoal, includeWeapon: true, weaponId: m.weaponId })
          : baseGoal,
      );
    }
    if (toAdd.length === 0) {
      toast.info(`「${sourceLabel}」成员均已在养成队列中`);
      return 0;
    }
    this.mutate((prev) => ({ ...prev, goals: [...toAdd, ...prev.goals] }));
    toast.success(`已从「${sourceLabel}」并入 ${toAdd.length} 名干员到养成队列`);
    return toAdd.length;
  }

  importPresetSquad(preset: CombatSquadPreset): number {
    return this.importSquadMembers(preset.members, preset.name);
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
        g.operatorId === operatorId
          ? applyGoalPreset(g, preset, entry, rosterStore.weapons)
          : g,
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

  clearAllGoals(): void {
    this.mutate((prev) => ({ ...prev, goals: [], foresightGoals: [] }));
  }

  toggleForesightOperator(
    charId: string,
    preferredWeaponId?: string,
    stage: ForesightStageId = 4,
  ): boolean {
    const op = isPlannerCatalogLoaded() ? getForesightOperator(charId) : undefined;
    const label = op?.name ?? charId;
    const exists = this.persisted.current.foresightGoals.some((g) => g.charId === charId);
    if (exists) {
      this.mutate((prev) => ({
        ...prev,
        foresightGoals: prev.foresightGoals.filter((g) => g.charId !== charId),
      }));
      toast.info(`已将前瞻干员「${label}」移出养成队列`);
      return false;
    }
    const created = createForesightGoal(charId, preferredWeaponId, stage);
    if (!created) return false;
    this.mutate((prev) => ({
      ...prev,
      foresightGoals: [created, ...prev.foresightGoals],
    }));
    toast.success(`已将前瞻干员「${label}」加入养成队列`);
    return true;
  }

  updateForesightGoal(charId: string, patch: Partial<ForesightGoal>): void {
    this.mutate((prev) => ({
      ...prev,
      foresightGoals: prev.foresightGoals
        .map((g) =>
          g.charId === charId
            ? sanitizeForesightGoal({ ...g, ...patch, charId })
            : g,
        )
        .filter((g): g is ForesightGoal => g !== null),
    }));
  }

  removeForesightGoal(charId: string): void {
    this.mutate((prev) => ({
      ...prev,
      foresightGoals: prev.foresightGoals.filter((g) => g.charId !== charId),
    }));
  }

  graduateGoal(operatorId: OperatorId): void {
    const goal = this.persisted.current.goals.find((g) => g.operatorId === operatorId);
    if (!goal) return;

    const beforePlanner = snapshotClone(this.persisted.current);
    const plainGoal = snapshotClone(goal);
    const prevEntry = snapshotClone(rosterStore.roster[operatorId]);
    const prevWeapons = snapshotClone(rosterStore.weapons);
    const resolved = resolveGoalWithRoster(plainGoal, prevEntry, prevWeapons);
    const cost = computeGoalCost(resolved, prevEntry, prevWeapons);

    const nextSpaceshipNodes = resolveGraduatedSpaceshipSkillNodes(
      operatorId,
      resolved.targetElite,
      resolved.includeBaseSkills,
      prevEntry,
    );

    const shouldGraduateWeapon = Boolean(resolved.includeWeapon && resolved.weaponId);
    let weaponChange: PlannerHistoryEntry["weapon"];
    if (shouldGraduateWeapon) {
      const wid = resolved.weaponId;
      const beforeWpn = prevWeapons[wid] ? snapshotClone(prevWeapons[wid]) : undefined;
      const baseWpn = resolveWeaponProgress(wid, prevWeapons);
      const afterWpn = sanitizeWeaponProgressEntry(wid, {
        ...baseWpn,
        owned: true,
        breakStage: Math.max(baseWpn.breakStage, resolved.targetWeaponBreak),
        level: Math.max(baseWpn.level, resolved.targetWeaponLevel),
      });
      weaponChange = { weaponId: wid, before: beforeWpn, after: afterWpn };
    }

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
      ...(shouldGraduateWeapon ? { weaponId: resolved.weaponId } : {}),
      ...(nextSpaceshipNodes !== undefined
        ? { latestSpaceshipSkillNodes: nextSpaceshipNodes }
        : {}),
    });

    const deductions = goalCostToItemAmounts(cost);
    const currentInv = snapshotClone(inventoryStore.items);
    const beforeInv: Record<string, number> = {};
    const afterInv: Record<string, number> = {};
    for (const [itemId, amount] of Object.entries(deductions)) {
      if (amount <= 0) continue;
      const prevCount = currentInv[itemId] ?? 0;
      const nextCount =
        itemId === "item_gold"
          ? Math.max(0, Math.round((prevCount - amount) * 10) / 10)
          : Math.max(0, Math.round(prevCount - amount));
      if (prevCount !== nextCount) {
        beforeInv[itemId] = prevCount;
        afterInv[itemId] = nextCount;
      }
    }

    rosterStore.restoreEntry(operatorId, nextEntry);
    if (weaponChange) {
      rosterStore.restoreWeapon(weaponChange.weaponId, weaponChange.after);
    }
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
      ...(weaponChange ? { weapon: weaponChange } : {}),
      ...(Object.keys(beforeInv).length > 0
        ? { inventory: { before: beforeInv, after: afterInv } }
        : {}),
    });

    void dijiangStore.refreshIfStale();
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
