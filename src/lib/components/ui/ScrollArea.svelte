<script lang="ts">
  import { OverlayScrollbars, type PartialOptions } from "overlayscrollbars";
  import { untrack, type Snippet } from "svelte";
  import { ensureOverlayScrollbarsPlugins } from "#lib/utils/scroll-area";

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
