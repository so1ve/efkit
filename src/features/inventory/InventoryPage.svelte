<script lang="ts">
  import { Camera, Minus, Plus, Trash2 } from "@lucide/svelte";
  import { PLANNER_CATALOG, type CatalogItem } from "#lib/planner-data";
  import { account } from "#stores/account.svelte";
  import {
    CheckFillButton,
    EnemyAvatar,
    ItemIconBox,
    matchBossIdsInText,
    OperatorAvatar,
    SearchInput,
    SegmentedControl,
  } from "#ui/index";
  import VisionImportModal from "#features/roster/VisionImportModal.svelte";

  const GROUPS: readonly { id: CatalogItem["category"]; title: string }[] = [
    { id: "currency_exp", title: "折金票与经验书（1 本 = 1 万经验）" },
    { id: "grow_cabin", title: "培养舱质料（晶植 / 菌类 / 矿物）" },
    { id: "dungeon", title: "协议空间进阶与技能提升素材" },
    { id: "rare", title: "危境再现与高阶培养专精素材" },
  ];

  function unitForItem(item: CatalogItem): string {
    if (item.id === "item_gold") return "万";
    if (item.category === "currency_exp") return "本";
    return "个";
  }

  let query = $state("");
  let visionOpen = $state(false);

  const allItems = Object.values(PLANNER_CATALOG.items).sort(
    (a, b) => b.rarity - a.rarity || a.id.localeCompare(b.id)
  );

  const neededKindsCount = $derived(
    Object.values(account.demandByItem).filter((v) => v > 0).length
  );
  let scope = $state<"needed" | "all">("all");
  let scopeInitialized = $state(false);
  $effect(() => {
    if (!scopeInitialized) {
      scopeInitialized = true;
      scope = neededKindsCount > 0 ? "needed" : "all";
    }
  });
  const effectiveScope = $derived(
    scope === "needed" && neededKindsCount > 0 ? "needed" : "all"
  );

  const filledKinds = $derived(
    Object.keys(account.sharedInventory).filter(
      (k) => (account.sharedInventory[k] ?? 0) > 0
    ).length
  );

  function setCount(itemId: string, rawVal: number) {
    const v = Math.max(0, Math.round(rawVal * 10) / 10);
    const next = { ...$state.snapshot(account.sharedInventory) };
    if (v <= 0) delete next[itemId];
    else next[itemId] = v;
    const itemName = PLANNER_CATALOG.items[itemId]?.name ?? itemId;
    account.setSharedInventory(next, {
      label: `修改「${itemName}」库存`,
      coalesceKey: `inv:${itemId}`,
    });
  }
</script>

