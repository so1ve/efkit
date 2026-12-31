<script lang="ts">
  import { ChevronLeft, ChevronRight } from "@lucide/svelte";
  import { ElementSize, useEventListener } from "runed";
  import type { Snippet } from "svelte";

  let {
    children,
    class: className = "",
    fadeFrom = "surface",
    ariaLabel,
  }: {
    children: Snippet;
    class?: string;
    fadeFrom?: "surface" | "subtle" | "raised";
    ariaLabel?: string;
  } = $props();

  let scrollEl: HTMLDivElement | undefined = $state();
  let contentEl: HTMLDivElement | undefined = $state();
  let scrollLeft = $state(0);

  const outerSize = new ElementSize(() => scrollEl);
  const innerSize = new ElementSize(() => contentEl);

  const canLeft = $derived(scrollLeft > 2);
  const canRight = $derived(
    outerSize.width > 0 && scrollLeft + outerSize.width < innerSize.width - 2,
  );

  useEventListener(
    () => scrollEl,
    "scroll",
    () => {
      if (scrollEl) scrollLeft = scrollEl.scrollLeft;
    },
    { passive: true },
  );

  useEventListener(
    () => scrollEl,
    "wheel",
    (e: WheelEvent) => {
      if (!scrollEl || scrollEl.scrollWidth <= scrollEl.clientWidth + 2) return;
      if (Math.abs(e.deltaY) <= Math.abs(e.deltaX)) return;
      const maxScroll = scrollEl.scrollWidth - scrollEl.clientWidth;
      const atStart = scrollEl.scrollLeft <= 1 && e.deltaY < 0;
      const atEnd = scrollEl.scrollLeft >= maxScroll - 1 && e.deltaY > 0;
      if (atStart || atEnd) return;
      e.preventDefault();
      scrollEl.scrollLeft += e.deltaY;
      scrollLeft = scrollEl.scrollLeft;
    },
    { passive: false },
  );

  function scrollByDir(dir: -1 | 1) {
    if (!scrollEl) return;
    const reducedMotion =
      typeof window !== "undefined" &&
      window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    scrollEl.scrollBy({
      left: dir * Math.max(150, scrollEl.clientWidth * 0.65),
      behavior: reducedMotion ? "auto" : "smooth",
    });
  }

  const fadeColor = $derived(
    fadeFrom === "subtle"
      ? "var(--surface-subtle)"
      : fadeFrom === "raised"
        ? "var(--surface-raised)"
        : "var(--surface)",
  );
</script>

<div class="strip-root {className}">
  <div bind:this={scrollEl} aria-label={ariaLabel} class="strip-scroll no-scrollbar">
    <div bind:this={contentEl} class="strip-content">
      {@render children()}
    </div>
  </div>
  {#if canLeft}
    <div
      class="strip-fade strip-fade--left"
      style:background="linear-gradient(to right, {fadeColor} 45%, transparent)"
    >
      <button
        type="button"
        class="strip-arrow"
        aria-label="向左滚动"
        onclick={() => scrollByDir(-1)}
      >
        <ChevronLeft size={14} />
      </button>
    </div>
  {/if}
  {#if canRight}
    <div
      class="strip-fade strip-fade--right"
      style:background="linear-gradient(to left, {fadeColor} 45%, transparent)"
    >
      <button
        type="button"
        class="strip-arrow"
        aria-label="向右滚动"
        onclick={() => scrollByDir(1)}
      >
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
    display: inline-flex;
    align-items: center;
    gap: 0.25rem;
    min-width: 100%;
  }
  .strip-fade {
    position: absolute;
    inset-block: 0;
    z-index: 10;
    display: flex;
    align-items: center;
    pointer-events: none;
  }
  .strip-fade--left {
    left: 0;
    padding-right: 0.75rem;
  }
  .strip-fade--right {
    right: 0;
    padding-left: 0.75rem;
  }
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
  @media (max-width: 639px) {
    .strip-fade--left {
      width: 0.875rem;
      padding-right: 0;
    }
    .strip-fade--right {
      width: 1.25rem;
      padding-left: 0;
    }
    .strip-arrow {
      display: none;
    }
  }
</style>
