<script lang="ts">
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import { getCombatOperator } from "#lib/domains/combat/catalog";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import {
    dragState,
    efDraggable,
    efDropZone,
    type EfkitDragPayload,
  } from "#lib/utils/dnd.svelte";
  import { useCombatUi } from "../context";

  let {
    activeSlotIdx,
    onSelectSlot,
  }: {
    activeSlotIdx: number;
    onSelectSlot: (slotIdx: number) => void;
  } = $props();

  const ui = useCombatUi();
  const store = ui.store;
  let hoverTabIdx = $state<number | null>(null);

  function canAcceptOnTab(p: EfkitDragPayload, idx: number): boolean {
    const slot = store.resolvedSquad[idx];
    if (!slot) return false;
    if (p.channel === "combat-squad-slot") return p.fromSlotIndex !== idx;
    if (p.channel === "combat-weapon") {
      const op = getCombatOperator(slot.operatorId);
      return Boolean(op && op.weaponType === p.weaponType);
    }
    if (p.channel === "combat-suit") return true;
    return false;
  }

  function handleDropOnTab(p: EfkitDragPayload, idx: number) {
    if (p.channel === "combat-squad-slot") {
      store.swapSlots(p.fromSlotIndex, idx);
    } else if (p.channel === "combat-weapon") {
      store.applyTableWeapon(idx, p.weaponId, p.weaponRanks);
    } else if (p.channel === "combat-suit") {
      if (p.equipIds) {
        store.applyTableEquips(idx, p.equipIds, p.suitName);
      } else {
        store.setSlotSuitOverride(idx, p.suitId, true);
      }
    }
  }
</script>

<div class="tst-tabs">
  {#each store.resolvedSquad as slot, idx (`sheet-op-${idx}`)}
    {const opLabel = $derived(OPERATOR_META[slot.operatorId].name)}
    <button
      type="button"
      class={[
        "tst-tab",
        idx === activeSlotIdx && "is-active",
        hoverTabIdx === idx && "is-over",
        dragState.active !== null && canAcceptOnTab(dragState.active, idx) && hoverTabIdx !== idx && "is-accept",
      ]}
      {@attach efDraggable({
        payload: {
          channel: "combat-squad-slot",
          fromSlotIndex: idx,
          operatorId: slot.operatorId,
        },
        ghost: { kind: "pill", badge: "站位", label: opLabel },
      })}
      {@attach efDropZone({
        accept: (p): p is EfkitDragPayload => canAcceptOnTab(p, idx),
        onDrop: (p) => {
          hoverTabIdx = null;
          handleDropOnTab(p, idx);
        },
        onStateChange: ({ isOver }) => {
          if (isOver) hoverTabIdx = idx;
          else if (hoverTabIdx === idx) hoverTabIdx = null;
        },
      })}
      onclick={() => onSelectSlot(idx)}
    >
      <span class="tst-num font-display-num">0{idx + 1}</span>
      <OperatorAvatar name={slot.operatorId} size="xs" />
      <span class="ef-trunc">{opLabel}</span>
    </button>
  {/each}
</div>

<style>
  .tst-tabs { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 0.25rem; }
  @media (min-width: 640px) { .tst-tabs { display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem; } }
  .tst-tab {
    display: inline-flex; height: 2.125rem; min-width: 0; cursor: grab; user-select: none;
    align-items: center; justify-content: center; gap: 0.25rem; border-radius: 4px;
    border: 1px solid var(--border); background: var(--surface-subtle); padding: 0 0.375rem;
    font-size: 0.75rem; font-weight: 500; color: var(--ink-secondary);
  }
  .tst-tab:hover { border-color: var(--border-strong); color: var(--ink); }
  .tst-tab:active { cursor: grabbing; }
  .tst-tab.is-active { border-color: var(--accent); background: var(--accent-bg); font-weight: 700; color: var(--ink); }
  .tst-tab.is-accept { border-style: dashed; border-color: var(--accent); font-weight: 600; color: var(--ink); }
  .tst-tab.is-over { border-color: var(--accent); background: var(--accent-bg); box-shadow: 0 0 0 2px var(--accent-bright); font-weight: 700; color: var(--ink); }
  .tst-num { display: none; font-size: 0.6875rem; color: var(--ink-muted); }
  @media (min-width: 640px) {
    .tst-tab { height: 2rem; justify-content: flex-start; gap: 0.375rem; padding: 0 0.625rem; }
    .tst-num { display: inline; }
  }
</style>
