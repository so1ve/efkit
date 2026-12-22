<script lang="ts">
  import type { Snippet } from "svelte";
  import HorizontalScrollStrip from "#lib/components/ui/HorizontalScrollStrip.svelte";

  let {
    label = "",
    ariaLabel = "筛选与对比选项",
    children,
    trailing,
  }: {
    label?: string;
    ariaLabel?: string;
    children: Snippet;
    trailing?: Snippet;
  } = $props();
</script>

<div class="scb-root">
  <div class="scb-main">
    {#if label}
      <span class="scb-label">{label}</span>
    {/if}
    <div class="scb-strip">
      <HorizontalScrollStrip fadeFrom="subtle" {ariaLabel}>
        {@render children()}
      </HorizontalScrollStrip>
    </div>
  </div>

  {#if trailing}
    <div class="scb-trailing">
      {@render trailing()}
    </div>
  {/if}
</div>

<style>
  .scb-root {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    border-radius: 4px;
    border: 1px solid var(--border-subtle);
    background: color-mix(in srgb, var(--surface-subtle) 55%, transparent);
    padding: 0.375rem 0.625rem;
    font-size: 0.75rem;
  }
  .scb-main { display: flex; min-width: 0; max-width: 100%; flex: 1; align-items: center; gap: 0.375rem; }
  .scb-label { flex-shrink: 0; font-weight: 600; color: var(--ink-secondary); white-space: nowrap; }
  .scb-strip { min-width: 0; flex: 1; }
  .scb-trailing { flex-shrink: 0; font-size: 0.6875rem; color: var(--ink-muted); }
</style>
