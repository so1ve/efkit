<script lang="ts">
  import type { AppRouteId } from "#lib/routes";
  import {
    appHistory,
    performRedo,
    performUndo,
  } from "#lib/stores/history.svelte";

  let { activeRoute }: { activeRoute: AppRouteId } = $props();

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
    if (activeRoute === "home") return;
    if (e.isComposing || e.altKey) return;
    const hasPrimaryMod = e.metaKey || e.ctrlKey;
    if (!hasPrimaryMod) return;
    const el = e.target as HTMLElement | null;
    if (isEditableTarget(el)) {
      return;
    }
    const key = e.key.toLowerCase();
    const isUndo = hasPrimaryMod && !e.shiftKey && key === "z";
    const isRedo =
      (hasPrimaryMod && e.shiftKey && key === "z") ||
      (e.ctrlKey && !e.metaKey && !e.shiftKey && key === "y");

    if (isUndo) {
      if (appHistory.canUndo) {
        e.preventDefault();
        performUndo(activeRoute);
      }
    } else if (isRedo) {
      if (appHistory.canRedo) {
        e.preventDefault();
        performRedo(activeRoute);
      }
    }
  }
</script>

<svelte:window onkeydown={handleKeyDown} />
