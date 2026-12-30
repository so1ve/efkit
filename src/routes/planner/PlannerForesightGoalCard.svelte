<script lang="ts">
  import { Trash2 } from "@lucide/svelte";
  import WeaponEssenceBar from "#lib/components/game/WeaponEssenceBar.svelte";
  import WeaponSourceBadge from "#lib/components/game/WeaponSourceBadge.svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import SegmentedControl, { type SegmentedOption } from "#lib/components/ui/SegmentedControl.svelte";
  import {
    getEssenceCatalog,
    getEssenceWeapon,
    hasUnreleasedTerm,
    termName,
  } from "#lib/domains/essence/catalog";
  import {
    getForesightOperator,
    getForesightWeapon,
    getPlannerCatalog,
    type ForesightWeaponCatalog,
  } from "#lib/domains/planner/catalog";
  import {
    FORESIGHT_STAGES,
    type ForesightStageId,
  } from "#lib/domains/planner/constants";
  import { computeForesightGoalCost } from "#lib/domains/planner/cost";
  import type { ForesightGoal } from "#lib/domains/planner/goal";
  import { essenceStore } from "#lib/stores/essence.svelte";
  import { plannerStore } from "#lib/stores/planner.svelte";
  import { getItemPicture } from "#lib/utils/assets/items";
  import { getOperatorPicture } from "#lib/utils/assets/operators";
  import { getWeaponPicture } from "#lib/utils/assets/weapons";
  import { formatWan, rarityColorVar } from "#lib/utils/format";
  import { usePlannerUi } from "./context";

  const STAGE_OPTIONS: readonly SegmentedOption<ForesightStageId>[] = FORESIGHT_STAGES.map(
    (st) => ({
      value: st.id,
      label: st.label,
      title: st.hint,
    }),
  );

  let { goal }: { goal: ForesightGoal } = $props();

  const ui = usePlannerUi();
  let expandedItems = $state(false);

  const catalog = $derived(getPlannerCatalog());
  const op = $derived(getForesightOperator(goal.charId));
  const opPic = $derived(op ? getOperatorPicture(op.portrait) : undefined);
  const linkedWeapons = $derived.by(() => {
    if (!op) return [] as ForesightWeaponCatalog[];
    const list: ForesightWeaponCatalog[] = [];
    for (const wid of op.weaponIds) {
      const w = getForesightWeapon(wid);
      if (w) list.push(w);
    }
    return list;
  });
  const selectedWeapon = $derived(
    goal.weaponId ? getForesightWeapon(goal.weaponId) : undefined,
  );
  const cost = $derived(computeForesightGoalCost(goal));
  const itemEntries = $derived(
    Object.entries(cost.items)
      .filter(([, cnt]) => cnt > 0)
      .sort((a, b) => {
        const ia = catalog.items[a[0]];
        const ib = catalog.items[b[0]];
        return (ib?.rarity ?? 0) - (ia?.rarity ?? 0) || b[1] - a[1];
      }),
  );
  const visibleItems = $derived(expandedItems ? itemEntries : itemEntries.slice(0, 7));

  const essenceCatalog = $derived(getEssenceCatalog());
  const essenceWeapon = $derived(
    goal.includeWeapon && goal.weaponId
      ? getEssenceWeapon(essenceCatalog, goal.weaponId)
      : undefined,
  );
  const unfarmableWeapon = $derived(
    goal.includeWeapon && goal.weaponId && !essenceWeapon
      ? essenceCatalog.unfarmableForesightWeapons[goal.weaponId]
      : undefined,
  );
  const essenceStop = $derived(
    essenceWeapon ? ui.getEssenceStop(essenceWeapon.id) : null,
  );
  const essenceGraduated = $derived(
    essenceWeapon ? ui.essenceGradSet.has(essenceWeapon.id) : false,
  );
  const inEssenceList = $derived(
    essenceWeapon ? ui.essenceSelectedSet.has(essenceWeapon.id) : false,
  );
</script>

