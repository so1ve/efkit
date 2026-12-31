<script lang="ts">
  import { Lock, Sparkles } from "@lucide/svelte";
  import PotentialSelect from "#lib/components/game/PotentialSelect.svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import { CONSUMABLE_EDITOR_LABELS, CONSUMABLE_LABELS } from "#lib/i18n/combat-consumables";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import { getItemPicture } from "#lib/utils/assets/items";
  import { efDropZone, isDragPayloadChannel } from "#lib/utils/dnd.svelte";
  import { useCombatUi, type CombatSquadSlotDragPayload } from "../context";
  import OperatorPickerPopover from "./OperatorPickerPopover.svelte";
  import RoleIntentPopover from "./RoleIntentPopover.svelte";
  import SquadCardFooterStats from "./SquadCardFooterStats.svelte";
  import SquadCardGearRow from "./SquadCardGearRow.svelte";
  import SquadCardHeader from "./SquadCardHeader.svelte";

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

  const snap = $derived(combatStore.slotSnapshots[slotIndex]);
  const resolved = $derived(snap.resolved);
  const equipped = $derived(snap.consumables);
  const operatorLabel = $derived(OPERATOR_META[resolved.operatorId].name);
  const squadIds = $derived(combatStore.resolvedSquad.map((s) => s.operatorId));
  const panel = $derived(snap.panel);
  const roleReport = $derived(snap.roleReport);
  const chargeReport = $derived(snap.chargeReport);
  const isMainControl = $derived(snap.isMainControl);
  const isMainPinned = $derived(snap.isMainPinned);
  const showUnownedBadge = $derived(
    combatStore.state.progressionSource === "roster" &&
      !rosterStore.roster[resolved.operatorId]?.owned,
  );
  const isPending = $derived(
    combatStore.isSolving && !combatStore.isCustom && !combatStore.activeSolution,
  );
  const canDragSlot = $derived(!onCollapseMobile);
  let isDropOver = $state(false);
</script>

<div
  data-testid="combat-squad-card-{slotIndex}"
  class={[
    "ef-panel csc-card",
    isFineTuning && "is-tuning",
    isMainControl && !isFineTuning && "is-main",
    isDropOver && "ef-drop-active",
  ]}
  {@attach efDropZone<CombatSquadSlotDragPayload>({
    disabled: !canDragSlot,
    accept: (p): p is CombatSquadSlotDragPayload =>
      isDragPayloadChannel<CombatSquadSlotDragPayload>(p, "combat-squad-slot") &&
      p.fromIndex !== slotIndex,
    onStateChange: ({ isOver }) => {
      isDropOver = isOver;
    },
    onDrop: (p) => {
      isDropOver = false;
      combatStore.swapSlots(p.fromIndex, slotIndex);
    },
  })}
>

  <SquadCardHeader
    {slotIndex}
    operatorId={resolved.operatorId}
    {roleReport}
    {slot0CdReduceSec}
    {isMainControl}
    {isMainPinned}
    {showUnownedBadge}
    {canDragSlot}
    onMoveSlot={(delta) =>
      onMoveSlot ? onMoveSlot(delta) : combatStore.swapSlots(slotIndex, slotIndex + delta)}
    onTogglePinMainControl={() =>
      combatStore.setPinnedMainControl(isMainPinned ? null : resolved.operatorId)}
    onFindSubstitute={() => ui.openSubstituteFinder(slotIndex)}
    {onCollapseMobile}
  />

  <div class="csc-row2">
    <OperatorPickerPopover
      operatorId={resolved.operatorId}
      squadOperatorIds={squadIds}
      onSelect={(opId) => combatStore.replaceSlotOperator(slotIndex, opId)}
    />
    <PotentialSelect
      value={resolved.potential}
      ariaLabel="{operatorLabel} 潜能"
      size="md"
      surface="subtle"
      compact
      align="end"
      class="csc-pot-sel"
      onchange={(potential) => combatStore.updateSlot(slotIndex, { potential }, true)}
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
            class={["csc-consumable", entry.isAuto ? "ef-state--auto is-auto" : "ef-state--locked"]}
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
    position: relative; display: flex; flex-direction: column; gap: 0.45rem;
    padding: 0.6rem 0.675rem;
    transition: border-color var(--motion-fast) ease, box-shadow var(--motion-fast) ease;
  }
  .csc-card.is-main {
    border-color: color-mix(in srgb, var(--accent) 42%, var(--border));
    border-top: 2px solid var(--accent);
    background: linear-gradient(
      180deg,
      color-mix(in srgb, var(--accent-bg) 22%, var(--surface)) 0%,
      var(--surface) 3.25rem
    );
  }
  .csc-card.is-tuning {
    border-color: var(--ink);
    box-shadow: 0 0 0 1px color-mix(in srgb, var(--ink) 18%, transparent);
  }
  .csc-row2 { display: flex; align-items: center; gap: 0.3rem; }
  .csc-consumables { display: flex; flex-wrap: wrap; gap: 0.25rem; }
  .csc-consumable {
    display: inline-flex; align-items: center; gap: 0.2rem; min-height: 1.375rem;
    border-width: 1px; border-radius: var(--radius-sm);
    padding: 0 0.25rem; color: var(--ink); font-size: 0.625rem; font-weight: 600; text-align: left;
  }
  .csc-consumable.is-auto { color: var(--auto); }
  .csc-consumable:hover { background: var(--surface-subtle); }
  .csc-consumable :global(.csc-consumable-img) { display: block; width: 14px; height: 14px; object-fit: contain; }
  :global(.csc-pot-sel) { height: 2.125rem; flex-shrink: 0; }
</style>
