<script lang="ts">
  import { Lock, SlidersHorizontal, Sparkles } from "@lucide/svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import { CONSUMABLE_EDITOR_LABELS, CONSUMABLE_LABELS as labels } from "#lib/i18n/combat-consumables";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { getItemPicture } from "#lib/utils/assets/items";
  import { useCombatUi } from "../context";

  let {
    onOpenFineTuneSlot,
  }: {
    onOpenFineTuneSlot?: () => void;
  } = $props();

  const ui = useCombatUi();

  const tacticalEligible = $derived(
    combatStore.state.squad.map((slot, idx) => {
      const charge = combatStore.activeSolution?.chargeBySlot.find(
        (c) => c.slot === idx && c.operatorId === slot.operatorId,
      );
      return charge ? charge.acceptsSpConvert : true;
    }),
  );

  const hasAuto = $derived(combatStore.autoConsumableSlotCount > 0);
  const isSolved = $derived(
    Boolean(combatStore.activeSolution) && !combatStore.isSolving && !combatStore.isReplaying,
  );

  const allTacticalAuto = $derived(
    combatStore.state.squad.every(
      (slot, idx) => !tacticalEligible[idx] || slot.tacticalItemAuto || slot.tacticalItemId !== null,
    ) && combatStore.state.squad.some((slot, idx) => tacticalEligible[idx] && slot.tacticalItemAuto),
  );
  const allPotionAuto = $derived(
    combatStore.state.squad.every((slot) => slot.prebattlePotionAuto || slot.prebattlePotionId !== null) &&
      combatStore.state.squad.some((slot) => slot.prebattlePotionAuto),
  );
  const anyTacticalAuto = $derived(combatStore.state.squad.some((slot) => slot.tacticalItemAuto));
  const anyPotionAuto = $derived(combatStore.state.squad.some((slot) => slot.prebattlePotionAuto));

  const isAllMode = $derived(allTacticalAuto && allPotionAuto);
  const isTacticalOnlyMode = $derived(allTacticalAuto && !anyPotionAuto);
  const isPotionOnlyMode = $derived(allPotionAuto && !anyTacticalAuto);

  function toggleSlot(slotIndex: number, kind: "tactical" | "potion") {
    const slot = combatStore.state.squad[slotIndex];
    if (kind === "tactical") {
      combatStore.setSlotTacticalItem(slotIndex, null, !slot.tacticalItemAuto);
    } else {
      combatStore.setSlotPrebattlePotion(slotIndex, null, !slot.prebattlePotionAuto);
    }
  }

  function openFineTune(slotIndex: number) {
    onOpenFineTuneSlot?.();
    ui.openFineTune(slotIndex);
  }
</script>

