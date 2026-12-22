<script lang="ts">
  import { onMount } from "svelte";
  import { getEssenceCatalog } from "#lib/domains/essence/catalog";
  import {
    buildEssenceFarmingRoute,
    getBestSpotForSingleWeapon,
  } from "#lib/domains/essence/route";
  import { OPERATOR_META, type OperatorId } from "#lib/domains/operators/operators.gen";
  import type { GoalPresetId } from "#lib/domains/planner/constants";
  import { createGoalForOperator } from "#lib/domains/planner/goal";
  import { dijiangStore } from "#lib/stores/dijiang.svelte";
  import { essenceStore } from "#lib/stores/essence.svelte";
  import { plannerStore } from "#lib/stores/planner.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import {
    efDropZone,
    reorderArrayByDrop,
    type PlannerGoalDragPayload,
  } from "#lib/utils/dnd.svelte";
  import { snapshotClone } from "#lib/utils/snapshot.svelte";
  import { setPlannerUiContext } from "./context";
  import PlannerGoalCard from "./PlannerGoalCard.svelte";
  import PlannerMaterialsPanel from "./PlannerMaterialsPanel.svelte";
  import PlannerSummaryStrip from "./PlannerSummaryStrip.svelte";
  import PlannerToolbar from "./PlannerToolbar.svelte";

  let addPreset = $state<GoalPresetId>("core_m3");
  let expandedIds = $state<Partial<Record<OperatorId, boolean>>>({});
  let emptyOver = $state(false);

  onMount(() => {
    if (plannerStore.state.includeBaseOutput && !dijiangStore.result) {
      void dijiangStore.ensureInitialSolve();
    }
  });

  const ps = $derived(plannerStore.state);
  const summary = $derived(plannerStore.computeSummary());
  const essenceCatalog = $derived(getEssenceCatalog());
  const essenceGradSet = $derived(new Set(essenceStore.graduatedWeaponIds));
  const essenceSelectedSet = $derived(new Set(essenceStore.selectedWeaponIds));

  const activeQueueWeapons = $derived.by(() => {
    const list: { weaponId: string; operators: string[] }[] = [];
    const byId = new Map<string, { weaponId: string; operators: string[] }>();
    for (const g of ps.goals) {
      if (!g.enabled || !g.includeWeapon || !g.weaponId || !essenceCatalog.weapons[g.weaponId]) continue;
      const opName = OPERATOR_META[g.operatorId].name;
      let item = byId.get(g.weaponId);
      if (!item) {
        item = { weaponId: g.weaponId, operators: [opName] };
        list.push(item);
        byId.set(g.weaponId, item);
      } else if (!item.operators.includes(opName)) {
        item.operators.push(opName);
      }
    }
    return list;
  });

  const activeQueueWeaponIds = $derived(activeQueueWeapons.map((x) => x.weaponId));
  const queueOwnersByWeapon = $derived(
    new Map(activeQueueWeapons.map((x) => [x.weaponId, x.operators])),
  );
  const queueEssenceRoute = $derived(
    buildEssenceFarmingRoute(activeQueueWeaponIds, [...essenceStore.graduatedWeaponIds]),
  );
  const missingInEssenceWeaponIds = $derived(
    activeQueueWeaponIds.filter((id) => !essenceSelectedSet.has(id)),
  );
  const allExpanded = $derived(
    ps.goals.length > 0 && ps.goals.every((g) => Boolean(expandedIds[g.operatorId])),
  );

  function toggleExpandAll() {
    if (allExpanded) {
      expandedIds = {};
      return;
    }
    const next: Partial<Record<OperatorId, boolean>> = {};
    for (const g of ps.goals) next[g.operatorId] = true;
    expandedIds = next;
  }

  function handleDropGoalAt(
    anchorIndex: number,
    payload: PlannerGoalDragPayload,
    position: "before" | "after",
  ) {
    const curGoals = snapshotClone(ps.goals);
    if (payload.mode === "reorder") {
      const reordered = reorderArrayByDrop(curGoals, payload.fromIndex, anchorIndex, position);
      if (reordered) plannerStore.reorderGoals(reordered.next);
      return;
    }
    const existingIdx = curGoals.findIndex((g) => g.operatorId === payload.operatorId);
    if (existingIdx >= 0) {
      const reordered = reorderArrayByDrop(curGoals, existingIdx, anchorIndex, position);
      if (reordered) plannerStore.reorderGoals(reordered.next);
      return;
    }
    const newGoal = createGoalForOperator(
      payload.operatorId,
      addPreset,
      rosterStore.roster[payload.operatorId],
    );
    const next = [...curGoals];
    const insertAt =
      anchorIndex < 0
        ? 0
        : position === "before"
          ? Math.max(0, anchorIndex)
          : Math.min(next.length, anchorIndex + 1);
    next.splice(insertAt, 0, newGoal);
    plannerStore.reorderGoals(next);
  }

  setPlannerUiContext({
    get summary() {
      return summary!;
    },
    get activeQueueWeaponIds() {
      return activeQueueWeaponIds;
    },
    get queueOwnersByWeapon() {
      return queueOwnersByWeapon;
    },
    get queueEssenceStops() {
      return queueEssenceRoute.stops;
    },
    get essenceGradSet() {
      return essenceGradSet;
    },
    get essenceSelectedSet() {
      return essenceSelectedSet;
    },
    get missingInEssenceWeaponIds() {
      return missingInEssenceWeaponIds;
    },
    getEssenceStop: (weaponId) =>
      queueEssenceRoute.byWeaponId[weaponId] ?? getBestSpotForSingleWeapon(weaponId),
    isExpanded: (operatorId) => Boolean(expandedIds[operatorId]),
    setExpanded: (operatorId, open) => {
      expandedIds[operatorId] = open;
    },
    dropGoalAt: handleDropGoalAt,
  });
