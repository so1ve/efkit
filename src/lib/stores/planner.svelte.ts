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
  migrateForesightGoalToLive,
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
import { resolveWeaponProgress } from "#lib/domains/roster/weapons";
import { createReversibleSlice } from "#lib/utils/history.svelte";
import { snapshotClone } from "#lib/utils/snapshot.svelte";
import { dijiangStore } from "./dijiang.svelte";
import {
  appHistory,
  toastWithUndo,
  type TransactionMeta,
  type TxId,
} from "./history.svelte";
import { inventoryStore } from "./inventory.svelte";
import { rosterStore } from "./roster.svelte";

const NUMERIC_GOAL_KEYS = new Set<keyof UpgradeGoal>([
  "targetLevel",
  "targetElite",
  "targetSkills",
  "targetWeaponLevel",
  "targetWeaponBreak",
]);

function describeGoalPatch(
  operatorId: OperatorId,
  patch: Partial<UpgradeGoal>,
): TransactionMeta {
  const name = OPERATOR_META[operatorId].name;
  const keys = (Object.keys(patch) as (keyof UpgradeGoal)[]).filter(
    (k) => k !== "operatorId",
  );
  if (keys.length > 0 && keys.every((k) => NUMERIC_GOAL_KEYS.has(k))) {
    return {
      label: `调整「${name}」养成目标`,
      mergeKey: `planner:goal:${operatorId}`,
    };
  }
  if (keys.length === 1 && keys[0] === "enabled") {
    return {
      label: patch.enabled ? `启用「${name}」养成目标` : `暂停「${name}」养成目标`,
    };
  }
  return { label: `调整「${name}」养成目标` };
}

function foresightLabelFor(charId: string): string {
  const op = isPlannerCatalogLoaded() ? getForesightOperator(charId) : undefined;
  return op?.name ?? charId;
}

class PlannerStore {
  private readonly slice = createReversibleSlice<PlannerState>(appHistory, {
    key: "efkit:planner",
    label: "养成规划",
    fallback: defaultPlannerState,
    sanitize: sanitizePlannerState,
  });

  readonly activeGoalCount = $derived.by(() => {
    let count = 0;
    for (const g of this.slice.current.goals) {
      if (g.enabled) count++;
    }
    for (const fg of this.slice.current.foresightGoals) {
      if (fg.enabled) count++;
    }
    return count;
  });

  readonly plannedOperatorIds: ReadonlySet<OperatorId> = $derived(
    new Set(this.slice.current.goals.map((g) => g.operatorId)),
  );

  readonly plannedForesightIds: ReadonlySet<string> = $derived(
    new Set(this.slice.current.foresightGoals.map((g) => g.charId)),
  );

  readonly plannedGoalsByOperator: ReadonlyMap<OperatorId, UpgradeGoal> = $derived.by(
    () => {
      const map = new Map<OperatorId, UpgradeGoal>();
      for (const g of this.slice.current.goals) {
        map.set(g.operatorId, g);
      }
      return map;
    },
  );

  readonly weaponIds = $derived.by(() => {
    const out: string[] = [];
    for (const g of this.slice.current.goals) {
      if (!g.enabled || !g.includeWeapon) continue;
      const resolved = resolveGoalWithRoster(
        g,
        rosterStore.roster[g.operatorId],
        rosterStore.weapons,
      );
      if (resolved.weaponId) out.push(resolved.weaponId);
    }
    for (const fg of this.slice.current.foresightGoals) {
      if (!fg.enabled || !fg.includeWeapon || !fg.weaponId) continue;
      out.push(fg.weaponId);
    }
    return out;
  });

  get isMemoryFallback(): boolean {
    return this.slice.isMemoryFallback;
  }

  get lastPersistError(): unknown {
    return this.slice.lastPersistError;
  }

  clearLastPersistError(): void {
    this.slice.clearLastPersistError();
  }

  get state(): PlannerState {
    return this.slice.current;
  }

  get goals(): readonly UpgradeGoal[] {
    return this.slice.current.goals;
  }

  get foresightGoals(): readonly ForesightGoal[] {
    return this.slice.current.foresightGoals;
  }