<div class="acp-panel">
  <div class="acp-quick" role="group" aria-label="快捷自动配药范围">
    <button
      type="button"
      aria-pressed={isAllMode}
      class={["ef-btn ef-btn--sm acp-qbtn", isAllMode && "ef-btn--auto"]}
      onclick={() => combatStore.setSquadAutoConsumablesScope("all", tacticalEligible)}
    >{labels.autoAll}</button>
    <button
      type="button"
      aria-pressed={isTacticalOnlyMode}
      class={["ef-btn ef-btn--sm acp-qbtn", isTacticalOnlyMode && "ef-btn--auto"]}
      onclick={() => combatStore.setSquadAutoConsumablesScope("tactical", tacticalEligible)}
    >{labels.autoTacticalOnly}</button>
    <button
      type="button"
      aria-pressed={isPotionOnlyMode}
      class={["ef-btn ef-btn--sm acp-qbtn", isPotionOnlyMode && "ef-btn--auto"]}
      onclick={() => combatStore.setSquadAutoConsumablesScope("potion", tacticalEligible)}
    >{labels.autoPotionOnly}</button>
    <button
      type="button"
      class="ef-btn ef-btn--sm acp-qbtn"
      disabled={!hasAuto}
      onclick={() => combatStore.setSquadAutoConsumablesScope("off")}
    >{labels.autoOff}</button>
  </div>

  <div class="acp-table">
    <div class="acp-head">
      <span>干员</span>
      <span>{labels.tactical}</span>
      <span>{labels.potionShort}</span>
      <span aria-hidden="true"></span>
    </div>

    {#each combatStore.state.squad as slot, idx (slot.operatorId + "-" + idx)}
      {const opId = $derived(slot.operatorId)}
      {const name = $derived(OPERATOR_META[opId].name)}
      {const equipped = $derived(combatStore.activeConsumablesBySlot[idx])}
      {const canTactical = $derived(tacticalEligible[idx])}
      {const rowAllAuto = $derived(slot.prebattlePotionAuto && (!canTactical || slot.tacticalItemAuto))}
      {const rowHasAuto = $derived(slot.prebattlePotionAuto || slot.tacticalItemAuto)}

      <div class="acp-row" data-testid="auto-consumable-row-{idx}">
        <button
          type="button"
          class={["acp-op", rowAllAuto && "is-all", rowHasAuto && !rowAllAuto && "is-part"]}
          aria-pressed={rowAllAuto}
          title={`点击切换 ${name} 自动配药`}
          onclick={() => combatStore.setSlotConsumablesAuto(idx, !rowAllAuto, canTactical)}
        >
          <OperatorAvatar name={opId} size="xs" />
          <span class="ef-trunc">{name}</span>
        </button>

        <button
          type="button"
          class={[
            "acp-cell",
            slot.tacticalItemAuto && "ef-state--auto is-auto",
            !slot.tacticalItemAuto && equipped.tacticalItem && "ef-state--locked",
          ]}
          aria-pressed={slot.tacticalItemAuto}
          disabled={!canTactical && !slot.tacticalItemAuto && !equipped.tacticalItem}
          title={!canTactical
            ? labels.ineligible
            : slot.tacticalItemAuto
              ? CONSUMABLE_EDITOR_LABELS.tactical.disableAuto
              : equipped.tacticalItem
                ? CONSUMABLE_EDITOR_LABELS.tactical.switchToAuto
                : CONSUMABLE_EDITOR_LABELS.tactical.enableAuto}
          onclick={() => toggleSlot(idx, "tactical")}
        >
          {#if !canTactical && !slot.tacticalItemAuto && !equipped.tacticalItem}
            <span class="acp-muted">{labels.ineligibleShort}</span>
          {:else if slot.tacticalItemAuto}
            {#if equipped.tacticalItem}
              <EnhancedImg picture={getItemPicture(equipped.tacticalItem.icon)} class="acp-ic" />
              <span class="ef-trunc">{equipped.tacticalItem.name}</span>
            {:else}
              <span class="ef-trunc">{isSolved ? labels.autoNoneShort : labels.autoPending}</span>
            {/if}
            <Sparkles size={10} class="acp-tag-ic" />
          {:else if equipped.tacticalItem}
            <EnhancedImg picture={getItemPicture(equipped.tacticalItem.icon)} class="acp-ic" />
            <span class="ef-trunc">{equipped.tacticalItem.name}</span>
            <Lock size={10} class="acp-tag-ic" />
          {:else}
            <span class="acp-muted">{labels.noTactical}</span>
          {/if}
        </button>

        <button
          type="button"
          class={[
            "acp-cell",
            slot.prebattlePotionAuto && "ef-state--auto is-auto",
            !slot.prebattlePotionAuto && equipped.prebattlePotion && "ef-state--locked",
          ]}
          aria-pressed={slot.prebattlePotionAuto}
          title={slot.prebattlePotionAuto
            ? CONSUMABLE_EDITOR_LABELS.potion.disableAuto
            : equipped.prebattlePotion
              ? CONSUMABLE_EDITOR_LABELS.potion.switchToAuto
              : CONSUMABLE_EDITOR_LABELS.potion.enableAuto}
          onclick={() => toggleSlot(idx, "potion")}
        >
          {#if slot.prebattlePotionAuto}
            {#if equipped.prebattlePotion}
              <EnhancedImg picture={getItemPicture(equipped.prebattlePotion.icon)} class="acp-ic" />
              <span class="ef-trunc">{equipped.prebattlePotion.name}</span>
            {:else}
              <span class="ef-trunc">{isSolved ? labels.autoNoneShort : labels.autoPending}</span>
            {/if}
            <Sparkles size={10} class="acp-tag-ic" />
          {:else if equipped.prebattlePotion}
            <EnhancedImg picture={getItemPicture(equipped.prebattlePotion.icon)} class="acp-ic" />
            <span class="ef-trunc">{equipped.prebattlePotion.name}</span>
            <Lock size={10} class="acp-tag-ic" />
          {:else}
            <span class="acp-muted">{labels.noPotion}</span>
          {/if}
        </button>

        <button
          type="button"
          class="ef-btn ef-btn--icon acp-tune"
          aria-label={`细调 ${name} 消耗品`}
          title={`在细调中手动指定 ${name} 消耗品`}
          onclick={() => openFineTune(idx)}
        >
          <SlidersHorizontal size={12} />
        </button>
      </div>
    {/each}
  </div>
</div>

<style>
  .acp-panel { display: flex; flex-direction: column; gap: 0.625rem; }
  .acp-quick { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 0.25rem; }
  .acp-qbtn { padding: 0 0.25rem; font-size: 0.6875rem; }

  .acp-table { display: flex; flex-direction: column; gap: 0.3rem; }
  .acp-head, .acp-row {
    display: grid;
    grid-template-columns: minmax(4.75rem, 0.9fr) minmax(0, 1.15fr) minmax(0, 1.15fr) 1.75rem;
    align-items: center; gap: 0.3rem;
  }
  .acp-head {
    padding: 0 0.125rem; font-size: 0.656rem; font-weight: 600; color: var(--ink-muted);
  }
  .acp-op {
    display: flex; height: 2rem; min-width: 0; align-items: center; gap: 0.35rem;
    border-radius: var(--radius-sm); border: 1px solid transparent; background: transparent;
    padding: 0 0.25rem; color: var(--ink); font-size: 0.72rem; font-weight: 600; text-align: left;
  }
  .acp-op:hover { background: var(--surface-subtle); border-color: var(--border); }
  .acp-op.is-all { border-color: var(--auto-border); background: var(--auto-bg); color: var(--auto); }
  .acp-op.is-part { border-color: color-mix(in srgb, var(--auto-border) 60%, transparent); }

  .acp-cell {
    display: flex; height: 2rem; min-width: 0; align-items: center; gap: 0.25rem;
    border-width: 1px; border-radius: var(--radius-sm);
    padding: 0 0.375rem; color: var(--ink); font-size: 0.6875rem; font-weight: 600; text-align: left;
  }
  .acp-cell:not(.ef-state--auto):not(.ef-state--locked) {
    border-style: solid; border-color: var(--border); background: var(--surface-subtle);
  }
  .acp-cell:hover:not(:disabled) { border-color: var(--border-strong); }
  .acp-cell.is-auto { color: var(--auto); }
  .acp-cell:disabled { opacity: 0.55; cursor: not-allowed; }
  .acp-cell :global(.acp-ic) { display: block; width: 1rem; height: 1rem; flex-shrink: 0; object-fit: contain; }
  .acp-cell :global(.acp-tag-ic) { margin-left: auto; flex-shrink: 0; }
  .acp-muted { color: var(--ink-muted); font-weight: 500; }

  .acp-tune { width: 1.75rem; border-radius: var(--radius-sm); }
</style>
