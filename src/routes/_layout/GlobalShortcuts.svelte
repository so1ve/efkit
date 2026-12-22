<script lang="ts">
  import type { AppRouteId } from "#lib/routes";
  import { getActiveUndoDomain } from "#lib/stores/undo";

  let { activeRoute }: { activeRoute: AppRouteId } = $props();

  const activeHistory = $derived(getActiveUndoDomain(activeRoute));

  function handleKeyDown(e: KeyboardEvent) {
    if (!activeHistory) return;
    if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
    const el = e.target as HTMLElement | null;
    if (
      el &&
      (el.tagName === "TEXTAREA" ||
        el.isContentEditable ||
        (el.tagName === "INPUT" && (el as HTMLInputElement).type === "text"))
    ) {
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
