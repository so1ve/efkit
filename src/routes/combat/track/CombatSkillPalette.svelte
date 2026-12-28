<script lang="ts">
  import { ArrowLeftRight, Clock, Layers, Package } from "@lucide/svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import type { HoldKind, InstructionActionKind } from "#lib/domains/combat/api.gen";
  import { resolveCueSkillIcon } from "#lib/domains/combat/catalog";
  import { isSpecialAccentForm } from "#lib/domains/combat/forms";
  import {
    buildOperatorPaletteMoves,
    resolveActiveControllerAtCursor,
    type CombatStepDragPayload,
  } from "#lib/domains/combat/timeline-editor";
  import {
    OPERATOR_META,
    type OperatorId,
  } from "#lib/domains/operators/operators.gen";
  import { COMBAT_TRACK_LABELS } from "#lib/i18n/combat-core";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { getSkillPicture } from "#lib/utils/assets/skills";
  import { efDraggable } from "#lib/utils/dnd.svelte";
  import { useCombatUi } from "../context";
  import { resolveOrbGhostColors } from "./orb-ghost";

  const ui = useCombatUi();

  const squad = $derived(combatStore.resolvedSquad);
  const paletteBySlot = $derived(combatStore.paletteBySlot);
  const activeControllerOperatorId = $derived(
    resolveActiveControllerAtCursor({
      squad,
      fallbackMainControlId: combatStore.mainControlOperatorId,
      selectedStepIndex: ui.selectedStepIndex,
      cues: combatStore.activeSolution?.cues,
      mainControlSlot: combatStore.activeSolution?.mainControlSlot,
      draftProgram: combatStore.state.customProgram,
    }),
  );
  const hasDamagePool = $derived(paletteBySlot.some((p) => p.hasDamagePool));
  const isEditLocked = $derived(combatStore.isCustomReplayStale);

  function chipTone(action: InstructionActionKind, formId?: string): string {
    if (action === "ultimate") return "is-ult";
    if (action === "combo") return "is-combo";
    if (action === "switch_controller") return "is-switch";
    if (action === "plunge" || action === "pickup" || isSpecialAccentForm(formId)) {
      return "is-spec";
    }
    if (action === "hold") return "is-wait";
    return "is-bat";
  }

  function insertMove(operatorId: OperatorId, action: InstructionActionKind, formId?: string) {
    const wasEmptyDraft = combatStore.isEmptyDraft;
    const next = combatStore.editCustomProgram({
      type: "insert",
      operatorId,
      action,
      formId,
      afterProgramIndex: ui.selectedStepIndex,
    });
    if (wasEmptyDraft) ui.showPalette = true;
    if (next != null) ui.selectedStepIndex = next;
  }

  function insertHold(holdKind: HoldKind, holdMs?: number) {
    const wasEmptyDraft = combatStore.isEmptyDraft;
    const next = combatStore.editCustomProgram({
      type: "insert",
      operatorId: activeControllerOperatorId,
      action: "hold",
      holdKind,
      holdMs,
      afterProgramIndex: ui.selectedStepIndex,
    });
    if (wasEmptyDraft) ui.showPalette = true;
    if (next != null) ui.selectedStepIndex = next;
  }
</script>

