<script lang="ts" generics="T extends string | number">
  import type { Picture } from "@sveltejs/enhanced-img";
  import { Select } from "bits-ui";
  import { Check, ChevronDown } from "@lucide/svelte";
  import { viewport } from "#lib/stores/viewport.svelte";
  import BottomSheet from "./BottomSheet.svelte";
  import EnhancedImg from "./EnhancedImg.svelte";
  import ScrollArea, { scrollTargetIntoScrollArea } from "./ScrollArea.svelte";

  export interface SelectOption<V extends string | number = string> {
    value: V;
    label: string;
    triggerLabel?: string;
    description?: string;
    icon?: string;
    picture?: Picture;
  }

  let {
    value,
    options,
    ariaLabel,
    size = "sm",
    surface = "raised",
    highlighted = false,
    compact = false,
    borderless = false,
    align = "start",
    class: className = "",
    onchange,
  }: {
    value: T;
    options: readonly SelectOption<T>[];
    ariaLabel: string;
    size?: "sm" | "md";
    surface?: "raised" | "subtle";
    highlighted?: boolean;
    compact?: boolean;
    borderless?: boolean;
    align?: "start" | "end";
    class?: string;
    onchange: (next: T) => void;
  } = $props();

  let sheetOpen = $state(false);
  let popOpen = $state(false);
  let sheetListEl = $state<HTMLDivElement | null>(null);
  let popContentEl = $state<HTMLElement | null>(null);

  $effect(() => {
    const root = sheetOpen ? sheetListEl : popOpen ? popContentEl : null;
    if (!root) return;
    void strValue;
    let raf2 = 0;
    const scrollSelected = () => {
      const target = root.querySelector<HTMLElement>(
        '[aria-selected="true"], [data-selected]',
      );
      scrollTargetIntoScrollArea(root, target, "center");
    };
    const raf1 = requestAnimationFrame(() => {
      scrollSelected();
      raf2 = requestAnimationFrame(scrollSelected);
    });
    return () => {
      cancelAnimationFrame(raf1);
      if (raf2) cancelAnimationFrame(raf2);
    };
  });

  const strValue = $derived(String(value));
  const current = $derived(
    options.find((o) => String(o.value) === strValue) ?? options[0],
  );

  function pickByString(v: string) {
    const found = options.find((o) => String(o.value) === v);
    if (found) onchange(found.value);
  }
</script>

