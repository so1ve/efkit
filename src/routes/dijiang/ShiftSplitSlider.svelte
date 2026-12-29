<script lang="ts">
  import { Lock, Unlock } from "@lucide/svelte";
  import {
    formatClockTime,
    getRoomShiftTimes,
  } from "#lib/domains/dijiang/shift-time";
  import { clampInt } from "#lib/utils/math";

  const HOUR_SEAMS = Array.from({ length: 23 }, (_, i) => i + 1);
  const RULER_TICKS = Array.from({ length: 25 }, (_, i) => i);
  const MAJOR_TICKS = [0, 6, 12, 18, 24] as const;

  let {
    roomLabel,
    startHour,
    hour,
    optimalHour = null,
    locked,
    onchange,
    ontoggleLock,
  }: {
    roomLabel: string;
    startHour: number;
    hour: number;
    optimalHour?: number | null;
    locked: boolean;
    onchange: (nextHour: number) => Promise<void> | void;
    ontoggleLock: () => void;
  } = $props();

  let trackEl = $state<HTMLDivElement | null>(null);
  let dragging = $state(false);
  let focused = $state(false);
  let draftHour = $state<number | null>(null);
  let pendingHour = $state<number | null>(null);

  const displayHour = $derived(draftHour ?? pendingHour ?? hour);
  const times = $derived(getRoomShiftTimes(startHour, displayHour));
  const splitPct = $derived((displayHour / 24) * 100);
  const optimalPct = $derived(
    optimalHour !== null ? (optimalHour / 24) * 100 : null,
  );
  const optimalClock = $derived(
    optimalHour !== null
      ? getRoomShiftTimes(startHour, optimalHour).swapClock
      : null,
  );
  const isAtOptimal = $derived(
    optimalHour !== null && displayHour === optimalHour,
  );
  const showTip = $derived(dragging || focused);
  const tipEdge = $derived(
    displayHour <= 3 ? "left" : displayHour >= 21 ? "right" : "center",
  );

  function hourFromClientX(clientX: number): number {
    if (!trackEl) return displayHour;
    const rect = trackEl.getBoundingClientRect();
    if (rect.width <= 0) return displayHour;
    const raw = Math.round(((clientX - rect.left) / rect.width) * 24);
    return clampInt(raw, 1, 23, displayHour);
  }

  function commitHour(next: number) {
    const clamped = clampInt(next, 1, 23, hour);
    if (clamped === hour) return;
    pendingHour = clamped;
    void Promise.resolve(onchange(clamped)).finally(() => {
      if (pendingHour === clamped) pendingHour = null;
    });
  }

  function handlePointerDown(e: PointerEvent & { currentTarget: HTMLDivElement }) {
    if (e.pointerType === "mouse" && e.button !== 0) return;
    e.currentTarget.focus();
    e.currentTarget.setPointerCapture(e.pointerId);
    dragging = true;
    draftHour = hourFromClientX(e.clientX);
  }

  function handlePointerMove(e: PointerEvent) {
    if (!dragging) return;
    draftHour = hourFromClientX(e.clientX);
  }

  function finishPointer(
    e: PointerEvent & { currentTarget: HTMLDivElement },
    shouldCommit: boolean,
  ) {
    if (!dragging) return;
    if (e.currentTarget.hasPointerCapture(e.pointerId)) {
      e.currentTarget.releasePointerCapture(e.pointerId);
    }
    const next = draftHour;
    dragging = false;
    draftHour = null;
    if (shouldCommit && next !== null) commitHour(next);
  }

  function handleKeyDown(e: KeyboardEvent) {
    let next: number | null = null;
    if (e.key === "ArrowLeft" || e.key === "ArrowDown") {
      next = displayHour - 1;
    } else if (e.key === "ArrowRight" || e.key === "ArrowUp") {
      next = displayHour + 1;
    } else if (e.key === "PageDown") {
      next = displayHour - 2;
    } else if (e.key === "PageUp") {
      next = displayHour + 2;
    } else if (e.key === "Home") {
      next = 1;
    } else if (e.key === "End") {
      next = 23;
    }
    if (next === null) return;
    e.preventDefault();
    commitHour(next);
  }
