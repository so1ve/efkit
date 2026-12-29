<script lang="ts">
  import TabsBar, { type TabItem } from "#lib/components/ui/TabsBar.svelte";
  import { usePlannerUi } from "./context";
  import FarmingRoutesPanel from "./FarmingRoutesPanel.svelte";
  import MaterialsTable from "./MaterialsTable.svelte";

  type RightTab = "materials" | "dungeons";

  const ui = usePlannerUi();
  const summary = $derived(ui.summary);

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
      badge: summary.dungeonPlan.length + ui.queueEssenceStops.length,
    },
  ]);
</script>

<aside data-tour="planner-step2" class="ef-panel ef-panel--clip">
  <header class="ef-panel-head">
    <h2>库存与刷本路线</h2>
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
    <MaterialsTable />
  {:else}
    <FarmingRoutesPanel />
  {/if}
</aside>

<style>
  .pm-tabs { padding: 0 0.625rem; }
</style>