<div class="csp-root">
  {#each squad as slot, slotIdx (`palette-${slotIdx}-${slot.operatorId}`)}
    {const opLabel = $derived(OPERATOR_META[slot.operatorId].name)}
    {const palReport = $derived(paletteBySlot.find((p) => p.slot === slotIdx || p.operatorId === slot.operatorId))}
    {const moves = $derived(buildOperatorPaletteMoves(slot.operatorId === activeControllerOperatorId, palReport))}
    <div class="csp-op-row">
      <span class="csp-op-lbl">
        <OperatorAvatar name={slot.operatorId} size="xs" />
        <span class="ef-trunc">{opLabel}</span>
      </span>
      <div class="csp-chips">
        {#each moves as m (`${slot.operatorId}-${m.action}-${m.formId ?? "base"}`)}
          {const iconPic = $derived(getSkillPicture(resolveCueSkillIcon(slot.operatorId, m.action, m.formId)))}
          <button
            type="button"
            disabled={isEditLocked}
            class={["csp-chip", chipTone(m.action, m.formId)]}
            title="插入 {opLabel} {m.label}（主控普攻与重击会自动补齐）"
            {@attach efDraggable({
              payload: {
                channel: "combat-step",
                mode: "new",
                operatorId: slot.operatorId,
                action: m.action,
                formId: m.formId,
              } satisfies CombatStepDragPayload,
              ghost: { kind: "circle", ...resolveOrbGhostColors(m.action, m.formId) },
              onDragStart: () => {
                if (combatStore.isEmptyDraft) ui.showPalette = true;
              },
            })}
            onclick={() => insertMove(slot.operatorId, m.action, m.formId)}
          >
            {#if m.action === "pickup"}
              <Package size={13} />
            {:else if m.action === "switch_controller"}
              <ArrowLeftRight size={12} />
            {:else}
              <EnhancedImg picture={iconPic} alt="" class="csp-chip-ic" />
            {/if}
            <span>{m.label}</span>
          </button>
        {/each}
      </div>
    </div>
  {/each}

  <div class="csp-holds">
    <button
      type="button"
      disabled={isEditLocked}
      class="csp-hold-btn"
      title="刻意憋技能直到敌方叠满 4 层法术附着或破防"
      onclick={() => insertHold("max_stacks")}
    >
      <Layers size={12} /><span>等满层</span>
    </button>
    {#if hasDamagePool}
      <button
        type="button"
        disabled={isEditLocked}
        class="csp-hold-btn is-pool"
        title="等待当前真伤记录池自然到期结算"
        onclick={() => insertHold("pool_settle")}
      >
        <Clock size={12} /><span>等真伤结算</span>
      </button>
    {/if}
    <button
      type="button"
      disabled={isEditLocked}
      class="csp-hold-btn"
      title={COMBAT_TRACK_LABELS.insertWait}
      onclick={() => insertHold("custom_duration", 1500)}
    >
      <Clock size={12} /><span>{COMBAT_TRACK_LABELS.customWait}</span>
    </button>
  </div>
</div>

<style>
  .csp-root { display: flex; flex-direction: column; gap: 0.375rem; border-radius: 6px; border: 1px solid var(--border); background: var(--surface); padding: 0.625rem 0.75rem; }
  @media (min-width: 640px) {
    .csp-root { flex-direction: row; flex-wrap: wrap; align-items: center; gap: 0.375rem 0.75rem; }
  }
  .csp-op-row { display: flex; align-items: center; gap: 0.375rem; }
  .csp-op-lbl { display: inline-flex; width: 4rem; flex-shrink: 0; align-items: center; gap: 0.25rem; font-size: 0.75rem; font-weight: 700; color: var(--ink); }
  @media (min-width: 640px) { .csp-op-lbl { width: auto; } }
  .csp-chips { display: flex; min-width: 0; flex: 1; align-items: center; gap: 0.25rem; overflow-x: auto; padding: 2px 0; }
  @media (max-width: 639px) { .csp-chips { flex-wrap: wrap; overflow-x: visible; } }
  .csp-chip {
    display: inline-flex;
    height: 1.85rem;
    flex-shrink: 0;
    align-items: center;
    gap: 0.25rem;
    border-radius: 999px;
    border: 1px solid var(--skill-battle-border);
    background: var(--skill-battle-bg);
    color: var(--skill-battle-ink);
    padding: 0 0.55rem;
    font-size: 0.6875rem;
    font-weight: 700;
    white-space: nowrap;
    cursor: grab;
  }
  .csp-chip:hover { filter: brightness(1.1); }
  .csp-chip.is-ult { border-color: var(--skill-ult-border); background: var(--skill-ult-bg); color: var(--skill-ult-ink); }
  .csp-chip.is-combo { border-color: var(--skill-combo-border); background: var(--skill-combo-bg); color: var(--skill-combo-ink); }
  .csp-chip.is-switch { border-color: var(--accent); background: var(--skill-switch-bg); color: var(--accent-bright); }
  .csp-chip.is-spec { border-color: var(--skill-spec-border); background: var(--skill-spec-bg); color: var(--skill-spec-ink); }
  .csp-chip.is-wait { border-style: dashed; border-color: var(--border-strong); background: var(--surface-subtle); color: var(--ink-secondary); }
  .csp-chip :global(.csp-chip-ic) { width: 1rem; height: 1rem; object-fit: contain; pointer-events: none; }
  @media (min-width: 640px) { .csp-chip { height: 1.75rem; padding: 0 0.5rem; } }
  .csp-holds { display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem; border-top: 1px solid var(--border-subtle); padding-top: 0.375rem; }
  @media (min-width: 640px) { .csp-holds { margin-left: auto; border-top: 0; padding-top: 0; } }
  .csp-hold-btn {
    display: inline-flex;
    height: 1.75rem;
    align-items: center;
    gap: 0.25rem;
    border-radius: 999px;
    border: 1px dashed var(--border-strong);
    background: var(--surface);
    padding: 0 0.55rem;
    font-size: 0.6875rem;
    font-weight: 600;
    color: var(--ink-secondary);
  }
  .csp-hold-btn:hover { border-color: var(--ink); color: var(--ink); }
  .csp-hold-btn.is-pool { border-color: color-mix(in srgb, var(--cat-op) 75%, transparent); color: var(--ink); }
</style>
