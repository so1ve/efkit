<script module lang="ts">
  import type { OperatorId } from "#lib/domains/operators/operators.gen";

  export interface EquippedWeaponOwner {
    operatorId: OperatorId;
    name: string;
    weaponLevel: number;
  }

  export interface EssenceWeaponDragPayload {
    channel: "essence-weapon";
    weaponId: string;
    fromIndex: number;
    weaponName: string;
  }
</script>

<script lang="ts">
  import { Check, Crosshair, Plus, Trash2 } from "@lucide/svelte";
  import type { EssenceWeapon } from "#lib/domains/essence/catalog";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import { operatorAtlasHref } from "#lib/routes";
  import { essenceStore } from "#lib/stores/essence.svelte";
  import { plannerStore } from "#lib/stores/planner.svelte";
  import DragGrip from "#lib/components/ui/DragGrip.svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import EssenceTermPills from "#lib/components/game/EssenceTermPills.svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import { getWeaponPicture } from "#lib/utils/assets/weapons";
  import {
    computeVerticalEdge,
    efDraggable,
    efDropZone,
    isDragPayloadChannel,
  } from "#lib/utils/dnd.svelte";
  import { rarityColorVar } from "#lib/utils/format";

  let {
    weapon,
    index,
    graduated,
    isFocused,
    canFocus,
    equippedOwners,
    onFocusWeapon,
    onDropWeapon,
  }: {
    weapon: EssenceWeapon;
    index: number;
    graduated: boolean;
    isFocused: boolean;
    canFocus: boolean;
    equippedOwners?: readonly EquippedWeaponOwner[];
    onFocusWeapon: (wid: string | null) => void;
    onDropWeapon: (payload: EssenceWeaponDragPayload, pos: "before" | "after") => void;
  } = $props();

  let dropEdge = $state<"before" | "after" | null>(null);

  const primaryOwner = $derived(equippedOwners?.[0]);
  const extraOwners = $derived(equippedOwners ? equippedOwners.slice(1) : []);
  const fallbackOpId = $derived(
    weapon.signatureFor[0] ?? weapon.recommendedFor[0] ?? null,
  );
  const sigOpId = $derived(primaryOwner?.operatorId ?? fallbackOpId);
  const sigOpName = $derived(sigOpId ? OPERATOR_META[sigOpId].name : undefined);
  const ownerInPlanner = $derived(
    sigOpId ? plannerStore.plannedOperatorIds.has(sigOpId) : false,
  );
  const pic = $derived(getWeaponPicture(weapon.icon));
</script>

<div
  data-testid="essence-weapon-row-{weapon.id}"
  class={["eqr-row", graduated && "is-dim", isFocused && !graduated && "is-focused"]}
  {@attach efDropZone({
    accept: (p): p is EssenceWeaponDragPayload =>
      isDragPayloadChannel<EssenceWeaponDragPayload>(p, "essence-weapon") &&
      p.weaponId !== weapon.id,
    computePosition: (_x, y, el) => computeVerticalEdge(el, y),
    onStateChange: ({ isOver, position }) => (dropEdge = isOver ? position : null),
    onDrop: (p, pos) => onDropWeapon(p, pos),
  })}
