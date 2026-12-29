<script lang="ts">
  import { replaceState } from "$app/navigation";
  import { page } from "$app/state";
  import { onMount } from "svelte";
  import { toast } from "svelte-sonner";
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
  import { rosterStore } from "#lib/stores/roster.svelte";
  import { useCatalogGate } from "#lib/utils/catalog-gate.svelte";
  import { WEAPON_TYPE_LABEL } from "#lib/utils/format";
  import { snapshotClone } from "#lib/utils/snapshot.svelte";
  import RosterTabSwitch from "#lib/components/game/RosterTabSwitch.svelte";
  import ProgressBar from "#lib/components/ui/ProgressBar.svelte";
  import RosterVisionImportModal from "./RosterVisionImportModal.svelte";
  import OperatorFilterBar, { type OwnedFilter, type RarityFilter } from "./OperatorFilterBar.svelte";
  import OperatorGridCard from "./OperatorGridCard.svelte";
  import OperatorToolbar from "./OperatorToolbar.svelte";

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
  let batchMode = $state(false);
  let visionOpen = $state(false);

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
      }),
      batchMode,
    }),
    restore: (saved) => {
      query = saved.query ?? "";
      batchMode = Boolean(saved.batchMode);
      try {
        const p = JSON.parse(saved.filter) as Record<string, unknown>;
        if (p.owned === "all" || p.owned === "owned" || p.owned === "unowned") ownedFilter = p.owned;
        if (p.rarity === "all" || p.rarity === "6" || p.rarity === "5" || p.rarity === "4") rarityFilter = p.rarity;
        if (typeof p.element === "string") elementFilter = p.element;
        if (typeof p.room === "string") roomFilter = p.room;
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

  const stats = $derived.by(() => {
    let owned = 0;
    let e4 = 0;
    for (const op of operators) {
      const entry = rosterStore.roster[op.id];
      if (entry?.owned) {
        owned++;
        if (entry.elite >= 4) e4++;
      }
    }
    return { total: operators.length, owned, e4 };
  });

  const filtered = $derived.by(() => {
    if (!gate.ready) return [];
    const q = query.trim().toLowerCase();
    return operators.filter((op) => {
      const isOwned = Boolean(rosterStore.roster[op.id]?.owned);
      if (ownedFilter === "owned" && !isOwned) return false;
      if (ownedFilter === "unowned" && isOwned) return false;
      if (rarityFilter !== "all" && String(op.rarity) !== rarityFilter) return false;
      if (elementFilter !== "all" && OPERATOR_META[op.id].element !== elementFilter) return false;
      const catOp = getShipCatalogOperator(op.id);
      if (roomFilter !== "all" && (!catOp || !catOp.skills.some((s) => s.roomName === roomFilter))) return false;
      if (!q) return true;
      const hay = `${op.name} ${catOp?.enName ?? op.enName} ${catOp?.profession ?? ""} ${WEAPON_TYPE_LABEL[op.weaponType] ?? ""} ${(catOp?.skills ?? []).map((s) => `${s.name} ${s.roomName}`).join(" ")}`.toLowerCase();
      return hay.includes(q);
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
    rosterStore.replaceRoster(next, undefined, { recordHistory: true });
    toast.success(`已通过截图识别写入 ${updates.length} 名干员`, {
      action: { label: "撤销", onClick: () => rosterStore.undo() },
    });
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
      bind:batchMode
      onOpenVision={() => (visionOpen = true)}
    />
    <OperatorFilterBar
      {query}
      bind:ownedFilter
      bind:rarityFilter
      bind:elementFilter
      bind:roomFilter
      onQueryChange={handleQueryChange}
    />
  </section>

  {#if filtered.length === 0}
    <div class="ef-empty">
      <span>当前筛选条件下没有匹配的干员。</span>
      <button
        type="button"
        class="ef-btn ef-btn--sm"
        onclick={() => {
          handleQueryChange("");
          ownedFilter = "all";
          rarityFilter = "all";
          elementFilter = "all";
          roomFilter = "all";
        }}
      >
        重置筛选条件
      </button>
    </div>
  {:else}
    <div class={["ops-grid", batchMode && "is-batch"]}>
      {#each filtered as op (op.id)}
        <OperatorGridCard {op} {batchMode} />
      {/each}
    </div>
  {/if}

  <RosterVisionImportModal bind:open={visionOpen} onApply={handleApplyVisionRoster} />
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
  .ops-page { display: flex; flex-direction: column; gap: 0.875rem; max-width: 76rem; margin: 0 auto; }
  .ops-toolbar { display: flex; flex-direction: column; gap: 0.75rem; padding: 0.875rem 1rem; }
  .ops-grid { display: grid; grid-template-columns: repeat(1, minmax(0, 1fr)); gap: 0.625rem; }
  @media (min-width: 640px) { .ops-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  @media (min-width: 1024px) { .ops-grid { grid-template-columns: repeat(3, minmax(0, 1fr)); } }
  @media (min-width: 1280px) { .ops-grid { grid-template-columns: repeat(4, minmax(0, 1fr)); } }
  .ops-grid.is-batch { grid-template-columns: repeat(1, minmax(0, 1fr)); }
  @media (min-width: 768px) { .ops-grid.is-batch { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  @media (min-width: 1280px) { .ops-grid.is-batch { grid-template-columns: repeat(3, minmax(0, 1fr)); } }
</style>
