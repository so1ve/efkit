<script lang="ts">
  import { useCatalogGate } from "#lib/utils/catalog-gate.svelte";
  import { snapshotClone } from "#lib/utils/snapshot.svelte";
  import { replaceState } from "$app/navigation";
  import { page } from "$app/state";
  import { onMount } from "svelte";
  import { ArrowRight, Camera, RefreshCw, Trash2 } from "@lucide/svelte";
  import { ensureShipCatalog, isShipCatalogLoaded } from "#lib/domains/dijiang/catalog";
  import {
    ensurePlannerCatalog,
    getPlannerCatalog,
    isPlannerCatalogLoaded,
    type CatalogItem,
  } from "#lib/domains/planner/catalog";
  import { toastWithUndo } from "#lib/stores/history.svelte";
  import { inventoryStore } from "#lib/stores/inventory.svelte";
  import { plannerStore } from "#lib/stores/planner.svelte";
  import { syncHubStore } from "#lib/stores/sync-hub.svelte";
  import ProgressBar from "#lib/components/ui/ProgressBar.svelte";
  import SearchInput from "#lib/components/ui/SearchInput.svelte";
  import SegmentedControl from "#lib/components/ui/SegmentedControl.svelte";
  import InventoryVisionImportModal from "./InventoryVisionImportModal.svelte";
  import InventoryCategorySection from "./InventoryCategorySection.svelte";

  const GROUPS: readonly { id: CatalogItem["category"]; title: string }[] = [
    { id: "currency_exp", title: "折金票与经验书（1 本 = 1 万经验）" },
    { id: "grow_cabin", title: "培养舱质料（晶植 / 菌类 / 矿物）" },
    { id: "dungeon", title: "协议空间进阶与技能提升素材" },
    { id: "rare", title: "危境再现与高阶培养专精素材" },
  ];

  const gate = useCatalogGate(
    () => isPlannerCatalogLoaded() && isShipCatalogLoaded(),
    () => Promise.all([ensurePlannerCatalog(), ensureShipCatalog()]),
  );

  const allItems = $derived(
    gate.ready
      ? Object.values(getPlannerCatalog().items).sort(
          (a, b) => b.rarity - a.rarity || a.id.localeCompare(b.id),
        )
      : [],
  );

  let query = $state("");
  let visionOpen = $state(false);

  onMount(() => {
    if (page.url.searchParams.get("vision") === "1") {
      visionOpen = true;
      const url = new URL(page.url.href);
      url.searchParams.delete("vision");
      void replaceState(url, page.state);
    }
  });

  const demandByItem = $derived(gate.ready ? plannerStore.computeDemandByItem() : {});
  const operatorsByItem = $derived(gate.ready ? plannerStore.computeOperatorsByItem() : {});
  const neededKindsCount = $derived(
    Object.values(demandByItem).filter((v) => v > 0).length,
  );
  const hasDemand = $derived(neededKindsCount > 0);
  let viewMode = $derived<"needed" | "all">(hasDemand ? "needed" : "all");

  const filledKinds = $derived(
    Object.values(inventoryStore.items).filter((v) => v > 0).length,
  );

  const visibleGroups = $derived.by(() => {
    const q = query.trim().toLowerCase();
    return GROUPS.map((grp) => ({
      ...grp,
      items: allItems.filter((item) => {
        if (item.category !== grp.id) return false;
        if (viewMode === "needed" && !((demandByItem[item.id] ?? 0) > 0)) return false;
        if (q && !item.name.toLowerCase().includes(q)) return false;
        return true;
      }),
    })).filter((g) => g.items.length > 0);
  });

  function handleClearInventory() {
    const prevCount = filledKinds;
    const txId = inventoryStore.replaceAll({}, "清空材料仓库");
    toastWithUndo(`已清空材料仓库（共 ${prevCount} 种材料）`, txId, "info");
  }

  function handleApplyVisionInventory(
    updates: Record<string, number>,
    mergeMode: "merge" | "replace",
  ) {
    const clean: Record<string, number> =
      mergeMode === "replace"
        ? {}
        : { ...snapshotClone(inventoryStore.items) };
    let updated = 0;
    for (const [id, count] of Object.entries(updates)) {
      const v = Math.max(0, Math.round(count * 10) / 10);
      if (v > 0) {
        clean[id] = v;
        updated++;
      } else {
        delete clean[id];
        if (mergeMode === "merge") updated++;
      }
    }
    const txId = inventoryStore.replaceAll(
      clean,
      mergeMode === "replace" ? "截图识别写入材料仓库" : "截图识别合并材料仓库",
    );
    toastWithUndo(
      mergeMode === "replace"
        ? `已通过截图识别写入 ${Object.keys(clean).length} 种材料`
        : `已通过截图识别合并更新 ${updated} 种材料`,
      txId,
      "success",
    );
  }
