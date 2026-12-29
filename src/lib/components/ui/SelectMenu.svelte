<script lang="ts" generics="T extends string | number">
  import type { Picture } from "@sveltejs/enhanced-img";
  import { Select } from "bits-ui";
  import { Check, ChevronDown } from "@lucide/svelte";
  import { viewport } from "#lib/stores/viewport.svelte";
  import { scheduleScrollSelectedIntoView } from "#lib/utils/scroll-area";
  import EnhancedImg from "./EnhancedImg.svelte";
  import ResponsiveModal from "./ResponsiveModal.svelte";
  import ScrollArea from "./ScrollArea.svelte";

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
    title,
    disabled = false,
    size = "sm",
    surface = "raised",
    highlighted = false,
    compact = false,
    align = "start",
    class: className = "",
    onchange,
  }: {
    value: T;
    options: readonly SelectOption<T>[];
    ariaLabel: string;
    title?: string;
    disabled?: boolean;
    size?: "sm" | "md";
    surface?: "raised" | "subtle";
    highlighted?: boolean;
    compact?: boolean;
    align?: "start" | "end";
    class?: string;
    onchange: (next: T) => void;
  } = $props();

  let sheetOpen = $state(false);
  let popOpen = $state(false);
  let sheetListEl = $state<HTMLDivElement | null>(null);
  let popContentEl = $state<HTMLElement | null>(null);

  const strValue = $derived(String(value));
  const current = $derived(
    options.find((o) => String(o.value) === strValue) ?? options[0],
  );
  const triggerClass = $derived(
    [
      `sel-trigger sel-trigger--${size} sel-trigger--${surface}`,
      className,
      compact && "is-compact",
      highlighted && "is-highlighted",
    ]
      .filter(Boolean)
      .join(" "),
  );

  $effect(() => {
    const root = sheetOpen ? sheetListEl : popOpen ? popContentEl : null;
    if (!root) return;
    void strValue;
    return scheduleScrollSelectedIntoView(root);
  });

  function pickByString(v: string) {
    const found = options.find((o) => String(o.value) === v);
    if (found) onchange(found.value);
  }
</script>

{#snippet triggerContent(isOpen: boolean)}
  <span class="sel-inner">
    {#if current?.picture || current?.icon}
      <EnhancedImg picture={current.picture} fallbackSrc={current.icon} alt="" class="sel-icon" />
    {/if}
    <span class="ef-trunc">{current?.triggerLabel ?? current?.label ?? strValue}</span>
  </span>
  <span class={["sel-chev", isOpen && "is-open"]}><ChevronDown size={14} /></span>
{/snippet}

{#snippet optionContent(opt: SelectOption<T>, isSelected: boolean)}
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
  {#if isSelected}
    <Check size={14} />
  {/if}
{/snippet}

{#if viewport.isMobile}
  <button
    type="button"
    {disabled}
    {title}
    aria-label={ariaLabel}
    aria-haspopup="listbox"
    aria-expanded={sheetOpen}
    class={triggerClass}
    onclick={() => {
      if (!disabled) sheetOpen = true;
    }}
  >
    {@render triggerContent(sheetOpen)}
  </button>
  <ResponsiveModal bind:open={sheetOpen} variant="sheet" title={ariaLabel}>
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
          {@render optionContent(opt, active)}
        </button>
      {/each}
    </div>
  </ResponsiveModal>
{:else}
  <Select.Root
    type="single"
    {disabled}
    value={strValue}
    open={popOpen}
    onOpenChange={(v) => (popOpen = v)}
    onValueChange={pickByString}
  >
    <Select.Trigger aria-label={ariaLabel} {title} {disabled} class={triggerClass}>
      {@render triggerContent(popOpen)}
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
                  {@render optionContent(opt, selected)}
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
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    background: var(--surface);
    color: var(--ink);
    font-size: 0.75rem;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    min-width: 0;
    transition:
      border-color var(--motion-fast) ease,
      background-color var(--motion-fast) ease;
  }
  :global(.sel-trigger:hover:not(:disabled)) {
    border-color: var(--border-strong);
  }
  :global(.sel-trigger:disabled) {
    opacity: 0.45;
    cursor: not-allowed;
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
    border-radius: var(--radius-xs);
    border: 1px solid var(--border-subtle);
    background: var(--avatar-dark-bg);
    object-fit: cover;
  }
  .sel-chev {
    display: inline-flex;
    flex-shrink: 0;
    color: var(--ink-muted);
    transition: transform var(--motion-fast) ease;
  }
  .sel-chev.is-open {
    transform: rotate(180deg);
  }
  :global(.sel-scroll) { flex: 1; min-height: 0; }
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
  :global(.ef-menu-item.sel-item-desc) {
    height: auto;
    min-height: 2.35rem;
    align-items: flex-start;
    padding-block: 0.35rem;
    max-width: min(20rem, calc(100vw - 2rem));
  }
  :global(.ef-menu-item.sel-item-desc svg) {
    margin-top: 2px;
    flex-shrink: 0;
  }
  :global(.sel-opt-icon) {
    width: 1.25rem;
    height: 1.25rem;
    flex-shrink: 0;
    border-radius: var(--radius-xs);
    border: 1px solid var(--border-subtle);
    background: var(--avatar-dark-bg);
    object-fit: cover;
  }
</style>
