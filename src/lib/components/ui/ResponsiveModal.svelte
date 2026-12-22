<script lang="ts">
  import { Dialog } from "bits-ui";
  import { X } from "@lucide/svelte";
  import type { Snippet } from "svelte";
  import ScrollArea from "./ScrollArea.svelte";
  import { viewport } from "#lib/stores/viewport.svelte";

  let {
    open = $bindable(false),
    title,
    onClose,
    header,
    toolbar,
    footer,
    maxWidth = "36rem",
    bodyClass = "",
    children,
  }: {
    open: boolean;
    title: string;
    onClose?: () => void;
    header?: Snippet;
    toolbar?: Snippet;
    footer?: Snippet;
    maxWidth?: string;
    bodyClass?: string;
    children: Snippet;
  } = $props();

  function handleOpenChange(next: boolean) {
    open = next;
    if (!next) onClose?.();
  }
</script>

<Dialog.Root {open} onOpenChange={handleOpenChange}>
  <Dialog.Portal>
    <Dialog.Overlay class="ef-dialog-overlay" />
    <Dialog.Content
      class={viewport.isMobile ? "ef-sheet-content" : "ef-dialog-content"}
      style={viewport.isMobile ? "--ef-sheet-max-h: 88dvh;" : `--ef-modal-max-w: ${maxWidth};`}
      aria-label={title}
    >
      {#if viewport.isMobile}
        <div class="ef-sheet-handle" aria-hidden="true"></div>
      {/if}
      <header class="ef-overlay-header">
        {#if header}
          {@render header()}
        {:else}
          <Dialog.Title class="ef-overlay-title">{title}</Dialog.Title>
          <Dialog.Close class="ef-btn ef-btn--sm ef-btn--icon" aria-label="关闭弹窗">
            <X size={14} />
          </Dialog.Close>
        {/if}
      </header>
      {#if toolbar}
        <div class="ef-overlay-toolbar">
          {@render toolbar()}
        </div>
      {/if}
      {#if bodyClass.includes("ef-overlay-body--flex")}
        <div class="ef-overlay-body {bodyClass}">
          {@render children()}
        </div>
      {:else}
        <ScrollArea class="ef-overlay-scroll" contentClass="ef-overlay-body--os {bodyClass}">
          {@render children()}
        </ScrollArea>
      {/if}
      {#if footer}
        <div class="ef-overlay-footer">
          {@render footer()}
        </div>
      {/if}
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>
