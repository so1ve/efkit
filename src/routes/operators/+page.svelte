<script lang="ts">
  import { replaceState } from "$app/navigation";
  import { page } from "$app/state";
  import { onMount } from "svelte";
  import type { Snapshot } from "./$types";
  import {
    ensureShipCatalog,
    getShipCatalogOperator,
    isShipCatalogLoaded,
  } from "#lib/domains/dijiang/catalog";
  import { ensureEssenceCatalog, isEssenceCatalogLoaded } from "#lib/domains/essence/catalog";
  import {
    OPERATOR_ID,
    OPERATOR_META,
    type OperatorId,
  } from "#lib/domains/operators/operators.gen";
  import {
    ensurePlannerCatalog,
    getPlannerOperators,
    isPlannerCatalogLoaded,
  } from "#lib/domains/planner/catalog";
  import {
    createDefaultProfileRoster,
    sanitizeProfileEntry,
    type ProfileRosterMap,
  } from "#lib/domains/roster/profile";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { toastWithUndo } from "#lib/stores/history.svelte";
  import { plannerStore } from "#lib/stores/planner.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import { useCatalogGate } from "#lib/utils/catalog-gate.svelte";
  import { WEAPON_TYPE_LABEL } from "#lib/utils/format";
  import { snapshotClone } from "#lib/utils/snapshot.svelte";
  import RosterTabSwitch from "#lib/components/game/RosterTabSwitch.svelte";
  import StandardSelectorModal from "#lib/components/game/StandardSelectorModal.svelte";
  import ProgressBar from "#lib/components/ui/ProgressBar.svelte";
  import OperatorFilterBar, {
    type OperatorSortKey,
    type OwnedFilter,
    type RarityFilter,
  } from "./OperatorFilterBar.svelte";
  import OperatorGridCard from "./OperatorGridCard.svelte";
  import OperatorQuickEditModal from "./OperatorQuickEditModal.svelte";
  import OperatorToolbar from "./OperatorToolbar.svelte";
  import RosterVisionImportModal from "./RosterVisionImportModal.svelte";

  const ELEMENT_SORT_ORDER: Record<string, number> = {
    Physical: 0,
    Fire: 1,
    Cryst: 2,
    Pulse: 3,
    Natural: 4,
  };

  const gate = useCatalogGate(
    () => isPlannerCatalogLoaded() && isShipCatalogLoaded() && isEssenceCatalogLoaded(),
    () => Promise.all([ensurePlannerCatalog(), ensureShipCatalog(), ensureEssenceCatalog()]),
  );

  const operators = $derived(gate.ready ? getPlannerOperators() : []);
  let query = $state("");
  let ownedFilter = $state<OwnedFilter>("all");
  let rarityFilter = $state<RarityFilter>("all");
  let elementFilter = $state("all");
  let roomFilter = $state("all");
  let sortBy = $state<OperatorSortKey>("default");
  let batchMode = $state(false);
  let visionOpen = $state(false);
  let selectorOpen = $state(false);
  let quickEditOpId = $state<OperatorId | null>(null);

  onMount(() => {
    const initialQuery = page.url.searchParams.get("q") ?? "";
    if (initialQuery && !query) {
      query = initialQuery;
    }
    if (page.url.searchParams.get("vision") === "1") {
      visionOpen = true;
      const url = new URL(page.url.href);
      url.searchParams.delete("vision");
      void replaceState(url, page.state);
    }
  });

  export const snapshot: Snapshot<{ query: string; filter: string; batchMode: boolean }> = {
    capture: () => ({
      query,
      filter: JSON.stringify({
        owned: ownedFilter,
        rarity: rarityFilter,
        element: elementFilter,
        room: roomFilter,
        sort: sortBy,
      }),
      batchMode,
    }),
    restore: (saved) => {
      query = saved.query ?? "";
      batchMode = Boolean(saved.batchMode);
      try {
        const p = JSON.parse(saved.filter) as Record<string, unknown>;
        if (
          p.owned === "all" ||
          p.owned === "owned" ||
          p.owned === "unowned" ||
          p.owned === "planned"
        ) {
          ownedFilter = p.owned;
        }
        if (p.rarity === "all" || p.rarity === "6" || p.rarity === "5" || p.rarity === "4") {
          rarityFilter = p.rarity;
        }
        if (typeof p.element === "string") elementFilter = p.element;
        if (typeof p.room === "string") roomFilter = p.room;
        if (
          p.sort === "default" ||
          p.sort === "rarity" ||
          p.sort === "level" ||
          p.sort === "planned" ||
          p.sort === "element"
        ) {
          sortBy = p.sort;
        }
      } catch {
        // Ignore malformed snapshot payload
      }
    },
  };

  function handleQueryChange(next: string) {
    query = next;
    const url = new URL(page.url.href);
    const trimmed = next.trim();
    if (trimmed) url.searchParams.set("q", trimmed);
    else url.searchParams.delete("q");
    if (url.href !== page.url.href) void replaceState(url, page.state);
  }

  function resetFilters() {
    handleQueryChange("");
    ownedFilter = "all";
    rarityFilter = "all";
    elementFilter = "all";
    roomFilter = "all";
  }

  const hasPersonalData = $derived(rosterStore.hasPersonalData);
  const plannedIds = $derived(plannerStore.plannedOperatorIds);
  const activeSquadIds = $derived(
    new Set(combatStore.state.squad.map((s) => s.operatorId)),
  );

  const stats = $derived.by(() => {
    let owned = 0;
    let e4 = 0;
    let planned = 0;
    for (const op of operators) {
      const entry = rosterStore.roster[op.id];
      if (entry?.owned) {
        owned++;
        if (entry.elite >= 4) e4++;
      }
      if (plannedIds.has(op.id)) planned++;
    }
    return { total: operators.length, owned, e4, planned };
  });

  const filtered = $derived.by(() => {
    if (!gate.ready) return [];
    const q = query.trim().toLowerCase();
    const list = operators.filter((op) => {
      const isOwned = Boolean(rosterStore.roster[op.id]?.owned);
      const isPlanned = plannedIds.has(op.id);
      if (ownedFilter === "owned" && !isOwned) return false;
      if (ownedFilter === "unowned" && isOwned) return false;
      if (ownedFilter === "planned" && !isPlanned) return false;
      if (rarityFilter !== "all" && String(op.rarity) !== rarityFilter) return false;
      if (elementFilter !== "all" && OPERATOR_META[op.id].element !== elementFilter) return false;
      const catOp = getShipCatalogOperator(op.id);
      if (roomFilter !== "all" && (!catOp || !catOp.skills.some((s) => s.roomName === roomFilter))) {
        return false;
      }
      if (!q) return true;
      const hay = `${op.name} ${catOp?.enName ?? op.enName} ${catOp?.profession ?? ""} ${WEAPON_TYPE_LABEL[op.weaponType] ?? ""} ${(catOp?.skills ?? []).map((s) => `${s.name} ${s.roomName}`).join(" ")}`.toLowerCase();
      return hay.includes(q);
    });

    return [...list].sort((a, b) => {
      const ea = rosterStore.roster[a.id];
      const eb = rosterStore.roster[b.id];
      const aOwned = ea?.owned ? 1 : 0;
      const bOwned = eb?.owned ? 1 : 0;
      const aLv = aOwned ? (ea.elite * 100 + ea.level) : -1;
      const bLv = bOwned ? (eb.elite * 100 + eb.level) : -1;

      if (sortBy === "planned") {
        const aP = plannedIds.has(a.id) ? 1 : 0;
        const bP = plannedIds.has(b.id) ? 1 : 0;
        if (aP !== bP) return bP - aP;
      } else if (sortBy === "element") {
        const aEl = ELEMENT_SORT_ORDER[OPERATOR_META[a.id].element] ?? 99;
        const bEl = ELEMENT_SORT_ORDER[OPERATOR_META[b.id].element] ?? 99;
        if (aEl !== bEl) return aEl - bEl;
      } else if (sortBy === "rarity") {
        if (a.rarity !== b.rarity) return b.rarity - a.rarity;
        if (aOwned !== bOwned) return bOwned - aOwned;
      } else if (sortBy === "level") {
        if (aOwned !== bOwned) return bOwned - aOwned;
        if (aLv !== bLv) return bLv - aLv;
      } else {
        // Default: owned first when user has personal BOX, then rarity & progression
        if (hasPersonalData && aOwned !== bOwned) return bOwned - aOwned;
        if (a.rarity !== b.rarity) return b.rarity - a.rarity;
        if (hasPersonalData && aLv !== bLv) return bLv - aLv;
      }

      if (a.rarity !== b.rarity) return b.rarity - a.rarity;
      if (aLv !== bLv) return bLv - aLv;
      return a.name.localeCompare(b.name, "zh-CN");
    });
  });

  function handleApplyVisionRoster(
    updates: Array<{ id: OperatorId; elite: number; level: number }>,
    mergeMode: "merge" | "replace",
  ) {
    const base = createDefaultProfileRoster("fresh");
    const curRoster = snapshotClone(rosterStore.roster);
    const next = {} as ProfileRosterMap;
    for (const op of operators) {
      const cur = curRoster[op.id] ?? base[op.id];
      next[op.id] =
        mergeMode === "replace" && op.id !== OPERATOR_ID.endministrator
          ? { ...cur, owned: false }
          : { ...cur };
    }
    for (const hit of updates) {
      const cur = next[hit.id];
      if (!cur) continue;
      next[hit.id] = sanitizeProfileEntry(
        {
          ...cur,
          id: hit.id,
          owned: true,
          elite: hit.elite,
          level: hit.level,
        },
        { shipOperator: getShipCatalogOperator(hit.id) },
      );
    }
    const txId = rosterStore.replaceRoster(next, undefined, "截图识别写入干员名册");
    toastWithUndo(`已通过截图识别写入 ${updates.length} 名干员`, txId, "success");
  }