{#if viewport.isMobile}
  <button
    type="button"
    aria-label={ariaLabel}
    aria-haspopup="listbox"
    aria-expanded={sheetOpen}
    class={[
      `sel-trigger sel-trigger--${size} sel-trigger--${surface} ${className}`,
      compact && "is-compact",
      highlighted && "is-highlighted",
      borderless && "is-borderless",
    ]}
    onclick={() => (sheetOpen = true)}
  >
    <span class="sel-inner">
      {#if current?.picture || current?.icon}
        <EnhancedImg picture={current.picture} fallbackSrc={current.icon} alt="" class="sel-icon" />
      {/if}
      <span class="ef-trunc">{current?.triggerLabel ?? current?.label ?? strValue}</span>
    </span>
    <span class={["sel-chev", sheetOpen && "is-open"]}><ChevronDown size={14} /></span>
  </button>
  <BottomSheet bind:open={sheetOpen} title={ariaLabel}>
    <div bind:this={sheetListEl} class="sel-sheet-list" role="listbox" aria-label={ariaLabel}>
      {#each options as opt (String(opt.value))}
        {const active = $derived(String(opt.value) === strValue)}
        <button
          type="button"
          role="option"
          aria-selected={active}
          class={["ef-menu-item", active && "is-selected", opt.description && "sel-item-desc"]}
          onclick={() => {
            onchange(opt.value);
            sheetOpen = false;
          }}
        >
          <span class="sel-opt-label">
            {#if opt.picture || opt.icon}
              <EnhancedImg picture={opt.picture} fallbackSrc={opt.icon} alt="" class="sel-opt-icon" />
            {/if}
            {#if opt.description}
              <span class="sel-opt-text">
                <span class="ef-trunc">{opt.label}</span>
                <small class="sel-opt-desc">{opt.description}</small>
              </span>
            {:else}
              <span class="ef-trunc">{opt.label}</span>
            {/if}
          </span>
          {#if active}
            <Check size={14} />
          {/if}
        </button>
      {/each}
    </div>
  </BottomSheet>
{:else}
  <Select.Root
    type="single"
    value={strValue}
    open={popOpen}
    onOpenChange={(v) => (popOpen = v)}
    onValueChange={pickByString}
  >
    <Select.Trigger
      aria-label={ariaLabel}
      class="sel-trigger sel-trigger--{size} sel-trigger--{surface} {className} {compact ? 'is-compact' : ''} {highlighted ? 'is-highlighted' : ''} {borderless ? 'is-borderless' : ''}"
    >
      <span class="sel-inner">
        {#if current?.picture || current?.icon}
          <EnhancedImg picture={current.picture} fallbackSrc={current.icon} alt="" class="sel-icon" />
        {/if}
        <span class="ef-trunc">{current?.triggerLabel ?? current?.label ?? strValue}</span>
      </span>
      <span class={["sel-chev", popOpen && "is-open"]}><ChevronDown size={14} /></span>
    </Select.Trigger>
    <Select.Portal>
      <Select.Content bind:ref={popContentEl} {align} sideOffset={4} collisionPadding={8} class="ef-select-content">
        <ScrollArea class="sel-scroll" contentClass="sel-vp-pad">
          <Select.Viewport>
            {#each options as opt (String(opt.value))}
              <Select.Item
                value={String(opt.value)}
                label={opt.label}
                class="ef-menu-item tabular-nums {opt.description ? 'sel-item-desc' : ''}"
              >
                {#snippet children({ selected })}
                  <span class="sel-opt-label">
                    {#if opt.picture || opt.icon}
                      <EnhancedImg picture={opt.picture} fallbackSrc={opt.icon} alt="" class="sel-opt-icon" />
                    {/if}
                    {#if opt.description}
                      <span class="sel-opt-text">
                        <span class="ef-trunc">{opt.label}</span>
                        <small class="sel-opt-desc">{opt.description}</small>
                      </span>
                    {:else}
                      <span class="ef-trunc">{opt.label}</span>
                    {/if}
                  </span>
                  {#if selected}
                    <Check size={14} />
                  {/if}
                {/snippet}
              </Select.Item>
            {/each}
          </Select.Viewport>
        </ScrollArea>
      </Select.Content>
    </Select.Portal>
  </Select.Root>
{/if}

<style>
  :global(.sel-trigger) {
    display: inline-flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.375rem;
    height: 1.75rem;
    padding: 0 0.5rem;
    border-radius: 4px;
    border: 1px solid var(--border);
    background: var(--surface);
    color: var(--ink);
    font-size: 0.75rem;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    min-width: 0;
    transition: border-color 0.14s ease, background-color 0.14s ease;
  }
  :global(.sel-trigger:hover) {
    border-color: var(--border-strong);
  }
  :global(.sel-trigger--md) {
    height: 2rem;
  }
  :global(.sel-trigger--subtle) {
    background: var(--surface-subtle);
  }
  :global(.sel-trigger.is-compact) {
    gap: 0.25rem;
    padding: 0 0.375rem;
  }
  :global(.sel-trigger.is-highlighted) {
    border-color: var(--accent);
    background: var(--accent-bg);
  }
  :global(.sel-trigger.is-borderless) {
    border: 0;
    background: transparent;
  }
  .sel-inner {
    display: inline-flex;
    align-items: center;
    gap: 0.375rem;
    min-width: 0;
  }
  :global(.sel-icon) {
    width: 1.125rem;
    height: 1.125rem;
    flex-shrink: 0;
    border-radius: 3px;
    border: 1px solid var(--border-subtle);
    background: #1e2026;
    object-fit: cover;
  }
  .sel-chev {
    display: inline-flex;
    flex-shrink: 0;
    color: var(--ink-muted);
    transition: transform 0.15s ease;
  }
  .sel-chev.is-open {
    transform: rotate(180deg);
  }
  :global(.sel-scroll) { flex: 1; min-height: 0; max-height: min(300px, var(--bits-select-content-available-height, 300px)); }
  :global(.sel-vp-pad) { padding: 0.25rem; }
  .sel-sheet-list {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .sel-opt-label {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    min-width: 0;
  }
  .sel-opt-text {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
    text-align: left;
  }
  .sel-opt-desc {
    font-size: 0.656rem;
    font-weight: 400;
    line-height: 1.35;
    color: var(--ink-muted);
    white-space: normal;
  }
  :global(.sel-item-desc) {
    height: auto !important;
    min-height: 2.35rem;
    align-items: flex-start !important;
    padding-block: 0.35rem !important;
    max-width: min(20rem, calc(100vw - 2rem));
  }
  :global(.sel-item-desc svg) {
    margin-top: 2px;
    flex-shrink: 0;
  }
  :global(.sel-opt-icon) {
    width: 1.25rem;
    height: 1.25rem;
    flex-shrink: 0;
    border-radius: 3px;
    border: 1px solid var(--border-subtle);
    background: #1e2026;
    object-fit: cover;
  }
</style>
