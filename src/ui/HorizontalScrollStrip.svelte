<script lang="ts">
  import { ChevronLeft, ChevronRight } from "@lucide/svelte";
  import type { Snippet } from "svelte";

  let {
    children,
    class: className = "",
    contentClass = "",
    fadeFrom = "surface",
    ariaLabel,
  }: {
    children: Snippet;
    class?: string;
    contentClass?: string;
    fadeFrom?: "surface" | "subtle";
    ariaLabel?: string;
  } = $props();

  let scrollEl: HTMLDivElement | undefined = $state();
  let canLeft = $state(false);
  let canRight = $state(false);

  function updateArrows() {
    if (!scrollEl) return;
    canLeft = scrollEl.scrollLeft > 2;
    canRight = scrollEl.scrollLeft + scrollEl.clientWidth < scrollEl.scrollWidth - 2;
  }

  function onWheel(e: WheelEvent) {
    if (!scrollEl || scrollEl.scrollWidth <= scrollEl.clientWidth + 2) return;
    if (Math.abs(e.deltaY) > Math.abs(e.deltaX)) {
      e.preventDefault();
      scrollEl.scrollLeft += e.deltaY;
    }
  }

  function scrollByDir(dir: -1 | 1) {
    if (!scrollEl) return;
    scrollEl.scrollBy({
      left: dir * Math.max(150, scrollEl.clientWidth * 0.65),
      behavior: "smooth",
    });
  }

  $effect(() => {
    const el = scrollEl;
    if (!el) return;
    updateArrows();
    el.addEventListener("scroll", updateArrows, { passive: true });
    el.addEventListener("wheel", onWheel, { passive: false });
    window.addEventListener("resize", updateArrows);
    const ro = typeof ResizeObserver !== "undefined" ? new ResizeObserver(updateArrows) : null;
    if (ro) {
      ro.observe(el);
      if (el.firstElementChild) ro.observe(el.firstElementChild);
    }
    return () => {
      el.removeEventListener("scroll", updateArrows);
      el.removeEventListener("wheel", onWheel);
      window.removeEventListener("resize", updateArrows);
      ro?.disconnect();
    };
  });

  const fadeColor = $derived(fadeFrom === "subtle" ? "var(--surface-subtle)" : "var(--surface)");
</script>

<div class="strip-root {className}">
  <div bind:this={scrollEl} aria-label={ariaLabel} class="strip-scroll no-scrollbar">
    <div class="strip-content {contentClass}">
      {@render children()}
    </div>
  </div>
  {#if canLeft}
    <div class="strip-fade strip-fade--left" style:background="linear-gradient(to right, {fadeColor} 45%, transparent)">
      <button type="button" class="strip-arrow" aria-label="向左滚动" onclick={() => scrollByDir(-1)}>
        <ChevronLeft size={14} />
      </button>
    </div>
  {/if}
  {#if canRight}
    <div class="strip-fade strip-fade--right" style:background="linear-gradient(to left, {fadeColor} 45%, transparent)">
      <button type="button" class="strip-arrow" aria-label="向右滚动" onclick={() => scrollByDir(1)}>
        <ChevronRight size={14} />
      </button>
    </div>
  {/if}
</div>

<style>
  .strip-root {
    position: relative;
    min-width: 0;
  }
  .strip-scroll {
    width: 100%;
    overflow-x: auto;
  }
  .strip-content {
    display: flex;
    align-items: center;
    gap: 0.25rem;
  }
  .strip-fade {
    position: absolute;
    inset-block: 0;
    z-index: 10;
    display: flex;
    align-items: center;
    pointer-events: none;
  }
  .strip-fade--left { left: 0; padding-right: 0.75rem; }
  .strip-fade--right { right: 0; padding-left: 0.75rem; }
  .strip-arrow {
    pointer-events: auto;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 1.5rem;
    height: 1.5rem;
    border-radius: 999px;
    border: 1px solid var(--border);
    background: var(--surface);
    color: var(--ink-secondary);
    box-shadow: var(--shadow-xs);
  }
  .strip-arrow:hover {
    border-color: var(--border-strong);
    color: var(--ink);
  }
</style>