</script>

<svelte:head>
  <title>干员 | EFKit</title>
</svelte:head>

{#if gate.ready}
  <div class="ops-page">
    <RosterTabSwitch active="operators" />

    <section data-tour="roster-toolbar" class="ef-panel ops-toolbar">
      <OperatorToolbar
        ownedCount={stats.owned}
        totalCount={stats.total}
        e4Count={stats.e4}
        plannedCount={stats.planned}
        {hasPersonalData}
        bind:batchMode
        onOpenVision={() => (visionOpen = true)}
        onOpenStandardSelector={() => (selectorOpen = true)}
      />
      <OperatorFilterBar
        {query}
        bind:ownedFilter
        bind:rarityFilter
        bind:elementFilter
        bind:roomFilter
        bind:sortBy
        onQueryChange={handleQueryChange}
        onReset={resetFilters}
      />
    </section>

    {#if filtered.length === 0}
      <div class="ef-empty">
        <span>当前筛选条件下没有匹配的干员。</span>
        <button type="button" class="ef-btn ef-btn--sm" onclick={resetFilters}>
          重置筛选条件
        </button>
      </div>
    {:else}
      <div class={["ops-grid", batchMode && "is-batch"]}>
        {#each filtered as op (op.id)}
          <OperatorGridCard
            {op}
            {batchMode}
            inActiveSquad={activeSquadIds.has(op.id)}
            onQuickEdit={(id) => (quickEditOpId = id)}
          />
        {/each}
      </div>
    {/if}

    <OperatorQuickEditModal
      operatorId={quickEditOpId}
      onClose={() => (quickEditOpId = null)}
    />

    <RosterVisionImportModal bind:open={visionOpen} onApply={handleApplyVisionRoster} />
    <StandardSelectorModal bind:open={selectorOpen} initialTab="operators" />
  </div>
{:else if gate.error}
  <div class="ef-empty" role="alert">
    <span>干员数据加载失败：{gate.error}</span>
    <button type="button" class="ef-btn ef-btn--sm" onclick={gate.retry}>
      重试
    </button>
  </div>
{:else}
  <ProgressBar fixedTop active label="正在加载干员数据" />
{/if}

<style>
  .ops-page { display: flex; flex-direction: column; gap: 0.75rem; max-width: 78rem; margin: 0 auto; }
  .ops-toolbar { display: flex; flex-direction: column; gap: 0.65rem; padding: 0.75rem 0.9rem; }
  .ops-grid { display: grid; grid-template-columns: repeat(1, minmax(0, 1fr)); gap: 0.625rem; }
  @media (min-width: 640px) { .ops-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  @media (min-width: 1024px) { .ops-grid { grid-template-columns: repeat(3, minmax(0, 1fr)); } }
  @media (min-width: 1280px) { .ops-grid { grid-template-columns: repeat(4, minmax(0, 1fr)); } }
  .ops-grid.is-batch { grid-template-columns: repeat(1, minmax(0, 1fr)); }
  @media (min-width: 768px) { .ops-grid.is-batch { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  @media (min-width: 1280px) { .ops-grid.is-batch { grid-template-columns: repeat(3, minmax(0, 1fr)); } }
</style>
