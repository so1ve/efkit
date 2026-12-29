<script lang="ts">
  import { Dialog } from "bits-ui";
  import { X } from "@lucide/svelte";
  import type { Snippet } from "svelte";
  import ScrollArea from "./ScrollArea.svelte";
  import { viewport } from "#lib/stores/viewport.svelte";

  let {
    open = $bindable(false),
    title,
    variant = "responsive",
    scrollable = true,
    onClose,
    header,
    titleExtra,
    headerActions,
    toolbar,
    footer,
    maxWidth = "36rem",
    bodyClass = "",
    children,
  }: {
    open: boolean;
    title: string;
    variant?: "responsive" | "sheet";
    scrollable?: boolean;
    onClose?: () => void;
    header?: Snippet;
    titleExtra?: Snippet;
    headerActions?: Snippet;
    toolbar?: Snippet;
    footer?: Snippet;
    maxWidth?: string;
    bodyClass?: string;
    children: Snippet;
  } = $props();

  const isSheet = $derived(variant === "sheet" || viewport.isMobile);
  const sheetMaxHeight = $derived(variant === "sheet" ? "84dvh" : "88dvh");

  function handleOpenChange(next: boolean) {
    open = next;
    if (!next) onClose?.();
  }
</script>

<Dialog.Root {open} onOpenChange={handleOpenChange}>
  <Dialog.Portal>
    <Dialog.Overlay class="ef-dialog-overlay" />
    <Dialog.Content
      class={isSheet ? "ef-sheet-content" : "ef-dialog-content"}
      style={isSheet ? `--ef-sheet-max-h: ${sheetMaxHeight};` : `--ef-modal-max-w: ${maxWidth};`}
      aria-label={title}
    >
      {#if isSheet}
        <div class="ef-sheet-handle" aria-hidden="true"></div>
      {/if}
      <header class="ef-overlay-header">
        {#if header}
          {@render header()}
        {:else}
          <div class="ef-overlay-header-main">
            <Dialog.Title class="ef-overlay-title">{title}</Dialog.Title>
            {#if titleExtra}
              {@render titleExtra()}
            {/if}
          </div>
          <div class="ef-overlay-header-actions">
            {#if headerActions}
              {@render headerActions()}
            {/if}
            <Dialog.Close class="ef-btn ef-btn--sm ef-btn--icon" aria-label="关闭弹窗">
              <X size={14} />
            </Dialog.Close>
          </div>
        {/if}
      </header>
      {#if toolbar}
        <div class="ef-overlay-toolbar">
          {@render toolbar()}
        </div>
      {/if}
      {#if scrollable}
        <ScrollArea class="ef-overlay-scroll" contentClass="ef-overlay-body--os {bodyClass}">
          {@render children()}
        </ScrollArea>
      {:else}
        <div class="ef-overlay-body ef-overlay-body--flex {bodyClass}">
          {@render children()}
        </div>
      {/if}
      {#if footer}
        <div class="ef-overlay-footer">
          {@render footer()}
        </div>
      {/if}
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>
