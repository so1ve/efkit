<script lang="ts">
  import { ChevronDown, Lock, SlidersHorizontal, Sparkles } from "@lucide/svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import ResponsivePopover from "#lib/components/ui/ResponsivePopover.svelte";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import { CONSUMABLE_EDITOR_LABELS, CONSUMABLE_LABELS as labels } from "#lib/i18n/combat-consumables";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { getItemPicture } from "#lib/utils/assets/items";
  import { useCombatUi } from "../context";

  let {
    layout = "inline",
  }: {
    layout?: "inline" | "stacked";
  } = $props();

  const ui = useCombatUi();
  let open = $state(false);

  const tacticalEligible = $derived(
    combatStore.state.squad.map((slot, idx) => {
      const charge = combatStore.activeSolution?.chargeBySlot.find(
        (c) => c.slot === idx && c.operatorId === slot.operatorId,
      );
      return charge ? charge.acceptsSpConvert : true;
    }),
  );

  const eligibleTotal = $derived(
    tacticalEligible.reduce((sum, ok) => sum + (ok ? 2 : 1), 0),
  );
  const autoCount = $derived(combatStore.autoConsumableSlotCount);
  const hasAuto = $derived(autoCount > 0);
  const isSolved = $derived(Boolean(combatStore.activeSolution) && !combatStore.isSolving && !combatStore.isReplaying);

  const allTacticalAuto = $derived(
    combatStore.state.squad.every((slot, idx) => !tacticalEligible[idx] || slot.tacticalItemAuto || slot.tacticalItemId !== null) &&
      combatStore.state.squad.some((slot, idx) => tacticalEligible[idx] && slot.tacticalItemAuto),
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

  const countBadge = $derived(
    hasAuto && autoCount < eligibleTotal ? `${autoCount}/${eligibleTotal}` : "",
  );

  function handleMainToggle() {
    if (hasAuto) {
      combatStore.clearAutoConsumables();
      return;
    }
    const hasEmptyEligible = combatStore.state.squad.some(
      (slot, idx) =>
        (tacticalEligible[idx] && slot.tacticalItemId === null) ||
        slot.prebattlePotionId === null,
    );
    if (!hasEmptyEligible) {
      open = true;
      return;
    }
    combatStore.setSquadAutoConsumablesScope("all", tacticalEligible);
  }

  function toggleSlot(slotIndex: number, kind: "tactical" | "potion") {
    const slot = combatStore.state.squad[slotIndex];
    if (kind === "tactical") {
      combatStore.setSlotTacticalItem(slotIndex, null, !slot.tacticalItemAuto);
    } else {
      combatStore.setSlotPrebattlePotion(slotIndex, null, !slot.prebattlePotionAuto);
    }
  }

  function openFineTune(slotIndex: number) {
    open = false;
    ui.openFineTune(slotIndex);
  }
</script>

<div class={["acp-split", layout === "stacked" && "is-stacked", hasAuto && "is-active"]}>
  <button
    type="button"
    class="acp-main"
    aria-pressed={hasAuto}
    title={labels.autoHelp}
    onclick={handleMainToggle}
  >
    <Sparkles size={11} />
    <span>{labels.auto}</span>
    {#if countBadge}
      <span class="acp-count tabular-nums">{countBadge}</span>
    {/if}
  </button>

  <ResponsivePopover
    bind:open
    title={labels.autoScopeTitle}
    align="end"
    showDesktopHeader
    panelStyle="width: 24.5rem;"
  >
    {#snippet trigger({ props })}
      <button
        {...props}
        type="button"
        class="acp-drop"
        aria-label={labels.autoScopeTrigger}
        title={labels.autoScopeTrigger}
      >
        <ChevronDown size={12} />
      </button>
    {/snippet}

    <div class="acp-panel">
      <div class="acp-quick" role="group" aria-label="快捷自动配药范围">
        <button
          type="button"
          class={["acp-qbtn", isAllMode && "is-active"]}
          onclick={() => combatStore.setSquadAutoConsumablesScope("all", tacticalEligible)}
        >{labels.autoAll}</button>
        <button
          type="button"
          class={["acp-qbtn", isTacticalOnlyMode && "is-active"]}
          onclick={() => combatStore.setSquadAutoConsumablesScope("tactical", tacticalEligible)}
        >{labels.autoTacticalOnly}</button>
        <button
          type="button"
          class={["acp-qbtn", isPotionOnlyMode && "is-active"]}
          onclick={() => combatStore.setSquadAutoConsumablesScope("potion", tacticalEligible)}
        >{labels.autoPotionOnly}</button>
        <button
          type="button"
          class="acp-qbtn"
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
                slot.tacticalItemAuto && "is-auto",
                !slot.tacticalItemAuto && equipped.tacticalItem && "is-locked",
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
                slot.prebattlePotionAuto && "is-auto",
                !slot.prebattlePotionAuto && equipped.prebattlePotion && "is-locked",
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
              class="acp-tune"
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
  </ResponsivePopover>
</div>

<style>
  .acp-split {
    display: inline-flex; height: 1.75rem; align-items: stretch;
    border-radius: 4px; border: 1px solid var(--border); background: var(--surface-subtle);
    color: var(--ink-secondary);
  }
  .acp-split.is-active {
    border-color: var(--auto-border); background: var(--auto-bg); color: var(--auto);
  }
  .acp-split.is-stacked { width: 100%; height: 2.25rem; }
  .acp-main {
    display: inline-flex; flex: 1; align-items: center; justify-content: center; gap: 0.25rem;
    border: 0; background: transparent; padding: 0 0.45rem;
    color: inherit; font-size: 0.6875rem; font-weight: 600; white-space: nowrap;
  }
  .acp-drop {
    display: grid; width: 1.55rem; flex-shrink: 0; place-items: center; padding: 0;
    border: 0; border-left: 1px solid color-mix(in srgb, currentColor 22%, transparent);
    background: transparent; color: inherit;
  }
  .acp-split.is-stacked .acp-drop { width: 2.25rem; }
  .acp-main:hover, .acp-drop:hover, .acp-drop[aria-expanded="true"] {
    background: color-mix(in srgb, currentColor 8%, transparent);
  }
  .acp-main:focus-visible, .acp-drop:focus-visible { outline: 2px solid var(--ink); outline-offset: -2px; }
  .acp-count {
    border-radius: 3px; padding: 0 0.25rem;
    background: color-mix(in srgb, var(--auto) 15%, transparent);
    font-size: 0.625rem; font-weight: 700; line-height: 1.3;
  }

  .acp-panel { display: flex; flex-direction: column; gap: 0.625rem; }
  .acp-quick { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 0.25rem; }
  .acp-qbtn {
    height: 1.75rem; border-radius: 4px; border: 1px solid var(--border);
    background: var(--surface-subtle); padding: 0 0.25rem;
    color: var(--ink-secondary); font-size: 0.6875rem; font-weight: 600; white-space: nowrap;
  }
  .acp-qbtn:hover:not(:disabled) { border-color: var(--border-strong); color: var(--ink); }
  .acp-qbtn.is-active { border-color: var(--auto-border); background: var(--auto-bg); color: var(--auto); }
  .acp-qbtn:disabled { opacity: 0.45; cursor: not-allowed; }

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
    border-radius: 4px; border: 1px solid transparent; background: transparent;
    padding: 0 0.25rem; color: var(--ink); font-size: 0.72rem; font-weight: 600; text-align: left;
  }
  .acp-op:hover { background: var(--surface-subtle); border-color: var(--border); }
  .acp-op.is-all { border-color: var(--auto-border); background: var(--auto-bg); color: var(--auto); }
  .acp-op.is-part { border-color: color-mix(in srgb, var(--auto-border) 60%, transparent); }

  .acp-cell {
    display: flex; height: 2rem; min-width: 0; align-items: center; gap: 0.25rem;
    border-radius: 4px; border: 1px solid var(--border); background: var(--surface-subtle);
    padding: 0 0.375rem; color: var(--ink); font-size: 0.6875rem; font-weight: 600; text-align: left;
  }
  .acp-cell:hover:not(:disabled) { border-color: var(--border-strong); }
  .acp-cell.is-auto {
    border-style: dashed; border-color: var(--auto-border); background: var(--auto-bg); color: var(--auto);
  }
  .acp-cell.is-locked {
    border-color: var(--accent); background: var(--accent-bg); color: var(--ink);
  }
  .acp-cell:disabled { opacity: 0.55; cursor: not-allowed; }
  .acp-cell :global(.acp-ic) { display: block; width: 1rem; height: 1rem; flex-shrink: 0; object-fit: contain; }
  .acp-cell :global(.acp-tag-ic) { margin-left: auto; flex-shrink: 0; }
  .acp-muted { color: var(--ink-muted); font-weight: 500; }

  .acp-tune {
    display: grid; width: 1.75rem; height: 2rem; place-items: center; padding: 0;
    border-radius: 4px; border: 1px solid var(--border); background: var(--surface-subtle);
    color: var(--ink-secondary);
  }
  .acp-tune:hover { border-color: var(--border-strong); color: var(--ink); }
</style>
