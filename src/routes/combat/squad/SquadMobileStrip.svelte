<script lang="ts">
  import { ChevronDown, GripVertical, Lock, Sparkles } from "@lucide/svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import {
    ELEMENT_COLORS,
    getCombatCatalog,
    getCombatOperator,
    resolveEquipIcon,
    resolveSuitIcon,
  } from "#lib/domains/combat/catalog";
  import { inspectSlotLocks } from "#lib/domains/combat/locks";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import { RESOLVED_ROLE_LABELS, ROLE_BADGE_LABELS } from "#lib/i18n/combat-core";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { getEquipPicture } from "#lib/utils/assets/equips";
  import { getItemPicture } from "#lib/utils/assets/items";
  import { getOperatorPicture } from "#lib/utils/assets/operators";
  import { getWeaponPicture } from "#lib/utils/assets/weapons";
  import { efDraggable, efDropZone, isDragPayloadChannel } from "#lib/utils/dnd.svelte";
  import { rarityColorVar } from "#lib/utils/format";
  import type { CombatSquadSlotDragPayload } from "../context";
  import CombatSquadCard from "./CombatSquadCard.svelte";

  let {
    fineTuneSlot = null,
    onInspectTheorycraft,
  }: {
    fineTuneSlot?: number | null;
    onInspectTheorycraft: (slotIndex: number) => void;
  } = $props();

  let activeSlot = $state<number | null>(null);
  let dropOverSlot = $state<number | null>(null);

  function handleSlotSwap(fromIndex: number, toIndex: number) {
    if (fromIndex === toIndex) return;
    combatStore.swapSlots(fromIndex, toIndex);
    if (activeSlot === fromIndex) {
      activeSlot = toIndex;
    } else if (activeSlot === toIndex) {
      activeSlot = fromIndex;
    }
  }
</script>

