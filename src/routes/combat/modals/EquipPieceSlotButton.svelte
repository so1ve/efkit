<script lang="ts">
  import { Lock, Sparkles } from "@lucide/svelte";
  import { getCombatCatalog, getEquipById } from "#lib/domains/combat/catalog";
  import type { GearOverrideSource } from "#lib/domains/combat/types";
  import { OPERATOR_META, type OperatorId } from "#lib/domains/operators/operators.gen";
  import {
    efDraggable,
    efDropZone,
    type CombatEquipPieceDragPayload,
  } from "#lib/utils/dnd.svelte";
  import { getEquipStatChips } from "../equip-helpers";
  import EquipThumb from "../squad/EquipThumb.svelte";

  let {
    operatorSlotIndex,
    operatorId,
    equipSlotIndex,
    part,
    partLabel,
    equipId,
    source,
    isAutoScope = true,
    activeSuitId = null,
    forge,
    mainLabel,
    subLabel,
    isPicking = false,
    onPick,
    onToggleLock,
    onDropPiece,
  }: {
    operatorSlotIndex: number;
    operatorId: OperatorId;
    equipSlotIndex: 0 | 1 | 2 | 3;
    part: 0 | 1 | 2;
    partLabel: string;
    equipId: string;
    source: GearOverrideSource;
    isAutoScope?: boolean;
    activeSuitId?: string | null;
    forge: number;
    mainLabel: string;
    subLabel: string;
    isPicking?: boolean;
    onPick: (el: HTMLElement | null) => void;
    onToggleLock: () => void;
    onDropPiece: (payload: CombatEquipPieceDragPayload) => void;
  } = $props();

  let cardEl = $state<HTMLElement | null>(null);
  let isOver = $state(false);

  const eq = $derived(getEquipById(equipId));
  const suitName = $derived(
    eq?.suitId && getCombatCatalog().suits[eq.suitId]
      ? getCombatCatalog().suits[eq.suitId].name
      : null,
  );
  const inActiveSuit = $derived(
    Boolean(activeSuitId && eq?.suitId && eq.suitId === activeSuitId),
  );
  const chips = $derived(getEquipStatChips(eq, forge, mainLabel, subLabel));
  const isLocked = $derived(source === "locked");
</script>

<div
  bind:this={cardEl}
  data-testid="fine-tune-equip-slot-{equipSlotIndex}"
  class={[
    "eps-card",
    isOver && "is-over",
    isPicking && "is-picking",
    isLocked ? "is-locked" : isAutoScope ? "is-auto" : "is-manual",
  ]}
  {@attach efDropZone({
    accept: (p): p is CombatEquipPieceDragPayload =>
      p.channel === "combat-equip-piece" &&
      p.part === part &&
      !(p.fromSlotIndex === operatorSlotIndex && p.fromEquipSlot === equipSlotIndex),
    onStateChange: ({ isOver: over }) => (isOver = over),
    onDrop: onDropPiece,
  })}
