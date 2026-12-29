<script lang="ts">
  import { Popover } from "bits-ui";
  import { X } from "@lucide/svelte";
  import type { Snippet } from "svelte";
  import { viewport } from "#lib/stores/viewport.svelte";
  import ResponsiveModal from "./ResponsiveModal.svelte";
  import ScrollArea from "./ScrollArea.svelte";

  let {
    open = $bindable(false),
    title,
    align = "start",
    side = "bottom",
    scrollable = true,
    showDesktopHeader = false,
    panelClass = "",
    panelStyle = "",
    bodyClass = "",
    trigger,
    anchorEl = null,
    toolbar,
    footer,
    onClose,
    children,
  }: {
    open?: boolean;
    title: string;
    align?: "start" | "center" | "end";
    side?: "bottom" | "top" | "left" | "right";
    scrollable?: boolean;
    showDesktopHeader?: boolean;
    panelClass?: string;
    panelStyle?: string;
    bodyClass?: string;
    trigger?: Snippet<[{ props: Record<string, unknown> }]>;
    anchorEl?: HTMLElement | null;
    toolbar?: Snippet;
    footer?: Snippet;
    onClose?: () => void;
    children: Snippet;
  } = $props();

  const useSheet = $derived(viewport.isMobile);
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
  <ResponsiveModal
    bind:open
    variant="sheet"
    {title}
    {scrollable}
    {bodyClass}
    {onClose}
    {toolbar}
    {footer}
  >
    {@render children()}
  </ResponsiveModal>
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
        sideOffset={4}
        collisionPadding={8}
        aria-label={title}
        class="ef-popover-content {hasChrome || !scrollable ? 'ef-popover-content--flex' : ''} {panelClass}"
        style={panelStyle}
      >
        {#if showDesktopHeader}
          <div class="ef-overlay-header ef-overlay-header--compact">
            <span class="ef-overlay-title">{title}</span>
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
          <div class="ef-overlay-toolbar ef-overlay-toolbar--compact">
            {@render toolbar()}
          </div>
        {/if}
        {#if hasChrome}
          {#if scrollable}
            <ScrollArea class="ef-overlay-scroll" contentClass="ef-overlay-body--compact {bodyClass}">
              {@render children()}
            </ScrollArea>
          {:else}
            <div class="ef-overlay-body ef-overlay-body--compact ef-overlay-body--flex {bodyClass}">
              {@render children()}
            </div>
          {/if}
        {:else}
          {@render children()}
        {/if}
        {#if footer}
          <div class="ef-overlay-footer ef-overlay-footer--compact">
            {@render footer()}
          </div>
        {/if}
      </Popover.Content>
    </Popover.Portal>
  </Popover.Root>
{/if}