</script>

<div class="ss-root">
  <div class="ss-summary tabular-nums">
    <div class="ss-side">
      <span class="ss-dot ss-dot--a"></span>
      <span class="ss-shift-name">A 班</span>
      <span class="ss-range">{times.shiftA.range}</span>
      <span class="ss-dur">{times.shiftA.duration}h</span>
    </div>
    <div class="ss-side ss-side--b">
      <span class="ss-dot ss-dot--b"></span>
      <span class="ss-shift-name">B 班</span>
      <span class="ss-range">{times.shiftB.range}</span>
      <span class="ss-dur">{times.shiftB.duration}h</span>
    </div>
  </div>

  <div class="ss-body">
    <div class="ss-slider-col">
      <div class="ss-slider-wrap">
        <div
          role="slider"
          tabindex="0"
          aria-label="{roomLabel} A/B 班换班时间段"
          aria-valuemin={1}
          aria-valuemax={23}
          aria-valuenow={displayHour}
          aria-valuetext="A 班 {times.shiftA.range}（{times.shiftA.duration}h），B 班 {times.shiftB.range}（{times.shiftB.duration}h）{optimalClock ? `，计算最优 ${optimalClock}` : ''}"
          class={["ss-slider", dragging && "is-dragging", locked && "is-locked"]}
          onpointerdown={handlePointerDown}
          onpointermove={handlePointerMove}
          onpointerup={(e) => finishPointer(e, true)}
          onpointercancel={(e) => finishPointer(e, false)}
          onkeydown={handleKeyDown}
          onfocus={() => (focused = true)}
          onblur={() => (focused = false)}
        >
          <div bind:this={trackEl} class="ss-track">
            <div class="ss-bar" aria-hidden="true">
              <span class="ss-seg ss-seg--a" style:width="{splitPct}%"></span>
              <span class="ss-seg ss-seg--b" style:width="{100 - splitPct}%"></span>
              {#each HOUR_SEAMS as seam (seam)}
                <span
                  class={[
                    "ss-seam",
                    seam % 6 === 0 && "is-major",
                  ]}
                  style:left="{(seam / 24) * 100}%"
                ></span>
              {/each}
            </div>

            <div class="ss-thumb" style:left="{splitPct}%" aria-hidden="true">
              <span class="ss-thumb-grip"></span>
              {#if showTip}
                <span
                  class={[
                    "ss-thumb-tip tabular-nums",
                    `is-${tipEdge}`,
                    isAtOptimal && "is-optimal",
                  ]}
                >
                  {times.swapClock}{#if isAtOptimal} 最优{/if}
                </span>
              {/if}
            </div>
          </div>
        </div>

        {#if optimalPct !== null && !isAtOptimal && optimalHour !== null}
          <button
            type="button"
            class="ss-opt-pin"
            style:left="{optimalPct}%"
            aria-label="恢复计算最优换班点 {optimalClock}"
            title="计算最优 {optimalClock}（点击恢复）"
            onclick={() => commitHour(optimalHour)}
          >
            <span class="ss-opt-stem"></span>
            <span class="ss-opt-diamond"></span>
          </button>
        {/if}
      </div>

      <div class="ss-ruler" aria-hidden="true">
        <div class="ss-ticks">
          {#each RULER_TICKS as tick (tick)}
            <span
              class={[
                "ss-tick-mark",
                tick % 3 === 0 && tick % 6 !== 0 && "is-mid",
                tick % 6 === 0 && "is-major",
                optimalHour !== null && tick === optimalHour && "is-optimal",
              ]}
              style:left="{(tick / 24) * 100}%"
            ></span>
          {/each}
        </div>
        <div class="ss-scale tabular-nums">
          {#each MAJOR_TICKS as tick (tick)}
            <span
              class={[
                "ss-tick-lbl",
                tick === 0 && "is-start",
                tick === 24 && "is-end",
              ]}
              style:left={tick === 24 ? undefined : `${(tick / 24) * 100}%`}
            >
              {formatClockTime(tick, startHour)}
            </span>
          {/each}
        </div>
      </div>
    </div>

    <button
      type="button"
      class={[
        "ef-btn ef-btn--xs ef-btn--icon ss-lock-btn",
        locked ? "ef-btn--accent" : "ef-btn--ghost",
      ]}
      aria-pressed={locked}
      aria-label={locked ? "取消锁定换班时间段" : "锁定换班时间段"}
      title={locked ? "已锁定换班时段（点击取消）" : "锁定当前换班时段"}
      onclick={ontoggleLock}
    >
      {#if locked}<Lock size={11} />{:else}<Unlock size={11} />{/if}
    </button>
  </div>
</div>

<style>
  .ss-root {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
  }

  .ss-summary {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.25rem 0.75rem;
    font-size: 0.6875rem;
    line-height: 1.25;
  }

  .ss-side {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    white-space: nowrap;
  }

  .ss-dot {
    width: 7px;
    height: 7px;
    border-radius: 999px;
    flex-shrink: 0;
  }

  .ss-dot--a {
    background: var(--shift-a);
  }

  .ss-dot--b {
    background: var(--shift-b);
  }

  .ss-shift-name {
    font-weight: 600;
    color: var(--ink-secondary);
  }

  .ss-range {
    font-weight: 600;
    color: var(--ink);
  }

  .ss-dur {
    font-size: 0.6875rem;
    font-weight: 500;
    color: var(--ink-secondary);
  }

  .ss-body {
    display: flex;
    align-items: flex-start;
    gap: 0.5rem;
  }

  .ss-slider-col {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 0.15rem;
  }

  .ss-slider-wrap {
    position: relative;
  }

  .ss-slider {
    position: relative;
    padding: 5px 0 4px;
    cursor: ew-resize;
    touch-action: none;
    user-select: none;
    outline: none;
  }

  .ss-slider:focus-visible {
    outline: none;
  }

  .ss-track {
    position: relative;
    height: 10px;
  }

  .ss-bar {
    position: relative;
    display: flex;
    width: 100%;
    height: 100%;
    border-radius: var(--radius-sm);
    overflow: hidden;
    background: var(--seg-track);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--ink) 12%, transparent);
    transition: box-shadow var(--motion-fast) ease;
  }

  .ss-slider.is-locked .ss-bar {
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent) 75%, transparent);
  }

  .ss-slider:focus-visible .ss-bar {
    box-shadow: 0 0 0 2px var(--accent);
  }

  .ss-seg {
    display: block;
    height: 100%;
    transition: filter var(--motion-fast) ease;
  }

  .ss-seg--a {
    background: color-mix(in srgb, var(--shift-a) 84%, var(--surface));
  }

  .ss-seg--b {
    background: color-mix(in srgb, var(--shift-b) 84%, var(--surface));
  }

  .ss-slider:hover .ss-seg,
  .ss-slider.is-dragging .ss-seg {
    filter: brightness(1.08);
  }

  .ss-seam {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 1px;
    transform: translateX(-50%);
    background: color-mix(in srgb, var(--surface) 62%, transparent);
    pointer-events: none;
  }

  .ss-seam.is-major {
    background: color-mix(in srgb, var(--surface) 92%, transparent);
  }

  .ss-opt-pin {
    position: absolute;
    top: 10px;
    transform: translate(-50%, -50%);
    width: 14px;
    height: 22px;
    padding: 0;
    border: 0;
    background: transparent;
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: center;
    z-index: 2;
  }

  .ss-opt-stem {
    position: absolute;
    width: 2px;
    height: 14px;
    border-radius: 1px;
    background: var(--accent);
    box-shadow: 0 0 0 1px var(--surface);
  }

  .ss-opt-diamond {
    position: absolute;
    top: -1px;
    width: 6px;
    height: 6px;
    border-radius: 1px;
    background: var(--accent);
    border: 1px solid var(--surface);
    transform: rotate(45deg);
    transition: transform var(--motion-fast) ease;
  }

  .ss-opt-pin:hover .ss-opt-diamond {
    transform: rotate(45deg) scale(1.2);
  }

  .ss-thumb {
    position: absolute;
    top: 50%;
    transform: translate(-50%, -50%);
    width: 10px;
    height: 20px;
    border-radius: var(--radius-xs);
    background: var(--surface);
    border: 1.5px solid var(--ink);
    box-shadow: 0 1px 4px rgba(0, 0, 0, 0.32);
    display: flex;
    align-items: center;
    justify-content: center;
    pointer-events: none;
    z-index: 3;
    transition:
      border-color var(--motion-fast) ease,
      box-shadow var(--motion-fast) ease;
  }

  .ss-thumb-grip {
    width: 2px;
    height: 9px;
    border-radius: 1px;
    background: var(--ink-muted);
    transition: background-color var(--motion-fast) ease;
  }

  .ss-slider.is-locked .ss-thumb {
    border-color: var(--accent);
  }

  .ss-slider.is-locked .ss-thumb-grip {
    background: var(--accent-text);
  }

  .ss-slider:hover .ss-thumb,
  .ss-slider:focus-visible .ss-thumb,
  .ss-slider.is-dragging .ss-thumb {
    border-color: var(--accent);
    box-shadow:
      0 0 0 3px var(--accent-bg),
      0 2px 6px rgba(0, 0, 0, 0.34);
  }

  .ss-slider.is-dragging .ss-thumb-grip {
    background: var(--accent-text);
  }

  .ss-thumb-tip {
    position: absolute;
    top: calc(100% + 4px);
    left: 50%;
    transform: translateX(-50%);
    padding: 0.1rem 0.38rem;
    border-radius: var(--radius-xs);
    background: var(--ink);
    color: var(--surface);
    font-size: 0.625rem;
    font-weight: 700;
    line-height: 1.3;
    white-space: nowrap;
    box-shadow: var(--shadow-xs);
    z-index: 4;
  }

  .ss-thumb-tip.is-optimal {
    background: var(--accent);
    color: var(--accent-ink);
  }

  .ss-thumb-tip.is-left {
    left: 0;
    transform: none;
  }

  .ss-thumb-tip.is-right {
    left: auto;
    right: 0;
    transform: none;
  }

  .ss-ruler {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
  }

  .ss-ticks {
    position: relative;
    height: 7px;
  }

  .ss-tick-mark {
    position: absolute;
    top: 0;
    width: 1px;
    height: 4px;
    background: var(--ink-muted);
    opacity: 0.5;
    transform: translateX(-50%);
  }

  .ss-tick-mark.is-mid {
    height: 5px;
    opacity: 0.72;
  }

  .ss-tick-mark.is-major {
    height: 7px;
    background: var(--ink-secondary);
    opacity: 0.9;
  }

  .ss-tick-mark.is-optimal {
    width: 2px;
    height: 7px;
    border-radius: 1px;
    background: var(--accent);
    opacity: 1;
  }

  .ss-scale {
    position: relative;
    height: 0.8rem;
    font-size: 0.625rem;
    line-height: 1;
    color: var(--ink-muted);
  }

  .ss-tick-lbl {
    position: absolute;
    top: 0;
    transform: translateX(-50%);
    white-space: nowrap;
  }

  .ss-tick-lbl.is-start {
    transform: none;
  }

  .ss-tick-lbl.is-end {
    right: 0;
    transform: none;
  }

  .ss-lock-btn {
    margin-top: -2px;
    flex-shrink: 0;
  }
</style>
