<script lang="ts">
  import SelectMenu from "#lib/components/ui/SelectMenu.svelte";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { dragState, efDropZone } from "#lib/utils/dnd.svelte";
  import { useCombatUi } from "../context";
  import {
    applySquadCardDrop,
    canAcceptSquadCardDrop,
    describeSquadCardDropHint,
  } from "./drop-handlers";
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
  let isDropOver = $state(false);

  const resolved = $derived(combatStore.resolvedSquad[slotIndex]);
  const squadIds = $derived(combatStore.resolvedSquad.map((s) => s.userInput.operatorId));
  const squadNames = $derived(combatStore.resolvedSquad.map((s) => s.operatorName));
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
  const dropHint = $derived.by(() => {
    const d = dragState.active;
    if (!d || !canAcceptSquadCardDrop(d, slotIndex, resolved, isMainControl)) return null;
    return describeSquadCardDropHint(d, squadNames);
  });
</script>

<div
  data-testid="combat-squad-card-{slotIndex}"
  class={[
    "csc-card",
    isDropOver && "is-over",
    isFineTuning && "is-tuning",
    isMainControl && !isFineTuning && "is-main",
  ]}
  {@attach efDropZone({
    accept: (p) => canAcceptSquadCardDrop(p, slotIndex, resolved, isMainControl),
    onStateChange: ({ isOver }) => (isDropOver = isOver),
    onDrop: (p) => applySquadCardDrop(p, slotIndex, resolved),
  })}
>
  {#if isDropOver && dropHint}<span class="csc-drop-hint">{dropHint}</span>{/if}

  <SquadCardHeader
    {slotIndex}
    operatorId={resolved.userInput.operatorId}
    operatorName={resolved.operatorName}
    {roleReport}
    {slot0CdReduceSec}
    {isMainControl}
    {isMainPinned}
    onMoveSlot={(delta) =>
      onMoveSlot ? onMoveSlot(delta) : combatStore.swapSlots(slotIndex, slotIndex + delta)}
    onTogglePinMainControl={() =>
      combatStore.setPinnedMainControl(isMainPinned ? null : resolved.userInput.operatorId)}
    {onCollapseMobile}
  />

  <div class="csc-row2">
    <OperatorPickerPopover
      operatorId={resolved.userInput.operatorId}
      squadOperatorIds={squadIds}
      onSelect={(opId) => combatStore.replaceSlotOperator(slotIndex, opId)}
    />
    <SelectMenu
      value={resolved.potential}
      options={POTENTIAL_OPTIONS}
      ariaLabel="{resolved.operatorName} 潜能"
      size="md"
      surface="subtle"
      compact
      align="end"
      class="csc-pot-sel"
      onchange={(potential) =>
        combatStore.updateSlot(slotIndex, { potential: potential as 0 | 1 | 2 | 3 | 4 | 5 }, true)}
    />
    <RoleIntentPopover
      operatorName={resolved.operatorName}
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
  .csc-card.is-over { border-color: var(--accent); box-shadow: 0 0 0 2px var(--accent-bright); }
  .csc-drop-hint {
    pointer-events: none; position: absolute; top: -0.65rem; right: 0.5rem; z-index: 20;
    border-radius: 4px; background: var(--accent-bright); padding: 2px 6px;
    font-size: 0.625rem; font-weight: 700; color: var(--accent-ink); box-shadow: var(--shadow-xs);
  }
  .csc-row2 { display: flex; align-items: center; gap: 0.3rem; }
  :global(.csc-pot-sel) { height: 2rem; flex-shrink: 0; }
</style>
