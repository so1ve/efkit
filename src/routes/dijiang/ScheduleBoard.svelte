<script lang="ts">
  import {
    getShipCatalog,
    type CenterResult,
    type DijiangSolveOutput,
    type RoomLock,
    type RoomResult,
  } from "#lib/domains/dijiang";
  import { compareOperatorsFeaturedFirst } from "#lib/domains/operators/sort";
  import ScheduleRoomCard, { type ScheduleRoomCardData } from "./ScheduleRoomCard.svelte";

  let {
    center,
    rooms,
    baseline = null,
    locks,
    ownedNames,
    onToggleOperatorLock,
    onToggleHourLock,
    onChangeHour,
    onSwapOperator,
    onInspectRoomCurve,
  }: {
    center: CenterResult;
    rooms: RoomResult[];
    baseline?: DijiangSolveOutput | null;
    locks: RoomLock[];
    ownedNames: readonly string[];
    onToggleOperatorLock: (roomKey: RoomLock["room_key"], shift: "A" | "B", operatorName: string) => void;
    onToggleHourLock: (roomKey: RoomLock["room_key"], hour: number) => void;
    onChangeHour: (roomKey: string, nextHour: number) => void;
    onSwapOperator: (roomKey: string, shift: "A" | "B", oldName: string, newName: string) => void;
    onInspectRoomCurve: (roomKey: string) => void;
  } = $props();

  const shipCatalog = getShipCatalog();
  const ownedSet = $derived(new Set(ownedNames));
  const candidates = $derived(
    shipCatalog.filter((op) => ownedSet.has(op.name)).sort(compareOperatorsFeaturedFirst),
  );

  const assignedLocation = $derived.by(() => {
    const map = new Map<string, string>();
    for (const n of center.a) map.set(n, "中枢 A");
    for (const n of center.b) map.set(n, "中枢 B");
    for (const r of rooms) {
      for (const n of r.a) map.set(n, `${r.label} A`);
      for (const n of r.b) map.set(n, `${r.label} B`);
    }
    return map;
  });

  const allCards = $derived<ScheduleRoomCardData[]>([
    {
      roomKey: "center",
      label: "总控中枢",
      category: "center",
      hour: center.hour,
      a: center.a,
      b: center.b,
      stable: center.mood_curves.every((c) => !c.burned_out),
      assist: false,
    },
    ...rooms.map((r) => ({
      roomKey: r.room_key,
      label: r.label,
      category: r.category,
      hour: r.hour,
      a: r.a,
      b: r.b,
      stable: r.stable_a && r.stable_b,
      assist: Boolean(r.assist),
    })),
  ]);

  function lockFor(roomKey: string): RoomLock | undefined {
    return locks.find((x) => x.room_key === roomKey);
  }

  function changedSet(roomKey: string, shift: "A" | "B", members: readonly string[]): Set<string> {
    if (!baseline?.center) return new Set();
    const baseRoom = roomKey === "center" ? baseline.center : baseline.rooms.find((x) => x.room_key === roomKey);
    if (!baseRoom) return new Set();
    const baseSet = new Set(shift === "A" ? baseRoom.a : baseRoom.b);
    return new Set(members.filter((n) => !baseSet.has(n)));
  }
</script>

<section data-tour="board" class="sb-grid">
  {#each allCards as card (card.roomKey)}
    {const lock = $derived(lockFor(card.roomKey))}
    <ScheduleRoomCard
      {card}
      hourLocked={lock?.hour != null}
      lockedA={new Set(lock?.locked_a ?? [])}
      lockedB={new Set(lock?.locked_b ?? [])}
      changedA={changedSet(card.roomKey, "A", card.a)}
      changedB={changedSet(card.roomKey, "B", card.b)}
      {candidates}
      {assignedLocation}
      {onToggleOperatorLock}
      {onToggleHourLock}
      {onChangeHour}
      {onSwapOperator}
      {onInspectRoomCurve}
    />
  {/each}
</section>

<style>
  .sb-grid { display: grid; grid-template-columns: 1fr; gap: 0.75rem; }
  @media (min-width: 1280px) { .sb-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
</style>
