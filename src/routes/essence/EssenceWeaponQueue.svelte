<script lang="ts">
  import { Plus } from "@lucide/svelte";
  import { toast } from "svelte-sonner";
  import { getEssenceCatalog } from "#lib/domains/essence/catalog";
  import { essenceStore } from "#lib/stores/essence.svelte";
  import { plannerStore } from "#lib/stores/planner.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import {
    efDropZone,
    reorderArrayByDrop,
    type EssenceWeaponDragPayload,
  } from "#lib/utils/dnd.svelte";
  import EssenceWeaponAddPicker, {
    type WeaponPickerFilter,
  } from "./EssenceWeaponAddPicker.svelte";
  import EssenceWeaponRow, {
    type EquippedWeaponOwner,
  } from "./EssenceWeaponRow.svelte";

  let {
    activeTargetIds,
    effectiveFocusId,
    equippedOwnerByWeapon,
    onFocusWeapon,
  }: {
    activeTargetIds: string[];
    effectiveFocusId: string | null;
    equippedOwnerByWeapon: Map<string, EquippedWeaponOwner>;
    onFocusWeapon: (wid: string | null) => void;
  } = $props();

  let pickerOpen = $state(false);
  let pickerFilter = $state<WeaponPickerFilter>("6");
  let emptyOver = $state(false);

  const catalog = $derived(getEssenceCatalog());
  const selectedIds = $derived(essenceStore.selectedWeaponIds);
  const gradSet = $derived(new Set(essenceStore.graduatedWeaponIds));
  const selectedSet = $derived(new Set(selectedIds));
  const rosterWeaponSet = $derived(new Set(rosterStore.weaponIds));
  const plannerSyncIds = $derived(
    [...new Set(plannerStore.weaponIds)].filter((id) => Boolean(catalog.weapons[id])),
  );
  const missingPlannerIds = $derived(
    plannerSyncIds.filter((id) => !selectedSet.has(id)),
  );

  function clearAll() {
    const count = selectedIds.length;
    essenceStore.clearSelected();
    onFocusWeapon(null);
    toast.info(`已清空 ${count} 把待刷基质武器`);
  }

  function handleDropAt(
    anchorIndex: number,
    payload: EssenceWeaponDragPayload,
    pos: "before" | "after",
  ) {
    const cur = [...selectedIds];
    if (payload.mode === "reorder") {
      const reordered = reorderArrayByDrop(cur, payload.fromIndex, anchorIndex, pos);
      if (reordered) essenceStore.reorderSelected(reordered.next);
      return;
    }
    const existingIdx = cur.indexOf(payload.weaponId);
    if (existingIdx >= 0 && anchorIndex >= 0) {
      const reordered = reorderArrayByDrop(cur, existingIdx, anchorIndex, pos);
      if (reordered) essenceStore.reorderSelected(reordered.next);
      return;
    }
    if (existingIdx >= 0) return;
    const next = [...cur];
    const at =
      anchorIndex < 0
        ? 0
        : pos === "before"
          ? Math.max(0, anchorIndex)
          : Math.min(next.length, anchorIndex + 1);
    next.splice(at, 0, payload.weaponId);
    essenceStore.reorderSelected(next);
  }
</script>

<section data-tour="essence-step1" class="ef-panel eq-panel">
  <div class="eq-head">
    <div class="eq-title-row">
      <span class="eq-num">1</span>
      <h1>待刷基质武器</h1>
      <span class="ef-badge tabular-nums">{activeTargetIds.length} / {selectedIds.length}</span>
    </div>
    <EssenceWeaponAddPicker
      bind:open={pickerOpen}
      bind:filter={pickerFilter}
      {rosterWeaponSet}
      {selectedSet}
    />
  </div>

  <div class="eq-quick">
    {#if plannerSyncIds.length > 0}
      <button
        type="button"
        class="ef-btn ef-btn--sm"
        disabled={missingPlannerIds.length === 0}
        onclick={() => essenceStore.mergeWeapons(missingPlannerIds)}
      >
        <Plus size={12} />
        <span>
          {missingPlannerIds.length > 0
            ? `并入养成专武 (+${missingPlannerIds.length})`
            : `养成专武已在列 (${plannerSyncIds.length})`}
        </span>
      </button>
    {/if}
    <button
      type="button"
      class="ef-btn ef-btn--sm"
      disabled={rosterWeaponSet.size === 0}
      onclick={() => {
        pickerFilter = "roster";
        pickerOpen = true;
      }}
    >
      从名册按需勾选
    </button>
    {#if selectedIds.length > 0}
      <button type="button" class="ef-btn ef-btn--sm" onclick={clearAll}>清空</button>
    {/if}
  </div>

  {#if selectedIds.length === 0}
    <div
      class={["ef-empty", emptyOver && "ef-drop-active"]}
      {@attach efDropZone({
        accept: (p): p is EssenceWeaponDragPayload => p.channel === "essence-weapon",
        onStateChange: ({ isOver }) => (emptyOver = isOver),
        onDrop: (p) => handleDropAt(-1, p, "before"),
      })}
    >
      点击「添加武器」或并入养成专武，自动计算同时覆盖最多专武的能量淤积点与预刻写方案。
    </div>
  {:else}
    <div class="eq-list">
      {#each selectedIds as wid, idx (wid)}
        {const w = $derived(catalog.weapons[wid])}
        {#if w}
          {const graduated = $derived(gradSet.has(w.id))}
          <EssenceWeaponRow
            weapon={w}
            index={idx}
            {graduated}
            isFocused={effectiveFocusId === w.id}
            canFocus={!graduated && activeTargetIds.length > 1}
            equippedOwner={equippedOwnerByWeapon.get(w.id)}
            {onFocusWeapon}
            onDropWeapon={(payload, pos) => handleDropAt(idx, payload, pos)}
          />
        {/if}
      {/each}
    </div>
  {/if}
</section>

<style>
  .eq-panel { display: flex; flex-direction: column; gap: 0.75rem; padding: 0.875rem; }
  .eq-head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .eq-title-row { display: flex; align-items: center; gap: 0.45rem; }
  .eq-title-row h1 { margin: 0; font-size: 0.875rem; font-weight: 600; color: var(--ink); }
  .eq-num { display: inline-flex; align-items: center; justify-content: center; width: 1.25rem; height: 1.25rem; border-radius: 999px; background: var(--ink); color: var(--surface); font-size: 0.6875rem; font-weight: 700; }
  .eq-quick { display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem; }
  .eq-list { border-radius: 4px; border: 1px solid var(--border); background: var(--surface-raised); overflow: hidden; }
</style>
