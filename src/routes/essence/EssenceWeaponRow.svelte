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
  import { operatorAtlasHref, weaponHref } from "#lib/routes";
  import { essenceStore } from "#lib/stores/essence.svelte";
  import { plannerStore } from "#lib/stores/planner.svelte";
  import DragGrip from "#lib/components/ui/DragGrip.svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import EssenceTermPills from "#lib/components/game/EssenceTermPills.svelte";
  import ItemIconBox from "#lib/components/game/ItemIconBox.svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import WeaponSourceBadge from "#lib/components/game/WeaponSourceBadge.svelte";
  import { getOperatorPicture } from "#lib/utils/assets/operators";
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
  const primaryForesightOwner = $derived(
    weapon.foresight ? weapon.foresightOwners?.[0] ?? null : null,
  );
  const foresightOwnerInPlanner = $derived(
    primaryForesightOwner
      ? plannerStore.plannedForesightIds.has(primaryForesightOwner.id)
      : false,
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
        touchActivation: "immediate",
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

    <ItemIconBox picture={pic} name={weapon.name} rarity={weapon.rarity} size="md" />

    <div class="eqr-meta">
      <div class="eqr-title">
        {#if weapon.foresight}
          <strong class="ef-trunc">{weapon.name}</strong>
          <span class="ef-badge ef-badge--accent">前瞻</span>
        {:else}
          <a href={weaponHref(weapon.id)} class="eqr-wpn-link ef-trunc">
            <strong>{weapon.name}</strong>
          </a>
        {/if}
        <span class="tabular-nums eqr-rarity" style:color={rarityColorVar(weapon.rarity)}>
          {weapon.rarity}★
        </span>
        <WeaponSourceBadge source={weapon.obtainSource} compact />
        {#if weapon.foresight && weapon.foresightOwners?.length}
          {#each weapon.foresightOwners as owner (owner.id)}
            {const ownerPic = $derived(getOperatorPicture(owner.portrait))}
            <span class="ef-badge eqr-op">
              {#if ownerPic}
                <EnhancedImg picture={ownerPic} alt="" class="eqr-fs-av" />
              {/if}
              <span>{owner.name}</span>
            </span>
          {/each}
          {#if primaryForesightOwner}
            <button
              type="button"
              aria-pressed={foresightOwnerInPlanner}
              class={["ef-btn ef-btn--xs", foresightOwnerInPlanner && "ef-btn--accent"]}
              onclick={() =>
                plannerStore.toggleForesightOperator(primaryForesightOwner.id, weapon.id)}
            >
              {#if foresightOwnerInPlanner}<Check size={10} />养成中{:else}<Plus size={10} />养成{/if}
            </button>
          {/if}
        {:else if sigOpId && sigOpName}
          <a href={operatorAtlasHref(sigOpId)} class="ef-chip-link eqr-op">
            <OperatorAvatar name={sigOpId} size="xs" />
            <span>{sigOpName}</span>
            {#if primaryOwner}
              <span class="eqr-muted tabular-nums">Lv.{primaryOwner.weaponLevel}</span>
            {/if}
          </a>
          {#each extraOwners.slice(0, 2) as extra (extra.operatorId)}
            <a href={operatorAtlasHref(extra.operatorId)} class="ef-chip-link eqr-op">
              <OperatorAvatar name={extra.operatorId} size="xs" />
              <span>{extra.name}</span>
            </a>
          {/each}
          {#if extraOwners.length > 2}
            <span class="eqr-muted">+{extraOwners.length - 2}</span>
          {/if}
          <button
            type="button"
            aria-pressed={ownerInPlanner}
            class={["ef-btn ef-btn--xs", ownerInPlanner && "ef-btn--accent"]}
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
      aria-pressed={graduated}
      class={["ef-btn ef-btn--sm", graduated && "ef-btn--ok"]}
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
  .eqr-row { position: relative; display: flex; flex-direction: column; gap: 0.5rem; padding: 0.625rem; }
  @media (min-width: 640px) { .eqr-row { flex-direction: row; align-items: center; justify-content: space-between; } }
  .eqr-row.is-dim { opacity: 0.55; }
  .eqr-row.is-focused { background: color-mix(in srgb, var(--accent-bg) 55%, transparent); }
  .eqr-drop { position: absolute; inset-inline: 0; height: 2px; background: var(--accent-bright); z-index: 5; }
  .eqr-drop--top { top: 0; }
  .eqr-drop--bot { bottom: 0; }
  .eqr-left { display: flex; align-items: center; gap: 0.5rem; min-width: 0; }
  .eqr-grip { display: inline-flex; flex-shrink: 0; }
  .eqr-meta { display: flex; flex-direction: column; gap: 0.25rem; min-width: 0; }
  .eqr-title { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem; font-size: 0.75rem; color: var(--ink); }
  .eqr-wpn-link { color: inherit; text-decoration: none; }
  .eqr-wpn-link:hover { text-decoration: underline; text-underline-offset: 2px; }
  .eqr-rarity { font-size: 0.6875rem; font-weight: 700; }
  .eqr-muted { font-size: 0.65rem; color: var(--ink-muted); }
  .eqr-op { font-size: 0.625rem; padding: 1px 5px 1px 2px; }
  :global(.eqr-fs-av) { width: 1rem; height: 1rem; border-radius: var(--radius-xs); object-fit: cover; object-position: top; }
  .eqr-btns { display: flex; align-items: center; justify-content: flex-end; gap: 0.25rem; flex-shrink: 0; }
</style>
