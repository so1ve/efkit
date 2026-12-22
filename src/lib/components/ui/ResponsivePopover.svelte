<script lang="ts">
  import { Popover } from "bits-ui";
  import { X } from "@lucide/svelte";
  import type { Snippet } from "svelte";
  import { viewport } from "#lib/stores/viewport.svelte";
  import BottomSheet from "./BottomSheet.svelte";
  import ScrollArea from "./ScrollArea.svelte";

  let {
    open = $bindable(false),
    title,
    align = "start",
    side = "bottom",
    sideOffset = 4,
    disableMobileSheet = false,
    scrollable = true,
    showDesktopHeader = false,
    panelClass = "",
    panelStyle = "",
    trigger,
    anchorEl = null,
    mobileHeader,
    toolbar,
    footer,
    onClose,
    children,
  }: {
    open?: boolean;
    title: string;
    align?: "start" | "center" | "end";
    side?: "bottom" | "top" | "left" | "right";
    sideOffset?: number;
    disableMobileSheet?: boolean;
    scrollable?: boolean;
    showDesktopHeader?: boolean;
    panelClass?: string;
    panelStyle?: string;
    trigger?: Snippet<[{ props: Record<string, unknown> }]>;
    anchorEl?: HTMLElement | null;
    mobileHeader?: Snippet;
    toolbar?: Snippet;
    footer?: Snippet;
    onClose?: () => void;
    children: Snippet;
  } = $props();

  const useSheet = $derived(!disableMobileSheet && viewport.isMobile);
  const hasChrome = $derived(showDesktopHeader || Boolean(toolbar) || Boolean(footer));

  function handleOpenChange(next: boolean) {
    open = next;
    if (!next) onClose?.();
  }
</script>

{#if useSheet}
  {#if trigger}
    {@render trigger({
      props: {
        type: "button",
        "aria-expanded": open,
        onclick: () => handleOpenChange(!open),
      },
    })}
  {/if}
  <BottomSheet
    bind:open
    {title}
    bodyClass={scrollable ? "" : "ef-overlay-body--flex"}
    {onClose}
    header={mobileHeader}
    {toolbar}
    {footer}
  >
    {@render children()}
  </BottomSheet>
{:else}
  <Popover.Root {open} onOpenChange={handleOpenChange}>
    {#if trigger}
      <Popover.Trigger>
        {#snippet child({ props })}
          {@render trigger({ props })}
        {/snippet}
      </Popover.Trigger>
    {/if}
    <Popover.Portal>
      <Popover.Content
        customAnchor={trigger ? undefined : anchorEl}
        {align}
        {side}
        {sideOffset}
        collisionPadding={8}
        aria-label={title}
        class="ef-popover-content {hasChrome || !scrollable ? 'ef-popover-content--flex' : ''} {panelClass}"
        style={panelStyle}
      >
        {#if showDesktopHeader}
          <div class="rp-desktop-head">
            <span class="rp-desktop-title ef-trunc">{title}</span>
            <button
              type="button"
              class="ef-btn ef-btn--xs ef-btn--icon"
              aria-label="关闭"
              onclick={() => handleOpenChange(false)}
            >
              <X size={13} />
            </button>
          </div>
        {/if}
        {#if toolbar}
          <div class="rp-desktop-toolbar">
            {@render toolbar()}
          </div>
        {/if}
        {#if hasChrome}
          {#if scrollable}
            <ScrollArea class="rp-desktop-scroll" contentClass="rp-desktop-body-inner">
              {@render children()}
            </ScrollArea>
          {:else}
            <div class="rp-desktop-body is-flex">
              {@render children()}
            </div>
          {/if}
        {:else}
          {@render children()}
        {/if}
        {#if footer}
          <div class="rp-desktop-footer">
            {@render footer()}
          </div>
        {/if}
      </Popover.Content>
    </Popover.Portal>
  </Popover.Root>
{/if}

<style>
  .rp-desktop-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    padding: 0.35rem 0.45rem;
    border-bottom: 1px solid var(--border-subtle);
    flex-shrink: 0;
  }
  .rp-desktop-title {
    font-size: 0.75rem;
    font-weight: 700;
    color: var(--ink);
  }
  .rp-desktop-toolbar {
    display: flex;
    flex-direction: column;
    gap: 0.45rem;
    padding: 0.45rem;
    border-bottom: 1px solid var(--border-subtle);
    flex-shrink: 0;
  }
  :global(.rp-desktop-scroll) { flex: 1; min-height: 0; }
  :global(.rp-desktop-body-inner) { padding: 0.4rem; }
  .rp-desktop-body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    padding: 0.4rem;
  }
  .rp-desktop-body.is-flex {
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .rp-desktop-footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    padding: 0.4rem 0.45rem;
    border-top: 1px solid var(--border-subtle);
    flex-shrink: 0;
  }
</style>
