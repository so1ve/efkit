<script lang="ts">
  import { Dialog } from "bits-ui";
  import { X } from "@lucide/svelte";
  import type { Snippet } from "svelte";
  import ScrollArea from "./ScrollArea.svelte";

  let {
    open = $bindable(false),
    title,
    onClose,
    header,
    toolbar,
    footer,
    bodyClass = "",
    maxHeight = "84dvh",
    children,
  }: {
    open: boolean;
    title: string;
    onClose?: () => void;
    header?: Snippet;
    toolbar?: Snippet;
    footer?: Snippet;
    bodyClass?: string;
    maxHeight?: string;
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
      class="ef-sheet-content"
      style="--ef-sheet-max-h: {maxHeight};"
      aria-label={title}
    >
      <div class="ef-sheet-handle" aria-hidden="true"></div>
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
