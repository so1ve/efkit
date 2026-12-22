<script lang="ts">
  import { Popover } from "bits-ui";
  import { MediaQuery } from "svelte/reactivity";
  import type { Snippet } from "svelte";
  import BottomSheet from "./BottomSheet.svelte";

  let {
    open = $bindable(false),
    title,
    align = "start",
    side = "bottom",
    sideOffset = 4,
    disableMobileSheet = false,
    scrollable = true,
    panelClass = "",
    panelStyle = "",
    trigger,
    anchorEl = null,
    mobileHeader,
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
    panelClass?: string;
    panelStyle?: string;
    trigger?: Snippet<[{ props: Record<string, unknown> }]>;
    anchorEl?: HTMLElement | null;
    mobileHeader?: Snippet;
    onClose?: () => void;
    children: Snippet;
  } = $props();

  const isMobile = new MediaQuery("(max-width: 639px)", false);
  const useSheet = $derived(!disableMobileSheet && isMobile.current);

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
  <BottomSheet bind:open {title} bodyClass={scrollable ? "" : "ef-overlay-body--flex"} {onClose} header={mobileHeader}>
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
        class="ef-popover-content {scrollable ? "" : "ef-popover-content--flex"} {panelClass}"
        style={panelStyle}
      >
        {@render children()}
      </Popover.Content>
    </Popover.Portal>
  </Popover.Root>
{/if}
