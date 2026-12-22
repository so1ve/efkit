<script lang="ts">
  import { Check } from "@lucide/svelte";

  let {
    filled,
    fillAmount,
    itemName,
    onclick,
  }: {
    filled: boolean;
    fillAmount: number;
    itemName: string;
    onclick: () => void;
  } = $props();
</script>

<button
  type="button"
  class={["check-fill", filled && "is-filled"]}
  title={filled ? "清零此项库存" : `一键标为已齐（填入 ${Math.ceil(fillAmount)}）`}
  aria-label={filled ? `清零 ${itemName} 库存` : `将 ${itemName} 标为已齐`}
  {onclick}
>
  <Check size={14} />
</button>

<style>
  .check-fill {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 1.75rem;
    height: 1.75rem;
    flex-shrink: 0;
    border-radius: 4px;
    border: 1px solid var(--border);
    background: var(--surface-subtle);
    color: var(--ink-muted);
    transition: all 0.14s ease;
  }
  .check-fill:hover {
    border-color: var(--border-strong);
    color: var(--ink);
  }
  .check-fill.is-filled {
    border-color: color-mix(in srgb, var(--ok) 45%, transparent);
    background: var(--ok-bg);
    color: var(--ok);
  }
</style>
