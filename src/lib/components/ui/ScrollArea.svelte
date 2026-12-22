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
