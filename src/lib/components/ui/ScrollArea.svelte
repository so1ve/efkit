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

  /**
   * Schedules a double-rAF scroll to bring the first matching element inside `root`
   * into view (handling OverlayScrollbars initialization latency). Returns cleanup fn.
   */
  export function scheduleScrollSelectedIntoView(
    root: HTMLElement | null,
    selector = '[aria-selected="true"], [data-selected]',
    block: "center" | "nearest" = "center",
  ): () => void {
    if (!root) return () => {};
    let raf2 = 0;
    const run = () => {
      const target = root.querySelector<HTMLElement>(selector);
      scrollTargetIntoScrollArea(root, target, block);
    };
    const raf1 = requestAnimationFrame(() => {
      run();
      raf2 = requestAnimationFrame(run);
    });
    return () => {
      cancelAnimationFrame(raf1);
      if (raf2) cancelAnimationFrame(raf2);
    };
  }
</script>

<script lang="ts">
  import { untrack, type Snippet } from "svelte";

  export type ScrollAxis = "y" | "x" | "both";

  let {
    axis = "y",
    class: className = "",
    contentClass = "",
    children,
  }: {
    axis?: ScrollAxis;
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
      autoHide: "leave",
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
