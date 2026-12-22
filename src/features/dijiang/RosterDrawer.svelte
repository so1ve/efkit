<script lang="ts">
  import { Check, Download, Plus, Sparkles, Trash2, Upload } from "@lucide/svelte";
  import {
    CATALOG,
    createMaxedRoster,
    maxSkillNodesFor,
    operatorTagSummary,
    type CatalogOperator,
  } from "#lib/game-data";
  import { downloadJson } from "#lib/storage";
  import type { RosterEntry } from "#lib/types";
  import { OperatorAvatar, rarityColorVar, ResponsiveModal, SearchInput } from "#ui/index";

  let {
    open = $bindable(false),
    operators,
    onChangeOperators,
    onTriggerImport,
  }: {
    open: boolean;
    operators: RosterEntry[];
    onChangeOperators: (next: RosterEntry[]) => void;
    onTriggerImport: () => void;
  } = $props();

  let query = $state("");
  let rarityFilter = $state<number | "all">("all");
  let roomFilter = $state("all");
  let onlyOwned = $state(false);

  const ownedMap = $derived(new Map(operators.map((op) => [op.name, op])));
  const filtered = $derived.by(() => {
    const q = query.trim().toLowerCase();
    return CATALOG.filter((op) => {
      if (onlyOwned && !ownedMap.has(op.name)) return false;
      if (rarityFilter !== "all" && op.rarity !== rarityFilter) return false;
      if (roomFilter !== "all" && !op.skills.some((s) => s.roomName === roomFilter)) return false;
      if (!q) return true;
      return `${op.name} ${op.enName} ${op.profession} ${op.skills.map((s) => `${s.name} ${s.desc} ${s.roomName}`).join(" ")}`
        .toLowerCase()
        .includes(q);
    });
  });

  function toggleOwned(op: CatalogOperator) {
    if (ownedMap.has(op.name)) onChangeOperators(operators.filter((x) => x.name !== op.name));
    else onChangeOperators([...operators, { name: op.name, elite: 4, latestSpaceshipSkillNodes: maxSkillNodesFor(op, 4) }]);
  }

  function setElite(op: CatalogOperator, elite: number) {
    onChangeOperators(
      operators.map((x) => (x.name === op.name ? { ...x, elite, latestSpaceshipSkillNodes: maxSkillNodesFor(op, elite) } : x))
    );
  }

  function toggleSkillNode(op: CatalogOperator, skillId: string, slot: number, unlock: number) {
    const entry = ownedMap.get(op.name);
    if (!entry) return;
    const current = new Set(entry.latestSpaceshipSkillNodes ?? maxSkillNodesFor(op, entry.elite));
    const sameSlotIds = op.skills.filter((s) => s.slot === slot).map((s) => s.skillId);
    if (current.has(skillId)) current.delete(skillId);
    else {
      sameSlotIds.forEach((id) => current.delete(id));
      current.add(skillId);
    }
    onChangeOperators(
      operators.map((x) => (x.name === op.name ? { ...x, elite: Math.max(entry.elite, unlock), latestSpaceshipSkillNodes: [...current] } : x))
    );
  }
</script>

<ResponsiveModal bind:open maxWidth="48rem" title="快速管理排班干员（{operators.length} / {CATALOG.length}）">
  <div class="rd-body">
    <div class="rd-top-actions">
      <button type="button" class="ef-btn ef-btn--primary ef-btn--sm" onclick={() => onChangeOperators(createMaxedRoster())}>
        <Sparkles size={13} />全员精四满技能
      </button>
      <button type="button" class="ef-btn ef-btn--sm" onclick={onTriggerImport}>
        <Download size={13} />导入 JSON
      </button>
      <button type="button" class="ef-btn ef-btn--sm" onclick={() => downloadJson("endfield-roster.json", { operators })}>
        <Upload size={13} />导出
      </button>
      <button type="button" class="ef-btn ef-btn--sm ef-btn--danger" aria-label="清空已选干员" onclick={() => onChangeOperators([])}>
        <Trash2 size={13} />
      </button>
    </div>

    <div class="rd-filters">
      <SearchInput bind:value={query} size="md" surface="raised" allowClear placeholder="搜索干员名或基建技能效果..." />
      <div class="rd-chips">
        {#each ["all", 6, 5, 4] as const as r (String(r))}
          <button type="button" class={["rd-chip", rarityFilter === r && "is-active"]} onclick={() => (rarityFilter = r)}>
            {r === "all" ? "全星级" : `${r}★`}
          </button>
        {/each}
        {#each ["all", "总控中枢", "会客室", "制造舱", "培养舱"] as rm (rm)}
          <button type="button" class={["rd-chip", roomFilter === rm && "is-active"]} onclick={() => (roomFilter = rm)}>
            {rm === "all" ? "全舱室" : rm}
          </button>
        {/each}
        <label class="rd-check"><input type="checkbox" bind:checked={onlyOwned} />仅看已选</label>
      </div>
    </div>

    <div class="rd-grid">
      {#each filtered as op (op.id)}
        {const entry = $derived(ownedMap.get(op.name))}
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
            <button type="button" aria-pressed={owned} class={["rd-toggle", owned && "is-owned"]} onclick={() => toggleOwned(op)}>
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
                  <button
                    type="button"
                    class={["rd-sk-btn", activeNodes.has(s.skillId) && "is-active"]}
                    title={s.desc}
                    onclick={() => toggleSkillNode(op, s.skillId, s.slot, s.unlock)}
                  >
                    {#if s.icon}<img src={s.icon} alt="" />{/if}
                    <span class="ef-trunc rd-sk-name">{s.name}</span>
                    <span class="rd-muted">E{s.unlock}</span>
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
  .rd-chips { display: flex; flex-wrap: wrap; align-items: center; gap: 0.3rem; font-size: 0.72rem; }
  .rd-chip { padding: 0.2rem 0.5rem; border-radius: 4px; border: 1px solid var(--border); background: var(--surface); color: var(--ink-muted); font-weight: 500; }
  .rd-chip.is-active { background: var(--ink); border-color: var(--ink); color: var(--surface); }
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
  .rd-sk-btn img { width: 1rem; height: 1rem; border-radius: 3px; flex-shrink: 0; }
  .rd-sk-name { flex: 1; }
</style>