</script>

<svelte:head>
  <title>养成规划 | efkit</title>
</svelte:head>

{#if summary}
  <div class="pl-page">
    <PlannerSummaryStrip />

    <div class="pl-cols">
      <div data-tour="planner-step1" class="pl-left">
        <PlannerToolbar
          activeGoalCount={summary.activeGoalCount}
          totalGoalCount={ps.goals.length}
          {allExpanded}
          bind:addPreset
          onToggleExpandAll={toggleExpandAll}
        />

        {#if ps.goals.length === 0}
          <div
            class={["ef-empty", emptyOver && "ef-drop-active"]}
            {@attach efDropZone({
              accept: (p): p is PlannerGoalDragPayload => p.channel === "planner-goal",
              onStateChange: ({ isOver }) => (emptyOver = isOver),
              onDrop: (p) => handleDropGoalAt(-1, p, "before"),
            })}
          >
            队列为空。点击「添加干员」或「按配队导入」规划等级、精阶、技能专精与配套专武。
          </div>
        {:else}
          <div class="pl-goals">
            {#each ps.goals as goal, gIdx (goal.operatorId)}
              <PlannerGoalCard {goal} goalIndex={gIdx} />
            {/each}
          </div>
        {/if}
      </div>

      <div class="pl-right">
        <PlannerMaterialsPanel />
      </div>
    </div>
  </div>
{/if}

<style>
  .pl-page { display: flex; flex-direction: column; gap: 1rem; }
  .pl-cols { display: grid; grid-template-columns: 1fr; gap: 1rem; align-items: start; }
  @media (min-width: 1024px) { .pl-cols { grid-template-columns: minmax(0, 7fr) minmax(0, 5fr); gap: 1.25rem; } }
  .pl-left { display: flex; flex-direction: column; gap: 0.75rem; min-width: 0; }
  .pl-right { min-width: 0; }
  .pl-goals { display: flex; flex-direction: column; gap: 0.75rem; }
</style>
