<script lang="ts">
  import { Check, Gift, RefreshCw, RotateCcw, SlidersHorizontal } from "@lucide/svelte";
  import { toastWithUndo } from "#lib/stores/history.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import { syncHubStore } from "#lib/stores/sync-hub.svelte";

  let {
    ownedCount,
    totalCount,
    equippedCount,
    graduatedCount,
    hasPersonalData = false,
    batchMode = $bindable(false),
    onOpenStandardSelector,
  }: {
    ownedCount: number;
    totalCount: number;
    equippedCount: number;
    graduatedCount: number;
    hasPersonalData?: boolean;
    batchMode: boolean;
    onOpenStandardSelector: () => void;
  } = $props();

  function handleResetWeapons() {
    const txId = rosterStore.resetWeapons();
    toastWithUndo("已清空武器库持有与干员武器装备，可直接勾选已有武器", txId, "info");
  }
</script>

<div class="wt-wrap">
  <div class="wt-row">
    <div class="wt-left">
      <h1 class="ef-page-title">武器</h1>
      {#if hasPersonalData}
        <span class="ef-badge tabular-nums">已持有 {ownedCount} / {totalCount}</span>
        <span class="ef-badge tabular-nums">已装备 {equippedCount}</span>
        {#if graduatedCount > 0}
          <span class="ef-badge ef-badge--ok tabular-nums">基质毕业 {graduatedCount}</span>
        {/if}
      {:else}
        <span class="ef-badge tabular-nums">图鉴 {totalCount} 把</span>
        <span class="ef-badge">默认满练参考</span>
      {/if}
    </div>

    <div class="wt-actions">
      <button
        type="button"
        class="ef-btn ef-btn--sm"
        onclick={onOpenStandardSelector}
      >
        <Gift size={13} />
        <span>常驻6★自选</span>
      </button>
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
          <span>完成批量调级</span>
        {:else}
          <SlidersHorizontal size={13} />
          <span>批量调级</span>
        {/if}
      </button>
    </div>
  </div>

  {#if !hasPersonalData && !batchMode}
    <div class="wt-onboard" role="status">
      <span class="wt-onboard-txt">
        尚未录入个人武器库，同步森空岛或清空从零勾选后，战斗排轴可按你的已有武器与持有把数自动配装
      </span>
      <div class="wt-batch-btns">
        <button
          type="button"
          class="ef-btn ef-btn--xs ef-btn--primary"
          onclick={() => syncHubStore.openHub("skland")}
        >
          <RefreshCw size={11} />
          <span>森空岛同步</span>
        </button>
        <button type="button" class="ef-btn ef-btn--xs" onclick={handleResetWeapons}>
          <RotateCcw size={11} />
          <span>清空从零勾选</span>
        </button>
      </div>
    </div>
  {:else if batchMode}
    <div class="ef-banner ef-banner--accent ef-banner--center wt-batch-strip">
      <span class="wt-batch-hint">已在持有武器下方展开突破等级、潜能与持有数量快调（不影响干员练度）</span>
      <div class="wt-batch-btns">
        <button type="button" class="ef-btn ef-btn--xs ef-btn--danger" onclick={handleResetWeapons}>
          <RotateCcw size={12} />
          <span>清空武器持有</span>
        </button>
      </div>
    </div>
  {/if}
</div>

<style>
  .wt-wrap { display: flex; flex-direction: column; gap: 0.55rem; }
  .wt-row { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem 0.75rem; }
  .wt-left, .wt-actions, .wt-batch-btns { display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem; }
  .wt-onboard {
    display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between;
    gap: 0.45rem 0.75rem; padding: 0.45rem 0.65rem;
    border-radius: var(--radius-sm);
    border: 1px solid color-mix(in srgb, var(--auto) 30%, var(--border));
    border-left: 3px solid var(--auto);
    background: color-mix(in srgb, var(--auto-bg) 35%, var(--surface));
  }
  .wt-onboard-txt { font-size: 0.72rem; color: var(--ink-secondary); line-height: 1.45; }
  .wt-batch-strip { flex-wrap: wrap; justify-content: space-between; }
  .wt-batch-hint { font-size: 0.72rem; color: var(--ink-secondary); }
</style>
