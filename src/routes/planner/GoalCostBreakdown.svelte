<script lang="ts">
  import { getPlannerCatalog } from "#lib/domains/planner/catalog";
  import { formatSkillLevel } from "#lib/domains/planner/constants";
  import type { GoalCostBreakdown } from "#lib/domains/planner/cost";
  import type { ResolvedUpgradeGoal } from "#lib/domains/planner/goal";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import { getItemPicture } from "#lib/utils/assets/items";
  import { formatWan } from "#lib/utils/format";

  let {
    resolved,
    cost,
    compact = false,
    onShowMore,
  }: {
    resolved: ResolvedUpgradeGoal;
    cost: GoalCostBreakdown;
    compact?: boolean;
    onShowMore?: () => void;
  } = $props();

  const catalog = $derived(getPlannerCatalog());
  const anySkillUp = $derived(
    resolved.targetSkills.some((t, i) => t > resolved.curSkills[i]),
  );
  const nodeParts = $derived(
    [
      resolved.includeTalents ? "天赋" : "",
      resolved.includeAttributes ? "属性" : "",
      resolved.includeBaseSkills ? "基建" : "",
    ].filter(Boolean),
  );

  const itemEntries = $derived(
    Object.entries(cost.items)
      .filter(([, cnt]) => cnt > 0)
      .sort((a, b) => {
        const ia = catalog.items[a[0]];
        const ib = catalog.items[b[0]];
        return (ib?.rarity ?? 0) - (ia?.rarity ?? 0) || b[1] - a[1];
      }),
  );
  const visibleItems = $derived(compact ? itemEntries.slice(0, 7) : itemEntries);
</script>

<div class={["gcb-wrap", !compact && "gcb-wrap--full"]}>
  <div class="gcb-top">
    {#if compact}
      <div class="gcb-tags">
        <span class="ef-badge tabular-nums">
          {anySkillUp ? `技能目标 ${resolved.targetSkills.map(formatSkillLevel).join(" / ")}` : "不升战斗技能"}
        </span>
        {#if nodeParts.length > 0}
          <span class="ef-badge">节点：{nodeParts.join("+")}</span>
        {/if}
        {#if !resolved.includeWeapon}
          <span class="ef-badge">不含武器</span>
        {/if}
      </div>
    {/if}

    <div class="gcb-exp tabular-nums">
      {#if !compact || cost.combatExp > 0}
        <span>{compact ? "作战" : "作战记录"} <strong>{formatWan(cost.combatExp)}</strong></span>
      {/if}
      {#if !compact || cost.cognitiveExp > 0}
        <span>{compact ? "认知" : "认知载体"} <strong>{formatWan(cost.cognitiveExp)}</strong></span>
      {/if}
      {#if resolved.includeWeapon && (!compact || cost.weaponExp > 0)}
        <span>{compact ? "武经" : "武器经验"} <strong>{formatWan(cost.weaponExp)}</strong></span>
      {/if}
      <span>折金票 <strong>{formatWan(cost.tcreds)}</strong></span>
    </div>
  </div>

  {#if visibleItems.length > 0}
    <div class="gcb-items">
      {#each visibleItems as [iid, cnt] (iid)}
        {const meta = $derived(catalog.items[iid])}
        {#if meta}
          <span class="gcb-chip tabular-nums" title={meta.name}>
            <EnhancedImg picture={getItemPicture(meta.icon)} alt={meta.name} class="gcb-ic" />
            <span class="gcb-name">{meta.name}</span>
            <strong>×{cnt}</strong>
          </span>
        {/if}
      {/each}
      {#if compact && itemEntries.length > 7 && onShowMore}
        <button type="button" class="ef-btn ef-btn--xs" onclick={onShowMore}>
          +{itemEntries.length - 7} 项材料
        </button>
      {/if}
    </div>
  {/if}
</div>

<style>
  .gcb-wrap { display: flex; flex-direction: column; gap: 0.5rem; font-size: 0.75rem; }
  .gcb-wrap--full { padding-top: 0.65rem; border-top: 1px solid var(--border-subtle); }
  .gcb-top { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.45rem; }
  .gcb-tags { display: flex; flex-wrap: wrap; gap: 0.35rem; }
  .gcb-exp { display: flex; flex-wrap: wrap; gap: 0.25rem 0.75rem; font-size: 0.6875rem; color: var(--ink-muted); }
  .gcb-exp strong { color: var(--ink); }
  .gcb-items { display: flex; flex-wrap: wrap; gap: 0.35rem; }
  .gcb-chip {
    display: inline-flex; align-items: center; gap: 0.25rem; height: 1.5rem; padding: 0 0.4rem;
    border-radius: 4px; border: 1px solid var(--border-subtle); background: var(--surface-subtle);
    font-size: 0.6875rem; color: var(--ink-secondary);
  }
  :global(.gcb-ic) { width: 1rem; height: 1rem; object-fit: contain; }
  .gcb-name { max-width: 5rem; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .gcb-chip strong { color: var(--ink); }
</style>
