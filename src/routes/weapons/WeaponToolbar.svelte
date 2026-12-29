<script lang="ts">
  import { Check, RefreshCw, RotateCcw, SlidersHorizontal, Sparkles } from "@lucide/svelte";
  import { toast } from "svelte-sonner";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import { syncHubStore } from "#lib/stores/sync-hub.svelte";

  let {
    ownedCount,
    totalCount,
    equippedCount,
    graduatedCount,
    batchMode = $bindable(false),
  }: {
    ownedCount: number;
    totalCount: number;
    equippedCount: number;
    graduatedCount: number;
    batchMode: boolean;
  } = $props();

  function handleMaxAllWeapons() {
    rosterStore.maxAllWeapons();
    toast.success("已将专武与已持有武器设为突4 Lv.90 无瑕毕业", {
      action: { label: "撤销", onClick: () => rosterStore.undo() },
    });
  }

  function handleResetWeapons() {
    rosterStore.resetWeapons();
    toast.info("已清空武器库持有与干员武器装备", {
      action: { label: "撤销", onClick: () => rosterStore.undo() },
    });
  }
</script>

<div class="wt-wrap">
  <div class="wt-row">
    <div class="wt-left">
      <h1 class="ef-page-title">武器</h1>
      <span class="ef-badge tabular-nums">已持有 {ownedCount} / {totalCount}</span>
      <span class="ef-badge tabular-nums">已装备 {equippedCount}</span>
      <span class="ef-badge ef-badge--ok tabular-nums">基质毕业 {graduatedCount}</span>
    </div>

    <div class="wt-actions">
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
        aria-pressed={batchMode}
        class={["ef-btn ef-btn--sm", batchMode && "ef-btn--primary"]}
        onclick={() => (batchMode = !batchMode)}
      >
        {#if batchMode}
          <Check size={14} />
          <span>完成批量维护</span>
        {:else}
          <SlidersHorizontal size={13} />
          <span>批量维护</span>
        {/if}
      </button>
    </div>
  </div>

  {#if batchMode}
    <div class="ef-banner ef-banner--accent ef-banner--center wt-batch-strip">
      <span class="wt-batch-hint">武器库预设（不影响干员等级与技能）</span>
      <div class="wt-batch-btns">
        <button type="button" class="ef-btn ef-btn--xs" onclick={handleMaxAllWeapons}>
          <Sparkles size={12} color="var(--accent)" />
          <span>专武满级满破</span>
        </button>
        <button type="button" class="ef-btn ef-btn--xs ef-btn--danger" onclick={handleResetWeapons}>
          <RotateCcw size={12} />
          <span>清空武器持有</span>
        </button>
      </div>
    </div>
  {/if}
</div>

<style>
  .wt-wrap { display: flex; flex-direction: column; gap: 0.625rem; }
  .wt-row { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.625rem; }
  .wt-left, .wt-actions, .wt-batch-btns { display: flex; flex-wrap: wrap; align-items: center; gap: 0.45rem; }
  .wt-batch-strip { flex-wrap: wrap; justify-content: space-between; }
  .wt-batch-hint { font-size: 0.72rem; color: var(--ink-secondary); }
</style>
