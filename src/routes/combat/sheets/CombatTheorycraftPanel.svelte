<script lang="ts">
  import { untrack } from "svelte";
  import { clamp } from "#lib/utils/math";
  import { Loader2 } from "@lucide/svelte";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import { formatCombatError } from "#lib/i18n/combat-core";
  import { combatStore } from "#lib/stores/combat.svelte";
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

  let subTab = $state<SheetSubTab>("mastery");

  const activeSlotIdx = $derived(clamp(combatStore.tablesFocusSlot, 0, 3));
  const solution = $derived(combatStore.activeSolution);
  const squad = $derived(combatStore.resolvedSquad);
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
  const tables = $derived(combatStore.activeTablesResponse);
  const hasTablesForSlot = $derived(
    Boolean(
      tables?.ok &&
        (!tables.focusOperatorId || tables.focusOperatorId === focusSlot.operatorId),
    ),
  );

  function selectFocusSlot(idx: number) {
    combatStore.tablesFocusSlot = clamp(idx, 0, 3);
  }

  $effect(() => {
    const ready = combatStore.catalogReady;
    const busy = combatStore.isSolving || combatStore.isReplaying;
    const tablesKey = combatStore.currentTablesKey;
    const tab = subTab;
    const slot = activeSlotIdx;
    if (ready && !busy && tablesKey && tab !== "mastery") {
      untrack(() => {
        void combatStore.loadTablesForSlot(slot);
      });
    }
  });

  async function handleRequestMarkdown(): Promise<string> {
    if (!solution || !focusSlot || combatStore.isSolving || combatStore.isReplaying || combatStore.isCustomReplayStale) {
      return "";
    }
    const expectedKey = combatStore.currentTablesKey;
    const freshTables = await combatStore.loadTablesForSlot(activeSlotIdx);
    const matchedTables =
      expectedKey && combatStore.currentTablesKey === expectedKey && freshTables?.ok
        ? freshTables
        : null;
    return buildTheorycraftMarkdown({
      focusSlot,
      squad,
      solution,
      tables: matchedTables,
    });
  }
</script>

{#if solution && focusSlot}
  <div data-tour="combat-sheets" class="tcp-root">
    <ChargeThresholdTable
      {squad}
      {solution}
      {activeSlotIdx}
      onSelectSlot={selectFocusSlot}
    />

    <section class="ef-card ef-card--compact">
      <div class="tcp-sheet-head">
        <TheorycraftSlotTabs
          {activeSlotIdx}
          onSelectSlot={selectFocusSlot}
        />
        <TheorycraftToolbar
          bind:subTab
          bind:metricBasis
          isComputing={combatStore.isComputingTables && subTab !== "mastery"}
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
      {:else if combatStore.isComputingTables && !hasTablesForSlot}
        <div class="tcp-state" role="status" aria-live="polite">
          <Loader2 size={15} class="ef-spin" />
          <span>正在后台 Worker 计算 {OPERATOR_META[focusSlot.operatorId].name} 拉表数据...</span>
        </div>
      {:else if tables && !tables.ok}
        <div class="ef-banner ef-banner--danger tcp-error" role="alert">
          <span>{formatCombatError(tables.error, "计算拉表失败")}</span>
          <button
            type="button"
            class="ef-btn ef-btn--xs"
            onclick={() => combatStore.loadTablesForSlot(activeSlotIdx, true)}
          >
            重试
          </button>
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
              {focusSlot}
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

  .tcp-sheet-head { display: flex; flex-direction: column; gap: 0.5rem; border-bottom: 1px solid var(--border-subtle); padding-bottom: 0.625rem; }
  .tcp-state { margin-top: 0.75rem; display: flex; align-items: center; justify-content: center; gap: 0.45rem; padding: 1.5rem 1rem; border-radius: 4px; border: 1px dashed var(--border); text-align: center; font-size: 0.75rem; color: var(--ink-muted); }
  .tcp-error { margin-top: 0.75rem; justify-content: center; padding: 1.5rem 1rem; }
</style>
