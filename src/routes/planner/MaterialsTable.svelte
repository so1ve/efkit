<script lang="ts">
  import { toast } from "svelte-sonner";
  import EnemyAvatar from "#lib/components/game/EnemyAvatar.svelte";
  import { matchBossIdsInText } from "#lib/components/game/enemy-avatar";
  import ItemIconBox from "#lib/components/game/ItemIconBox.svelte";
  import InventoryQuickFillButton from "#lib/components/game/InventoryQuickFillButton.svelte";
  import type { MaterialRequirementRow } from "#lib/domains/planner/summary";
  import { inventoryStore } from "#lib/stores/inventory.svelte";
  import { usePlannerUi } from "./context";

  const ui = usePlannerUi();
  const summary = $derived(ui.summary);

  const CURRENCY_STAGE_LABEL: Record<string, string> = {
    item_expcard_stage1_high: "协议空间 干员经验（噩梦昭显之地）",
    item_expcard_stage2_high: "协议空间 干员经验（噩梦昭显之地）",
    item_weapon_expcard_high: "协议空间 武器经验（铳匠们的埋骨冢）",
    item_gold: "协议空间 钱币收集（金币之祝）",
  };

  let onlyMissing = $state(false);

  const allRows = $derived([
    ...summary.materials.currencyExp,
    ...summary.materials.growCabin,
    ...summary.materials.dungeon,
    ...summary.materials.rare,
  ]);
  const missingCount = $derived(allRows.filter((r) => r.net > 0).length);

  const groups = $derived(
    (
      [
        ["经验与折金票", summary.materials.currencyExp],
        ["帝江号培养舱质料", summary.materials.growCabin],
        ["协议空间常规素材", summary.materials.dungeon],
        ["危境再现与高阶专精素材", summary.materials.rare],
      ] as const
    )
      .map(([title, rows]) => ({
        title,
        rows: onlyMissing ? rows.filter((r) => r.net > 0) : rows,
      }))
      .filter((g) => g.rows.length > 0),
  );

  function getSubText(row: MaterialRequirementRow): { text: string; warn: boolean } {
    const { item, net, runs, sanity, growDays } = row;
    const done = net <= 0;
    if (item.category === "currency_exp") {
      const st = CURRENCY_STAGE_LABEL[item.id] ?? "协议空间";
      const note = item.id === "item_gold" ? "单位：万" : "1 本 = 1 万经验";
      return {
        text:
          !done && runs != null && runs > 0 && sanity != null
            ? `${st} / 约 ${Math.ceil(runs)} 把 (${Math.ceil(sanity)} 理智) / ${note}`
            : `${st} / ${note}`,
        warn: false,
      };
    }
    if (item.category === "grow_cabin" && item.grow) {
      const kind =
        item.grow.kind === "crystal"
          ? "培养舱 晶植"
          : item.grow.kind === "fungus"
            ? "培养舱 菌类"
            : "培养舱 矿物";
      if (done) return { text: kind, warn: false };
      if (row.growStatus === "insufficient_level") {
        return { text: `${kind} / 需 Lv.${row.requiredGrowLevel ?? item.grow.cabinLevel} 培养舱`, warn: true };
      }
      if (row.growStatus === "unassigned_plots") {
        return { text: `${kind} / 未分配地块`, warn: true };
      }
      if (row.growStatus === "zero_output") {
        return { text: `${kind} / 当前排班 0 产出`, warn: true };
      }
      if (row.growStatus === "unsolved" || growDays == null) {
        return { text: `${kind} / 待计算排班`, warn: false };
      }
      return { text: `${kind} / 约 ${growDays.toFixed(1)} 天`, warn: false };
    }
    if (runs != null && runs > 0 && sanity != null) {
      const st = item.dungeon?.dungeon ?? (item.boss ? `${item.boss.bossStage}（深潜）` : "危境再现");
      return { text: `${st} / 约 ${Math.ceil(runs)} 把 (${Math.ceil(sanity)} 理智)`, warn: false };
    }
    if (item.dungeon) return { text: item.dungeon.dungeon, warn: false };
    if (item.boss) return { text: `${item.boss.bossStage} / ${item.boss.altStage}`, warn: false };
    return { text: item.sourceHint ?? "", warn: false };
  }

  function clearInventory() {
    inventoryStore.replaceAll({}, true);
    toast.info("已清空材料仓库库存", {
      action: { label: "撤销", onClick: () => inventoryStore.undo() },
    });
  }
</script>

