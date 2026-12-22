<script lang="ts">
  import { onMount } from "svelte";
  import {
    buildEssenceFarmingRoute,
    getBestSpotForSingleWeapon,
    getEssenceCatalog,
  } from "#lib/domains/essence";
  import { OPERATOR_META, type OperatorId } from "#lib/domains/operators/operators.gen";
  import {
    createGoalForOperator,
    type GoalPresetId,
    type UpgradeGoal,
  } from "#lib/domains/planner";
  import { dijiangStore, essenceStore, plannerStore, rosterStore } from "#lib/stores";
  import {
    efDropZone,
    reorderArrayByDrop,
    type PlannerGoalDragPayload,
  } from "#lib/utils/dnd.svelte";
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
    const curGoals = $state.snapshot(ps.goals) as UpgradeGoal[];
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
</script>

<svelte:head>
  <title>养成规划 | efkit</title>
</svelte:head>

{#if summary}
  <div class="pl-page">
    <PlannerSummaryStrip {summary} />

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
              {const essenceWeapon = $derived(goal.includeWeapon && goal.weaponId ? essenceCatalog.weapons[goal.weaponId] : undefined)}
              {const essenceStop = $derived(essenceWeapon ? (queueEssenceRoute.byWeaponId[essenceWeapon.id] ?? getBestSpotForSingleWeapon(essenceWeapon.id)) : null)}
              <PlannerGoalCard
                {goal}
                goalIndex={gIdx}
                expanded={Boolean(expandedIds[goal.operatorId])}
                {essenceStop}
                essenceGraduated={essenceWeapon ? essenceGradSet.has(essenceWeapon.id) : false}
                inEssenceList={essenceWeapon ? essenceSelectedSet.has(essenceWeapon.id) : false}
                onSetExpanded={(open) => (expandedIds[goal.operatorId] = open)}
                onDropGoal={(payload, pos) => handleDropGoalAt(gIdx, payload, pos)}
              />
            {/each}
          </div>
        {/if}
      </div>

      <div class="pl-right">
        <PlannerMaterialsPanel
          {summary}
          {activeQueueWeaponIds}
          {queueOwnersByWeapon}
          queueEssenceStops={queueEssenceRoute.stops}
          {essenceGradSet}
          {missingInEssenceWeaponIds}
        />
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
