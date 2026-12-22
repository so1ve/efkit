<script lang="ts">
  import { Sparkles } from "@lucide/svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import { ELEMENT_COLORS } from "#lib/domains/combat/catalog";
  import type { SynergyBuffCoverageItem } from "#lib/domains/combat/synergy/types";

  let { items }: { items: readonly SynergyBuffCoverageItem[] } = $props();
</script>

<section class="bcl-card">
  <div class="bcl-head">
    <h2 class="bcl-title">团队协同增益与脆弱</h2>
    <span class="bcl-meta tabular-nums">共 {items.length} 项生效</span>
  </div>

  {#if items.length === 0}
    <div class="bcl-empty">当前轴内未检测到持续性团队增益或易伤覆盖</div>
  {:else}
    <div class="bcl-list tabular-nums">
      {#each items.slice(0, 12) as b (b.key)}
        <div class="bcl-item">
          <div class="bcl-row">
            <div class="bcl-left">
              {#if b.ownerName}
                <OperatorAvatar name={b.ownerName} size="xs" />
              {:else}
                <Sparkles size={14} class="bcl-ico-muted" />
              {/if}
              <span class="ef-trunc bcl-label">{b.label}</span>
              {#if b.valueLabel}
                <span class="bcl-val font-display-num">{b.valueLabel}</span>
              {/if}
            </div>
            <span class="bcl-pct font-display-num">{b.uptimePct.toFixed(0)}%</span>
          </div>
          <div class="bcl-track">
            <div
              class="bcl-fill"
              style:width="{Math.max(3, b.uptimePct)}%"
              style:background={b.element ? ELEMENT_COLORS[b.element] : "var(--ink-secondary)"}
            ></div>
          </div>
        </div>
      {/each}
    </div>
  {/if}
</section>

<style>
  .bcl-card { border-radius: 6px; border: 1px solid var(--border); background: var(--surface); padding: 0.875rem; }
  @media (min-width: 640px) { .bcl-card { padding: 1rem; } }
  .bcl-head { display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; border-bottom: 1px solid var(--border-subtle); padding-bottom: 0.625rem; }
  .bcl-title { margin: 0; font-size: 0.875rem; font-weight: 700; color: var(--ink); }
  .bcl-meta { font-size: 0.6875rem; color: var(--ink-muted); white-space: nowrap; }
  .bcl-empty { padding: 1.25rem 0; text-align: center; font-size: 0.75rem; color: var(--ink-muted); }
  .bcl-list { margin-top: 0.625rem; display: flex; flex-direction: column; gap: 0.5rem; font-size: 0.75rem; }
  .bcl-item { display: flex; flex-direction: column; gap: 0.25rem; }
  .bcl-row { display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .bcl-left { display: flex; min-width: 0; align-items: center; gap: 0.375rem; }
  .bcl-label { font-weight: 500; color: var(--ink); }
  .bcl-val { flex-shrink: 0; border-radius: 4px; background: var(--surface-subtle); padding: 0.0625rem 0.25rem; font-size: 0.656rem; font-weight: 700; color: var(--ink-secondary); }
  .bcl-pct { flex-shrink: 0; font-size: 0.6875rem; font-weight: 600; color: var(--ink-secondary); }
  .bcl-track { height: 0.25rem; width: 100%; overflow: hidden; border-radius: 999px; background: var(--surface-subtle); }
  .bcl-fill { height: 100%; border-radius: 999px; transition: width 0.2s ease; }
  :global(.bcl-ico-muted) { color: var(--ink-muted); flex-shrink: 0; }
</style>
