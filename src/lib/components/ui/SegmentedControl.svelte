<script lang="ts" generics="T extends string | number">
  import { RadioGroup, mergeProps } from "bits-ui";
  import type { Component } from "svelte";
  import Tooltip from "./Tooltip.svelte";

  export interface SegmentedOption<V extends string | number = string> {
    value: V;
    label: string;
    title?: string;
    badge?: string | number | null;
    icon?: Component<{ size?: number }>;
    disabled?: boolean;
  }

  let {
    value,
    options,
    size = "sm",
    tone = "default",
    fullWidth = false,
    ariaLabel,
    class: className = "",
    onchange,
  }: {
    value: T | null;
    options: readonly SegmentedOption<T>[];
    size?: "xs" | "sm" | "md";
    tone?: "default" | "accent";
    fullWidth?: boolean;
    ariaLabel?: string;
    class?: string;
    onchange: (next: T) => void;
  } = $props();

  const strValue = $derived(value == null ? "" : String(value));

  function handleChange(v: string) {
    const found = options.find((o) => String(o.value) === v);
    if (found) onchange(found.value);
  }
</script>

{#snippet optionContent(opt: SegmentedOption<T>)}
  {#if opt.icon}
    {const Icon = $derived(opt.icon)}
    <Icon size={size === "xs" ? 11 : 13} />
  {/if}
  <span>{opt.label}</span>
  {#if opt.badge != null && opt.badge !== ""}
    <span class="seg-badge tabular-nums">{opt.badge}</span>
  {/if}
{/snippet}

<RadioGroup.Root
  orientation="horizontal"
  value={strValue}
  onValueChange={handleChange}
  aria-label={ariaLabel}
  class="seg-root seg-root--{size} seg-root--{tone} {fullWidth ? 'is-full' : ''} no-scrollbar {className}"
>
  {#each options as opt (String(opt.value))}
    {#if opt.title}
      <Tooltip text={opt.title}>
        {#snippet child({ props: tipProps })}
          <RadioGroup.Item value={String(opt.value)} disabled={opt.disabled}>
            {#snippet child({ props: radioProps })}
              <button
                {...mergeProps(tipProps, radioProps)}
                class="seg-item {fullWidth ? 'is-full' : ''}"
              >
                {@render optionContent(opt)}
              </button>
            {/snippet}
          </RadioGroup.Item>
        {/snippet}
      </Tooltip>
    {:else}
      <RadioGroup.Item
        value={String(opt.value)}
        disabled={opt.disabled}
        class="seg-item {fullWidth ? 'is-full' : ''}"
      >
        {@render optionContent(opt)}
      </RadioGroup.Item>
    {/if}
  {/each}
</RadioGroup.Root>

<style>
  :global(.seg-root) {
    display: inline-flex;
    align-items: center;
    height: 1.75rem;
    min-width: 0;
    max-width: 100%;
    overflow-x: auto;
    padding: 2px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    background: var(--seg-track);
  }
  :global(.seg-root--xs) {
    height: 1.5rem;
  }
  :global(.seg-root--md) {
    height: 2rem;
  }
  :global(.seg-root.is-full) {
    display: flex;
    width: 100%;
  }
  :global(.seg-item) {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 0.25rem;
    height: 100%;
    padding: 0 0.5rem;
    border: 0;
    border-radius: var(--radius-xs);
    background: transparent;
    color: var(--ink-muted);
    font-size: 0.75rem;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    transition:
      background-color var(--motion-fast) ease,
      color var(--motion-fast) ease;
  }
  :global(.seg-root--xs .seg-item) {
    padding: 0 0.375rem;
    font-size: 0.6875rem;
  }
  :global(.seg-root--md .seg-item) {
    padding: 0 0.6rem;
  }
  :global(.seg-item.is-full) {
    flex: 1 0 auto;
  }
  :global(.seg-item:hover:not(:disabled)) {
    color: var(--ink);
  }
  :global(.seg-item[data-state="checked"]) {
    background: var(--seg-active);
    color: var(--ink);
    box-shadow: var(--shadow-xs), inset 0 0 0 1px var(--seg-active-border);
  }
  :global(.seg-root--accent .seg-item[data-state="checked"]) {
    background: var(--accent-bright);
    color: var(--accent-ink);
    box-shadow: none;
  }
  :global(.seg-item:disabled) {
    opacity: 0.3;
    cursor: not-allowed;
  }
  .seg-badge {
    padding: 0 0.28rem;
    border-radius: var(--radius-xs);
    background: color-mix(in srgb, var(--surface) 75%, transparent);
    color: var(--ink-secondary);
    font-size: 0.625rem;
    font-weight: 600;
    line-height: 1.3;
  }
  :global(.seg-item[data-state="checked"]) .seg-badge {
    background: var(--surface-subtle);
    color: var(--ink);
  }
  :global(.seg-root--accent .seg-item[data-state="checked"]) .seg-badge {
    background: color-mix(in srgb, var(--accent-ink) 14%, transparent);
    color: var(--accent-ink);
  }
</style>
