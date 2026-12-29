<script lang="ts" generics="T extends string">
  import type { Component, Snippet } from "svelte";

  export interface TabItem<V extends string = string> {
    value: V;
    label: string;
    badge?: string | number | null;
    icon?: Component<{ size?: number }>;
    disabled?: boolean;
  }

  let {
    value = $bindable(),
    items,
    ariaLabel,
    variant = "underline",
    size = "sm",
    class: className = "",
    item: itemSnippet,
    onchange,
  }: {
    value: T;
    items: readonly TabItem<T>[];
    ariaLabel?: string;
    variant?: "underline" | "pill";
    size?: "sm" | "md";
    class?: string;
    item?: Snippet<[{ item: TabItem<T>; active: boolean }]>;
    onchange?: (next: T) => void;
  } = $props();

  let listEl = $state<HTMLDivElement | null>(null);

  function selectItem(entry: TabItem<T>) {
    if (entry.disabled || entry.value === value) return;
    value = entry.value;
    onchange?.(entry.value);
  }

  function handleKeydown(e: KeyboardEvent, idx: number) {
    const enabledIndices = items
      .map((entry, i) => (entry.disabled ? -1 : i))
      .filter((i) => i >= 0);
    if (enabledIndices.length === 0) return;

    const pos = enabledIndices.indexOf(idx);
    let targetIdx: number | null = null;
    if (e.key === "ArrowRight") {
      targetIdx = enabledIndices[(pos + 1) % enabledIndices.length]!;
    } else if (e.key === "ArrowLeft") {
      targetIdx = enabledIndices[(pos - 1 + enabledIndices.length) % enabledIndices.length]!;
    } else if (e.key === "Home") {
      targetIdx = enabledIndices[0]!;
    } else if (e.key === "End") {
      targetIdx = enabledIndices[enabledIndices.length - 1]!;
    }
    if (targetIdx === null) return;

    e.preventDefault();
    const target = items[targetIdx];
    if (!target) return;
    selectItem(target);
    const tabs = listEl?.querySelectorAll<HTMLButtonElement>('[role="tab"]');
    tabs?.[targetIdx]?.focus();
  }
</script>

<div class="ef-tabs-root {className}">
  <div class="ef-tabs-row">
    <div
      bind:this={listEl}
      role="tablist"
      aria-label={ariaLabel}
      class="ef-tabs-list ef-tabs-list--{variant} ef-tabs-list--{size} no-scrollbar"
    >
      {#each items as entry, idx (entry.value)}
        {const isActive = $derived(value === entry.value)}
        <button
          type="button"
          role="tab"
          aria-selected={isActive}
          tabindex={isActive ? 0 : -1}
          disabled={entry.disabled}
          data-state={isActive ? "active" : "inactive"}
          class="ef-tabs-trigger ef-tabs-trigger--{variant} ef-tabs-trigger--{size}"
          onclick={() => selectItem(entry)}
          onkeydown={(e) => handleKeydown(e, idx)}
        >
          {#if itemSnippet}
            {@render itemSnippet({ item: entry, active: isActive })}
          {:else}
            {#if entry.icon}
              {const Icon = $derived(entry.icon)}
              <Icon size={13} />
            {/if}
            <span>{entry.label}</span>
            {#if entry.badge != null && entry.badge !== ""}
              <span class="ef-tabs-badge tabular-nums">{entry.badge}</span>
            {/if}
          {/if}
        </button>
      {/each}
    </div>
  </div>
</div>

<style>
  .ef-tabs-root {
    min-width: 0;
  }
  .ef-tabs-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    min-width: 0;
  }
  .ef-tabs-list {
    display: inline-flex;
    align-items: center;
    gap: 0.25rem;
    max-width: 100%;
    overflow-x: auto;
  }
  .ef-tabs-list--underline {
    width: 100%;
    border-bottom: 1px solid var(--border);
    gap: 0.125rem;
  }
  .ef-tabs-trigger {
    display: inline-flex;
    align-items: center;
    gap: 0.3rem;
    border: 0;
    background: transparent;
    color: var(--ink-muted);
    font-size: 0.75rem;
    font-weight: 600;
    white-space: nowrap;
    flex-shrink: 0;
    transition:
      color var(--motion-fast) ease,
      background-color var(--motion-fast) ease,
      border-color var(--motion-fast) ease;
  }
  .ef-tabs-trigger--sm {
    height: 1.875rem;
    padding: 0 0.6rem;
  }
  .ef-tabs-trigger--md {
    height: 2.125rem;
    padding: 0 0.75rem;
  }
  .ef-tabs-trigger:hover:not(:disabled) {
    color: var(--ink);
  }
  .ef-tabs-trigger--underline {
    position: relative;
    margin-bottom: -1px;
    border-bottom: 2px solid transparent;
  }
  .ef-tabs-trigger--underline[data-state="active"] {
    color: var(--ink);
    border-bottom-color: var(--accent);
  }
  .ef-tabs-trigger--pill {
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    background: var(--surface-subtle);
    color: var(--ink-secondary);
  }
  .ef-tabs-trigger--pill:hover:not(:disabled):not([data-state="active"]) {
    border-color: var(--border-strong);
    color: var(--ink);
  }
  .ef-tabs-trigger--pill[data-state="active"] {
    background: var(--ink);
    border-color: var(--ink);
    color: var(--surface);
  }
  .ef-tabs-trigger:disabled {
    opacity: 0.35;
    cursor: not-allowed;
  }
  .ef-tabs-badge {
    padding: 0 0.3rem;
    border-radius: var(--radius-xs);
    background: var(--surface-subtle);
    color: var(--ink-secondary);
    font-size: 0.625rem;
    font-weight: 600;
    line-height: 1.35;
  }
  .ef-tabs-trigger--underline[data-state="active"] .ef-tabs-badge {
    background: var(--accent-bg);
    color: var(--ink);
  }
  .ef-tabs-trigger--pill .ef-tabs-badge {
    background: var(--surface);
    border: 1px solid var(--border-subtle);
    color: var(--ink-secondary);
  }
  .ef-tabs-trigger--pill[data-state="active"] .ef-tabs-badge {
    background: color-mix(in srgb, var(--surface) 18%, transparent);
    border-color: transparent;
    color: var(--surface);
  }
</style>
