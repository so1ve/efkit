<script lang="ts">
  import { Check, Download, Plus, Sparkles, Trash2, Upload } from "@lucide/svelte";
  import { toast } from "svelte-sonner";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import ShipSkillNodeGrid from "#lib/components/game/ShipSkillNodeGrid.svelte";
  import FilterChipBar, { type FilterChipOption } from "#lib/components/ui/FilterChipBar.svelte";
  import ResponsiveModal from "#lib/components/ui/ResponsiveModal.svelte";
  import SearchInput from "#lib/components/ui/SearchInput.svelte";
  import SegmentedControl from "#lib/components/ui/SegmentedControl.svelte";
  import {
    getShipCatalog,
    maxSkillNodesFor,
    type CatalogOperator,
    type CatalogSkill,
  } from "#lib/domains/dijiang/catalog";

  import { ELITE_MAX_LEVEL, ELITE_MIN_LEVEL } from "#lib/domains/operators/progression";
  import { compareOperatorsFeaturedFirst } from "#lib/domains/operators/sort";
  import { profileRosterToSolverEntries } from "#lib/domains/roster/profile";
  import { formatDijiangRoom, operatorTagSummary } from "#lib/i18n/dijiang";
  import { exportRiicWorkspace } from "#lib/stores/archive-actions";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import { syncHubStore } from "#lib/stores/sync-hub.svelte";
  import { rarityColorVar } from "#lib/utils/format";
  import { clamp } from "#lib/utils/math";

  let { open = $bindable(false) }: { open: boolean } = $props();

  type RoomFilterKey = "all" | "control_center" | "reception" | "manufacture" | "growth_chamber";

  const RARITY_CHIPS: readonly FilterChipOption<string>[] = [
    { key: "all", label: "全星级" },
    { key: "6", label: "6★" },
    { key: "5", label: "5★" },
    { key: "4", label: "4★" },
  ];
  const ROOM_CHIPS: readonly FilterChipOption<RoomFilterKey>[] = [
    { key: "all", label: "全舱室" },
    { key: "control_center", label: formatDijiangRoom("control_center") },
    { key: "reception", label: formatDijiangRoom("reception") },
    { key: "manufacture", label: "制造舱" },
    { key: "growth_chamber", label: formatDijiangRoom("growth_chamber") },
  ];
  const ELITE_OPTIONS = [0, 1, 2, 3, 4].map((lv) => ({ value: lv, label: `E${lv}` }));

  function matchesRoomFilter(skill: CatalogSkill, filter: RoomFilterKey): boolean {
    switch (filter) {
      case "all":
        return true;
      case "control_center":
        return skill.roomType === 0;
      case "manufacture":
        return skill.roomType === 1;
      case "growth_chamber":
        return skill.roomType === 2;
      case "reception":
        return skill.roomType === 3 || skill.roomType === 5;
    }
  }

  const shipCatalog = [...getShipCatalog()].sort(compareOperatorsFeaturedFirst);

  let query = $state("");
  let rarityFilter = $state("all");
  let roomFilter = $state<RoomFilterKey>("all");
  let onlyOwned = $state(false);

  const solverEntries = $derived(profileRosterToSolverEntries(rosterStore.roster, shipCatalog));
  const ownedMap = $derived(new Map(solverEntries.map((op) => [op.id, op])));

  const filtered = $derived.by(() => {
    const q = query.trim().toLowerCase();
    return shipCatalog.filter((op) => {
      if (onlyOwned && !ownedMap.has(op.id)) return false;
      if (rarityFilter !== "all" && String(op.rarity) !== rarityFilter) return false;
      if (roomFilter !== "all" && !op.skills.some((s) => matchesRoomFilter(s, roomFilter))) return false;
      if (!q) return true;
      return `${op.name} ${op.enName} ${op.profession} ${op.skills.map((s) => `${s.name} ${s.desc} ${s.roomName}`).join(" ")}`
        .toLowerCase()
        .includes(q);
    });
  });

  function selectAllMaxed() {
    rosterStore.applyMaxedDijiang(shipCatalog);
    toast.success("已将帝江号全员设为精四满基建技能", {
      action: { label: "撤销", onClick: () => rosterStore.undo() },
    });
  }

  function clearSelected() {
    rosterStore.applySolverEntries([], shipCatalog);
    toast.info("已清空帝江号已选干员", {
      action: { label: "撤销", onClick: () => rosterStore.undo() },
    });
  }

  function toggleOwned(op: CatalogOperator) {
    const cur = rosterStore.roster[op.id];
    const nextOwned = !cur?.owned;
    rosterStore.updateEntry(op.id, {
      owned: nextOwned,
      ...(nextOwned && !cur?.latestSpaceshipSkillNodes
        ? { latestSpaceshipSkillNodes: maxSkillNodesFor(op, cur?.elite ?? 4) }
        : {}),
    });
  }

  function setElite(op: CatalogOperator, elite: number) {
    const curLv = rosterStore.roster[op.id]?.level ?? ELITE_MAX_LEVEL[elite];
    const nextLv = clamp(curLv, ELITE_MIN_LEVEL[elite], ELITE_MAX_LEVEL[elite]);
    rosterStore.updateEntry(op.id, {
      owned: true,
      elite,
      level: nextLv,
    });
  }

  function resetFilters() {
    query = "";
    rarityFilter = "all";
    roomFilter = "all";
    onlyOwned = false;
  }

  const hasFilters = $derived(
    query.trim() !== "" || rarityFilter !== "all" || roomFilter !== "all" || onlyOwned,
  );
