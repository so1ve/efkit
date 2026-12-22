<script lang="ts">
  import { snapshotClone } from "#lib/utils/snapshot.svelte";
  import { replaceState } from "$app/navigation";
  import { page } from "$app/state";
  import { onMount } from "svelte";
  import { toast } from "svelte-sonner";
  import type { Snapshot } from "./$types";
  import { getShipCatalogOperator } from "#lib/domains/dijiang/catalog";
  import {
    OPERATOR_META,
    resolveOperatorId,
    type OperatorId,
  } from "#lib/domains/operators/operators.gen";
  import { getPlannerOperators } from "#lib/domains/planner/catalog";
  import {
    createDefaultProfileRoster,
    sanitizeProfileEntry,
    type ProfileRosterMap,
  } from "#lib/domains/roster/profile";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import { WEAPON_TYPE_LABEL } from "#lib/utils/format";
  import VisionImportModal from "#lib/components/game/VisionImportModal.svelte";
  import RosterBatchActions from "./RosterBatchActions.svelte";
  import RosterFilterBar, { type OwnedFilter, type RarityFilter } from "./RosterFilterBar.svelte";
  import RosterOperatorCard from "./RosterOperatorCard.svelte";

  const operators = getPlannerOperators();
  let query = $state("");
  let ownedFilter = $state<OwnedFilter>("all");
  let rarityFilter = $state<RarityFilter>("all");
  let elementFilter = $state("all");
  let roomFilter = $state("all");
  let expandAll = $state(false);
  let expandedIds = $state<string[]>([]);
  let visionOpen = $state(false);

  onMount(() => {
    const initialQuery = page.url.searchParams.get("q") ?? "";
    if (initialQuery && !query) {
      query = initialQuery;
      const matchedId = resolveOperatorId(initialQuery);
      if (matchedId && !expandedIds.includes(matchedId)) {
        expandedIds = [...expandedIds, matchedId];
      }
    }
    if (page.url.searchParams.get("vision") === "1") {
      visionOpen = true;
      const url = new URL(page.url.href);
      url.searchParams.delete("vision");
      void replaceState(url, page.state);
    }
  });

  export const snapshot: Snapshot<{ query: string; filter: string; expandedIds: string[] }> = {
    capture: () => ({
      query,
      filter: JSON.stringify({ owned: ownedFilter, rarity: rarityFilter, element: elementFilter, room: roomFilter, expandAll }),
      expandedIds: [...expandedIds],
    }),
    restore: (saved) => {
      query = saved.query ?? "";
      expandedIds = Array.isArray(saved.expandedIds) ? saved.expandedIds : [];
      try {
        const p = JSON.parse(saved.filter) as Record<string, unknown>;
        if (p.owned === "all" || p.owned === "owned" || p.owned === "unowned") ownedFilter = p.owned;
        if (p.rarity === "all" || p.rarity === "6" || p.rarity === "5" || p.rarity === "4") rarityFilter = p.rarity;
        if (typeof p.element === "string") elementFilter = p.element;
        if (typeof p.room === "string") roomFilter = p.room;
        if (typeof p.expandAll === "boolean") expandAll = p.expandAll;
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

  const expandedSet = $derived(new Set(expandedIds));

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

  function toggleCardExpand(id: OperatorId) {
    if (expandAll) {
      expandAll = false;
      expandedIds = operators.filter((o) => o.id !== id).map((o) => o.id);
    } else if (expandedSet.has(id)) {
      expandedIds = expandedIds.filter((x) => x !== id);
    } else {
      expandedIds = [...expandedIds, id];
    }
  }

  function handleApplyVisionRoster(
    updates: Array<{ id: OperatorId; elite: number; level: number }>,
    mergeMode: "merge" | "replace",
  ) {
    const base = createDefaultProfileRoster("fresh");
    const curRoster = snapshotClone(rosterStore.roster);
    const next = {} as ProfileRosterMap;
    for (const op of operators) {
      const cur = curRoster[op.id] ?? base[op.id];
      next[op.id] = mergeMode === "replace" ? { ...cur, owned: false } : { ...cur };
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
          latestSpaceshipSkillNodes:
            hit.elite !== cur.elite ? undefined : cur.latestSpaceshipSkillNodes,
        },
        { shipOperator: getShipCatalogOperator(hit.id) },
      );
    }
    rosterStore.replaceRoster(next);
    toast.success(`已通过截图识别写入 ${updates.length} 名干员`);
  }
</script>

<svelte:head>
  <title>干员名册 | efkit</title>
</svelte:head>

<div class="ros-page">
  <section data-tour="roster-toolbar" class="ef-panel ros-toolbar">
    <RosterBatchActions
      ownedCount={stats.owned}
      totalCount={stats.total}
      e4Count={stats.e4}
      {expandAll}
      onToggleExpandAll={() => {
        expandAll = !expandAll;
        if (!expandAll) expandedIds = [];
      }}
      onOpenVision={() => (visionOpen = true)}
    />
    <RosterFilterBar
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
    <div class="ros-grid">
      {#each filtered as op (op.id)}
        <RosterOperatorCard
          {op}
          expanded={expandAll || expandedSet.has(op.id)}
          onToggleExpand={() => toggleCardExpand(op.id)}
        />
      {/each}
    </div>
  {/if}

  <VisionImportModal bind:open={visionOpen} kind="roster" onApplyRoster={handleApplyVisionRoster} />
</div>

<style>
  .ros-page { display: flex; flex-direction: column; gap: 1rem; }
  .ros-toolbar { display: flex; flex-direction: column; gap: 0.75rem; padding: 0.875rem 1rem; }
  .ros-grid { display: grid; grid-template-columns: 1fr; gap: 0.75rem; align-items: start; }
  @media (min-width: 768px) { .ros-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  @media (min-width: 1280px) { .ros-grid { grid-template-columns: repeat(3, minmax(0, 1fr)); } }
</style>
