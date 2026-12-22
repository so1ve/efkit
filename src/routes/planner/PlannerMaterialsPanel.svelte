<script lang="ts">
  import type { EssenceRouteStop } from "#lib/domains/essence";
  import type { PlannerSummary } from "#lib/domains/planner";
  import { TabsBar, type TabItem } from "#lib/components/ui";
  import FarmingRoutesPanel from "./FarmingRoutesPanel.svelte";
  import MaterialsTable from "./MaterialsTable.svelte";

  type RightTab = "materials" | "dungeons";

  let {
    summary,
    activeQueueWeaponIds,
    queueOwnersByWeapon,
    queueEssenceStops,
    essenceGradSet,
    missingInEssenceWeaponIds,
  }: {
    summary: PlannerSummary;
    activeQueueWeaponIds: string[];
    queueOwnersByWeapon: Map<string, string[]>;
    queueEssenceStops: EssenceRouteStop[];
    essenceGradSet: ReadonlySet<string>;
    missingInEssenceWeaponIds: string[];
  } = $props();

  let rightTab = $state<RightTab>("materials");

  const allRowCount = $derived(
    summary.materials.currencyExp.length +
      summary.materials.growCabin.length +
      summary.materials.dungeon.length +
      summary.materials.rare.length,
  );
  const missingCount = $derived(
    [
      ...summary.materials.currencyExp,
      ...summary.materials.growCabin,
      ...summary.materials.dungeon,
      ...summary.materials.rare,
    ].filter((r) => r.net > 0).length,
  );

  const tabItems = $derived<TabItem<RightTab>[]>([
    { value: "materials", label: "材料与库存", badge: `${missingCount}/${allRowCount}` },
    {
      value: "dungeons",
      label: "刷本路线",
      badge: summary.dungeonPlan.length + queueEssenceStops.length,
    },
  ]);
</script>

<aside data-tour="planner-step2" class="ef-panel pm-aside">
  <header class="pm-head">
    <div class="pm-step">
      <span class="pm-num">2</span>
      <h2>扣减库存与刷本路线</h2>
    </div>
    <span class="pm-muted tabular-nums">待刷 {missingCount} / {allRowCount} 项</span>
  </header>

  <div data-tour="planner-views" class="pm-tabs">
    <TabsBar
      bind:value={rightTab}
      items={tabItems}
      variant="underline"
      size="md"
      ariaLabel="清单视图切换"
    />
  </div>

  {#if rightTab === "materials"}
    <MaterialsTable {summary} />
  {:else}
    <FarmingRoutesPanel
      {summary}
      {activeQueueWeaponIds}
      {queueOwnersByWeapon}
      {queueEssenceStops}
      {essenceGradSet}
      {missingInEssenceWeaponIds}
    />
  {/if}
</aside>

<style>
  .pm-aside { overflow: hidden; }
  .pm-head {
    display: flex; align-items: center; justify-content: space-between; gap: 0.5rem;
    padding: 0.625rem 0.875rem; border-bottom: 1px solid var(--border-subtle);
  }
  .pm-step { display: flex; align-items: center; gap: 0.5rem; }
  .pm-step h2 { margin: 0; font-size: 0.875rem; font-weight: 600; color: var(--ink); }
  .pm-num {
    display: inline-flex; align-items: center; justify-content: center;
    width: 1.25rem; height: 1.25rem; border-radius: 999px;
    background: var(--ink); color: var(--surface); font-size: 0.6875rem; font-weight: 700;
  }
  .pm-muted { font-size: 0.6875rem; color: var(--ink-muted); }
  .pm-tabs { padding: 0 0.625rem; }
</style>
