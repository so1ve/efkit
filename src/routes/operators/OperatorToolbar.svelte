<script lang="ts">
  import { Camera, Check, Gift, RefreshCw, RotateCcw, SlidersHorizontal, Sparkles } from "@lucide/svelte";
  import { toastWithUndo } from "#lib/stores/history.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import { syncHubStore } from "#lib/stores/sync-hub.svelte";

  let {
    ownedCount,
    totalCount,
    e4Count,
    plannedCount = 0,
    hasPersonalData = false,
    batchMode = $bindable(false),
    onOpenVision,
    onOpenStandardSelector,
  }: {
    ownedCount: number;
    totalCount: number;
    e4Count: number;
    plannedCount?: number;
    hasPersonalData?: boolean;
    batchMode: boolean;
    onOpenVision: () => void;
    onOpenStandardSelector: () => void;
  } = $props();

  function handleMaxedAll() {
    const txId = rosterStore.applyMaxedAll();
    toastWithUndo(`已将全部 ${totalCount} 名干员与武器设为 Lv.90 满级满专三`, txId, "success");
  }

  function handleFreshStart() {
    const txId = rosterStore.applyFreshStart();
    toastWithUndo("已切换为新号初始状态，可直接勾选你持有的干员", txId, "info");
  }
</script>

<div class="ot-wrap">
  <div class="ot-row">
    <div class="ot-left">
      <h1 class="ef-page-title">干员</h1>
      {#if hasPersonalData}
        <span class="ef-badge tabular-nums">已持有 {ownedCount} / {totalCount}</span>
        <span class="ef-badge tabular-nums">精四 {e4Count}</span>
        {#if plannedCount > 0}
          <span class="ef-badge ef-badge--accent tabular-nums">养成中 {plannedCount}</span>
        {/if}
      {:else}
        <span class="ef-badge tabular-nums">图鉴 {totalCount} 名</span>
        <span class="ef-badge">默认满练参考</span>
      {/if}
    </div>

    <div class="ot-actions">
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
        data-tour="roster-vision"
        class="ef-btn ef-btn--sm"
        onclick={onOpenVision}
      >
        <Camera size={13} />
        <span>截图识别</span>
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
    <div class="ot-onboard" role="status">
      <span class="ot-onboard-txt">
        尚未录入个人 BOX，同步森空岛或清空从新号开始勾选后，战斗排轴与配队推荐将按你的真实练度计算
      </span>
      <div class="ot-batch-btns">
        <button
          type="button"
          class="ef-btn ef-btn--xs ef-btn--primary"
          onclick={() => syncHubStore.openHub("skland")}
        >
          <RefreshCw size={11} />
          <span>森空岛同步</span>
        </button>
        <button type="button" class="ef-btn ef-btn--xs" onclick={handleFreshStart}>
          <RotateCcw size={11} />
          <span>从新号手动勾选</span>
        </button>
      </div>
    </div>
  {:else if batchMode}
    <div class="ef-banner ef-banner--accent ef-banner--center ot-batch-strip">
      <span class="ot-batch-hint">已在持有卡片下方展开精阶、等级与潜能快捷编辑</span>
      <div class="ot-batch-btns">
        <button type="button" class="ef-btn ef-btn--xs" onclick={handleMaxedAll}>
          <Sparkles size={12} color="var(--accent)" />
          <span>全员满级满专三</span>
        </button>
        <button type="button" class="ef-btn ef-btn--xs ef-btn--danger" onclick={handleFreshStart}>
          <RotateCcw size={12} />
          <span>重置初始状态</span>
        </button>
      </div>
    </div>
  {/if}
</div>

<style>
  .ot-wrap { display: flex; flex-direction: column; gap: 0.55rem; }
  .ot-row { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem 0.75rem; }
  .ot-left, .ot-actions, .ot-batch-btns { display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem; }
  .ot-onboard {
    display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between;
    gap: 0.45rem 0.75rem; padding: 0.45rem 0.65rem;
    border-radius: var(--radius-sm);
    border: 1px solid color-mix(in srgb, var(--auto) 30%, var(--border));
    border-left: 3px solid var(--auto);
    background: color-mix(in srgb, var(--auto-bg) 35%, var(--surface));
  }
  .ot-onboard-txt { font-size: 0.72rem; color: var(--ink-secondary); line-height: 1.45; }
  .ot-batch-strip { flex-wrap: wrap; justify-content: space-between; }
  .ot-batch-hint { font-size: 0.72rem; color: var(--ink-secondary); }
</style>
