<script lang="ts">
  import { Camera, Layers, RotateCcw, Sparkles } from "@lucide/svelte";
  import { toast } from "svelte-sonner";
  import { rosterStore } from "#lib/stores/roster.svelte";

  let {
    ownedCount,
    totalCount,
    e4Count,
    expandAll,
    onToggleExpandAll,
    onOpenVision,
  }: {
    ownedCount: number;
    totalCount: number;
    e4Count: number;
    expandAll: boolean;
    onToggleExpandAll: () => void;
    onOpenVision: () => void;
  } = $props();

  function handleMaxedAll() {
    rosterStore.applyMaxedAll();
    toast.success(`已将全部 ${totalCount} 名干员与武器设为 Lv.90 满级满专三`);
  }

  function handleFreshStart() {
    rosterStore.applyFreshStart();
    toast.info("已将干员名册重置为初始状态");
  }
</script>

<div class="rb-top-row">
  <div class="rb-title-row">
    <h1 class="rb-title">干员名册</h1>
    <span class="ef-badge tabular-nums">已持有 {ownedCount} / {totalCount}</span>
    <span class="ef-badge tabular-nums">精四 {e4Count} 名</span>
  </div>

  <div class="rb-actions">
    <button
      type="button"
      data-tour="roster-vision"
      class="ef-btn ef-btn--dark ef-btn--sm"
      onclick={onOpenVision}
    >
      <Camera size={14} />
      <span>截图识别</span>
    </button>
    <button type="button" class="ef-btn ef-btn--sm" onclick={onToggleExpandAll}>
      <Layers size={12} />
      <span>{expandAll ? "收起详情" : "展开技能与武器"}</span>
    </button>
    <button type="button" class="ef-btn ef-btn--sm" onclick={handleMaxedAll}>
      <Sparkles size={13} color="var(--accent)" />
      <span>全员满级满专三</span>
    </button>
    <button type="button" class="ef-btn ef-btn--sm" onclick={handleFreshStart}>
      <RotateCcw size={12} />
      <span>重置为初始状态</span>
    </button>
  </div>
</div>

<style>
  .rb-top-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.625rem;
  }
  .rb-title-row, .rb-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.45rem;
  }
  .rb-title {
    margin: 0;
    font-size: 0.875rem;
    font-weight: 700;
    color: var(--ink);
  }
</style>