<div class="mt-bar">
  <label class="mt-check">
    <input type="checkbox" bind:checked={onlyMissing} />
    <span>只看未齐</span>
  </label>
  <div class="mt-bar-acts">
    <a href="/inventory?vision=1" class="mt-link">截图录入</a>
    <a href="/inventory" class="mt-link">材料仓库</a>
    {#if inventoryStore.trackedCount > 0}
      <button type="button" class="mt-clear" onclick={clearInventory}>清空库存</button>
    {/if}
  </div>
</div>

{#if allRows.length === 0}
  <div class="ef-empty mt-empty">当前队列暂无材料需求。</div>
{:else if groups.length === 0 && onlyMissing && missingCount === 0}
  <div class="mt-all-ok">所有目标所需材料均已齐备！</div>
{:else}
  {#each groups as group (group.title)}
    <div>
      <div class="mt-group-head">
        <span>{group.title}</span>
        <span>已有库存</span>
      </div>
      <div class="mt-list">
        {#each group.rows as row (row.item.id)}
          {const done = $derived(row.net <= 0)}
          {const sub = $derived(getSubText(row))}
          <div class={["mt-row", done && "is-done"]}>
            <ItemIconBox icon={row.item.icon} name={row.item.name} rarity={row.item.rarity} />
            <div class="mt-info">
              <div class="mt-top">
                <span class="ef-trunc mt-name">{row.item.name}</span>
                {#if done}
                  <span class="ef-badge ef-badge--ok">已齐</span>
                {:else}
                  <span class="mt-net tabular-nums">缺 {row.net}{row.unit}</span>
                {/if}
                <span class="mt-muted tabular-nums">/ 需 {row.gross}{row.unit}</span>
              </div>
              {#if sub.text}
                <div class={["mt-sub tabular-nums", sub.warn && "is-warn"]}>
                  {#if row.item.boss}
                    {#each matchBossIdsInText(row.item.boss.bossStage) as bid (bid)}
                      <EnemyAvatar enemyId={bid} size="xs" />
                    {/each}
                  {/if}
                  <span class="ef-trunc">{sub.text}</span>
                </div>
              {/if}
            </div>
            <div class="mt-ctrl">
              <input
                type="number"
                min={0}
                step={row.item.id === "item_gold" ? 0.1 : 1}
                aria-label="已有 {row.item.name} ({row.unit})"
                value={row.owned > 0 ? row.owned : ""}
                placeholder="0"
                class="ef-input mt-num tabular-nums"
                oninput={(e) =>
                  inventoryStore.setCount(
                    row.item.id,
                    Math.max(0, Number(e.currentTarget.value) || 0),
                  )}
              />
              <InventoryQuickFillButton
                filled={done}
                fillAmount={row.gross}
                itemName={row.item.name}
                onclick={() =>
                  inventoryStore.setCount(row.item.id, done ? 0 : Math.ceil(row.gross))}
              />
            </div>
          </div>
        {/each}
      </div>
    </div>
  {/each}
{/if}

<style>
  .mt-bar { display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; padding: 0.45rem 0.875rem; border-bottom: 1px solid var(--border-subtle); }
  .mt-check { display: inline-flex; align-items: center; gap: 0.3rem; font-size: 0.6875rem; color: var(--ink-secondary); cursor: pointer; }
  .mt-bar-acts { display: inline-flex; align-items: center; gap: 0.625rem; }
  .mt-link { color: var(--ink-secondary); font-size: 0.6875rem; font-weight: 500; }
  .mt-link:hover { color: var(--ink); text-decoration: underline; }
  .mt-clear { border: 0; padding: 0; background: transparent; color: var(--ink-muted); font-size: 0.6875rem; }
  .mt-clear:hover { color: var(--danger); text-decoration: underline; }
  .mt-empty { margin: 0.875rem; }
  .mt-all-ok { padding: 1.5rem; text-align: center; font-size: 0.75rem; font-weight: 600; color: var(--ok); }
  .mt-group-head { display: flex; justify-content: space-between; padding: 0.375rem 0.875rem; background: color-mix(in srgb, var(--surface-subtle) 75%, transparent); font-size: 0.6875rem; font-weight: 600; color: var(--ink-muted); }
  .mt-list { display: flex; flex-direction: column; }
  .mt-row { display: flex; align-items: center; gap: 0.625rem; padding: 0.5rem 0.875rem; border-top: 1px solid var(--border-subtle); }
  .mt-row.is-done { opacity: 0.6; }
  .mt-info { flex: 1; min-width: 0; }
  .mt-top { display: flex; align-items: center; gap: 0.35rem; font-size: 0.75rem; }
  .mt-name { font-weight: 600; color: var(--ink); }
  .mt-net { flex-shrink: 0; font-size: 0.6875rem; font-weight: 600; color: var(--ink); }
  .mt-muted { font-size: 0.6875rem; color: var(--ink-muted); }
  .mt-sub { display: flex; align-items: center; gap: 0.25rem; font-size: 0.6875rem; color: var(--ink-muted); }
  .mt-sub.is-warn { color: var(--warn); font-weight: 500; }
  .mt-ctrl { display: flex; align-items: center; gap: 0.25rem; flex-shrink: 0; }
  .mt-num { width: 4rem; text-align: right; font-weight: 600; background: var(--surface-subtle); }
</style>
