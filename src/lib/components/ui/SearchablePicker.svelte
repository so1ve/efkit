<script lang="ts" generics="TItem, TFilter extends string = string">
  import { untrack, type Snippet } from "svelte";
  import { viewport } from "#lib/stores/viewport.svelte";
  import {
    scheduleScrollSelectedIntoView,
    scrollTargetIntoScrollArea,
  } from "#lib/utils/scroll-area";
  import FilterChipBar, { type FilterChipOption } from "./FilterChipBar.svelte";
  import ResponsivePopover from "./ResponsivePopover.svelte";
  import ScrollArea from "./ScrollArea.svelte";
  import SearchInput from "./SearchInput.svelte";

  let {
    open = $bindable(false),
    query = $bindable(""),
    filter = $bindable("" as TFilter),
    title,
    placeholder = "搜索...",
    emptyText = "未找到匹配项",
    items,
    getKey,
    getLabel,
    filterChips,
    selectedKey = "",
    align = "start",
    side = "bottom",
    showDesktopHeader = false,
    gridColumns = 1,
    panelClass = "",
    anchorEl = null,
    trigger,
    toolbarExtra,
    item,
    footer,
    onSelect,
    onClose,
  }: {
    open?: boolean;
    query?: string;
    filter?: TFilter;
    title: string;
    placeholder?: string;
    emptyText?: string;
    items: readonly TItem[];
    getKey: (item: TItem) => string;
    getLabel: (item: TItem) => string;
    filterChips?: readonly FilterChipOption<TFilter>[];
    selectedKey?: string;
    align?: "start" | "center" | "end";
    side?: "bottom" | "top" | "left" | "right";
    showDesktopHeader?: boolean;
    gridColumns?: 1 | 2;
    panelClass?: string;
    anchorEl?: HTMLElement | null;
    trigger?: Snippet<[{ props: Record<string, unknown> }]>;
    toolbarExtra?: Snippet;
    item: Snippet<[{ item: TItem; active: boolean }]>;
    footer?: Snippet;
    onSelect: (picked: TItem) => void;
    onClose?: () => void;
  } = $props();

  const listId = $props.id();
  let contentEl = $state<HTMLDivElement | null>(null);
  let highlightedIndex = $state(-1);
  let highlightViaKeyboard = $state(false);

  const effectiveCols = $derived(gridColumns === 2 && !viewport.isMobile ? 2 : 1);
  const selectedIndex = $derived(
    selectedKey ? items.findIndex((entry) => getKey(entry) === selectedKey) : -1,
  );
  const activeOptionId = $derived(
    highlightedIndex >= 0 && highlightedIndex < items.length
      ? `${listId}-opt-${highlightedIndex}`
      : undefined,
  );

  function scrollOptionIntoView(index: number, block: "center" | "nearest" = "nearest") {
    if (!contentEl || index < 0) return;
    const el = document.getElementById(`${listId}-opt-${index}`);
    scrollTargetIntoScrollArea(contentEl, el, block);
  }

  // Sync highlighted index when list or query changes
  $effect(() => {
    const count = items.length;
    const isOpen = open;
    const q = query.trim();
    if (!isOpen || count === 0) {
      highlightedIndex = -1;
      highlightViaKeyboard = false;
      return;
    }
    if (!q && selectedIndex >= 0) {
      highlightedIndex = selectedIndex;
    } else if (highlightedIndex < 0 || highlightedIndex >= count) {
      highlightedIndex = 0;
    }
  });

  // On open without search query, scroll selected item into view
  $effect(() => {
    const isOpen = open;
    const el = contentEl;
    const key = selectedKey;
    void anchorEl;
    if (!isOpen || !el || !key) return;
    if (untrack(() => query).trim()) return;
    return scheduleScrollSelectedIntoView(el, '[data-picker-selected="true"]', "center");
  });

  function moveHighlight(next: number) {
    if (items.length === 0) return;
    const clamped = Math.max(0, Math.min(items.length - 1, next));
    highlightedIndex = clamped;
    highlightViaKeyboard = true;
    queueMicrotask(() => scrollOptionIntoView(clamped, "nearest"));
  }

  function handleSearchKeydown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.stopPropagation();
      open = false;
      onClose?.();
      return;
    }
    if (items.length === 0) return;
    const use2DGrid = effectiveCols === 2 && !query;
    const rowStep = use2DGrid ? 2 : 1;
    if (e.key === "ArrowDown") {
      e.preventDefault();
      moveHighlight(highlightedIndex < 0 ? 0 : highlightedIndex + rowStep);
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      moveHighlight(highlightedIndex <= 0 ? 0 : highlightedIndex - rowStep);
    } else if (use2DGrid && e.key === "ArrowRight") {
      e.preventDefault();
      moveHighlight(highlightedIndex < 0 ? 0 : highlightedIndex + 1);
    } else if (use2DGrid && e.key === "ArrowLeft") {
      e.preventDefault();
      moveHighlight(highlightedIndex <= 0 ? 0 : highlightedIndex - 1);
    } else if (e.key === "PageDown") {
      e.preventDefault();
      moveHighlight((highlightedIndex < 0 ? 0 : highlightedIndex) + 6);
    } else if (e.key === "PageUp") {
      e.preventDefault();
      moveHighlight((highlightedIndex < 0 ? 0 : highlightedIndex) - 6);
    } else if (!query && e.key === "Home") {
      e.preventDefault();
      moveHighlight(0);
    } else if (!query && e.key === "End") {
      e.preventDefault();
      moveHighlight(items.length - 1);
    } else if (e.key === "Enter" && highlightedIndex >= 0 && highlightedIndex < items.length) {
      e.preventDefault();
      onSelect(items[highlightedIndex]!);
    }
  }
