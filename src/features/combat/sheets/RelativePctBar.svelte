<script lang="ts">
  let {
    pct,
    maxBar,
    color = "var(--cat-op)",
  }: {
    pct: number;
    maxBar: number;
    color?: string;
  } = $props();

  const width = $derived(Math.max(4, Math.min(100, (pct / maxBar) * 100)));
</script>

<div class="rpb-root">
  <div class="rpb-track">
    <div class="rpb-fill" style={`width:${width}%;background:${color};`}></div>
  </div>
  <span class="rpb-val font-display-num">{pct.toFixed(1)}%</span>
</div>

<style>
  .rpb-root { display: flex; align-items: center; gap: 0.5rem; }
  .rpb-track {
    height: 0.625rem;
    flex: 1;
    overflow: hidden;
    border-radius: 999px;
    background: var(--surface-subtle);
  }
  .rpb-fill { height: 100%; border-radius: 999px; }
  .rpb-val {
    width: 3rem;
    flex-shrink: 0;
    text-align: right;
    font-size: 0.75rem;
    font-weight: 700;
    color: var(--ink);
  }
</style>