</script>

<ResponsiveModal bind:open maxWidth="48rem" title="快速管理排班干员（{solverEntries.length} / {shipCatalog.length}）">
  {#snippet toolbar()}
    <div class="rd-top-actions">
      <button type="button" class="ef-btn ef-btn--primary ef-btn--sm" onclick={selectAllMaxed}>
        <Sparkles size={13} />全员精四满技能
      </button>
      <button
        type="button"
        class="ef-btn ef-btn--sm"
        onclick={() => {
          open = false;
          syncHubStore.openHub("import");
        }}
      >
        <Download size={13} />导入 / 互通
      </button>
      <button type="button" class="ef-btn ef-btn--sm" onclick={() => void exportRiicWorkspace()}>
        <Upload size={13} />导出工作区
      </button>
      <button type="button" class="ef-btn ef-btn--sm ef-btn--danger" aria-label="清空已选干员" onclick={clearSelected}>
        <Trash2 size={13} />
      </button>
    </div>

    <SearchInput bind:value={query} size="sm" surface="raised" allowClear placeholder="搜索干员名或基建技能效果..." />
    <div class="rd-chips">
      <FilterChipBar bind:value={rarityFilter} options={RARITY_CHIPS} ariaLabel="按星级筛选" />
      <FilterChipBar bind:value={roomFilter} options={ROOM_CHIPS} ariaLabel="按舱室筛选" />
      <button
        type="button"
        aria-pressed={onlyOwned}
        class={["ef-btn ef-btn--xs rd-owned-btn", onlyOwned && "ef-btn--accent"]}
        onclick={() => (onlyOwned = !onlyOwned)}
      >
        仅看已选
      </button>
    </div>
  {/snippet}

  {#if filtered.length === 0}
    <div class="ef-empty">
      <span>没有符合条件的干员。</span>
      {#if hasFilters}
        <button type="button" class="ef-btn ef-btn--xs" onclick={resetFilters}>重置筛选</button>
      {/if}
    </div>
  {:else}
    <div class="ef-grid-2 rd-grid">
      {#each filtered as op (op.id)}
        {const entry = $derived(ownedMap.get(op.id))}
        {const owned = $derived(Boolean(entry))}
        {const tags = $derived(operatorTagSummary(op))}
        <article class={["ef-panel rd-card", !owned && "is-unowned"]}>
          <div class="rd-card-head">
            <OperatorAvatar name={op.id} size="lg" />
            <div class="rd-meta">
              <div class="rd-name-line">
                <strong class="ef-trunc">{op.name}</strong>
                <span class="tabular-nums" style:color={rarityColorVar(op.rarity)}>{op.rarity}★</span>
                <span class="rd-muted">{op.profession}</span>
              </div>
              <div class="rd-tags">
                {#each tags as t (t)}<span class="ef-badge">{t}</span>{/each}
              </div>
            </div>
            <button
              type="button"
              aria-pressed={owned}
              aria-label={owned ? `取消持有 ${op.name}` : `设为已持有 ${op.name}`}
              class={["ef-btn ef-btn--icon rd-toggle", owned && "ef-btn--dark"]}
              onclick={() => toggleOwned(op)}
            >
              {#if owned}<Check size={16} />{:else}<Plus size={16} />{/if}
            </button>
          </div>

          {#if owned && entry}
            <div class="rd-detail">
              <div class="rd-elite-row">
                <span class="rd-muted">精阶</span>
                <SegmentedControl
                  size="xs"
                  value={entry.elite}
                  options={ELITE_OPTIONS}
                  ariaLabel="{op.name} 精阶"
                  onchange={(lv) => setElite(op, lv)}
                />
              </div>
              <ShipSkillNodeGrid
                shipOp={op}
                elite={entry.elite}
                selectedNodes={entry.latestSpaceshipSkillNodes}
                variant="compact"
              />
            </div>
          {/if}
        </article>
      {/each}
    </div>
  {/if}
</ResponsiveModal>

<style>
  .rd-top-actions { display: flex; flex-wrap: wrap; gap: 0.375rem; }
  .rd-chips { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem 0.6rem; }
  .rd-owned-btn { margin-left: auto; }
  .rd-grid { gap: 0.5rem; }
  .rd-card { padding: 0.75rem; border-color: var(--border-strong); }
  .rd-card.is-unowned { border-color: var(--border); background: var(--surface-subtle); opacity: 0.75; }
  .rd-card-head { display: flex; align-items: center; gap: 0.625rem; }
  .rd-meta { flex: 1; min-width: 0; }
  .rd-name-line { display: flex; align-items: center; gap: 0.35rem; font-size: 0.8125rem; }
  .rd-muted { font-size: 0.6875rem; color: var(--ink-muted); }
  .rd-tags { display: flex; flex-wrap: wrap; gap: 0.25rem; margin-top: 2px; }
  .rd-toggle { flex-shrink: 0; border-radius: 999px; }
  .rd-detail { margin-top: 0.625rem; padding-top: 0.625rem; border-top: 1px solid var(--border-subtle); display: flex; flex-direction: column; gap: 0.5rem; }
  .rd-elite-row { display: flex; align-items: center; justify-content: space-between; font-size: 0.75rem; }
</style>
