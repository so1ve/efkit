<script lang="ts">
  import { Camera, Check, RotateCcw, SlidersHorizontal, Sparkles } from "@lucide/svelte";
  import { toast } from "svelte-sonner";
  import { rosterStore } from "#lib/stores/roster.svelte";

  let {
    ownedCount,
    totalCount,
    e4Count,
    batchMode = $bindable(false),
    onOpenVision,
  }: {
    ownedCount: number;
    totalCount: number;
    e4Count: number;
    batchMode: boolean;
    onOpenVision: () => void;
  } = $props();

  function handleMaxedAll() {
    rosterStore.applyMaxedAll();
    toast.success(`已将全部 ${totalCount} 名干员与武器设为 Lv.90 满级满专三`, {
      action: { label: "撤销", onClick: () => rosterStore.undo() },
    });
  }

  function handleFreshStart() {
    rosterStore.applyFreshStart();
    toast.info("已将干员名册重置为初始状态", {
      action: { label: "撤销", onClick: () => rosterStore.undo() },
    });
  }
</script>

<div class="ot-wrap">
  <div class="ot-row">
    <div class="ot-left">
      <h1 class="ot-title">干员</h1>
      <span class="ef-badge tabular-nums">已持有 {ownedCount} / {totalCount}</span>
      <span class="ef-badge tabular-nums">精四 {e4Count}</span>
    </div>

    <div class="ot-actions">
      <button
        type="button"
        data-tour="roster-vision"
        class="ef-btn ef-btn--sm"
        onclick={onOpenVision}
      >
        <Camera size={14} />
        <span>截图识别</span>
      </button>
      <button
        type="button"
        aria-pressed={batchMode}
        class={["ef-btn ef-btn--sm", batchMode ? "ef-btn--primary" : "ef-btn--dark"]}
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
    <div class="ot-batch-strip">
      <span class="ot-batch-hint">快捷预设</span>
      <div class="ot-batch-btns">
        <button type="button" class="ef-btn ef-btn--xs" onclick={handleMaxedAll}>
          <Sparkles size={12} color="var(--accent)" />
          <span>全员满级满专三</span>
        </button>
        <button type="button" class="ef-btn ef-btn--xs" onclick={handleFreshStart}>
          <RotateCcw size={12} />
          <span>重置初始状态</span>
        </button>
      </div>
    </div>
  {/if}
</div>

<style>
  .ot-wrap { display: flex; flex-direction: column; gap: 0.625rem; }
  .ot-row { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.625rem; }
  .ot-left, .ot-actions, .ot-batch-btns { display: flex; flex-wrap: wrap; align-items: center; gap: 0.45rem; }
  .ot-title { margin: 0; font-size: 1rem; font-weight: 800; color: var(--ink); letter-spacing: -0.01em; }
  .ot-batch-strip {
    display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem;
    padding: 0.5rem 0.625rem; border-radius: var(--radius-sm);
    border: 1px solid color-mix(in srgb, var(--accent) 45%, var(--border));
    background: color-mix(in srgb, var(--accent-bg) 45%, var(--surface-subtle));
  }
  .ot-batch-hint { font-size: 0.72rem; color: var(--ink-secondary); }
</style>
