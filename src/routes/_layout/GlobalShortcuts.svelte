<script lang="ts">
  import type { AppRouteId } from "#lib/routes";
  import { getActiveUndoDomain } from "#lib/stores/undo";

  let { activeRoute }: { activeRoute: AppRouteId } = $props();

  const activeHistory = $derived(getActiveUndoDomain(activeRoute));

  const NON_EDITABLE_INPUT_TYPES = new Set([
    "button",
    "checkbox",
    "color",
    "file",
    "hidden",
    "image",
    "radio",
    "range",
    "reset",
    "submit",
  ]);

  function isEditableTarget(el: HTMLElement | null): boolean {
    if (!el) return false;
    if (el.tagName === "TEXTAREA" || el.isContentEditable) return true;
    if (el.tagName === "INPUT") {
      const type = ((el as HTMLInputElement).type || "text").toLowerCase();
      return !NON_EDITABLE_INPUT_TYPES.has(type);
    }
    return false;
  }

  function handleKeyDown(e: KeyboardEvent) {
    if (!activeHistory) return;
    if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
    const el = e.target as HTMLElement | null;
    if (isEditableTarget(el)) {
      return;
    }
    const key = e.key.toLowerCase();
    if (key === "z" && !e.shiftKey) {
      if (activeHistory.canUndo) {
        e.preventDefault();
        activeHistory.undo();
      }
    } else if ((key === "z" && e.shiftKey) || key === "y") {
      if (activeHistory.canRedo) {
        e.preventDefault();
        activeHistory.redo();
      }
    }
  }
</script>

<svelte:window onkeydown={handleKeyDown} />
