<script lang="ts">
  import {
    Activity,
    AlertTriangle,
    CheckCircle2,
    RotateCcw,
  } from "@lucide/svelte";
  import { getRoomShiftTimes } from "#lib/domains/dijiang/shift-time";
  import type { Category, RoomKey } from "#lib/domains/dijiang/types";
  import type { OperatorId } from "#lib/domains/operators/operators.gen";
  import { dijiangStore } from "#lib/stores/dijiang.svelte";
  import { useDijiangUi } from "./context";
  import ScheduleOperatorSlot from "./ScheduleOperatorSlot.svelte";
  import ShiftSplitSlider from "./ShiftSplitSlider.svelte";

  export interface ScheduleRoomCardData {
    roomKey: RoomKey;
    label: string;
    category: Category | "center";
    hour: number;
    optimalHour: number | null;
    a: OperatorId[];
    b: OperatorId[];
    stable: boolean;
    assist: boolean;
  }

  let {
    card,
    hourLocked,
    lockedA,
    lockedB,
    changedA,
    changedB,
  }: {
    card: ScheduleRoomCardData;
    hourLocked: boolean;
    lockedA: ReadonlySet<OperatorId>;
    lockedB: ReadonlySet<OperatorId>;
    changedA: ReadonlySet<OperatorId>;
    changedB: ReadonlySet<OperatorId>;
  } = $props();

  const ui = useDijiangUi();
  const startHour = $derived(dijiangStore.shiftStartHour);
  const optimalClock = $derived(
    card.optimalHour !== null
      ? getRoomShiftTimes(startHour, card.optimalHour).swapClock
      : null,
  );
  const isAtOptimal = $derived(
    card.optimalHour !== null && card.hour === card.optimalHour,
  );

  function roomColor(cat: Category | "center"): string {
    if (cat === "clue") return "var(--cat-clue)";
    if (cat === "op_exp") return "var(--cat-op)";
    if (cat === "wp_exp") return "var(--cat-wp)";
    if (cat === "grow") return "var(--cat-grow)";
    return "var(--ink-muted)";
  }
</script>

<article class="ef-panel ef-panel--clip">
  <header class="ef-panel-head">
    <div class="sb-head-left">
      <span class="sb-dot" style:background={roomColor(card.category)}></span>
      <h3>{card.label}</h3>
      {#if card.assist}<span class="ef-badge ef-badge--accent">助力</span>{/if}
      {#if card.stable}
        <span class="ef-badge ef-badge--ok"><CheckCircle2 size={11} />稳态</span>
      {:else}
        <span class="ef-badge ef-badge--warn"><AlertTriangle size={11} />注意心情</span>
      {/if}
    </div>
    <div class="sb-head-right">
      {#if card.optimalHour !== null && optimalClock !== null}
        {#if isAtOptimal && !hourLocked}
          <span
            class="sb-opt-tag tabular-nums"
            title="当前换班点为求解器计算最优（{optimalClock}）"
          >
            <span class="sb-opt-dot" aria-hidden="true"></span>最优 {optimalClock}
          </span>
        {:else if !isAtOptimal}
          <button
            type="button"
            class="ef-btn ef-btn--xs sb-opt-reset tabular-nums"
            aria-label="恢复 {card.label} 计算最优换班点 {optimalClock}"
            title="点击恢复计算最优换班点（{optimalClock}）"
            onclick={() => ui.changeHour(card.roomKey, card.optimalHour!)}
          >
            <RotateCcw size={11} /><span>最优 {optimalClock}</span>
          </button>
        {/if}
      {/if}
      <button
        type="button"
        class="ef-btn ef-btn--xs ef-btn--ghost"
        aria-label="查看 {card.label} 心情曲线"
        onclick={() => ui.inspectRoomCurve(card.roomKey)}
      >
        <Activity size={12} /><span>曲线</span>
      </button>
    </div>
  </header>

  <div class="sb-slider-band">
    <ShiftSplitSlider
      roomLabel={card.label}
      {startHour}
      hour={card.hour}
      optimalHour={card.optimalHour}
      locked={hourLocked}
      onchange={(nextHour) => ui.changeHour(card.roomKey, nextHour)}
      ontoggleLock={() => ui.toggleHourLock(card.roomKey, card.hour)}
    />
  </div>

  <div class="ef-grid-2 sb-shifts">
    {#each [["A", card.a, lockedA, changedA], ["B", card.b, lockedB, changedB]] as const as [shift, members, lockedSet, changedSet] (shift)}
      <div class="sb-shift">
        <div class="sb-shift-mobile-lbl">
          <span class="sb-shift-dot" style:background={shift === "A" ? "var(--shift-a)" : "var(--shift-b)"}></span>
          <span>{shift} 班</span>
        </div>
        <div class="sb-members">
          {#each members as operatorId (`${card.roomKey}-${shift}-${operatorId}`)}
            <ScheduleOperatorSlot
              roomKey={card.roomKey}
              roomLabel={card.label}
              category={card.category}
              {shift}
              {operatorId}
              locked={lockedSet.has(operatorId)}
              changed={changedSet.has(operatorId)}
            />
          {/each}
        </div>
      </div>
    {/each}
  </div>
</article>

<style>
  .sb-head-left, .sb-head-right { display: flex; flex-wrap: wrap; align-items: center; gap: 0.4rem; }
  .sb-dot { width: 8px; height: 8px; border-radius: 999px; flex-shrink: 0; }
  .sb-opt-tag {
    display: inline-flex; align-items: center; gap: 0.3rem;
    font-size: 0.6875rem; font-weight: 500; color: var(--ink-muted);
    padding: 0 0.25rem; white-space: nowrap;
  }
  .sb-opt-dot {
    width: 5px; height: 5px; border-radius: 1px;
    background: var(--accent); transform: rotate(45deg); flex-shrink: 0;
  }
  .sb-opt-reset {
    border-color: color-mix(in srgb, var(--accent) 55%, var(--border));
    background: var(--accent-bg);
    color: var(--ink);
  }
  .sb-opt-reset:hover {
    border-color: var(--accent);
  }
  .sb-slider-band {
    padding: 0.625rem 0.875rem 0.55rem;
    border-bottom: 1px solid var(--border-subtle);
    background: color-mix(in srgb, var(--surface-subtle) 35%, transparent);
  }
  .sb-shifts { padding: 0.675rem 0.875rem 0.75rem; }
  .sb-shift { display: flex; flex-direction: column; gap: 0.35rem; min-width: 0; }
  .sb-shift-mobile-lbl {
    display: flex; align-items: center; gap: 0.3rem;
    font-size: 0.6875rem; font-weight: 600; color: var(--ink-secondary);
  }
  @media (min-width: 640px) {
    .sb-shift-mobile-lbl { display: none; }
  }
  .sb-shift-dot { width: 7px; height: 7px; border-radius: 999px; display: inline-block; flex-shrink: 0; }
  .sb-members { display: flex; flex-direction: column; gap: 0.35rem; }
</style>