>
  <button
    type="button"
    class={["eps-body", (isAutoScope || isLocked) && "has-lock-pad"]}
    aria-expanded={isPicking}
    aria-label="更换 {OPERATOR_META[operatorId].name} {partLabel} ({eq?.name ?? '未装备'})"
    {@attach efDraggable({
      disabled: !eq,
      payload: () => ({
        channel: "combat-equip-piece",
        equipId,
        equipName: eq?.name ?? equipId,
        part,
        fromSlotIndex: operatorSlotIndex,
        fromEquipSlot: equipSlotIndex,
      }),
      ghost: { kind: "pill", badge: partLabel, label: eq?.name ?? partLabel },
    })}
    onclick={() => onPick(cardEl)}
  >
    <EquipThumb equipOrId={eq} {part} size="lg" {inActiveSuit} {source} />
    <div class="eps-meta">
      <div class="eps-top">
        <span class="eps-part">{partLabel}</span>
        {#if suitName}
          <span class={["ef-trunc eps-suit", inActiveSuit && "is-active"]}>{suitName}</span>
        {/if}
      </div>
      <div class="ef-trunc eps-name" title={eq?.name}>{eq?.name ?? "点击选择装备"}</div>
      <div class="eps-chips">
        {#each chips as chip, cIdx (`${chip.label}-${cIdx}`)}
          <span
            class={[
              "eps-chip font-display-num tabular-nums",
              chip.tone === "charge" && "is-charge",
              chip.tone === "special" && "is-special",
            ]}
          >
            {chip.label}{chip.value}
          </span>
        {/each}
      </div>
    </div>
  </button>

  {#if isAutoScope || isLocked}
    <button
      type="button"
      aria-pressed={isLocked}
      class={["eps-lock-btn", isLocked ? "is-locked" : "is-auto"]}
      title={isLocked ? `${partLabel}已手动锁定，点击恢复自动推荐` : `${partLabel}自动推荐中，点击锁定当前散件`}
      onclick={onToggleLock}
    >
      {#if isLocked}
        <Lock size={10} /><span>已锁</span>
      {:else}
        <Sparkles size={10} /><span>自动</span>
      {/if}
    </button>
  {/if}
</div>

<style>
  .eps-card {
    position: relative; display: flex; align-items: flex-start; gap: 0.5rem;
    border-radius: 6px; border: 1px solid var(--border); background: var(--surface-subtle);
    padding: 0.375rem; transition: border-color 0.14s ease, background-color 0.14s ease;
  }
  .eps-card.is-auto { border-style: dashed; border-color: var(--auto-border); background: var(--auto-bg); }
  .eps-card.is-locked { border-color: var(--accent); background: color-mix(in srgb, var(--accent-bg) 38%, transparent); }
  .eps-card.is-picking { border-color: var(--ink); background: var(--surface-subtle); }
  .eps-card.is-over { border-color: var(--accent); background: var(--accent-bg); box-shadow: 0 0 0 1px var(--accent-bright); }
  .eps-body {
    display: flex; min-width: 0; flex: 1; align-items: flex-start; gap: 0.5rem;
    border: 0; background: transparent; padding: 0; text-align: left;
  }
  .eps-body.has-lock-pad { padding-right: 2.75rem; }
  .eps-meta { min-width: 0; flex: 1; }
  .eps-top { display: flex; align-items: center; gap: 0.25rem; font-size: 0.625rem; line-height: 1; }
  .eps-part { font-weight: 600; color: var(--ink-muted); flex-shrink: 0; }
  .eps-suit { border-radius: 2px; background: color-mix(in srgb, var(--surface) 70%, transparent); padding: 1px 4px; font-weight: 600; color: var(--ink-muted); }
  .eps-suit.is-active { background: var(--surface); color: var(--ink); }
  .eps-name { margin-top: 2px; font-size: 0.75rem; font-weight: 700; color: var(--ink); }
  .eps-chips { display: flex; flex-wrap: wrap; align-items: center; gap: 0.25rem; margin-top: 0.25rem; }
  .eps-chip {
    display: inline-flex; align-items: center; border-radius: 2px;
    border: 1px solid var(--border-subtle); background: var(--surface);
    padding: 1px 4px; font-size: 0.625rem; line-height: 1.15; color: var(--ink-secondary);
  }
  .eps-chip.is-special { border-color: color-mix(in srgb, var(--accent) 55%, transparent); background: var(--accent-bg); font-weight: 600; color: var(--ink); }
  .eps-chip.is-charge { border-color: color-mix(in srgb, var(--auto) 40%, transparent); background: var(--auto-bg); font-weight: 600; color: var(--ink); }
  .eps-lock-btn {
    position: absolute; top: 0.375rem; right: 0.375rem;
    display: inline-flex; height: 1.35rem; align-items: center; gap: 2px;
    border-radius: 4px; padding: 0 0.3rem; font-size: 0.6rem; font-weight: 700;
  }
  .eps-lock-btn.is-locked { border: 1px solid var(--accent); background: var(--accent-bg); color: var(--ink); }
  .eps-lock-btn.is-auto { border: 1px dashed var(--auto-border); background: var(--surface); color: var(--auto); }
</style>
