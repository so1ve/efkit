<script lang="ts">
  import { onMount } from "svelte";
  import { getEssenceCatalog, hasEssenceWeapon } from "#lib/domains/essence/catalog";
  import {
    buildEssenceFarmingRoute,
    getBestSpotForSingleWeapon,
  } from "#lib/domains/essence/route";
  import { OPERATOR_META, type OperatorId } from "#lib/domains/operators/operators.gen";
  import type { GoalPresetId } from "#lib/domains/planner/constants";
  import { resolveGoalWithRoster } from "#lib/domains/planner/goal";
  import { dijiangStore } from "#lib/stores/dijiang.svelte";
  import { essenceStore } from "#lib/stores/essence.svelte";
  import { plannerStore } from "#lib/stores/planner.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import { reorderArrayByDrop } from "#lib/utils/dnd.svelte";
  import { snapshotClone } from "#lib/utils/snapshot.svelte";
  import { setPlannerUiContext, type PlannerGoalDragPayload } from "./context";
  import PlannerGoalCard from "./PlannerGoalCard.svelte";
  import PlannerGoalEditModal from "./PlannerGoalEditModal.svelte";
  import PlannerMaterialsPanel from "./PlannerMaterialsPanel.svelte";
  import PlannerSummaryStrip from "./PlannerSummaryStrip.svelte";
  import PlannerToolbar from "./PlannerToolbar.svelte";

  let addPreset = $state<GoalPresetId>("core_m3");
  let editingOperatorId = $state<OperatorId | null>(null);

  onMount(() => {
    plannerStore.hydrateMissingWeaponIds();
    essenceStore.reconcileWithCatalog();
  });

  const ps = $derived(plannerStore.state);
  const summary = $derived(plannerStore.computeSummary());
  const needsDijiangOutput = $derived(
    ps.includeBaseOutput ||
      Boolean(summary && summary.materials.growCabin.some((r) => r.net > 0)),
  );

  $effect(() => {
    if (
      needsDijiangOutput &&
      !dijiangStore.verifiedDailyOutput &&
      dijiangStore.result === null &&
      !dijiangStore.busy &&
      !dijiangStore.lastError
    ) {
      void dijiangStore.ensureInitialSolve();
    }
  });
  const essenceCatalog = $derived(getEssenceCatalog());
  const essenceGradSet = $derived(new Set(essenceStore.graduatedWeaponIds));
  const essenceSelectedSet = $derived(new Set(essenceStore.selectedWeaponIds));

  const activeQueueWeapons = $derived.by(() => {
    const list: { weaponId: string; operators: string[] }[] = [];
    const byId = new Map<string, { weaponId: string; operators: string[] }>();
    for (const g of ps.goals) {
      if (!g.enabled || !g.includeWeapon) continue;
      const resolved = resolveGoalWithRoster(g, rosterStore.roster[g.operatorId], rosterStore.weapons);
      const wid = resolved.weaponId;
      if (!wid || !hasEssenceWeapon(essenceCatalog, wid)) continue;
      const opName = OPERATOR_META[g.operatorId].name;
      let item = byId.get(wid);
      if (!item) {
        item = { weaponId: wid, operators: [opName] };
        list.push(item);
        byId.set(wid, item);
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
  function handleDropGoalAt(
    anchorIndex: number,
    payload: PlannerGoalDragPayload,
    position: "before" | "after",
  ) {
    const curGoals = snapshotClone(ps.goals);
    const reordered = reorderArrayByDrop(curGoals, payload.fromIndex, anchorIndex, position);
    if (reordered) plannerStore.reorderGoals(reordered.next);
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
    get editingOperatorId() {
      return editingOperatorId;
    },
    getEssenceStop: (weaponId) =>
      queueEssenceRoute.byWeaponId[weaponId] ?? getBestSpotForSingleWeapon(weaponId),
    openGoalEditor: (operatorId) => {
      editingOperatorId = operatorId;
    },
    dropGoalAt: handleDropGoalAt,
  });
</script>

<svelte:head>
  <title>养成规划 | EFKit</title>
</svelte:head>

{#if summary}
  <div class="pl-page">
    <h1 class="ef-page-title">养成规划</h1>
    <PlannerSummaryStrip />

    <div class="pl-cols">
      <div data-tour="planner-step1" class="pl-left">
        <PlannerToolbar
          activeGoalCount={summary.activeGoalCount}
          totalGoalCount={ps.goals.length}
          bind:addPreset
        />

        {#if ps.goals.length === 0}
          <div class="ef-empty">
            养成队列为空，点击上方添加干员或导入编队。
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

  <PlannerGoalEditModal
    operatorId={editingOperatorId}
    onClose={() => (editingOperatorId = null)}
  />
{/if}

<style>
  .pl-page { display: flex; flex-direction: column; gap: 1rem; }
  .pl-cols { display: grid; grid-template-columns: 1fr; gap: 1rem; align-items: start; }
  @media (min-width: 1024px) { .pl-cols { grid-template-columns: minmax(0, 7fr) minmax(0, 5fr); gap: 1.25rem; } }
  .pl-left { display: flex; flex-direction: column; gap: 0.75rem; min-width: 0; }
  .pl-right { min-width: 0; }
  .pl-goals { display: flex; flex-direction: column; gap: 0.75rem; }
</style>
