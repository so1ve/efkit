<script lang="ts">
  import { Check, Download, Plus, Sparkles, Trash2, Upload } from "@lucide/svelte";
  import {
    getShipCatalog,
    maxSkillNodesFor,
    operatorTagSummary,
    type CatalogOperator,
    type RosterSolverEntry,
  } from "#lib/domains/dijiang";
  import { compareOperatorsFeaturedFirst } from "#lib/domains/operators/sort";
  import { ELITE_MAX_LEVEL, ELITE_MIN_LEVEL } from "#lib/domains/planner/constants";
  import { profileRosterToSolverEntries } from "#lib/domains/roster";
  import { importArchiveFile, rosterStore } from "#lib/stores";
  import { getSkillPicture } from "#lib/utils/assets/skills";
  import { downloadJson, rarityColorVar } from "#lib/utils/format";
  import {
    EnhancedImg,
    FilterChipBar,
    ResponsiveModal,
    SearchInput,
    type FilterChipOption,
  } from "#lib/components/ui";
  import { OperatorAvatar } from "#lib/components/game";

  let { open = $bindable(false) }: { open: boolean } = $props();

  const RARITY_CHIPS: readonly FilterChipOption<string>[] = [
    { key: "all", label: "全星级" },
    { key: "6", label: "6★" },
    { key: "5", label: "5★" },
    { key: "4", label: "4★" },
  ];
  const ROOM_CHIPS: readonly FilterChipOption<string>[] = [
    { key: "all", label: "全舱室" },
    { key: "总控中枢", label: "总控中枢" },
    { key: "会客室", label: "会客室" },
    { key: "制造舱", label: "制造舱" },
    { key: "培养舱", label: "培养舱" },
  ];

  const shipCatalog = [...getShipCatalog()].sort(compareOperatorsFeaturedFirst);

  let query = $state("");
  let rarityFilter = $state("all");
  let roomFilter = $state("all");
  let onlyOwned = $state(false);
  let fileInputEl: HTMLInputElement | undefined = $state();

  const solverEntries = $derived(profileRosterToSolverEntries(rosterStore.roster, shipCatalog));
  const ownedMap = $derived(new Map(solverEntries.map((op) => [op.id, op])));

  const filtered = $derived.by(() => {
    const q = query.trim().toLowerCase();
    return shipCatalog.filter((op) => {
      if (onlyOwned && !ownedMap.has(op.id)) return false;
      if (rarityFilter !== "all" && String(op.rarity) !== rarityFilter) return false;
      if (roomFilter !== "all" && !op.skills.some((s) => s.roomName === roomFilter)) return false;
      if (!q) return true;
      return `${op.name} ${op.enName} ${op.profession} ${op.skills.map((s) => `${s.name} ${s.desc} ${s.roomName}`).join(" ")}`
        .toLowerCase()
        .includes(q);
    });
  });

  function selectAllMaxed() {
    const maxed: RosterSolverEntry[] = shipCatalog.map((op) => ({
      id: op.id,
      name: op.name,
      elite: 4,
      latestSpaceshipSkillNodes: maxSkillNodesFor(op, 4),
    }));
    rosterStore.applySolverEntries(maxed, shipCatalog);
  }

  function clearSelected() {
    rosterStore.applySolverEntries([], shipCatalog);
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
    const nextLv = Math.max(ELITE_MIN_LEVEL[elite], Math.min(ELITE_MAX_LEVEL[elite], curLv));
    rosterStore.updateEntry(op.id, {
      owned: true,
      elite,
      level: nextLv,
      latestSpaceshipSkillNodes: maxSkillNodesFor(op, elite),
    });
  }

  function toggleSkillNode(op: CatalogOperator, skillId: string, slot: number, unlock: number) {
    const entry = ownedMap.get(op.id);
    if (!entry) return;
    const current = new Set(entry.latestSpaceshipSkillNodes ?? maxSkillNodesFor(op, entry.elite));
    const sameSlotIds = op.skills.filter((s) => s.slot === slot).map((s) => s.skillId);
    if (current.has(skillId)) current.delete(skillId);
    else {
      sameSlotIds.forEach((id) => current.delete(id));
      current.add(skillId);
    }
    const nextElite = Math.max(entry.elite, unlock);
    const curLv = rosterStore.roster[op.id]?.level ?? ELITE_MIN_LEVEL[nextElite];
    rosterStore.updateEntry(op.id, {
      elite: nextElite,
      level: Math.max(curLv, ELITE_MIN_LEVEL[nextElite]),
      latestSpaceshipSkillNodes: [...current],
    });
  }
