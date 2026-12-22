<script lang="ts">
  import { clamp } from "#lib/utils/math";
  import { Loader2 } from "@lucide/svelte";
  import { useCombatUi } from "../context";
  import ChargeGearSheet from "./ChargeGearSheet.svelte";
  import ChargeThresholdTable from "./ChargeThresholdTable.svelte";
  import { buildTheorycraftMarkdown } from "./markdown-export";
  import MasteryPrioritySheet from "./MasteryPrioritySheet.svelte";
  import PotentialLadderSheet from "./PotentialLadderSheet.svelte";
  import SuitComparisonSheet from "./SuitComparisonSheet.svelte";
  import TheorycraftSlotTabs from "./TheorycraftSlotTabs.svelte";
  import TheorycraftToolbar, {
    type MetricBasis,
    type SheetSubTab,
  } from "./TheorycraftToolbar.svelte";
  import WeaponSpreadsheetSheet from "./WeaponSpreadsheetSheet.svelte";

  const ui = useCombatUi();
  const store = ui.store;

  let subTab = $state<SheetSubTab>("mastery");

  const activeSlotIdx = $derived(clamp(store.tablesFocusSlot, 0, 3));
  const solution = $derived(store.activeSolution);
  const squad = $derived(store.resolvedSquad);
  const focusSlot = $derived(squad[activeSlotIdx] ?? squad[0]);
  const focusRole = $derived(
    solution?.resolvedRoles[activeSlotIdx]?.resolved ?? "sub_core",
  );
  const isCarryRole = $derived(
    focusRole === "primary_core" || focusRole === "sub_core",
  );

  let metricBasis = $derived<MetricBasis>(
    activeSlotIdx >= 0 && isCarryRole ? "personal" : "team",
  );

  const focusPanel = $derived(solution?.panels[activeSlotIdx] ?? null);
  const focusCharge = $derived(
    solution?.chargeBySlot.find((c) => c.slot === activeSlotIdx),
  );
  const tables = $derived(store.tablesResponse);
  const hasTablesForSlot = $derived(
    Boolean(
      tables?.ok &&
        (!tables.focusOperatorId || tables.focusOperatorId === focusSlot.operatorId),
    ),
  );

  function selectFocusSlot(idx: number) {
    store.tablesFocusSlot = clamp(idx, 0, 3);
  }

  $effect(() => {
    const sol = store.activeSolution;
    const rev = store.revision;
    const tab = subTab;
    const slot = activeSlotIdx;
    if (store.catalogReady && sol && tab !== "mastery" && rev >= 0) {
      store.loadTablesForSlot(slot);
    }
  });

  async function handleRequestMarkdown(): Promise<string> {
    if (!solution || !focusSlot) return "";
    if (!hasTablesForSlot) {
      await store.loadTablesForSlot(activeSlotIdx);
    }
    return buildTheorycraftMarkdown({
      focusSlot,
      squad,
      solution,
      tables: store.tablesResponse,
    });
  }
</script>

{#if solution && focusSlot}
  <div class="tcp-root">
    <ChargeThresholdTable
      {squad}
      {solution}
      {activeSlotIdx}
      onSelectSlot={selectFocusSlot}
    />

    <section class="tcp-card">
      <div class="tcp-sheet-head">
        <TheorycraftSlotTabs
          {activeSlotIdx}
          onSelectSlot={selectFocusSlot}
        />
        <TheorycraftToolbar
          bind:subTab
          bind:metricBasis
          isComputing={store.isComputingTables && subTab !== "mastery"}
          onRequestMarkdown={handleRequestMarkdown}
        />
      </div>

      {#if subTab === "mastery"}
        <MasteryPrioritySheet
          {squad}
          {solution}
          {activeSlotIdx}
          onSelectSlot={selectFocusSlot}
        />
      {:else if store.isComputingTables && !hasTablesForSlot}
        <div class="tcp-state" role="status" aria-live="polite">
          <Loader2 size={15} class="ef-spin" />
          <span>正在后台 Worker 计算 {focusSlot.operatorName} 拉表数据...</span>
        </div>
      {:else if tables && !tables.ok}
        <div class="tcp-state is-error" role="alert">
          {tables.error || "计算拉表失败"}
        </div>
      {:else if tables && hasTablesForSlot}
        {#key activeSlotIdx}
          {#if subTab === "charge_tiers"}
            <ChargeGearSheet
              rows={tables.chargeRows}
              requiredChargeEff={tables.requiredChargeEff}
              {activeSlotIdx}
              {focusSlot}
              {focusPanel}
              chargeReport={focusCharge}
            />
          {:else if subTab === "weapons"}
            <WeaponSpreadsheetSheet
              rows={tables.weaponRows}
              {metricBasis}
              {activeSlotIdx}
              {focusSlot}
            />
          {:else if subTab === "suits"}
            <SuitComparisonSheet
              rows={tables.suitRows}
              {metricBasis}
              {activeSlotIdx}
              {focusSlot}
            />
          {:else if subTab === "potentials"}
            <PotentialLadderSheet
              rows={tables.potentialRows}
              {metricBasis}
              {activeSlotIdx}
            />
          {/if}
        {/key}
      {:else}
        <div class="tcp-state">正在准备拉表计算...</div>
      {/if}
    </section>
  </div>
{/if}

<style>
  .tcp-root { display: flex; flex-direction: column; gap: 0.75rem; }
  .tcp-card { border-radius: 6px; border: 1px solid var(--border); background: var(--surface); padding: 0.625rem; min-width: 0; }
  @media (min-width: 640px) { .tcp-card { padding: 0.875rem; } }
  .tcp-sheet-head { display: flex; flex-direction: column; gap: 0.5rem; border-bottom: 1px solid var(--border-subtle); padding-bottom: 0.625rem; }
  .tcp-state { margin-top: 0.75rem; display: flex; align-items: center; justify-content: center; gap: 0.45rem; padding: 1.5rem 1rem; border-radius: 4px; border: 1px dashed var(--border); text-align: center; font-size: 0.75rem; color: var(--ink-muted); }
  .tcp-state.is-error { border-style: solid; border-color: color-mix(in srgb, var(--danger) 40%, transparent); background: var(--danger-bg); color: var(--danger); }
</style>
