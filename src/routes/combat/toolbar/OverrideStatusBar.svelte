<script lang="ts">
  import { Lock, RotateCcw } from "@lucide/svelte";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { useCombatUi } from "../context";

  let {
    compact = false,
  }: {
    compact?: boolean;
  } = $props();

  const ui = useCombatUi();
  const summary = $derived(combatStore.overrideSummary);
  const itemsText = $derived(summary.items.join(" / "));

  function handleReset() {
    ui.selectedStepIndex = null;
    combatStore.resetAllOverridesToAuto();
  }
</script>

{#if summary.count > 0}
  {#if compact}
    <button
      type="button"
      class="osb-compact"
      title="当前手动覆盖: {itemsText}（点击全部恢复自动）"
      onclick={handleReset}
    >
      <Lock size={10} />
      <span>锁{summary.count}</span>
      <RotateCcw size={10} />
    </button>
  {:else}
    <div class="osb-pill" title="当前手动覆盖项: {itemsText}">
      <span class="osb-count">
        <Lock size={10} />
        <span>已锁 {summary.count} 项</span>
      </span>
      <button
        type="button"
        class="osb-reset"
        title="将已锁定的 {summary.items.join('、')} 全部恢复为自动推荐"
        onclick={handleReset}
      >
        <RotateCcw size={10} />
        <span>全部恢复自动</span>
      </button>
    </div>
  {/if}
{/if}

<style>
  .osb-pill {
    display: inline-flex;
    height: 1.75rem;
    flex-shrink: 0;
    align-items: center;
    overflow: hidden;
    border-radius: 4px;
    border: 1px solid var(--accent);
    background: var(--accent-bg);
    font-size: 0.6875rem;
    color: var(--ink);
  }
  .osb-count {
    display: inline-flex;
    align-items: center;
    gap: 0.25rem;
    padding: 0 0.5rem;
    font-weight: 700;
    white-space: nowrap;
  }
  .osb-reset {
    display: inline-flex;
    height: 100%;
    align-items: center;
    gap: 0.25rem;
    border: 0;
    border-left: 1px solid color-mix(in srgb, var(--accent) 50%, transparent);
    background: color-mix(in srgb, var(--surface) 82%, transparent);
    padding: 0 0.5rem;
    font-size: 0.6875rem;
    font-weight: 600;
    color: var(--ink-secondary);
    white-space: nowrap;
  }
  .osb-reset:hover {
    background: var(--surface);
    color: var(--ink);
  }
  .osb-compact {
    display: inline-flex;
    height: 1.5rem;
    align-items: center;
    gap: 2px;
    border-radius: 4px;
    border: 1px solid var(--accent);
    background: var(--accent-bg);
    padding: 0 0.375rem;
    font-size: 0.625rem;
    font-weight: 700;
    color: var(--ink);
    white-space: nowrap;
  }
</style>
