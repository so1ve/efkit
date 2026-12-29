<script lang="ts">
  import { Minus, Plus } from "@lucide/svelte";
  import type { CatalogItem } from "#lib/domains/planner/catalog";
  import type { ItemOperatorDemand } from "#lib/domains/planner/cost";
  import { operatorAtlasHref } from "#lib/routes";
  import { inventoryStore } from "#lib/stores/inventory.svelte";
  import InventoryQuickFillButton from "#lib/components/game/InventoryQuickFillButton.svelte";
  import EnemyAvatar from "#lib/components/game/EnemyAvatar.svelte";
  import ItemIconBox from "#lib/components/game/ItemIconBox.svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import UnitNumberInput from "#lib/components/ui/UnitNumberInput.svelte";
  import { getOperatorPicture } from "#lib/utils/assets/operators";
  import { matchBossIdsInText } from "#lib/components/game/enemy-avatar";

  let {
    title,
    items,
    demandByItem,
    operatorsByItem,
  }: {
    title: string;
    items: readonly CatalogItem[];
    demandByItem: Readonly<Record<string, number>>;
    operatorsByItem: Readonly<Record<string, ItemOperatorDemand[]>>;
  } = $props();

  function unitForItem(item: CatalogItem): string {
    if (item.id === "item_gold") return "万";
    if (item.category === "currency_exp") return "本";
    return "个";
  }

  function growLabel(kind: "crystal" | "fungus" | "mineral"): string {
    if (kind === "crystal") return "培养舱 晶植";
    if (kind === "fungus") return "培养舱 菌类";
    return "培养舱 矿物";
  }
</script>

<section class="ef-panel ef-panel--clip">
  <header class="ef-panel-head">
    <h2>{title}</h2>
  </header>
  <div class="inv-grid">
    {#each items as item (item.id)}
      {const owned = $derived(inventoryStore.items[item.id] ?? 0)}
      {const need = $derived(demandByItem[item.id] ?? 0)}
      {const deficit = $derived(Math.max(0, Math.ceil((need - owned) * 10) / 10))}
      {const unit = $derived(unitForItem(item))}
      {const consumers = $derived(operatorsByItem[item.id] ?? [])}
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
                  {growLabel(item.grow.kind)}
                {:else if item.dungeon}
                  {item.dungeon.dungeon}
                {:else}
                  {item.sourceHint ?? unit}
                {/if}
              </span>
            </div>
            {#if consumers.length > 0}
              <div class="inv-consumers">
                {#each consumers.slice(0, 3) as c (c.operatorId)}
                  {#if c.foresight}
                    {const fsPic = $derived(getOperatorPicture(c.portrait))}
                    <span
                      class="ef-badge inv-consumer-chip tabular-nums"
                      title="前瞻干员 {c.name} 需 {c.count}{unit}"
                    >
                      {#if fsPic}
                        <EnhancedImg picture={fsPic} alt="" class="inv-fs-av" />
                      {/if}
                      <span class="inv-consumer-name">{c.name}</span>
                      <span class="inv-consumer-cnt">×{c.count}</span>
                    </span>
                  {:else}
                    <a
                      href={operatorAtlasHref(c.operatorId)}
                      class="ef-chip-link inv-consumer-chip tabular-nums"
                      title="{c.name} 需 {c.count}{unit}（点击查看干员能力）"
                    >
                      <OperatorAvatar name={c.operatorId} size="xs" />
                      <span class="inv-consumer-name">{c.name}</span>
                      <span class="inv-consumer-cnt">×{c.count}</span>
                    </a>
                  {/if}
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
            onclick={() =>
              inventoryStore.setCount(
                item.id,
                Math.max(0, Math.round((owned - 1) * 10) / 10),
              )}
          >
            <Minus size={12} />
          </button>
          <UnitNumberInput
            value={owned}
            min={0}
            step={item.id === "item_gold" ? 0.1 : 1}
            integer={item.id !== "item_gold"}
            suffix={unit}
            placeholder="0"
            emptyWhenZero
            surface="subtle"
            commitMode="immediate"
            ariaLabel="库存 {item.name} ({unit})"
            class="inv-num-box"
            inputClass="inv-num-in"
            onchange={(v) => inventoryStore.setCount(item.id, v)}
          />
          <button
            type="button"
            class="ef-btn ef-btn--sm tabular-nums"
            aria-label="增加 10 {item.name}"
            title="+10 {unit}"
            onclick={() =>
              inventoryStore.setCount(
                item.id,
                Math.round((owned + 10) * 10) / 10,
              )}
          >
            <Plus size={11} />10
          </button>
          {#if need > 0}
            <InventoryQuickFillButton
              filled={deficit <= 0}
              fillAmount={need}
              itemName={item.name}
              onclick={() => inventoryStore.setCount(item.id, deficit <= 0 ? 0 : Math.ceil(need))}
            />
          {/if}
        </div>
      </div>
    {/each}
  </div>
</section>

<style>
  .inv-grid {
    display: grid;
    grid-template-columns: 1fr;
    margin-right: -1px;
    margin-bottom: -1px;
  }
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
  .inv-consumer-chip { font-size: 0.625rem; padding: 1px 4px 1px 2px; }
  :global(.inv-fs-av) { width: 1rem; height: 1rem; border-radius: var(--radius-xs); object-fit: cover; object-position: top; }
  .inv-consumer-name { max-width: 3.5rem; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .inv-consumer-cnt { color: var(--ink-muted); }
  .inv-more { font-size: 0.625rem; color: var(--ink-muted); }
  .inv-cell-ctrl { display: flex; align-items: center; gap: 0.25rem; flex-shrink: 0; }
  :global(.inv-num-box) { width: 4.75rem; }
  :global(.inv-num-in) { width: 2.85rem; }
</style>
