<script lang="ts">
  import { Lock, Sparkles } from "@lucide/svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import SelectMenu from "#lib/components/ui/SelectMenu.svelte";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import { CONSUMABLE_EDITOR_LABELS, CONSUMABLE_LABELS } from "#lib/i18n/combat-consumables";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { getItemPicture } from "#lib/utils/assets/items";
  import { useCombatUi } from "../context";
  import OperatorPickerPopover from "./OperatorPickerPopover.svelte";
  import RoleIntentPopover from "./RoleIntentPopover.svelte";
  import SquadCardFooterStats from "./SquadCardFooterStats.svelte";
  import SquadCardGearRow from "./SquadCardGearRow.svelte";
  import SquadCardHeader from "./SquadCardHeader.svelte";

  const POTENTIAL_OPTIONS = [
    { value: 0, label: "0潜 (P0)", triggerLabel: "0潜" },
    { value: 1, label: "1潜 (P1)", triggerLabel: "1潜" },
    { value: 2, label: "2潜 (P2)", triggerLabel: "2潜" },
    { value: 3, label: "3潜 (P3)", triggerLabel: "3潜" },
    { value: 4, label: "4潜 (P4)", triggerLabel: "4潜" },
    { value: 5, label: "5潜 满潜 (P5)", triggerLabel: "5潜" },
  ] as const;

  let {
    slotIndex,
    slot0CdReduceSec = 0,
    isFineTuning = false,
    onMoveSlot,
    onInspectTheorycraft,
    onCollapseMobile,
  }: {
    slotIndex: number;
    slot0CdReduceSec?: number;
    isFineTuning?: boolean;
    onMoveSlot?: (delta: -1 | 1) => void;
    onInspectTheorycraft: () => void;
    onCollapseMobile?: () => void;
  } = $props();

  const ui = useCombatUi();

  const resolved = $derived(combatStore.resolvedSquad[slotIndex]);
  const equipped = $derived(combatStore.activeConsumablesBySlot[slotIndex]);
  const operatorLabel = $derived(OPERATOR_META[resolved.operatorId].name);
  const squadIds = $derived(combatStore.resolvedSquad.map((s) => s.operatorId));
  const panel = $derived(
    combatStore.activePanels.find((p) => p?.operatorId === resolved.operatorId) ??
      combatStore.panelsResponse?.panels.find((p) => p?.operatorId === resolved.operatorId) ??
      null,
  );
  const roleReport = $derived(
    combatStore.resolvedRoles.find(
      (r) => r.slot === slotIndex && r.operatorId === resolved.operatorId,
    ) ?? combatStore.resolvedRoles.find((r) => r.slot === slotIndex),
  );
  const chargeReport = $derived(
    combatStore.activeSolution?.chargeBySlot.find(
      (c) => c.slot === slotIndex && c.operatorId === resolved.operatorId,
    ),
  );
  const isMainControl = $derived(combatStore.mainControlOperatorId === resolved.operatorId);
  const isMainPinned = $derived(combatStore.state.pinnedMainControl === resolved.operatorId);
  const isPending = $derived(
    combatStore.isSolving && !combatStore.isCustom && !combatStore.activeSolution,
  );
</script>

<div
  data-testid="combat-squad-card-{slotIndex}"
  class={[
    "csc-card",
    isFineTuning && "is-tuning",
    isMainControl && !isFineTuning && "is-main",
  ]}
