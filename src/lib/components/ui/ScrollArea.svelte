<script module lang="ts">
  import {
    ClickScrollPlugin,
    OverlayScrollbars,
    type PartialOptions,
  } from "overlayscrollbars";

  let pluginRegistered = false;
  export function ensureOverlayScrollbarsPlugins() {
    if (pluginRegistered || typeof window === "undefined") return;
    OverlayScrollbars.plugin(ClickScrollPlugin);
    pluginRegistered = true;
  }

  export const EF_BODY_SCROLLBAR_OPTIONS: PartialOptions = {
    overflow: {
      x: "hidden",
      y: "scroll",
    },
    scrollbars: {
      theme: "os-theme-efkit",
      autoHide: "scroll",
      autoHideDelay: 800,
      autoHideSuspend: true,
      clickScroll: true,
    },
  };

  /**
   * Scrolls `target` into view inside the enclosing `ScrollArea` viewport
   * without scrolling the outer document window.
   */
  export function scrollTargetIntoScrollArea(
    root: HTMLElement | null,
    target: HTMLElement | null,
    block: "center" | "nearest" = "center",
  ): void {
    if (!root || !target) return;
    const viewport =
      root.querySelector<HTMLElement>("[data-overlayscrollbars-viewport]") ??
      root.closest<HTMLElement>("[data-overlayscrollbars-viewport]") ??
      root.querySelector<HTMLElement>("[data-overlayscrollbars-contents]") ??
      root.closest<HTMLElement>("[data-overlayscrollbars-contents]") ??
      (root.scrollHeight > root.clientHeight ? root : null);
    if (!viewport) {
      if (typeof target.scrollIntoView === "function") {
        target.scrollIntoView({ block });
      }
      return;
    }
    const vpRect = viewport.getBoundingClientRect();
    const tRect = target.getBoundingClientRect();
    if (vpRect.height <= 0 || tRect.height <= 0) return;
    const relTop = tRect.top - vpRect.top + viewport.scrollTop;
    const relBottom = relTop + tRect.height;
    let nextTop = viewport.scrollTop;
    if (block === "center") {
      nextTop = relTop - (vpRect.height - tRect.height) / 2;
    } else if (relTop < viewport.scrollTop) {
      nextTop = relTop - 6;
    } else if (relBottom > viewport.scrollTop + vpRect.height) {
      nextTop = relBottom - vpRect.height + 6;
    }
    const maxTop = Math.max(0, viewport.scrollHeight - viewport.clientHeight);
    viewport.scrollTop = Math.max(0, Math.min(maxTop, Math.round(nextTop)));
  }
</script>

<script lang="ts">
  import { untrack, type Snippet } from "svelte";

  export type ScrollAxis = "y" | "x" | "both";
  export type ScrollAutoHide = "leave" | "scroll" | "move" | "never";

  let {
    axis = "y",
    autoHide = "leave",
    class: className = "",
    contentClass = "",
    children,
  }: {
    axis?: ScrollAxis;
    autoHide?: ScrollAutoHide;
    class?: string;
    contentClass?: string;
    children: Snippet;
  } = $props();

  let hostEl = $state<HTMLDivElement | null>(null);
  let viewportEl = $state<HTMLDivElement | null>(null);
  let instance = $state<OverlayScrollbars | null>(null);

  const options = $derived<PartialOptions>({
    overflow: {
      x: axis === "x" || axis === "both" ? "scroll" : "hidden",
      y: axis === "y" || axis === "both" ? "scroll" : "hidden",
    },
    scrollbars: {
      theme: "os-theme-efkit",
      autoHide,
      autoHideDelay: 600,
      autoHideSuspend: true,
      clickScroll: true,
    },
  });

  $effect(() => {
    if (!hostEl || !viewportEl) return;
    ensureOverlayScrollbarsPlugins();
    const os = OverlayScrollbars(
      {
        target: hostEl,
        elements: {
          viewport: viewportEl,
          content: viewportEl,
        },
      },
      untrack(() => options),
    );
    instance = os;
    return () => {
      os.destroy();
      instance = null;
    };
  });

  $effect(() => {
    if (instance && OverlayScrollbars.valid(instance)) {
      instance.options(options, true);
    }
  });
</script>

<div data-overlayscrollbars-initialize="" bind:this={hostEl} class={className}>
  <div data-overlayscrollbars-contents="" bind:this={viewportEl}>
    {#if contentClass}
      <div class={contentClass}>
        {@render children()}
      </div>
    {:else}
      {@render children()}
    {/if}
  </div>
</div>
