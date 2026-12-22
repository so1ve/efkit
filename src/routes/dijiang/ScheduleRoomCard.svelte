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
  import type { CatalogOperator, Category, RoomLock } from "#lib/domains/dijiang";
  import ScheduleOperatorSlot from "./ScheduleOperatorSlot.svelte";

  export interface ScheduleRoomCardData {
    roomKey: RoomLock["room_key"];
    label: string;
    category: Category | "center";
    hour: number;
    a: string[];
    b: string[];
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
    candidates,
    assignedLocation,
    onToggleOperatorLock,
    onToggleHourLock,
    onChangeHour,
    onSwapOperator,
    onInspectRoomCurve,
  }: {
    card: ScheduleRoomCardData;
    hourLocked: boolean;
    lockedA: ReadonlySet<string>;
    lockedB: ReadonlySet<string>;
    changedA: ReadonlySet<string>;
    changedB: ReadonlySet<string>;
    candidates: readonly CatalogOperator[];
    assignedLocation: ReadonlyMap<string, string>;
    onToggleOperatorLock: (roomKey: RoomLock["room_key"], shift: "A" | "B", operatorName: string) => void;
    onToggleHourLock: (roomKey: RoomLock["room_key"], hour: number) => void;
    onChangeHour: (roomKey: string, nextHour: number) => void;
    onSwapOperator: (roomKey: string, shift: "A" | "B", oldName: string, newName: string) => void;
    onInspectRoomCurve: (roomKey: string) => void;
  } = $props();

  function roomColor(cat: Category | "center"): string {
    if (cat === "clue") return "var(--cat-clue)";
    if (cat === "op_exp") return "var(--cat-op)";
    if (cat === "wp_exp") return "var(--cat-wp)";
    if (cat === "grow") return "var(--cat-grow)";
    return "var(--ink-muted)";
  }
</script>

<article class="ef-panel sb-card">
  <header class="sb-head">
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
        <button type="button" class="sb-step" disabled={card.hour <= 1} aria-label="减少 A 班时长" onclick={() => onChangeHour(card.roomKey, card.hour - 1)}>
          <Minus size={11} />
        </button>
        <span>{card.hour}h / {24 - card.hour}h</span>
        <button type="button" class="sb-step" disabled={card.hour >= 23} aria-label="增加 A 班时长" onclick={() => onChangeHour(card.roomKey, card.hour + 1)}>
          <Plus size={11} />
        </button>
        <button type="button" class={["sb-step", hourLocked && "is-locked"]} aria-label="锁定换班时长" onclick={() => onToggleHourLock(card.roomKey, card.hour)}>
          {#if hourLocked}<Lock size={11} />{:else}<Unlock size={11} />{/if}
        </button>
      </div>
      <button type="button" class="ef-btn ef-btn--xs ef-btn--ghost" title="查看心情曲线" aria-label="查看 {card.label} 心情曲线" onclick={() => onInspectRoomCurve(card.roomKey)}>
        <Activity size={13} />
      </button>
    </div>
  </header>

  <div class="sb-shifts">
    {#each [["A", card.a, lockedA, changedA], ["B", card.b, lockedB, changedB]] as const as [shift, members, lockedSet, changedSet] (shift)}
      <div class="sb-shift">
        <div class="sb-shift-lbl">
          <i style:background={shift === "A" ? "var(--shift-a)" : "var(--shift-b)"}></i>
          <span>{shift} 班（{shift === "A" ? card.hour : 24 - card.hour}h）</span>
        </div>
        <div class="sb-members">
          {#each members as name (`${card.roomKey}-${shift}-${name}`)}
            <ScheduleOperatorSlot
              roomKey={card.roomKey}
              roomLabel={card.label}
              category={card.category}
              {shift}
              {name}
              locked={lockedSet.has(name)}
              changed={changedSet.has(name)}
              {candidates}
              {assignedLocation}
              onToggleLock={() => onToggleOperatorLock(card.roomKey, shift, name)}
              onSwap={(newName) => onSwapOperator(card.roomKey, shift, name, newName)}
            />
          {/each}
        </div>
      </div>
    {/each}
  </div>
</article>

<style>
  .sb-card { overflow: hidden; }
  .sb-head {
    display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between;
    gap: 0.5rem; padding: 0.625rem 0.875rem; border-bottom: 1px solid var(--border-subtle); background: var(--surface-raised);
  }
  .sb-head-left, .sb-head-right { display: flex; flex-wrap: wrap; align-items: center; gap: 0.4rem; }
  .sb-head h3 { margin: 0; font-size: 0.8125rem; font-weight: 700; }
  .sb-dot { width: 8px; height: 8px; border-radius: 999px; flex-shrink: 0; }
  .sb-hour-ctrl {
    display: inline-flex; align-items: center; gap: 2px; height: 1.5rem; padding: 0 2px;
    border-radius: 4px; border: 1px solid var(--border); background: var(--surface);
    font-size: 0.6875rem; font-weight: 600;
  }
  .sb-step {
    display: inline-flex; align-items: center; justify-content: center;
    width: 1.25rem; height: 1.25rem; border: 0; border-radius: 3px;
    background: transparent; color: var(--ink-muted);
  }
  .sb-step:hover:not(:disabled) { background: var(--surface-subtle); color: var(--ink); }
  .sb-step.is-locked { color: var(--accent); }
  .sb-shifts { display: grid; grid-template-columns: 1fr; gap: 0.625rem; padding: 0.75rem 0.875rem; }
  @media (min-width: 640px) { .sb-shifts { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  .sb-shift { display: flex; flex-direction: column; gap: 0.375rem; }
  .sb-shift-lbl { display: inline-flex; align-items: center; gap: 0.35rem; font-size: 0.6875rem; font-weight: 600; color: var(--ink-muted); }
  .sb-shift-lbl i { width: 7px; height: 7px; border-radius: 999px; display: inline-block; }
  .sb-members { display: flex; flex-direction: column; gap: 0.35rem; }
</style>