>
  {#if dropEdge === "before"}
    <span class="eqr-drop eqr-drop--top" aria-hidden="true"></span>
  {:else if dropEdge === "after"}
    <span class="eqr-drop eqr-drop--bot" aria-hidden="true"></span>
  {/if}

  <div class="eqr-left">
    <span
      class="eqr-grip"
      {@attach efDraggable({
        payload: () => ({
          channel: "essence-weapon",
          weaponId: weapon.id,
          fromIndex: index,
          weaponName: weapon.name,
        }),
        ghost: { kind: "pill", badge: `#${index + 1}`, label: weapon.name, iconUrl: pic?.img.src },
      })}
    >
      <DragGrip title="按住拖动调整武器优先级" />
    </span>

    <div class="eqr-box" style:border-bottom-color={rarityColorVar(weapon.rarity)}>
      <EnhancedImg picture={pic} alt={weapon.name} class="eqr-img" />
    </div>

    <div class="eqr-meta">
      <div class="eqr-title">
        <strong class="ef-trunc">{weapon.name}</strong>
        <span class="tabular-nums eqr-rarity" style:color={rarityColorVar(weapon.rarity)}>
          {weapon.rarity}★
        </span>
        {#if sigOpId && sigOpName}
          <a href={operatorAtlasHref(sigOpId)} class="eqr-op">
            <OperatorAvatar name={sigOpId} size="xs" />
            <span>{sigOpName}</span>
            {#if primaryOwner}
              <span class="eqr-muted tabular-nums">Lv.{primaryOwner.weaponLevel}</span>
            {/if}
          </a>
          {#each extraOwners.slice(0, 2) as extra (extra.operatorId)}
            <a href={operatorAtlasHref(extra.operatorId)} class="eqr-op">
              <OperatorAvatar name={extra.operatorId} size="xs" />
              <span>{extra.name}</span>
            </a>
          {/each}
          {#if extraOwners.length > 2}
            <span class="eqr-muted">+{extraOwners.length - 2}</span>
          {/if}
          <button
            type="button"
            class={["ef-btn ef-btn--xs", ownerInPlanner && "eqr-in-plan"]}
            onclick={() => plannerStore.toggleOperator(sigOpId, weapon.id)}
          >
            {#if ownerInPlanner}<Check size={10} />养成中{:else}<Plus size={10} />养成{/if}
          </button>
        {/if}
      </div>
      <EssenceTermPills terms={weapon.terms} />
    </div>
  </div>

  <div class="eqr-btns">
    {#if canFocus}
      <button
        type="button"
        aria-pressed={isFocused}
        class={["ef-btn ef-btn--sm", isFocused && "ef-btn--primary"]}
        onclick={() => onFocusWeapon(isFocused ? null : weapon.id)}
      >
        <Crosshair size={12} /><span>聚焦</span>
      </button>
    {/if}
    <button
      type="button"
      class={["ef-btn ef-btn--sm", graduated && "eqr-grad"]}
      onclick={() => essenceStore.toggleGraduated(weapon.id)}
    >
      <Check size={12} /><span>{graduated ? "已毕业" : "毕业"}</span>
    </button>
    <button
      type="button"
      class="ef-btn ef-btn--sm ef-btn--icon ef-btn--ghost"
      aria-label="移除 {weapon.name}"
      onclick={() => essenceStore.toggleSelected(weapon.id)}
    >
      <Trash2 size={14} />
    </button>
  </div>
</div>

<style>
  .eqr-row { position: relative; display: flex; flex-direction: column; gap: 0.5rem; padding: 0.625rem; border-bottom: 1px solid var(--border-subtle); }
  .eqr-row:last-child { border-bottom: 0; }
  @media (min-width: 640px) { .eqr-row { flex-direction: row; align-items: center; justify-content: space-between; } }
  .eqr-row.is-dim { opacity: 0.55; }
  .eqr-row.is-focused { background: color-mix(in srgb, var(--accent-bg) 55%, transparent); }
  .eqr-drop { position: absolute; inset-inline: 0; height: 2px; background: var(--accent-bright); z-index: 5; }
  .eqr-drop--top { top: 0; }
  .eqr-drop--bot { bottom: 0; }
  .eqr-left { display: flex; align-items: center; gap: 0.5rem; min-width: 0; }
  .eqr-grip { display: inline-flex; flex-shrink: 0; }
  .eqr-box { display: flex; align-items: center; justify-content: center; width: 2.25rem; height: 2.25rem; padding: 3px; flex-shrink: 0; border-radius: 4px; border: 1px solid var(--border); border-bottom-width: 2px; background: var(--surface-subtle); }
  :global(.eqr-img) { width: 100%; height: 100%; object-fit: contain; }
  .eqr-meta { display: flex; flex-direction: column; gap: 0.25rem; min-width: 0; }
  .eqr-title { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem; font-size: 0.75rem; color: var(--ink); }
  .eqr-rarity { font-size: 0.6875rem; font-weight: 700; }
  .eqr-muted { font-size: 0.65rem; color: var(--ink-muted); }
  .eqr-op { display: inline-flex; align-items: center; gap: 0.25rem; padding: 1px 5px; border: 0; border-radius: 3px; background: var(--surface-subtle); color: var(--ink-secondary); font-size: 0.625rem; }
  .eqr-op:hover { color: var(--ink); text-decoration: underline; }
  .eqr-in-plan { border-color: var(--accent); background: var(--accent-bg); color: var(--ink); font-weight: 600; }
  .eqr-grad { border-color: color-mix(in srgb, var(--ok) 45%, transparent); background: var(--ok-bg); color: var(--ok); }
  .eqr-btns { display: flex; align-items: center; justify-content: flex-end; gap: 0.25rem; flex-shrink: 0; }
</style>