</script>

<ResponsivePopover
  bind:open
  {title}
  {align}
  {side}
  {anchorEl}
  {showDesktopHeader}
  scrollable={false}
  panelClass="sp-popover {panelClass}"
  bodyClass="sp-body-flush"
  {trigger}
  {footer}
  {onClose}
>
  {#snippet toolbar()}
    <SearchInput
      bind:value={query}
      allowClear
      {placeholder}
      ariaLabel={title}
      role="combobox"
      ariaExpanded={open}
      ariaControls={listId}
      ariaActivedescendant={activeOptionId}
      ariaAutocomplete="list"
      onkeydown={handleSearchKeydown}
    />
    {#if filterChips && filterChips.length > 0}
      <FilterChipBar bind:value={filter} options={filterChips} />
    {/if}
    {#if toolbarExtra}
      {@render toolbarExtra()}
    {/if}
  {/snippet}

  <div
    bind:this={contentEl}
    id={listId}
    role="listbox"
    aria-label={title}
    class="sp-content"
  >
    <ScrollArea
      class="sp-scroll"
      contentClass={gridColumns === 2 ? "sp-list sp-list--grid" : "sp-list"}
    >
      {#if items.length === 0}
        <div class="ef-empty sp-empty">{emptyText}</div>
      {:else}
        {#each items as entry, idx (getKey(entry))}
          {const key = $derived(getKey(entry))}
          {const active = $derived(key === selectedKey)}
          <!-- svelte-ignore a11y_click_events_have_key_events -->
          <div
            id="{listId}-opt-{idx}"
            role="option"
            tabindex="-1"
            aria-label={getLabel(entry)}
            aria-selected={active}
            data-picker-selected={active ? "true" : undefined}
            data-highlighted={idx === highlightedIndex ? "" : undefined}
            data-keyboard-highlighted={highlightViaKeyboard && idx === highlightedIndex ? "" : undefined}
            class="sp-item-reset"
            onpointerenter={() => {
              highlightViaKeyboard = false;
              highlightedIndex = idx;
            }}
            onclick={() => onSelect(entry)}
          >
            {@render item({ item: entry, active })}
          </div>
        {/each}
      {/if}
    </ScrollArea>
  </div>
</ResponsivePopover>

<style>
  :global(.ef-popover-content.sp-popover) {
    width: min(var(--sp-width, 23rem), calc(100vw - 1.5rem));
    max-width: calc(100vw - 1rem);
    max-height: min(
      var(--sp-max-height, 420px),
      var(--bits-popover-content-available-height, 76vh)
    );
    padding: 0;
  }
  :global(.ef-overlay-body.sp-body-flush) {
    padding: 0;
    gap: 0;
  }
  .sp-content {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
    overflow: hidden;
  }
  :global(.sp-scroll) {
    flex: 1;
    min-height: 0;
  }
  :global(.sp-list) {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 0.4rem;
  }
  :global(.ef-sheet-content .sp-list) {
    padding: 0.55rem 0.75rem max(0.95rem, env(safe-area-inset-bottom));
  }
  :global(.sp-list--grid) {
    display: grid;
    grid-template-columns: 1fr;
    gap: 0.5rem;
    align-content: start;
  }
  @media (min-width: 640px) {
    :global(.sp-list--grid) {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
  .sp-empty {
    grid-column: 1 / -1;
  }
  .sp-item-reset {
    display: block;
    width: 100%;
    cursor: pointer;
    outline: none;
    border-radius: var(--radius-sm);
  }
  .sp-item-reset[data-keyboard-highlighted] {
    outline: 1.5px solid var(--accent);
    outline-offset: -1px;
  }
</style>