<div class="sms-root">
  <div class="sms-tiles">
    {#each combatStore.slotSnapshots as snap, idx (`m-tile-${idx}`)}
      {const slot = $derived(snap.resolved)}
      {const isSelected = $derived(activeSlot === idx)}
      {const isMain = $derived(snap.isMainControl)}
      {const op = $derived(getCombatOperator(slot.operatorId))}
      {const wpn = $derived(getCombatCatalog().weapons[slot.weaponId])}
      {const panel = $derived(snap.panel)}
      {const roleRep = $derived(snap.roleReport)}
      {const chargeRep = $derived(snap.chargeReport)}
      {const suitPic = $derived(
        getEquipPicture(
          panel?.activeSuitId
            ? resolveSuitIcon(panel.activeSuitId)
            : resolveEquipIcon(slot.equipIds[0], 0),
        ),
      )}
      {const hasManualLock = $derived(
        inspectSlotLocks(slot.userInput, combatStore.state.gearScope).hasAnyLock ||
          snap.isMainPinned,
      )}
      {const equipped = $derived(snap.consumables)}
      {const roleText = $derived(
        (panel?.stanceBadge ? ROLE_BADGE_LABELS[panel.stanceBadge] : null) ||
          (roleRep?.badge ? ROLE_BADGE_LABELS[roleRep.badge] : null) ||
          RESOLVED_ROLE_LABELS[roleRep?.resolved ?? "sub_core"],
      )}
      {const opMeta = $derived(OPERATOR_META[slot.operatorId])}
      {const opPic = $derived(getOperatorPicture(opMeta.portrait))}
      <button
        type="button"
        data-testid="mobile-squad-tile-{idx}"
        aria-expanded={isSelected}
        class={[
          "sms-tile",
          isSelected && "is-selected",
          !isSelected && isMain && "is-main",
          dropOverSlot === idx && "ef-drop-active",
        ]}
        onclick={() => (activeSlot = isSelected ? null : idx)}
        {@attach efDraggable<CombatSquadSlotDragPayload>({
          touchActivation: "horizontal",
          payload: () => ({
            channel: "combat-squad-slot",
            fromIndex: idx,
            operatorId: slot.operatorId,
          }),
          ghost: {
            kind: "pill",
            badge: `0${idx + 1}`,
            label: opMeta.name,
            iconUrl: opPic?.img.src,
            tone: isMain ? "accent" : "dark",
          },
        })}
        {@attach efDropZone<CombatSquadSlotDragPayload>({
          accept: (p): p is CombatSquadSlotDragPayload =>
            isDragPayloadChannel<CombatSquadSlotDragPayload>(p, "combat-squad-slot") &&
            p.fromIndex !== idx,
          onStateChange: ({ isOver }) => {
            if (isOver) {
              dropOverSlot = idx;
            } else if (dropOverSlot === idx) {
              dropOverSlot = null;
            }
          },
          onDrop: (p) => {
            dropOverSlot = null;
            handleSlotSwap(p.fromIndex, idx);
          },
        })}
      >
        <div class="sms-top">
          <span class="sms-top-l">
            <GripVertical size={10} class="sms-grip" aria-hidden="true" />
            <span class={["ef-badge font-display-num sms-num", idx === 0 && "ef-badge--dark"]}>0{idx + 1}</span>
          </span>
          <span class="sms-dots">
            {#if hasManualLock}<Lock size={10} class="sms-ico-warn" />{/if}
            {#if chargeRep && chargeRep.status !== "no_target"}
              <span aria-hidden="true" class={["sms-cdot", `st-${chargeRep.status}`]}></span>
            {/if}
          </span>
        </div>

        <div class="sms-ava">
          <EnhancedImg
            picture={opPic}
            alt={opMeta.name}
            class="sms-ava-img"
          />
          {#if op}
            <span aria-hidden="true" class="sms-el" style:background={ELEMENT_COLORS[op.element]}></span>
          {/if}
          {#if isMain}<span class="sms-main">主控</span>{/if}
          {#if suitPic}
            <span class="sms-badge is-left">
              <EnhancedImg picture={suitPic} alt="" class="sms-badge-img" />
            </span>
          {/if}
          {#if wpn}
            <span class="sms-badge is-right">
              <EnhancedImg picture={getWeaponPicture(wpn.icon)} alt="" class="sms-badge-img" />
            </span>
          {/if}
          {#if op}
            <span aria-hidden="true" class="sms-rarity" style:background={rarityColorVar(op.rarity)}></span>
          {/if}
        </div>

        <div class="sms-name">
          <span>{OPERATOR_META[slot.operatorId].name}</span>
          <ChevronDown size={10} class={isSelected ? "sms-chev-up" : "sms-chev"} />
        </div>

        <div class="sms-sub tabular-nums">
          <span class="sms-role">{roleText}</span>
          {#if panel}
            <span class={chargeRep?.status === "deficit" ? "sms-deficit" : ""}>
              {Math.round(panel.ultChargeEff * 100)}%
            </span>
          {/if}
        </div>
        {#if equipped.tacticalItem || equipped.prebattlePotion || equipped.tacticalItemAuto || equipped.prebattlePotionAuto}
          <span class="sms-consumables">
            {#each [
              { kind: "tactical" as const, item: equipped.tacticalItem, isAuto: equipped.tacticalItemAuto },
              { kind: "potion" as const, item: equipped.prebattlePotion, isAuto: equipped.prebattlePotionAuto },
            ] as entry (entry.kind)}
              {#if entry.item}
                <EnhancedImg picture={getItemPicture(entry.item.icon)} alt={entry.item.name} class={entry.isAuto ? "sms-consumable-img ef-state--auto" : "sms-consumable-img"} />
              {:else if entry.isAuto}
                <span class="sms-consumable-auto ef-state--auto" aria-hidden="true"><Sparkles size={9} /></span>
              {/if}
            {/each}
          </span>
        {/if}
      </button>
    {/each}
  </div>

  {#if activeSlot !== null && combatStore.resolvedSquad[activeSlot]}
    {const idx = $derived(activeSlot)}
    <CombatSquadCard
      slotIndex={idx}
      slot0CdReduceSec={idx === 0 ? combatStore.slot0CdReduceSec : 0}
      isFineTuning={fineTuneSlot === idx}
      onMoveSlot={(delta) => {
        const target = idx + delta;
        if (target >= 0 && target < 4) {
          combatStore.swapSlots(idx, target);
          activeSlot = target;
        }
      }}
      onInspectTheorycraft={() => onInspectTheorycraft(idx)}
      onCollapseMobile={() => (activeSlot = null)}
    />
  {/if}
</div>

<style>
  .sms-root { display: flex; flex-direction: column; gap: 0.5rem; }
  .sms-tiles { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 0.375rem; }
  .sms-tile {
    position: relative; display: flex; min-width: 0; flex-direction: column; align-items: center;
    border-radius: var(--radius-md); border: 1px solid var(--border); background: var(--surface);
    padding: 0.375rem; text-align: center; color: var(--ink);
    user-select: none; -webkit-user-select: none; -webkit-touch-callout: none;
  }
  .sms-tile.is-main { border-color: var(--accent); }
  .sms-tile.is-selected {
    border-color: var(--ink);
    background: color-mix(in srgb, var(--accent-bg) 55%, transparent);
    box-shadow: 0 0 0 1px color-mix(in srgb, var(--ink) 20%, transparent);
  }
  .sms-top {
    margin-bottom: 0.25rem; display: flex; width: 100%; align-items: center;
    justify-content: space-between; gap: 0.125rem; font-size: 9.5px; line-height: 1;
  }
  .sms-top-l { display: inline-flex; align-items: center; gap: 1px; }
  :global(.sms-grip) { color: var(--ink-muted); opacity: 0.7; flex-shrink: 0; }
  .sms-num { padding: 1px 4px; font-size: 9.5px; font-weight: 700; line-height: 1.1; }
  .sms-dots { display: inline-flex; align-items: center; gap: 2px; }
  .sms-cdot { width: 6px; height: 6px; border-radius: 999px; background: var(--ok); }
  .sms-cdot.st-deficit { background: var(--danger); }
  .sms-cdot.st-tight { background: var(--warn); }
  .sms-ava {
    position: relative; height: 2.75rem; width: 2.75rem; flex-shrink: 0; overflow: hidden;
    border-radius: var(--radius-sm); border: 1px solid var(--border); background: var(--surface-subtle);
  }
  :global(.sms-ava-img) { height: 100%; width: 100%; object-fit: cover; object-position: top; display: block; }
  .sms-el { position: absolute; top: 2px; right: 2px; height: 6px; width: 6px; border-radius: 999px; box-shadow: 0 0 0 1px var(--surface); }
  .sms-main {
    position: absolute; top: 0; left: 0; border-bottom-right-radius: var(--radius-xs);
    background: var(--accent-bright); padding: 0 4px; font-size: 8.5px; line-height: 12px; font-weight: 800; color: var(--accent-ink);
  }
  .sms-badge {
    position: absolute; bottom: 2px; display: inline-flex; height: 1rem; width: 1rem;
    align-items: center; justify-content: center; overflow: hidden;
    border-top: 1px solid var(--border); background: color-mix(in srgb, var(--surface) 95%, transparent);
  }
  .sms-badge.is-left { left: 0; border-right: 1px solid var(--border); border-top-right-radius: var(--radius-xs); }
  .sms-badge.is-right { right: 0; border-left: 1px solid var(--border); border-top-left-radius: var(--radius-xs); }
  :global(.sms-badge-img) { height: 100%; width: 100%; object-fit: contain; padding: 0.5px; display: block; }
  .sms-rarity { position: absolute; inset: auto 0 0 0; height: 2px; }
  .sms-name {
    margin-top: 0.25rem; display: flex; width: 100%; align-items: center; justify-content: center;
    gap: 2px; font-size: 11px; line-height: 1.25; font-weight: 700; color: var(--ink);
  }
  .sms-name span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sms-sub {
    margin-top: 2px; display: flex; width: 100%; align-items: center; justify-content: center;
    gap: 0.25rem; font-size: 9.5px; line-height: 1; color: var(--ink-muted);
  }
  .sms-consumables {
    margin-top: 3px; display: flex; justify-content: center; gap: 3px;
  }
  .sms-consumables :global(.sms-consumable-img) {
    display: block; width: 14px; height: 14px; border-width: 1px; border-radius: var(--radius-xs);
    object-fit: contain;
  }
  .sms-consumables :global(.sms-consumable-img:not(.ef-state--auto)) {
    border-style: solid; border-color: var(--accent); background: var(--surface);
  }
  .sms-consumable-auto {
    display: inline-grid; width: 14px; height: 14px; place-items: center; border-radius: var(--radius-xs);
    border-width: 1px; color: var(--auto);
  }
  .sms-role { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sms-deficit { font-weight: 700; color: var(--danger); }
  :global(.sms-ico-warn) { color: var(--warn); }
  :global(.sms-chev) { flex-shrink: 0; color: var(--ink-muted); transition: transform var(--motion-fast) ease; }
  :global(.sms-chev-up) { flex-shrink: 0; color: var(--ink); transform: rotate(180deg); transition: transform var(--motion-fast) ease; }
</style>
