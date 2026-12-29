<script lang="ts">
  import type {
    CenterResult,
    RoomKey,
    RoomLock,
    RoomResult,
  } from "#lib/domains/dijiang/types";
  import type { OperatorId } from "#lib/domains/operators/operators.gen";
  import { formatDijiangRoom } from "#lib/i18n/dijiang";
  import { useDijiangUi } from "./context";
  import ScheduleRoomCard, { type ScheduleRoomCardData } from "./ScheduleRoomCard.svelte";

  let {
    center,
    rooms,
  }: {
    center: CenterResult;
    rooms: RoomResult[];
  } = $props();

  const ui = useDijiangUi();

  const allCards = $derived<ScheduleRoomCardData[]>([
    {
      roomKey: "control_center",
      label: formatDijiangRoom("control_center"),
      category: "center",
      hour: center.hour,
      optimalHour: ui.solvedResult?.center?.hour ?? null,
      a: center.a,
      b: center.b,
      stable: center.mood_curves.every((c) => !c.burned_out),
      assist: false,
    },
    ...rooms.map((r) => ({
      roomKey: r.room_key,
      label: formatDijiangRoom(r.room_key),
      category: r.category,
      hour: r.hour,
      optimalHour:
        ui.solvedResult?.rooms.find((x) => x.room_key === r.room_key)?.hour ??
        null,
      a: r.a,
      b: r.b,
      stable: r.stable_a && r.stable_b,
      assist: Boolean(r.assist),
    })),
  ]);

  function lockFor(roomKey: RoomKey): RoomLock | undefined {
    return ui.locks.find((x) => x.room_key === roomKey);
  }

  function changedSet(roomKey: RoomKey, shift: "A" | "B", members: readonly OperatorId[]): Set<OperatorId> {
    if (!ui.baseline?.center) return new Set();
    const baseRoom =
      roomKey === "control_center"
        ? ui.baseline.center
        : ui.baseline.rooms.find((x) => x.room_key === roomKey);
    if (!baseRoom) return new Set();
    const baseSet = new Set(shift === "A" ? baseRoom.a : baseRoom.b);
    return new Set(members.filter((id) => !baseSet.has(id)));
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
    />
  {/each}
</section>

<style>
  .sb-grid { display: grid; grid-template-columns: 1fr; gap: 0.75rem; }
  @media (min-width: 1280px) { .sb-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
</style>
