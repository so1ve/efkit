<script lang="ts" generics="T extends string">
  import { Tabs } from "bits-ui";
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

  function getTabValue(): string {
    return value;
  }

  function setTabValue(next: string) {
    const entry = items.find((i) => i.value === next);
    if (!entry || entry.disabled || entry.value === value) return;
    value = entry.value;
    onchange?.(entry.value);
  }
</script>

<Tabs.Root
  bind:value={getTabValue, setTabValue}
  loop
  class="ef-tabs-root {className}"
>
  <div class="ef-tabs-row">
    <Tabs.List
      aria-label={ariaLabel}
      class="ef-tabs-list ef-tabs-list--{variant} ef-tabs-list--{size} no-scrollbar"
    >
      {#each items as entry (entry.value)}
        {const isActive = $derived(value === entry.value)}
        <Tabs.Trigger
          value={entry.value}
          disabled={entry.disabled}
          class="ef-tabs-trigger ef-tabs-trigger--{variant} ef-tabs-trigger--{size}"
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
        </Tabs.Trigger>
      {/each}
    </Tabs.List>
  </div>
</Tabs.Root>

<style>
  :global(.ef-tabs-root) {
    min-width: 0;
  }
  .ef-tabs-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    min-width: 0;
  }
  :global(.ef-tabs-list) {
    display: inline-flex;
    align-items: center;
    gap: 0.25rem;
    max-width: 100%;
    overflow-x: auto;
  }
  :global(.ef-tabs-list--underline) {
    width: 100%;
    border-bottom: 1px solid var(--border);
    gap: 0.125rem;
  }
  :global(.ef-tabs-trigger) {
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
  :global(.ef-tabs-trigger--sm) {
    height: 1.875rem;
    padding: 0 0.6rem;
  }
  :global(.ef-tabs-trigger--md) {
    height: 2.125rem;
    padding: 0 0.75rem;
  }
  :global(.ef-tabs-trigger:hover:not(:disabled)) {
    color: var(--ink);
  }
  :global(.ef-tabs-trigger--underline) {
    position: relative;
    margin-bottom: -1px;
    border-bottom: 2px solid transparent;
  }
  :global(.ef-tabs-trigger--underline[data-state="active"]) {
    color: var(--ink);
    border-bottom-color: var(--accent);
  }
  :global(.ef-tabs-trigger--pill) {
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    background: var(--surface-subtle);
    color: var(--ink-secondary);
  }
  :global(.ef-tabs-trigger--pill:hover:not(:disabled):not([data-state="active"])) {
    border-color: var(--border-strong);
    color: var(--ink);
  }
  :global(.ef-tabs-trigger--pill[data-state="active"]) {
    background: var(--ink);
    border-color: var(--ink);
    color: var(--surface);
  }
  :global(.ef-tabs-trigger:disabled) {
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
  :global(.ef-tabs-trigger--underline[data-state="active"]) .ef-tabs-badge {
    background: var(--accent-bg);
    color: var(--ink);
  }
  :global(.ef-tabs-trigger--pill) .ef-tabs-badge {
    background: var(--surface);
    border: 1px solid var(--border-subtle);
    color: var(--ink-secondary);
  }
  :global(.ef-tabs-trigger--pill[data-state="active"]) .ef-tabs-badge {
    background: color-mix(in srgb, var(--surface) 18%, transparent);
    border-color: transparent;
    color: var(--surface);
  }
</style>