<div class="inv-page">
  <section class="ef-panel inv-toolbar">
    <div class="inv-toolbar-left">
      <h1 class="inv-title">材料仓库</h1>
      <span class="ef-badge tabular-nums">已录入 {filledKinds} / {allItems.length} 种</span>
      <div data-tour="inventory-mode">
        <SegmentedControl
          value={effectiveScope}
          ariaLabel="仓库材料显示范围"
          options={[
            { value: "needed", label: `当前规划所需 (${neededKindsCount})`, disabled: neededKindsCount === 0 },
            { value: "all", label: `全部材料 (${allItems.length})` },
          ]}
          onchange={(v) => (scope = v)}
        />
      </div>
    </div>

    <div class="inv-toolbar-right">
      <button type="button" data-tour="inventory-vision" class="ef-btn ef-btn--dark ef-btn--sm" onclick={() => (visionOpen = true)}>
        <Camera size={14} />
        截图识别
      </button>
      <SearchInput
        bind:value={query}
        allowClear
        placeholder="搜索材料..."
        class="inv-search"
      />
      {#if filledKinds > 0}
        <button
          type="button"
          class="ef-btn ef-btn--sm"
          onclick={() =>
            account.setSharedInventory(
              {},
              {
                label: "清空材料仓库",
                undoNotice: `已清空材料仓库（共 ${filledKinds} 种材料）`,
              }
            )}
        >
          <Trash2 size={12} />
          清空仓库
        </button>
      {/if}
    </div>
  </section>

  <div data-tour="inventory-grid" class="inv-groups">
    {#each GROUPS as grp (grp.id)}
      {const q = $derived(query.trim().toLowerCase())}
      {const items = $derived(allItems.filter((item) => {
        if (item.category !== grp.id) return false;
        if (effectiveScope === "needed" && !(account.demandByItem[item.id] > 0)) return false;
        if (q && !item.name.toLowerCase().includes(q)) return false;
        return true;
      }))}
      {#if items.length > 0}
        <section class="ef-panel inv-group">
          <header class="inv-group-head">{grp.title}</header>
          <div class="inv-grid">
            {#each items as item (item.id)}
              {const owned = $derived(account.sharedInventory[item.id] ?? 0)}
              {const need = $derived(account.demandByItem[item.id] ?? 0)}
              {const deficit = $derived(Math.max(0, Math.ceil((need - owned) * 10) / 10))}
              {const unit = $derived(unitForItem(item))}
              {const consumers = $derived(account.operatorsByItem[item.id] ?? [])}
              <div class="inv-cell">
                <div class="inv-cell-main">
                  <ItemIconBox icon={item.icon} name={item.name} rarity={item.rarity} />
                  <div class="inv-item-info">
                    <div class="inv-item-name ef-trunc">{item.name}</div>
                    <div class="inv-item-sub tabular-nums">
                      {#if need === 0 && item.boss}
                        {#each matchBossIdsInText(item.boss.bossStage) as bid (bid)}
                          <EnemyAvatar enemyId={bid} size="xs" />
                        {/each}
                      {/if}
                      <span class="ef-trunc">
                        {#if need > 0}
                          {#if deficit <= 0}
                            <span class="is-ok">规划需 {need}{unit}<span class="ef-divider-slash">/</span>已够</span>
                          {:else}
                            规划需 {need}{unit}<span class="ef-divider-slash">/</span>还缺 <strong>{deficit}</strong>
                          {/if}
                        {:else if item.grow}
                          {item.grow.kind === "crystal" ? "培养舱 晶植" : item.grow.kind === "fungus" ? "培养舱 菌类" : "培养舱 矿物"}
                        {:else if item.dungeon}
                          {item.dungeon.dungeon}
                        {:else}
                          {item.sourceHint ?? unit}
                        {/if}
                      </span>
                    </div>
                    {#if consumers.length > 0}
                      <div class="inv-consumers">
                        {#each consumers.slice(0, 3) as c (c.name)}
                          <button
                            type="button"
                            class="inv-consumer-chip tabular-nums"
                            title="{c.name} 需 {c.count}{unit}（点击查看干员能力）"
                            onclick={() => account.inspectOperator(c.name)}
                          >
                            <OperatorAvatar name={c.name} size="xs" />
                            <span class="inv-consumer-name">{c.name}</span>
                            <span class="inv-consumer-cnt">×{c.count}</span>
                          </button>
                        {/each}
                        {#if consumers.length > 3}
                          <span class="inv-more">+{consumers.length - 3}</span>
                        {/if}
                      </div>
                    {/if}
                  </div>
                </div>

                <div class="inv-cell-ctrl">
                  <button
                    type="button"
                    class="ef-btn ef-btn--sm ef-btn--icon"
                    aria-label="减少 {item.name}"
                    disabled={owned <= 0}
                    onclick={() => setCount(item.id, Math.max(0, owned - 1))}
                  >
                    <Minus size={12} />
                  </button>
                  <input
                    type="number"
                    min={0}
                    step={1}
                    aria-label="库存 {item.name} ({unit})"
                    value={owned > 0 ? owned : ""}
                    placeholder="0"
                    class="ef-input inv-num tabular-nums"
                    oninput={(e) => setCount(item.id, Number((e.currentTarget as HTMLInputElement).value) || 0)}
                  />
                  <button
                    type="button"
                    class="ef-btn ef-btn--sm tabular-nums"
                    aria-label="增加 10 {item.name}"
                    title="+10 {unit}"
                    onclick={() => setCount(item.id, owned + 10)}
                  >
                    <Plus size={11} />10
                  </button>
                  {#if need > 0}
                    <CheckFillButton
                      filled={deficit <= 0}
                      fillAmount={need}
                      itemName={item.name}
                      onclick={() => setCount(item.id, deficit <= 0 ? 0 : Math.ceil(need))}
                    />
                  {/if}
                </div>
              </div>
            {/each}
          </div>
        </section>
      {/if}
    {/each}
  </div>

  <VisionImportModal
    bind:open={visionOpen}
    kind="inventory"
    onApplyInventory={(updates, mergeMode) => {
      const clean: Record<string, number> =
        mergeMode === "replace" ? {} : { ...$state.snapshot(account.sharedInventory) };
      let written = 0;
      for (const [id, count] of Object.entries(updates)) {
        const v = Math.max(0, Math.round(count * 10) / 10);
        if (v > 0) {
          clean[id] = v;
          written++;
        }
      }
      account.setSharedInventory(clean, {
        label: mergeMode === "replace" ? "截图识别覆盖材料仓库" : "截图识别合并材料仓库",
        undoNotice: mergeMode === "replace"
          ? `已通过截图识别写入 ${Object.keys(clean).length} 种材料`
          : `已通过截图识别合并更新 ${written} 种材料`,
      });
    }}
  />
</div>

<style>
  .inv-page { display: flex; flex-direction: column; gap: 1rem; }
  .inv-toolbar {
    display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between;
    gap: 0.625rem; padding: 0.75rem 1rem;
  }
  .inv-toolbar-left, .inv-toolbar-right {
    display: flex; flex-wrap: wrap; align-items: center; gap: 0.5rem;
  }
  .inv-toolbar-right { width: 100%; }
  @media (min-width: 640px) { .inv-toolbar-right { width: auto; } }
  .inv-title { margin: 0; font-size: 0.875rem; font-weight: 700; color: var(--ink); }
  :global(.inv-search) { flex: 1; min-width: 140px; }
  @media (min-width: 640px) { :global(.inv-search) { width: 15rem; flex: none; } }
  .inv-groups { display: flex; flex-direction: column; gap: 1rem; }
  .inv-group { overflow: hidden; }
  .inv-group-head {
    padding: 0.5rem 1rem; border-bottom: 1px solid var(--border-subtle);
    background: var(--surface-raised); font-size: 0.75rem; font-weight: 600; color: var(--ink-secondary);
  }
  .inv-grid { display: grid; grid-template-columns: 1fr; }
  @media (min-width: 640px) { .inv-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  @media (min-width: 1024px) { .inv-grid { grid-template-columns: repeat(3, minmax(0, 1fr)); } }
  .inv-cell {
    display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between;
    gap: 0.5rem; padding: 0.625rem 0.85rem;
    border-bottom: 1px solid var(--border-subtle);
    border-right: 1px solid var(--border-subtle);
  }
  @media (min-width: 640px) { .inv-cell { flex-wrap: nowrap; } }
  .inv-cell-main { display: flex; align-items: center; gap: 0.625rem; min-width: 0; }
  .inv-item-info { min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .inv-item-name { font-size: 0.75rem; font-weight: 600; color: var(--ink); }
  .inv-item-sub { display: flex; align-items: center; gap: 0.25rem; font-size: 0.6875rem; color: var(--ink-muted); min-width: 0; }
  .inv-item-sub strong { color: var(--ink); }
  .is-ok { color: var(--ok); }
  .inv-consumers { display: flex; flex-wrap: wrap; align-items: center; gap: 0.25rem; padding-top: 2px; }
  .inv-consumer-chip {
    display: inline-flex; align-items: center; gap: 0.25rem;
    padding: 1px 4px; border: 0; border-radius: 3px;
    background: var(--surface-subtle); color: var(--ink-secondary); font-size: 0.625rem;
  }
  .inv-consumer-chip:hover { color: var(--ink); text-decoration: underline; }
  .inv-consumer-name { max-width: 3.5rem; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .inv-consumer-cnt { color: var(--ink-muted); }
  .inv-more { font-size: 0.625rem; color: var(--ink-muted); }
  .inv-cell-ctrl { display: flex; align-items: center; gap: 0.25rem; flex-shrink: 0; }
  .inv-num { width: 4rem; text-align: right; font-weight: 600; background: var(--surface-subtle); }
</style>
