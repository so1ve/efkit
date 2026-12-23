<script lang="ts">
  let {
    gapMs,
    heavyCount,
    needsSp,
  }: {
    gapMs: number;
    heavyCount: number;
    needsSp: boolean;
  } = $props();

  const secText = $derived((gapMs / 1000).toFixed(1));
  const mode = $derived(needsSp ? "攒技" : "等待");
</script>

<div
  class="cgp-root"
  title="{mode} {secText}s{heavyCount ? `，重击 ${heavyCount} 次` : ""}"
>
  <span class="cgp-top">{heavyCount > 0 ? `重击x${heavyCount}` : "驻场"}</span>
  <span class="cgp-line" aria-hidden="true"></span>
  <small class="font-display-num">+{secText}s{mode}</small>
</div>

<style>
  .cgp-root {
    display: flex;
    flex-direction: column;
    align-items: center;
    padding: 1.25rem 2px 0;
    user-select: none;
  }
  .cgp-top {
    border-radius: 3px;
    border: 1px dashed color-mix(in srgb, var(--accent) 55%, transparent);
    background: color-mix(in srgb, var(--accent-bg) 30%, transparent);
    padding: 1px 5px;
    font-size: 9.5px;
    font-weight: 700;
    color: var(--ink-secondary);
    white-space: nowrap;
  }
  .cgp-line {
    width: 2rem;
    border-top: 1px dashed var(--border-strong);
    margin: 4px 0;
  }
  .cgp-root small {
    font-size: 9.5px;
    color: var(--ink-muted);
  }
</style>
