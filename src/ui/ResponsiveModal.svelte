<script lang="ts">
  import { Dialog } from "bits-ui";
  import { X } from "@lucide/svelte";
  import { MediaQuery } from "svelte/reactivity";
  import type { Snippet } from "svelte";

  let {
    open = $bindable(false),
    title,
    onClose,
    header,
    maxWidth = "36rem",
    bodyClass = "",
    children,
  }: {
    open: boolean;
    title: string;
    onClose?: () => void;
    header?: Snippet;
    maxWidth?: string;
    bodyClass?: string;
    children: Snippet;
  } = $props();

  const isMobile = new MediaQuery("(max-width: 639px)", false);

  function handleOpenChange(next: boolean) {
    open = next;
    if (!next) onClose?.();
  }
</script>

<Dialog.Root {open} onOpenChange={handleOpenChange}>
  <Dialog.Portal>
    <Dialog.Overlay class="ef-dialog-overlay" />
    <Dialog.Content
      class={isMobile.current ? "ef-sheet-content" : "ef-dialog-content"}
      style={isMobile.current ? "--ef-sheet-max-h: 88dvh;" : `--ef-modal-max-w: ${maxWidth};`}
      aria-label={title}
    >
      {#if isMobile.current}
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
      <div class="ef-overlay-body {bodyClass}">
        {@render children()}
      </div>
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>
