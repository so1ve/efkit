<script lang="ts">
  import { ChevronDown, Lock, Sparkles } from "@lucide/svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import {
    ELEMENT_COLORS,
    getCombatCatalog,
    getCombatOperator,
    RESOLVED_ROLE_LABELS,
    resolveEquipIcon,
    resolveSuitIcon,
  } from "#lib/domains/combat/catalog";
  import { countSlotOverrides } from "#lib/domains/combat/loadout";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import { ROLE_BADGE_LABELS } from "#lib/i18n/combat-core";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { getEquipPicture } from "#lib/utils/assets/equips";
  import { getItemPicture } from "#lib/utils/assets/items";
  import { getOperatorPicture } from "#lib/utils/assets/operators";
  import { getWeaponPicture } from "#lib/utils/assets/weapons";
  import { rarityColorVar } from "#lib/utils/format";
  import CombatSquadCard from "./CombatSquadCard.svelte";

  let {
    fineTuneSlot = null,
    onInspectTheorycraft,
  }: {
    fineTuneSlot?: number | null;
    onInspectTheorycraft: (slotIndex: number) => void;
  } = $props();

  let activeSlot = $state<number | null>(null);

  const slot0CdReduceSec = $derived(
    Math.max(0, ...combatStore.activePanels.map((p) => p?.slot0CdReduceSec ?? 0)),
  );
</script>

<div class="sms-root">
  <div class="sms-tiles">
    {#each combatStore.resolvedSquad as slot, idx (`m-tile-${idx}`)}
      {const isSelected = $derived(activeSlot === idx)}
      {const isMain = $derived(combatStore.mainControlOperatorId === slot.operatorId)}
      {const op = $derived(getCombatOperator(slot.operatorId))}
      {const wpn = $derived(getCombatCatalog().weapons[slot.weaponId])}
      {const panel = $derived(
        combatStore.activePanels.find((p) => p?.operatorId === slot.operatorId) ??
          combatStore.panelsResponse?.panels.find((p) => p?.operatorId === slot.operatorId) ??
          null,
      )}
      {const roleRep = $derived(
        combatStore.resolvedRoles.find((r) => r.slot === idx && r.operatorId === slot.operatorId) ??
          combatStore.resolvedRoles.find((r) => r.slot === idx),
      )}
      {const chargeRep = $derived(
        combatStore.activeSolution?.chargeBySlot.find(
          (c) => c.slot === idx && c.operatorId === slot.operatorId,
        ),
      )}
      {const suitPic = $derived(
        getEquipPicture(
          panel?.activeSuitId
            ? resolveSuitIcon(panel.activeSuitId)
            : resolveEquipIcon(slot.equipIds[0], 0),
        ),
      )}
      {const hasManualLock = $derived(countSlotOverrides(slot.userInput) > 0)}
      {const equipped = $derived(combatStore.activeConsumablesBySlot[idx])}
      {const roleText = $derived(
        (panel?.stanceBadge ? ROLE_BADGE_LABELS[panel.stanceBadge] : null) ||
          (roleRep?.badge ? ROLE_BADGE_LABELS[roleRep.badge] : null) ||
          RESOLVED_ROLE_LABELS[roleRep?.resolved ?? "sub_core"],
      )}
      <button
        type="button"
        aria-expanded={isSelected}
        class={["sms-tile", isSelected && "is-selected", !isSelected && isMain && "is-main"]}
        onclick={() => (activeSlot = isSelected ? null : idx)}
      >
        <div class="sms-top">
          <span class={["sms-num font-display-num", idx === 0 && "is-first"]}>0{idx + 1}</span>
          <span class="sms-dots">
            {#if hasManualLock}<Lock size={10} class="sms-ico-warn" />{/if}
            {#if chargeRep && chargeRep.status !== "no_target"}
              <span aria-hidden="true" class={["sms-cdot", `st-${chargeRep.status}`]}></span>
            {/if}
          </span>
        </div>

        <div class="sms-ava">
          <EnhancedImg
            picture={getOperatorPicture(OPERATOR_META[slot.operatorId].portrait)}
            alt={OPERATOR_META[slot.operatorId].name}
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
                <EnhancedImg picture={getItemPicture(entry.item.icon)} alt={entry.item.name} class={entry.isAuto ? "sms-consumable-img is-auto" : "sms-consumable-img"} />
              {:else if entry.isAuto}
                <span class="sms-consumable-auto" aria-hidden="true"><Sparkles size={9} /></span>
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
      slot0CdReduceSec={idx === 0 ? slot0CdReduceSec : 0}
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
    border-radius: 6px; border: 1px solid var(--border); background: var(--surface);
    padding: 0.375rem; text-align: center; color: var(--ink);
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
  .sms-num { border-radius: 3px; background: var(--surface-subtle); padding: 2px 4px; font-weight: 700; color: var(--ink-secondary); }
  .sms-num.is-first { background: var(--ink); color: var(--surface); }
  .sms-dots { display: inline-flex; align-items: center; gap: 2px; }
  .sms-cdot { width: 6px; height: 6px; border-radius: 999px; background: var(--ok); }
  .sms-cdot.st-deficit { background: var(--danger); }
  .sms-cdot.st-tight { background: var(--warn); }
  .sms-ava {
    position: relative; height: 2.75rem; width: 2.75rem; flex-shrink: 0; overflow: hidden;
    border-radius: 4px; border: 1px solid var(--border); background: var(--surface-subtle);
  }
  :global(.sms-ava-img) { height: 100%; width: 100%; object-fit: cover; object-position: top; display: block; }
  .sms-el { position: absolute; top: 2px; right: 2px; height: 6px; width: 6px; border-radius: 999px; box-shadow: 0 0 0 1px var(--surface); }
  .sms-main {
    position: absolute; top: 0; left: 0; border-bottom-right-radius: 3px;
    background: var(--accent-bright); padding: 0 4px; font-size: 8.5px; line-height: 12px; font-weight: 800; color: var(--accent-ink);
  }
  .sms-badge {
    position: absolute; bottom: 2px; display: inline-flex; height: 1rem; width: 1rem;
    align-items: center; justify-content: center; overflow: hidden;
    border-top: 1px solid var(--border); background: color-mix(in srgb, var(--surface) 95%, transparent);
  }
  .sms-badge.is-left { left: 0; border-right: 1px solid var(--border); border-top-right-radius: 3px; }
  .sms-badge.is-right { right: 0; border-left: 1px solid var(--border); border-top-left-radius: 3px; }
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
    display: block; width: 14px; height: 14px; border-radius: 3px;
    border: 1px solid var(--accent); background: var(--surface); object-fit: contain;
  }
  .sms-consumables :global(.sms-consumable-img.is-auto) { border: 1px dashed var(--auto-border); background: var(--auto-bg); }
  .sms-consumable-auto {
    display: inline-grid; width: 14px; height: 14px; place-items: center; border-radius: 3px;
    border: 1px dashed var(--auto-border); background: var(--auto-bg); color: var(--auto);
  }
  .sms-role { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sms-deficit { font-weight: 700; color: var(--danger); }
  :global(.sms-ico-warn) { color: var(--warn); }
  :global(.sms-chev) { flex-shrink: 0; color: var(--ink-muted); transition: transform 0.15s ease; }
  :global(.sms-chev-up) { flex-shrink: 0; color: var(--ink); transform: rotate(180deg); transition: transform 0.15s ease; }
</style>