{#if op}
  <section
    data-testid="planner-foresight-card-{goal.charId}"
    class={["ef-panel ef-panel--clip pfc-card", !goal.enabled && "is-disabled"]}
  >
    <header class="ef-panel-head">
      <div class="pfc-id">
        <input
          type="checkbox"
          checked={goal.enabled}
          aria-label="计入前瞻干员 {op.name} 预囤目标"
          onchange={(e) =>
            plannerStore.updateForesightGoal(goal.charId, {
              enabled: e.currentTarget.checked,
            })}
        />

        {#if opPic}
          <span class="pfc-avatar">
            <EnhancedImg picture={opPic} alt={op.name} class="pfc-avatar-img" />
          </span>
        {/if}

        <div class="pfc-name-line">
          <strong class="pfc-name">{op.name}</strong>
          <span class="pfc-rarity tabular-nums" style:color={rarityColorVar(op.rarity)}>
            {op.rarity}★
          </span>
          <span class="ef-badge ef-badge--accent">前瞻</span>
          {#if goal.includeWeapon && selectedWeapon}
            <span class="ef-badge">
              <EnhancedImg
                picture={getWeaponPicture(selectedWeapon.icon)}
                alt={selectedWeapon.name}
                class="pfc-wpn-ic"
              />
              <span>{selectedWeapon.name}</span>
            </span>
          {/if}
        </div>
      </div>

      <div class="pfc-actions">
        <SegmentedControl
          size="xs"
          tone="accent"
          value={goal.stage}
          options={STAGE_OPTIONS}
          ariaLabel="{op.name} 培养期望档位"
          onchange={(stage) =>
            plannerStore.updateForesightGoal(goal.charId, { stage })}
        />

        <span class="pfc-sanity tabular-nums">
          约 <strong class="font-display-num">{Math.ceil(cost.sanityEquiv)}</strong> 理智
        </span>

        <button
          type="button"
          class="ef-btn ef-btn--sm ef-btn--icon ef-btn--ghost"
          aria-label="移除前瞻目标 {op.name}"
          onclick={() => plannerStore.removeForesightGoal(goal.charId)}
        >
          <Trash2 size={14} />
        </button>
      </div>
    </header>

    <div class="pfc-body">
      <div class="pfc-top">
        {#if linkedWeapons.length > 0}
          <div class="pfc-wpn-row">
            <label class="pfc-wpn-toggle">
              <input
                type="checkbox"
                checked={goal.includeWeapon}
                onchange={(e) =>
                  plannerStore.updateForesightGoal(goal.charId, {
                    includeWeapon: e.currentTarget.checked,
                  })}
              />
              <span>关联武器</span>
            </label>
            {#each linkedWeapons as w (w.id)}
              {const active = $derived(goal.includeWeapon && goal.weaponId === w.id)}
              <button
                type="button"
                aria-pressed={active}
                class={["ef-btn ef-btn--xs", active && "ef-btn--accent"]}
                onclick={() =>
                  plannerStore.updateForesightGoal(goal.charId, {
                    includeWeapon: true,
                    weaponId: w.id,
                  })}
              >
                <EnhancedImg
                  picture={getWeaponPicture(w.icon)}
                  alt=""
                  class="pfc-wpn-ic"
                />
                <span>{w.name}</span>
                <WeaponSourceBadge source={w.obtainSource} compact />
              </button>
            {/each}
          </div>
        {/if}

        <div class="pfc-exp tabular-nums">
          {#if cost.combatExp > 0}
            <span>作战 <strong>{formatWan(cost.combatExp)}</strong></span>
          {/if}
          {#if cost.cognitiveExp > 0}
            <span>认知 <strong>{formatWan(cost.cognitiveExp)}</strong></span>
          {/if}
          {#if goal.includeWeapon && cost.weaponExp > 0}
            <span>武经 <strong>{formatWan(cost.weaponExp)}</strong></span>
          {/if}
          <span>折金票 <strong>{formatWan(cost.tcreds)}</strong></span>
        </div>
      </div>

      {#if visibleItems.length > 0}
        <div class="pfc-items">
          {#each visibleItems as [iid, cnt] (iid)}
            {const meta = $derived(catalog.items[iid])}
            {#if meta}
              <span class="pfc-chip tabular-nums" title={meta.name}>
                <EnhancedImg picture={getItemPicture(meta.icon)} alt={meta.name} class="pfc-ic" />
                <span class="pfc-item-name">{meta.name}</span>
                <strong>×{cnt}</strong>
              </span>
            {/if}
          {/each}
          {#if itemEntries.length > 7}
            <button
              type="button"
              class="ef-btn ef-btn--xs"
              onclick={() => (expandedItems = !expandedItems)}
            >
              {expandedItems ? "收起材料" : `+${itemEntries.length - 7} 项材料`}
            </button>
          {/if}
        </div>
      {/if}

      {#if essenceWeapon}
        <WeaponEssenceBar
          weapon={essenceWeapon}
          stop={essenceStop}
          graduated={essenceGraduated}
          {inEssenceList}
          onToggleGraduated={() => essenceStore.toggleGraduated(essenceWeapon.id)}
          onToggleInEssenceList={() => essenceStore.toggleSelected(essenceWeapon.id)}
        />
      {:else if unfarmableWeapon}
        <div class="pfc-unfarmable">
          <span class="ef-badge">暂不可预刷基质</span>
          <span>
            {unfarmableWeapon.name}（{unfarmableWeapon.terms.map(termName).join(" + ")}）{hasUnreleasedTerm(unfarmableWeapon.terms) ? "含未实装词条" : "暂无对应淤积点"}
          </span>
        </div>
      {/if}
    </div>
  </section>
{/if}

<style>
  .pfc-card { transition: opacity var(--motion-fast) ease; }
  .pfc-card.is-disabled { opacity: 0.55; }
  .pfc-id { display: flex; align-items: center; gap: 0.45rem; min-width: 0; }
  .pfc-avatar {
    display: inline-flex; width: 2rem; height: 2rem; border-radius: var(--radius-sm);
    overflow: hidden; background: var(--surface-subtle); flex-shrink: 0;
  }
  :global(.pfc-avatar-img) { width: 100%; height: 100%; object-fit: cover; object-position: top; display: block; }
  .pfc-name-line { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem; min-width: 0; }
  .pfc-name { font-size: 0.875rem; font-weight: 600; color: var(--ink); }
  .pfc-rarity { font-size: 0.6875rem; font-weight: 700; }
  :global(.pfc-wpn-ic) { width: 0.875rem; height: 0.875rem; object-fit: contain; }
  .pfc-actions { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem; }
  .pfc-sanity { font-size: 0.72rem; color: var(--ink-muted); margin-left: 0.15rem; }
  .pfc-sanity strong { font-size: 1rem; color: var(--ink); }
  .pfc-body { padding: 0.625rem 0.875rem; display: flex; flex-direction: column; gap: 0.5rem; }
  .pfc-top { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.45rem; }
  .pfc-wpn-row { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem; }
  .pfc-wpn-toggle { display: inline-flex; align-items: center; gap: 0.3rem; font-size: 0.6875rem; font-weight: 600; color: var(--ink-secondary); cursor: pointer; }
  .pfc-exp { display: flex; flex-wrap: wrap; gap: 0.25rem 0.75rem; font-size: 0.6875rem; color: var(--ink-muted); }
  .pfc-exp strong { color: var(--ink); }
  .pfc-items { display: flex; flex-wrap: wrap; gap: 0.35rem; }
  .pfc-chip {
    display: inline-flex; align-items: center; gap: 0.25rem; height: 1.5rem; padding: 0 0.4rem;
    border-radius: var(--radius-sm); border: 1px solid var(--border-subtle); background: var(--surface-subtle);
    font-size: 0.6875rem; color: var(--ink-secondary);
  }
  :global(.pfc-ic) { width: 1rem; height: 1rem; object-fit: contain; }
  .pfc-item-name { max-width: 5rem; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .pfc-chip strong { color: var(--ink); }
  .pfc-unfarmable {
    display: flex; flex-wrap: wrap; align-items: center; gap: 0.4rem;
    padding: 0.375rem 0.625rem; border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
    background: color-mix(in srgb, var(--surface-subtle) 65%, transparent);
    font-size: 0.6875rem; color: var(--ink-muted);
  }
</style>
