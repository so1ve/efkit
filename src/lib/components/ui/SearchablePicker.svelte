<script lang="ts" generics="TItem, TFilter extends string = string">
  import { Combobox } from "bits-ui";
  import { Search, X } from "@lucide/svelte";
  import { untrack, type Snippet } from "svelte";
  import FilterChipBar, { type FilterChipOption } from "./FilterChipBar.svelte";
  import ResponsivePopover from "./ResponsivePopover.svelte";
  import ScrollArea, { scrollTargetIntoScrollArea } from "./ScrollArea.svelte";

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
    item: Snippet<[{ item: TItem; active: boolean }]>;
    footer?: Snippet;
    onSelect: (picked: TItem) => void;
    onClose?: () => void;
  } = $props();

  let comboboxValue = $state("");
  let contentEl = $state<HTMLElement | null>(null);

  function dispatchHighlight(target: HTMLElement) {
    const ev =
      typeof PointerEvent !== "undefined"
        ? new PointerEvent("pointermove", { bubbles: true, pointerType: "mouse" })
        : new Event("pointermove", { bubbles: true });
    target.dispatchEvent(ev);
  }

  function scrollHighlightedIntoView() {
    queueMicrotask(() => {
      const highlighted = contentEl?.querySelector<HTMLElement>("[data-highlighted]");
      scrollTargetIntoScrollArea(contentEl, highlighted ?? null, "nearest");
    });
  }

  function focusSelectedItem() {
    if (!contentEl || !selectedKey || query.trim()) return;
    const selectedEl = contentEl.querySelector<HTMLElement>('[data-picker-selected="true"]');
    if (!selectedEl) return;
    scrollTargetIntoScrollArea(contentEl, selectedEl, "center");
    dispatchHighlight(selectedEl);
  }

  $effect(() => {
    const isOpen = open;
    const el = contentEl;
    const key = selectedKey;
    void anchorEl;
    if (!isOpen || !el || !key) return;
    if (untrack(() => query).trim()) return;
    let raf2 = 0;
    const raf1 = requestAnimationFrame(() => {
      focusSelectedItem();
      raf2 = requestAnimationFrame(() => {
        focusSelectedItem();
      });
    });
    return () => {
      cancelAnimationFrame(raf1);
      if (raf2) cancelAnimationFrame(raf2);
    };
  });

  function highlightEdgeCandidate(edge: "first" | "last") {
    const candidates = contentEl?.querySelectorAll<HTMLElement>(
      "[data-combobox-item]:not([data-disabled])",
    );
    if (!candidates || candidates.length === 0) return false;
    const target = edge === "first" ? candidates[0] : candidates[candidates.length - 1];
    if (!target) return false;
    dispatchHighlight(target);
    scrollTargetIntoScrollArea(contentEl, target, "nearest");
    return true;
  }

  function handleSelectValue(val: string) {
    if (!val) return;
    const found = items.find((x) => getKey(x) === val);
    comboboxValue = "";
    if (found) onSelect(found);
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
  {trigger}
  {footer}
  {onClose}
>
  <Combobox.Root
    type="single"
    bind:open={() => open, () => {}}
    bind:value={comboboxValue}
    inputValue={query}
    onValueChange={handleSelectValue}
  >
    <div class="sp-toolbar">
      <div class="sp-search-wrap">
        <span class="sp-search-icon" aria-hidden="true">
          <Search size={14} />
        </span>
        <Combobox.Input>
          {#snippet child({ props })}
            <input
              {...props}
              value={query}
              class="sp-search-input {query ? 'has-clear' : ''}"
              {placeholder}
              aria-label={title}
              onkeydown={(e) => {
                if (e.key === "Escape") {
                  e.stopPropagation();
                  open = false;
                  onClose?.();
                  return;
                }
                if (!query && (e.key === "Home" || e.key === "End")) {
                  if (highlightEdgeCandidate(e.key === "Home" ? "first" : "last")) {
                    e.preventDefault();
                    return;
                  }
                }
                (props.onkeydown as ((ev: KeyboardEvent) => void) | undefined)?.(e);
                if (
                  e.key === "ArrowDown" ||
                  e.key === "ArrowUp" ||
                  e.key === "PageDown" ||
                  e.key === "PageUp"
                ) {
                  scrollHighlightedIntoView();
                }
              }}
              oninput={(e) => {
                query = (e.currentTarget as HTMLInputElement).value;
                (props.oninput as ((ev: Event) => void) | undefined)?.(e);
              }}
            />
          {/snippet}
        </Combobox.Input>
        {#if query}
          <button
            type="button"
            class="sp-search-clear"
            aria-label="清空搜索"
            onclick={() => (query = "")}
          >
            <X size={14} />
          </button>
        {/if}
      </div>
      {#if filterChips && filterChips.length > 0}
        <FilterChipBar bind:value={filter} options={filterChips} />
      {/if}
    </div>

    <Combobox.ContentStatic
      bind:ref={contentEl}
      aria-label={title}
      class="sp-content"
      interactOutsideBehavior="ignore"
      escapeKeydownBehavior="ignore"
      onInteractOutside={(e) => e.preventDefault()}
      onEscapeKeydown={(e) => e.preventDefault()}
    >
      <ScrollArea
        class="sp-scroll"
        contentClass={gridColumns === 2 ? "sp-list sp-list--grid" : "sp-list"}
      >
        {#if items.length === 0}
          <div class="ef-empty sp-empty">{emptyText}</div>
        {:else}
          {#each items as entry (getKey(entry))}
            {const key = $derived(getKey(entry))}
            {const active = $derived(key === selectedKey)}
            <Combobox.Item
              value={key}
              label={getLabel(entry)}
              data-picker-selected={active ? "true" : undefined}
              class="sp-item-reset"
            >
              {@render item({ item: entry, active })}
            </Combobox.Item>
          {/each}
        {/if}
      </ScrollArea>
    </Combobox.ContentStatic>
  </Combobox.Root>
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
  .sp-toolbar {
    display: flex;
    flex-direction: column;
    gap: 0.45rem;
    padding: 0.45rem;
    border-bottom: 1px solid var(--border-subtle);
    flex-shrink: 0;
  }
  .sp-search-wrap {
    position: relative;
    min-width: 0;
  }
  .sp-search-icon {
    position: absolute;
    left: 0.6rem;
    top: 50%;
    transform: translateY(-50%);
    pointer-events: none;
    display: flex;
    color: var(--ink-muted);
  }
  :global(.sp-search-input) {
    width: 100%;
    height: 2.125rem;
    padding: 0 0.625rem 0 2rem;
    border-radius: 4px;
    border: 1px solid var(--border);
    background: var(--surface-subtle);
    color: var(--ink);
    font-size: 1rem;
  }
  @media (min-width: 640px) {
    :global(.sp-search-input) {
      height: 1.75rem;
      font-size: 0.75rem;
    }
  }
  :global(.sp-search-input.has-clear) {
    padding-right: 1.85rem;
  }
  :global(.sp-search-input::placeholder) {
    color: var(--ink-muted);
  }
  .sp-search-clear {
    position: absolute;
    right: 0.45rem;
    top: 50%;
    transform: translateY(-50%);
    display: flex;
    padding: 2px;
    border: 0;
    background: transparent;
    color: var(--ink-muted);
  }
  .sp-search-clear:hover {
    color: var(--ink);
  }
  :global(.sp-content) {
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
  :global(.sp-item-reset) {
    display: block;
    width: 100%;
    cursor: pointer;
    outline: none;
  }
  :global(.sp-item-reset[data-highlighted]) {
    outline: 1.5px solid var(--accent);
    outline-offset: -1px;
    border-radius: var(--radius-sm);
  }
</style>
