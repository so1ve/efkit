<script lang="ts">
  import {
    Activity,
    AlertTriangle,
    CheckCircle2,
    Lock,
    Minus,
    Plus,
    Unlock,
  } from "@lucide/svelte";
  import type { Category, RoomKey } from "#lib/domains/dijiang/types";
  import type { OperatorId } from "#lib/domains/operators/operators.gen";
  import { useDijiangUi } from "./context";
  import ScheduleOperatorSlot from "./ScheduleOperatorSlot.svelte";

  export interface ScheduleRoomCardData {
    roomKey: RoomKey;
    label: string;
    category: Category | "center";
    hour: number;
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
      <div class="sb-hour-ctrl tabular-nums">
        <button
          type="button"
          class="ef-btn ef-btn--xs ef-btn--icon ef-btn--ghost"
          disabled={card.hour <= 1}
          aria-label="减少 A 班时长"
          onclick={() => ui.changeHour(card.roomKey, card.hour - 1)}
        >
          <Minus size={11} />
        </button>
        <span class="sb-hour-val">{card.hour}h / {24 - card.hour}h</span>
        <button
          type="button"
          class="ef-btn ef-btn--xs ef-btn--icon ef-btn--ghost"
          disabled={card.hour >= 23}
          aria-label="增加 A 班时长"
          onclick={() => ui.changeHour(card.roomKey, card.hour + 1)}
        >
          <Plus size={11} />
        </button>
        <button
          type="button"
          class={["ef-btn ef-btn--xs ef-btn--icon", hourLocked ? "ef-btn--accent" : "ef-btn--ghost"]}
          aria-pressed={hourLocked}
          aria-label={hourLocked ? "取消锁定换班时长" : "锁定换班时长"}
          onclick={() => ui.toggleHourLock(card.roomKey, card.hour)}
        >
          {#if hourLocked}<Lock size={11} />{:else}<Unlock size={11} />{/if}
        </button>
      </div>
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

  <div class="ef-grid-2 sb-shifts">
    {#each [["A", card.a, lockedA, changedA], ["B", card.b, lockedB, changedB]] as const as [shift, members, lockedSet, changedSet] (shift)}
      <div class="sb-shift">
        <div class="sb-shift-lbl">
          <span class="sb-shift-dot" style:background={shift === "A" ? "var(--shift-a)" : "var(--shift-b)"}></span>
          <span>{shift} 班（{shift === "A" ? card.hour : 24 - card.hour}h）</span>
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
  .sb-hour-ctrl {
    display: inline-flex; align-items: center; gap: 2px; padding: 1px;
    border-radius: var(--radius-sm); border: 1px solid var(--border); background: var(--surface);
    font-size: 0.6875rem; font-weight: 600;
  }
  .sb-hour-val { padding: 0 0.25rem; }
  .sb-shifts { padding: 0.75rem 0.875rem; }
  .sb-shift { display: flex; flex-direction: column; gap: 0.375rem; }
  .sb-shift-lbl { display: inline-flex; align-items: center; gap: 0.35rem; font-size: 0.6875rem; font-weight: 600; color: var(--ink-muted); }
  .sb-shift-dot { width: 7px; height: 7px; border-radius: 999px; display: inline-block; flex-shrink: 0; }
  .sb-members { display: flex; flex-direction: column; gap: 0.35rem; }
</style>