  /**
   * Hydrates goals created prior to planner catalog load (whose `weaponId` was `""`)
   * without creating a spurious undo history entry.
   */
  hydrateMissingWeaponIds(): void {
    if (!isPlannerCatalogLoaded()) return;
    const catalog = getPlannerCatalog();
    this.slice.setSilent((cur) => {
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
      const seenGoalOps = new Set<OperatorId>(nextGoals.map((g) => g.operatorId));
      const nextForesight: ForesightGoal[] = [];
      for (const fg of cur.foresightGoals) {
        const clean = sanitizeForesightGoal(fg);
        if (!clean) {
          changed = true;
          const migrated = migrateForesightGoalToLive(fg);
          if (migrated && !seenGoalOps.has(migrated.operatorId)) {
            seenGoalOps.add(migrated.operatorId);
            nextGoals.push(migrated);
          }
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
      return changed
        ? {
            ...cur,
            goals: nextGoals,
            foresightGoals: nextForesight,
          }
        : cur;
    });
  }

  /**
   * Computes full planner summary on demand (only call on routes that have loaded planner-catalog.json).
   * Only consumes verified, non-stale Dijiang output.
   */
  computeSummary(): PlannerSummary | null {
    if (!isPlannerCatalogLoaded()) return null;
    const pl = this.slice.current;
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
      this.slice.current.goals,
      rosterStore.roster,
      rosterStore.weapons,
      this.slice.current.foresightGoals,
    );
  }

  replaceState(next: PlannerState, label = "替换养成规划"): TxId | null {
    return this.slice.update(next, { label });
  }

  setDailySanity(dailySanity: number): TxId | null {
    return this.slice.update(
      (draft) => ({ ...draft, dailySanity }),
      { label: "调整每日理智", mergeKey: "planner:dailySanity" },
    );
  }

  setIncludeBaseOutput(includeBaseOutput: boolean): TxId | null {
    return this.slice.update(
      (draft) => ({ ...draft, includeBaseOutput }),
      {
        label: includeBaseOutput ? "开启计入帝江号产出" : "关闭计入帝江号产出",
      },
    );
  }

  toggleOperator(operatorId: OperatorId, preferredWeaponId?: string): TxId | null {
    const name = OPERATOR_META[operatorId].name;
    const exists = this.slice.current.goals.some((g) => g.operatorId === operatorId);
    if (exists) {
      const txId = this.slice.update(
        (draft) => ({
          ...draft,
          goals: draft.goals.filter((g) => g.operatorId !== operatorId),
        }),
        { label: `移出「${name}」养成规划` },
      );
      if (txId !== null) {
        toastWithUndo(`已将「${name}」移出养成规划队列`, txId, "info");
      }
      return txId;
    }

    const entry = rosterStore.roster[operatorId];
    const preset: GoalPresetId =
      entry && entry.owned && entry.elite >= 4 ? "grad_90" : "core_m3";
    const baseGoal = createGoalForOperator(
      operatorId,
      preset,
      entry,
      rosterStore.weapons,
    );
    const goal =
      preferredWeaponId && baseGoal.weaponId !== preferredWeaponId
        ? sanitizeGoal({ ...baseGoal, includeWeapon: true, weaponId: preferredWeaponId })
        : baseGoal;

    const txId = this.slice.update(
      (draft) => ({ ...draft, goals: [goal, ...draft.goals] }),
      { label: `加入「${name}」到养成规划` },
    );
    if (txId !== null) {
      toastWithUndo(`已将「${name}」加入养成规划队列`, txId, "success");
    }
    return txId;
  }

  addOperator(
    operatorId: OperatorId,
    preset: GoalPresetId = "core_m3",
    preferredWeaponId?: string,
  ): TxId | null {
    if (this.slice.current.goals.some((g) => g.operatorId === operatorId)) return null;
    const name = OPERATOR_META[operatorId].name;
    const entry = rosterStore.roster[operatorId];
    const baseGoal = createGoalForOperator(
      operatorId,
      preset,
      entry,
      rosterStore.weapons,
    );
    const goal =
      preferredWeaponId && baseGoal.weaponId !== preferredWeaponId
        ? sanitizeGoal({ ...baseGoal, includeWeapon: true, weaponId: preferredWeaponId })
        : baseGoal;
    return this.slice.update(
      (draft) => ({ ...draft, goals: [goal, ...draft.goals] }),
      { label: `加入「${name}」到养成规划` },
    );
  }

  importSquadMembers(
    members: readonly { operatorId: OperatorId; weaponId?: string | null }[],
    sourceLabel: string,
  ): TxId | null {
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
      return null;
    }
    const txId = this.slice.update(
      (draft) => ({ ...draft, goals: [...toAdd, ...draft.goals] }),
      { label: `从「${sourceLabel}」并入 ${toAdd.length} 名干员` },
    );
    if (txId !== null) {
      toastWithUndo(
        `已从「${sourceLabel}」并入 ${toAdd.length} 名干员到养成队列`,
        txId,
        "success",
      );
    }
    return txId;
  }

  importPresetSquad(preset: CombatSquadPreset): TxId | null {
    return this.importSquadMembers(preset.members, preset.name);
  }

  updateGoal(operatorId: OperatorId, patch: Partial<UpgradeGoal>): TxId | null {
    return this.slice.update(
      (draft) => ({
        ...draft,
        goals: draft.goals.map((g) =>
          g.operatorId === operatorId
            ? sanitizeGoal({ ...g, ...patch, operatorId })
            : g,
        ),
      }),
      describeGoalPatch(operatorId, patch),
    );
  }

  applyPresetToGoal(operatorId: OperatorId, preset: GoalPresetId): TxId | null {
    const name = OPERATOR_META[operatorId].name;
    const entry = rosterStore.roster[operatorId];
    return this.slice.update(
      (draft) => ({
        ...draft,
        goals: draft.goals.map((g) =>
          g.operatorId === operatorId
            ? applyGoalPreset(g, preset, entry, rosterStore.weapons)
            : g,
        ),
      }),
      { label: `应用「${name}」养成预设` },
    );
  }