</script>

<input
  bind:this={fileInputEl}
  type="file"
  accept=".json,application/json"
  class="sr-only"
  onchange={(e) => {
    const input = e.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = "";
    if (file) void importArchiveFile(file);
  }}
/>

<ResponsiveModal bind:open maxWidth="48rem" title="快速管理排班干员（{solverEntries.length} / {shipCatalog.length}）">
  <div class="rd-body">
    <div class="rd-top-actions">
      <button type="button" class="ef-btn ef-btn--primary ef-btn--sm" onclick={selectAllMaxed}>
        <Sparkles size={13} />全员精四满技能
      </button>
      <button type="button" class="ef-btn ef-btn--sm" onclick={() => fileInputEl?.click()}>
        <Download size={13} />导入 JSON
      </button>
      <button type="button" class="ef-btn ef-btn--sm" onclick={() => downloadJson("endfield-roster.json", { operators: solverEntries })}>
        <Upload size={13} />导出
      </button>
      <button type="button" class="ef-btn ef-btn--sm ef-btn--danger" aria-label="清空已选干员" onclick={clearSelected}>
        <Trash2 size={13} />
      </button>
    </div>

    <div class="rd-filters">
      <SearchInput bind:value={query} size="md" surface="raised" allowClear placeholder="搜索干员名或基建技能效果..." />
      <div class="rd-chips">
        <FilterChipBar bind:value={rarityFilter} options={RARITY_CHIPS} ariaLabel="按星级筛选" />
        <FilterChipBar bind:value={roomFilter} options={ROOM_CHIPS} ariaLabel="按舱室筛选" />
        <label class="rd-check"><input type="checkbox" bind:checked={onlyOwned} />仅看已选</label>
      </div>
    </div>

    <div class="rd-grid">
      {#each filtered as op (op.id)}
        {const entry = $derived(ownedMap.get(op.id))}
        {const owned = $derived(Boolean(entry))}
        {const activeNodes = $derived(new Set(entry ? (entry.latestSpaceshipSkillNodes ?? maxSkillNodesFor(op, entry.elite)) : []))}
        {const tags = $derived(operatorTagSummary(op))}
        <article class={["rd-card", !owned && "is-unowned"]}>
          <div class="rd-card-head">
            <OperatorAvatar name={op.name} size="lg" />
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
            <button type="button" aria-pressed={owned} aria-label={owned ? `取消持有 ${op.name}` : `设为已持有 ${op.name}`} class={["rd-toggle", owned && "is-owned"]} onclick={() => toggleOwned(op)}>
              {#if owned}<Check size={16} />{:else}<Plus size={16} />{/if}
            </button>
          </div>

          {#if owned && entry}
            <div class="rd-detail">
              <div class="rd-elite-row">
                <span class="rd-muted">精英化阶段</span>
                <div class="rd-elites">
                  {#each [0, 1, 2, 3, 4] as lv (lv)}
                    <button type="button" class={["rd-elite-btn tabular-nums", entry.elite === lv && "is-active"]} onclick={() => setElite(op, lv)}>
                      E{lv}
                    </button>
                  {/each}
                </div>
              </div>
              <div class="rd-skills">
                {#each op.skills as s (s.skillId)}
                  {const pic = $derived(getSkillPicture(s.icon))}
                  <button
                    type="button"
                    class={["rd-sk-btn", activeNodes.has(s.skillId) && "is-active"]}
                    title={s.desc}
                    onclick={() => toggleSkillNode(op, s.skillId, s.slot, s.unlock)}
                  >
                    {#if pic}<EnhancedImg picture={pic} alt="" class="rd-sk-icon" />{/if}
                    <span class="ef-trunc rd-sk-name">{s.name}</span>
                    <span class="rd-muted tabular-nums">E{s.unlock}</span>
                  </button>
                {/each}
              </div>
            </div>
          {/if}
        </article>
      {/each}
    </div>
  </div>
</ResponsiveModal>

<style>
  .rd-body { display: flex; flex-direction: column; gap: 0.75rem; }
  .rd-top-actions { display: flex; flex-wrap: wrap; gap: 0.375rem; }
  .rd-filters { display: flex; flex-direction: column; gap: 0.5rem; padding: 0.625rem; border-radius: 6px; border: 1px solid var(--border); background: var(--surface-subtle); }
  .rd-chips { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem 0.6rem; font-size: 0.72rem; }
  .rd-check { margin-left: auto; display: inline-flex; align-items: center; gap: 0.3rem; cursor: pointer; }
  .rd-grid { display: grid; grid-template-columns: 1fr; gap: 0.5rem; }
  @media (min-width: 640px) { .rd-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  .rd-card { padding: 0.75rem; border-radius: 6px; border: 1px solid var(--border-strong); background: var(--surface); }
  .rd-card.is-unowned { border-color: var(--border); background: var(--surface-subtle); opacity: 0.75; }
  .rd-card-head { display: flex; align-items: center; gap: 0.625rem; }
  .rd-meta { flex: 1; min-width: 0; }
  .rd-name-line { display: flex; align-items: center; gap: 0.35rem; font-size: 0.8125rem; }
  .rd-muted { font-size: 0.6875rem; color: var(--ink-muted); }
  .rd-tags { display: flex; flex-wrap: wrap; gap: 0.25rem; margin-top: 2px; }
  .rd-toggle {
    display: flex; align-items: center; justify-content: center; width: 2rem; height: 2rem; flex-shrink: 0;
    border-radius: 999px; border: 1px solid var(--border-strong); background: var(--surface); color: var(--ink-muted);
  }
  .rd-toggle.is-owned { border-color: var(--ink); background: var(--ink); color: var(--surface); }
  .rd-detail { margin-top: 0.625rem; padding-top: 0.625rem; border-top: 1px solid var(--border-subtle); display: flex; flex-direction: column; gap: 0.5rem; }
  .rd-elite-row { display: flex; align-items: center; justify-content: space-between; font-size: 0.75rem; }
  .rd-elites { display: flex; gap: 0.2rem; }
  .rd-elite-btn { width: 1.75rem; height: 1.5rem; border-radius: 3px; border: 1px solid var(--border); background: var(--surface-subtle); color: var(--ink-muted); font-size: 0.7rem; font-weight: 600; }
  .rd-elite-btn.is-active { background: var(--ink); border-color: var(--ink); color: var(--surface); }
  .rd-skills { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 0.25rem; }
  .rd-sk-btn { display: flex; align-items: center; gap: 0.35rem; padding: 0.25rem 0.4rem; border-radius: 4px; border: 1px solid var(--border); background: var(--surface-subtle); color: var(--ink-muted); font-size: 0.6875rem; text-align: left; }
  .rd-sk-btn.is-active { border-color: var(--accent); background: var(--accent-bg); color: var(--ink); }
  :global(.rd-sk-icon) { width: 1rem; height: 1rem; border-radius: 3px; flex-shrink: 0; object-fit: cover; }
  .rd-sk-name { flex: 1; }
</style>