>

  <SquadCardHeader
    {slotIndex}
    operatorId={resolved.operatorId}
    {roleReport}
    {slot0CdReduceSec}
    {isMainControl}
    {isMainPinned}
    onMoveSlot={(delta) =>
      onMoveSlot ? onMoveSlot(delta) : combatStore.swapSlots(slotIndex, slotIndex + delta)}
    onTogglePinMainControl={() =>
      combatStore.setPinnedMainControl(isMainPinned ? null : resolved.operatorId)}
    {onCollapseMobile}
  />

  <div class="csc-row2">
    <OperatorPickerPopover
      operatorId={resolved.operatorId}
      squadOperatorIds={squadIds}
      onSelect={(opId) => combatStore.replaceSlotOperator(slotIndex, opId)}
    />
    <SelectMenu
      value={resolved.potential}
      options={POTENTIAL_OPTIONS}
      ariaLabel="{operatorLabel} 潜能"
      size="md"
      surface="subtle"
      compact
      align="end"
      class="csc-pot-sel"
      onchange={(potential) =>
        combatStore.updateSlot(slotIndex, { potential: potential as 0 | 1 | 2 | 3 | 4 | 5 }, true)}
    />
    <RoleIntentPopover
      operatorId={resolved.operatorId}
      roleIntent={resolved.roleIntent}
      {roleReport}
      onchange={(next) => combatStore.setSlotRoleIntent(slotIndex, next)}
    />
  </div>

  <SquadCardGearRow
    {slotIndex}
    {resolved}
    gearScope={combatStore.state.gearScope}
    {panel}
    {isFineTuning}
    isWeaponPending={isPending &&
      combatStore.state.gearScope === "weapons_and_equips" &&
      resolved.weaponSource === "auto"}
    isEquipPending={isPending &&
      combatStore.state.gearScope !== "locked_only" &&
      resolved.equipSources.some((s) => s === "auto")}
    onOpenFineTune={() => ui.openFineTune(slotIndex)}
  />

  {#if equipped.tacticalItem || equipped.prebattlePotion || equipped.tacticalItemAuto || equipped.prebattlePotionAuto}
    <div class="csc-consumables">
      {#each [
        { kind: "tactical" as const, item: equipped.tacticalItem, isAuto: equipped.tacticalItemAuto },
        { kind: "potion" as const, item: equipped.prebattlePotion, isAuto: equipped.prebattlePotionAuto },
      ] as entry (entry.kind)}
        {#if entry.item || entry.isAuto}
          <button
            type="button"
            class={["csc-consumable", entry.isAuto && "is-auto"]}
            title={entry.item
              ? `${entry.item.name} / ${entry.isAuto ? CONSUMABLE_LABELS.autoRecommended : CONSUMABLE_LABELS.locked}`
              : `${CONSUMABLE_EDITOR_LABELS[entry.kind].label} / ${CONSUMABLE_EDITOR_LABELS[entry.kind].autoEmpty}`}
            onclick={() => ui.openFineTune(slotIndex)}
          >
            {#if entry.item}
              <EnhancedImg picture={getItemPicture(entry.item.icon)} class="csc-consumable-img" />
              <span>{entry.item.name}</span>
            {:else}
              <span>{CONSUMABLE_EDITOR_LABELS[entry.kind].shortLabel} {combatStore.activeSolution && !combatStore.isSolving ? CONSUMABLE_LABELS.autoNoneShort : CONSUMABLE_LABELS.autoPending}</span>
            {/if}
            {#if entry.isAuto}<Sparkles size={9} />{:else}<Lock size={9} />{/if}
          </button>
        {/if}
      {/each}
    </div>
  {/if}

  <SquadCardFooterStats
    {slotIndex}
    operatorId={resolved.userInput.operatorId}
    {panel}
    {chargeReport}
    isPanelPending={!panel}
    isChargePending={(combatStore.isSolving || combatStore.isReplaying) && !chargeReport}
    onOpenInspector={() => ui.openInspector(slotIndex)}
    {onInspectTheorycraft}
  />
</div>

<style>
  .csc-card {
    position: relative; display: flex; flex-direction: column; gap: 0.375rem;
    border-radius: 6px; border: 1px solid var(--border); background: var(--surface);
    padding: 0.5rem 0.625rem; transition: border-color 0.14s ease, box-shadow 0.14s ease;
  }
  .csc-card.is-main { border-top: 2px solid var(--accent); }
  .csc-card.is-tuning { border-color: var(--ink); }
  .csc-row2 { display: flex; align-items: center; gap: 0.3rem; }
  .csc-consumables { display: flex; flex-wrap: wrap; gap: 0.25rem; }
  .csc-consumable {
    display: inline-flex; align-items: center; gap: 0.2rem; min-height: 1.375rem;
    border: 1px solid var(--accent); border-radius: 4px; background: var(--accent-bg);
    padding: 0 0.25rem; color: var(--ink); font-size: 0.625rem; font-weight: 600; text-align: left;
  }
  .csc-consumable.is-auto { border: 1px dashed var(--auto-border); background: var(--auto-bg); color: var(--auto); }
  .csc-consumable:hover { background: var(--surface-subtle); }
  .csc-consumable :global(.csc-consumable-img) { display: block; width: 14px; height: 14px; object-fit: contain; }
  :global(.csc-pot-sel) { height: 2rem; flex-shrink: 0; }
</style>
