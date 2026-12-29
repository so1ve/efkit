<script lang="ts">
  import { Plus, Swords } from "@lucide/svelte";
  import { toast } from "svelte-sonner";
  import { getEssenceCatalog, getEssenceWeapon, hasEssenceWeapon } from "#lib/domains/essence/catalog";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { essenceStore } from "#lib/stores/essence.svelte";
  import { plannerStore } from "#lib/stores/planner.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import { reorderArrayByDrop } from "#lib/utils/dnd.svelte";
  import EssenceWeaponAddPicker, {
    type WeaponPickerFilter,
  } from "./EssenceWeaponAddPicker.svelte";
  import EssenceWeaponRow, {
    type EquippedWeaponOwner,
    type EssenceWeaponDragPayload,
  } from "./EssenceWeaponRow.svelte";

  let {
    activeTargetIds,
    effectiveFocusId,
    equippedOwnersByWeapon,
    onFocusWeapon,
  }: {
    activeTargetIds: string[];
    effectiveFocusId: string | null;
    equippedOwnersByWeapon: Map<string, EquippedWeaponOwner[]>;
    onFocusWeapon: (wid: string | null) => void;
  } = $props();

  let pickerOpen = $state(false);
  let pickerFilter = $state<WeaponPickerFilter>("6");

  const catalog = $derived(getEssenceCatalog());
  const selectedIds = $derived(essenceStore.selectedWeaponIds);
  const gradSet = $derived(new Set(essenceStore.graduatedWeaponIds));
  const selectedSet = $derived(new Set(selectedIds));
  const rosterWeaponSet = $derived(
    new Set(rosterStore.weaponIds.filter((id) => hasEssenceWeapon(catalog, id))),
  );
  const plannerSyncIds = $derived(
    [...new Set(plannerStore.weaponIds)].filter((id) => hasEssenceWeapon(catalog, id)),
  );
  const missingPlannerIds = $derived(
    plannerSyncIds.filter((id) => !selectedSet.has(id)),
  );
  const combatSyncIds = $derived(
    [...new Set(combatStore.resolvedSquad.map((s) => s.weaponId))].filter((id) =>
      hasEssenceWeapon(catalog, id),
    ),
  );
  const missingCombatIds = $derived(
    combatSyncIds.filter((id) => !selectedSet.has(id)),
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
    const reordered = reorderArrayByDrop(selectedIds, payload.fromIndex, anchorIndex, pos);
    if (reordered) essenceStore.reorderSelected(reordered.next);
  }
</script>

<section data-tour="essence-step1" class="ef-panel eq-panel">
  <div class="eq-head">
    <div class="eq-title-row">
      <span class="ef-step-num">1</span>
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
            ? `并入养成武器 (+${missingPlannerIds.length})`
            : `养成武器已在列 (${plannerSyncIds.length})`}
        </span>
      </button>
    {/if}
    {#if combatSyncIds.length > 0}
      <button
        type="button"
        class="ef-btn ef-btn--sm"
        disabled={missingCombatIds.length === 0}
        onclick={() => essenceStore.mergeWeapons(missingCombatIds)}
      >
        <Swords size={12} />
        <span>
          {missingCombatIds.length > 0
            ? `并入排轴武器 (+${missingCombatIds.length})`
            : `排轴武器已在列 (${combatSyncIds.length})`}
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
    <div class="ef-empty">
      点击「添加武器」或并入养成专武，自动计算同时覆盖最多专武的能量淤积点与预刻写方案。
    </div>
  {:else}
    <div class="eq-list">
      {#each selectedIds as wid, idx (wid)}
        {const w = $derived(getEssenceWeapon(catalog, wid))}
        {#if w}
          {const graduated = $derived(gradSet.has(w.id))}
          <EssenceWeaponRow
            weapon={w}
            index={idx}
            {graduated}
            isFocused={effectiveFocusId === w.id}
            canFocus={!graduated && activeTargetIds.length > 1}
            equippedOwners={equippedOwnersByWeapon.get(w.id)}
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
  .eq-quick { display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem; }
  .eq-list { border-radius: 4px; border: 1px solid var(--border); background: var(--surface-raised); overflow: hidden; }
</style>
