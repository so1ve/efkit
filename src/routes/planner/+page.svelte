<script lang="ts">
  import { untrack } from "svelte";
  import ProgressBar from "#lib/components/ui/ProgressBar.svelte";
  import { ensureCombatPresets, isCombatPresetsLoaded } from "#lib/domains/combat/presets";
  import { ensureShipCatalog, isShipCatalogLoaded } from "#lib/domains/dijiang/catalog";
  import {
    ensureEssenceCatalog,
    getEssenceCatalog,
    hasEssenceWeapon,
    isEssenceCatalogLoaded,
  } from "#lib/domains/essence/catalog";
  import {
    buildEssenceFarmingRoute,
    getBestSpotForSingleWeapon,
  } from "#lib/domains/essence/route";
  import { OPERATOR_META, type OperatorId } from "#lib/domains/operators/operators.gen";
  import {
    ensurePlannerCatalog,
    getForesightOperator,
    isPlannerCatalogLoaded,
  } from "#lib/domains/planner/catalog";
  import type { GoalPresetId } from "#lib/domains/planner/constants";
  import { resolveGoalWithRoster } from "#lib/domains/planner/goal";
  import { dijiangStore } from "#lib/stores/dijiang.svelte";
  import { essenceStore } from "#lib/stores/essence.svelte";
  import { plannerStore } from "#lib/stores/planner.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import { useCatalogGate } from "#lib/utils/catalog-gate.svelte";
  import { reorderArrayByDrop } from "#lib/utils/dnd.svelte";
  import { snapshotClone } from "#lib/utils/snapshot.svelte";
  import { setPlannerUiContext, type PlannerGoalDragPayload } from "./context";
  import PlannerForesightGoalCard from "./PlannerForesightGoalCard.svelte";
  import PlannerGoalCard from "./PlannerGoalCard.svelte";
  import PlannerGoalEditModal from "./PlannerGoalEditModal.svelte";
  import PlannerMaterialsPanel from "./PlannerMaterialsPanel.svelte";
  import PlannerSummaryStrip from "./PlannerSummaryStrip.svelte";
  import PlannerToolbar from "./PlannerToolbar.svelte";

  let addPreset = $state<GoalPresetId>("core_m3");
  let editingOperatorId = $state<OperatorId | null>(null);

  const gate = useCatalogGate(
    () =>
      isPlannerCatalogLoaded() &&
      isShipCatalogLoaded() &&
      isEssenceCatalogLoaded() &&
      isCombatPresetsLoaded(),
    () =>
      Promise.all([
        ensurePlannerCatalog(),
        ensureShipCatalog(),
        ensureEssenceCatalog(),
        ensureCombatPresets(),
      ]),
  );

  let initialized = false;
  $effect(() => {
    if (!gate.ready || initialized) return;
    initialized = true;
    untrack(() => {
      plannerStore.hydrateMissingWeaponIds();
      essenceStore.reconcileWithCatalog();
    });
  });

  const ps = $derived(plannerStore.state);
  const summary = $derived(gate.ready ? plannerStore.computeSummary() : null);
  const needsDijiangOutput = $derived(
    ps.includeBaseOutput ||
      Boolean(summary && summary.materials.growCabin.some((r) => r.net > 0)),
  );

  $effect(() => {
    if (
      gate.ready &&
      needsDijiangOutput &&
      !dijiangStore.verifiedDailyOutput &&
      dijiangStore.result === null &&
      !dijiangStore.busy &&
      !dijiangStore.lastError
    ) {
      void dijiangStore.ensureInitialSolve();
    }
  });
  const essenceCatalog = $derived(gate.ready ? getEssenceCatalog() : null);
  const essenceGradSet = $derived(new Set(essenceStore.graduatedWeaponIds));
  const essenceSelectedSet = $derived(new Set(essenceStore.selectedWeaponIds));

  const activeQueueWeapons = $derived.by(() => {
    if (!gate.ready || !essenceCatalog) return [];
    const list: { weaponId: string; operators: string[] }[] = [];
    const byId = new Map<string, { weaponId: string; operators: string[] }>();
    const addWeapon = (wid: string, opName: string) => {
      if (!wid || !hasEssenceWeapon(essenceCatalog, wid)) return;
      let item = byId.get(wid);
      if (!item) {
        item = { weaponId: wid, operators: [opName] };
        list.push(item);
        byId.set(wid, item);
      } else if (!item.operators.includes(opName)) {
        item.operators.push(opName);
      }
    };
    for (const g of ps.goals) {
      if (!g.enabled || !g.includeWeapon) continue;
      const resolved = resolveGoalWithRoster(g, rosterStore.roster[g.operatorId], rosterStore.weapons);
      addWeapon(resolved.weaponId, OPERATOR_META[g.operatorId].name);
    }
    for (const fg of ps.foresightGoals) {
      if (!fg.enabled || !fg.includeWeapon || !fg.weaponId) continue;
      const op = getForesightOperator(fg.charId);
      addWeapon(fg.weaponId, op?.name ?? fg.charId);
    }
    return list;
  });

  const activeQueueWeaponIds = $derived(activeQueueWeapons.map((x) => x.weaponId));
  const queueOwnersByWeapon = $derived(
    new Map(activeQueueWeapons.map((x) => [x.weaponId, x.operators])),
  );
  const queueEssenceRoute = $derived(
    gate.ready
      ? buildEssenceFarmingRoute(activeQueueWeaponIds, [...essenceStore.graduatedWeaponIds])
      : null,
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
      return queueEssenceRoute?.stops ?? [];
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
      queueEssenceRoute?.byWeaponId[weaponId] ?? getBestSpotForSingleWeapon(weaponId),
    openGoalEditor: (operatorId) => {
      editingOperatorId = operatorId;
    },
    dropGoalAt: handleDropGoalAt,
  });
</script>

<svelte:head>
  <title>养成规划 | EFKit</title>
</svelte:head>

{#if gate.ready && summary}
  <div class="pl-page">
    <h1 class="ef-page-title">养成规划</h1>
    <PlannerSummaryStrip />

    <div class="pl-cols">
      <div data-tour="planner-step1" class="pl-left">
        <PlannerToolbar
          activeGoalCount={summary.activeGoalCount}
          totalGoalCount={ps.goals.length + ps.foresightGoals.length}
          bind:addPreset
        />

        {#if ps.goals.length === 0 && ps.foresightGoals.length === 0}
          <div class="ef-empty">
            养成队列为空，点击上方添加干员或导入编队。
          </div>
        {:else}
          <div class="pl-goals">
            {#each ps.foresightGoals as fGoal (fGoal.charId)}
              <PlannerForesightGoalCard goal={fGoal} />
            {/each}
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
{:else if gate.error}
  <div class="ef-empty" role="alert">
    <span>养成规划数据加载失败：{gate.error}</span>
    <button type="button" class="ef-btn ef-btn--sm" onclick={gate.retry}>
      重试
    </button>
  </div>
{:else}
  <ProgressBar fixedTop active label="正在加载养成规划" />
{/if}

<style>
  .pl-page { display: flex; flex-direction: column; gap: 1rem; }
  .pl-cols { display: grid; grid-template-columns: 1fr; gap: 1rem; align-items: start; }
  @media (min-width: 1024px) { .pl-cols { grid-template-columns: minmax(0, 7fr) minmax(0, 5fr); gap: 1.25rem; } }
  .pl-left { display: flex; flex-direction: column; gap: 0.75rem; min-width: 0; }
  .pl-right { min-width: 0; }
  .pl-goals { display: flex; flex-direction: column; gap: 0.75rem; }
</style>