</script>

<svelte:head>
  <title>材料仓库 | EFKit</title>
</svelte:head>

{#if gate.ready}
  <div class="inv-page">
  <section class="ef-panel inv-toolbar">
    <div class="inv-toolbar-left">
      <h1 class="ef-page-title">材料仓库</h1>
      <span class="ef-badge tabular-nums">已录入 {filledKinds} / {allItems.length} 种</span>
      <div data-tour="inventory-mode">
        <SegmentedControl
          value={viewMode}
          ariaLabel="仓库材料显示范围"
          options={[
            { value: "needed", label: `当前规划所需 (${neededKindsCount})`, disabled: !hasDemand },
            { value: "all", label: `全部材料 (${allItems.length})` },
          ]}
          onchange={(v) => (viewMode = v)}
        />
      </div>
    </div>

    <div class="inv-toolbar-right">
      {#if hasDemand}
        <a href="/planner" class="ef-btn ef-btn--sm">
          <span>返回养成规划</span><ArrowRight size={12} />
        </a>
      {/if}
      <button
        type="button"
        class="ef-btn ef-btn--sm"
        onclick={() => syncHubStore.openHub("skland")}
      >
        <RefreshCw size={13} />
        <span>森空岛同步</span>
      </button>
      <button
        type="button"
        data-tour="inventory-vision"
        class="ef-btn ef-btn--dark ef-btn--sm"
        onclick={() => (visionOpen = true)}
      >
        <Camera size={14} />
        <span>截图识别</span>
      </button>
      <SearchInput
        bind:value={query}
        allowClear
        ariaLabel="搜索材料"
        placeholder="搜索材料..."
        class="inv-search"
      />
      {#if filledKinds > 0}
        <button type="button" class="ef-btn ef-btn--sm ef-btn--danger" onclick={handleClearInventory}>
          <Trash2 size={12} />
          <span>清空仓库</span>
        </button>
      {/if}
    </div>
  </section>

  <div data-tour="inventory-grid" class="inv-groups">
    {#if visibleGroups.length === 0}
      <div class="ef-empty">
        <span>未找到匹配的材料。</span>
        {#if query}
          <button type="button" class="ef-btn ef-btn--sm" onclick={() => (query = "")}>
            清空搜索
          </button>
        {/if}
      </div>
    {:else}
      {#each visibleGroups as grp (grp.id)}
        <InventoryCategorySection
          title={grp.title}
          items={grp.items}
          {demandByItem}
          {operatorsByItem}
        />
      {/each}
    {/if}
  </div>

  <InventoryVisionImportModal
    bind:open={visionOpen}
    onApply={handleApplyVisionInventory}
  />
</div>
{:else if gate.error}
  <div class="ef-empty" role="alert">
    <span>材料仓库数据加载失败：{gate.error}</span>
    <button type="button" class="ef-btn ef-btn--sm" onclick={gate.retry}>
      重试
    </button>
  </div>
{:else}
  <ProgressBar fixedTop active label="正在加载材料仓库" />
{/if}

<style>
  .inv-page { display: flex; flex-direction: column; gap: 1rem; }
  .inv-toolbar {
    display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between;
    gap: 0.625rem; padding: 0.75rem 1rem;
  }
  .inv-toolbar-left, .inv-toolbar-right {
    display: flex; flex-wrap: wrap; align-items: center; gap: 0.5rem;
  }
  .inv-toolbar-right { width: 100%; }
  :global(.inv-search) { flex: 1 1 100%; }
  @media (min-width: 640px) {
    .inv-toolbar-right { width: auto; }
    :global(.inv-search) { width: 15rem; flex: none; }
  }
  .inv-groups { display: flex; flex-direction: column; gap: 1rem; }
</style>