  removeGoal(operatorId: OperatorId): TxId | null {
    const name = OPERATOR_META[operatorId].name;
    return this.slice.update(
      (draft) => ({
        ...draft,
        goals: draft.goals.filter((g) => g.operatorId !== operatorId),
      }),
      { label: `移除「${name}」养成目标` },
    );
  }

  reorderGoals(nextGoals: UpgradeGoal[]): TxId | null {
    return this.slice.update(
      (draft) => ({ ...draft, goals: nextGoals }),
      { label: "调整养成规划顺序" },
    );
  }

  clearAllGoals(): TxId | null {
    return this.slice.update(
      (draft) => ({ ...draft, goals: [], foresightGoals: [] }),
      { label: "清空养成规划队列" },
    );
  }

  toggleForesightOperator(
    charId: string,
    preferredWeaponId?: string,
    stage: ForesightStageId = 4,
  ): TxId | null {
    const label = foresightLabelFor(charId);
    const exists = this.slice.current.foresightGoals.some((g) => g.charId === charId);
    if (exists) {
      const txId = this.slice.update(
        (draft) => ({
          ...draft,
          foresightGoals: draft.foresightGoals.filter((g) => g.charId !== charId),
        }),
        { label: `移出前瞻干员「${label}」` },
      );
      if (txId !== null) {
        toastWithUndo(`已将前瞻干员「${label}」移出养成队列`, txId, "info");
      }
      return txId;
    }
    const created = createForesightGoal(charId, preferredWeaponId, stage);
    if (!created) return null;
    const txId = this.slice.update(
      (draft) => ({
        ...draft,
        foresightGoals: [created, ...draft.foresightGoals],
      }),
      { label: `加入前瞻干员「${label}」` },
    );
    if (txId !== null) {
      toastWithUndo(`已将前瞻干员「${label}」加入养成队列`, txId, "success");
    }
    return txId;
  }

  updateForesightGoal(charId: string, patch: Partial<ForesightGoal>): TxId | null {
    const label = foresightLabelFor(charId);
    const keys = (Object.keys(patch) as (keyof ForesightGoal)[]).filter(
      (k) => k !== "charId",
    );
    const meta: TransactionMeta =
      keys.length === 1 && keys[0] === "stage"
        ? {
            label: `调整前瞻干员「${label}」养成阶段`,
            mergeKey: `planner:foresight:${charId}`,
          }
        : { label: `调整前瞻干员「${label}」养成目标` };

    return this.slice.update(
      (draft) => ({
        ...draft,
        foresightGoals: draft.foresightGoals
          .map((g) =>
            g.charId === charId
              ? sanitizeForesightGoal({ ...g, ...patch, charId })
              : g,
          )
          .filter((g): g is ForesightGoal => g !== null),
      }),
      meta,
    );
  }

  removeForesightGoal(charId: string): TxId | null {
    const label = foresightLabelFor(charId);
    return this.slice.update(
      (draft) => ({
        ...draft,
        foresightGoals: draft.foresightGoals.filter((g) => g.charId !== charId),
      }),
      { label: `移除前瞻干员「${label}」` },
    );
  }

  graduateGoal(operatorId: OperatorId): TxId | null {
    const goal = this.slice.current.goals.find((g) => g.operatorId === operatorId);
    if (!goal) return null;

    const opName = OPERATOR_META[operatorId].name;
    const txId = appHistory.transaction(
      { label: `达成「${opName}」养成目标` },
      () => {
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

        const shouldGraduateWeapon = Boolean(
          resolved.includeWeapon && resolved.weaponId,
        );

        rosterStore.updateEntry(operatorId, {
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

        if (shouldGraduateWeapon) {
          const wid = resolved.weaponId;
          const baseWpn = resolveWeaponProgress(wid, prevWeapons);
          rosterStore.updateWeaponProgress(wid, {
            owned: true,
            breakStage: Math.max(baseWpn.breakStage, resolved.targetWeaponBreak),
            level: Math.max(baseWpn.level, resolved.targetWeaponLevel),
          });
        }

        const deductions = goalCostToItemAmounts(cost);
        const currentInv = snapshotClone(inventoryStore.items);
        const afterInv: Record<string, number> = {};
        for (const [itemId, amount] of Object.entries(deductions)) {
          if (amount <= 0) continue;
          const prevCount = currentInv[itemId] ?? 0;
          const nextCount =
            itemId === "item_gold"
              ? Math.max(0, Math.round((prevCount - amount) * 10) / 10)
              : Math.max(0, Math.round(prevCount - amount));
          if (prevCount !== nextCount) {
            afterInv[itemId] = nextCount;
          }
        }
        if (Object.keys(afterInv).length > 0) {
          inventoryStore.patchCounts(afterInv);
        }

        this.slice.update((draft) => ({
          ...draft,
          goals: draft.goals.filter((g) => g.operatorId !== operatorId),
        }));
      },
    );

    if (txId !== null) {
      toastWithUndo(
        `「${opName}」已达成目标，名册已更新并扣减库存`,
        txId,
        "success",
      );
    }
    return txId;
  }
}

export const plannerStore = new PlannerStore();
