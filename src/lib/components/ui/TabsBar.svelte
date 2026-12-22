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
    onchange,
    trailing,
  }: {
    value: T;
    items: readonly TabItem<T>[];
    ariaLabel?: string;
    variant?: "underline" | "pill" | "segment";
    size?: "sm" | "md";
    class?: string;
    onchange?: (next: T) => void;
    trailing?: Snippet;
  } = $props();

  function handleChange(next: string) {
    const match = items.find((i) => i.value === next);
    if (!match) return;
    value = match.value;
    onchange?.(match.value);
  }
</script>

<Tabs.Root value={value} onValueChange={handleChange} class="ef-tabs-root {className}">
  <div class="ef-tabs-row">
    <Tabs.List aria-label={ariaLabel} class="ef-tabs-list ef-tabs-list--{variant} ef-tabs-list--{size} no-scrollbar">
      {#each items as item (item.value)}
        <Tabs.Trigger
          value={item.value}
          disabled={item.disabled}
          class="ef-tabs-trigger ef-tabs-trigger--{variant} ef-tabs-trigger--{size}"
        >
          {#if item.icon}
            {const Icon = $derived(item.icon)}
            <Icon size={13} />
          {/if}
          <span>{item.label}</span>
          {#if item.badge != null && item.badge !== ""}
            <span class="ef-tabs-badge tabular-nums">{item.badge}</span>
          {/if}
        </Tabs.Trigger>
      {/each}
    </Tabs.List>
    {#if trailing}
      <div class="ef-tabs-trailing">
        {@render trailing()}
      </div>
    {/if}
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
  :global(.ef-tabs-list--segment) {
    padding: 2px;
    border-radius: 5px;
    border: 1px solid var(--border);
    background: var(--surface-subtle);
    gap: 2px;
  }
  :global(.ef-tabs-trigger) {
    display: inline-flex;
    align-items: center;
    gap: 0.3rem;
    border: 0;
    background: transparent;
    color: var(--ink-muted);
    font-size: 0.75rem;
    font-weight: 500;
    white-space: nowrap;
    flex-shrink: 0;
    transition: color 0.12s ease, background-color 0.12s ease, border-color 0.12s ease;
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
    font-weight: 700;
    border-bottom-color: var(--accent);
  }
  :global(.ef-tabs-trigger--pill) {
    border-radius: 4px;
    border: 1px solid var(--border);
    background: var(--surface-subtle);
  }
  :global(.ef-tabs-trigger--pill[data-state="active"]) {
    background: var(--ink);
    border-color: var(--ink);
    color: var(--surface);
    font-weight: 600;
  }
  :global(.ef-tabs-trigger--segment) {
    border-radius: 3px;
  }
  :global(.ef-tabs-trigger--segment[data-state="active"]) {
    background: var(--surface);
    color: var(--ink);
    font-weight: 600;
    box-shadow: var(--shadow-xs);
  }
  :global(.ef-tabs-trigger:disabled) {
    opacity: 0.35;
    cursor: not-allowed;
  }
  .ef-tabs-badge {
    padding: 0 0.3rem;
    border-radius: 3px;
    background: var(--surface-subtle);
    color: var(--ink-secondary);
    font-size: 0.625rem;
    font-weight: 700;
  }
  .ef-tabs-trailing {
    display: flex;
    align-items: center;
    gap: 0.375rem;
    flex-shrink: 0;
  }
</style>
