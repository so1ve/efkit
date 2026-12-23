<script lang="ts">
  import { Check, ChevronDown, Info, X } from "@lucide/svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import ResponsivePopover from "#lib/components/ui/ResponsivePopover.svelte";
  import SegmentedControl from "#lib/components/ui/SegmentedControl.svelte";
  import {
    formatPrebattlePotionEffects,
    formatTacticalItemRule,
    formatTacticalItemSummary,
    getCombatCatalog,
    PREBATTLE_POTION_CATEGORY_LABELS,
    type CombatPrebattlePotion,
    type CombatTacticalItem,
    type PrebattlePotionCategory,
  } from "#lib/domains/combat/catalog";
  import { CONSUMABLE_LABELS as labels } from "#lib/i18n/combat-consumables";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { getItemPicture } from "#lib/utils/assets/items";
  import { rarityColorVar } from "#lib/utils/format";

  type Category = "all" | PrebattlePotionCategory;
  const categories: { value: Category; label: string }[] = [
    { value: "all", label: labels.allCategories },
    ...(Object.entries(PREBATTLE_POTION_CATEGORY_LABELS) as [PrebattlePotionCategory, string][])
      .map(([value, label]) => ({ value, label })),
  ];

  let { slotIndex }: { slotIndex: number } = $props();
  let tacticalOpen = $state(false);
  let potionOpen = $state(false);
  let category = $state<Category>("all");

  const { tacticalItems, prebattlePotions } = getCombatCatalog();
  const equipped = $derived(combatStore.activeConsumablesBySlot[slotIndex]);
  const chargeReport = $derived(combatStore.activeSolution?.chargeBySlot.find((ch) => ch.slot === slotIndex));
  const filteredPotions = $derived(category === "all"
    ? prebattlePotions
    : prebattlePotions.filter((item) => item.category === category));

  function selectTactical(id: string | null) {
    tacticalOpen = false;
    combatStore.updateSlot(slotIndex, { tacticalItemId: id });
  }

  function selectPotion(id: string | null) {
    potionOpen = false;
    combatStore.updateSlot(slotIndex, { prebattlePotionId: id });
  }
</script>

{#snippet itemFace(item: CombatTacticalItem | CombatPrebattlePotion)}
  <span class="ce-icon" style:--item-rarity={rarityColorVar(item.rarity)}>
    <EnhancedImg picture={getItemPicture(item.icon)} class="ce-img" />
  </span>
  <span class="ce-item-text">
    <strong>{item.name}</strong>
    <span class="ce-effects">
      {#each "category" in item ? formatPrebattlePotionEffects(item) : [formatTacticalItemSummary(item)] as effect (effect)}
        <small>{effect}</small>
      {/each}
    </span>
  </span>
{/snippet}

<div class="ce-editor">
  <div class="ce-field">
    <strong>{labels.tactical}</strong>
    <div class="ce-controls">
      <ResponsivePopover bind:open={tacticalOpen} title={labels.tactical} showDesktopHeader panelStyle="width: 19rem;">
        {#snippet trigger({ props })}
          <button {...props} type="button" class="ce-trigger" aria-label="{labels.tactical} / {equipped.tacticalItem?.name ?? labels.noTactical}">
            {#if equipped.tacticalItem}{@render itemFace(equipped.tacticalItem)}{:else}<span>{labels.noTactical}</span>{/if}
            <ChevronDown size={13} class="ce-chevron" />
          </button>
        {/snippet}
        <div class="ce-options">
          <button type="button" class="ce-option" aria-pressed={!equipped.tacticalItem} onclick={() => selectTactical(null)}>
            {labels.removeTactical}
            {#if !equipped.tacticalItem}<Check size={14} />{/if}
          </button>
          {#each tacticalItems as item (item.id)}
            <button type="button" class="ce-option" aria-pressed={equipped.tacticalItem?.id === item.id} onclick={() => selectTactical(item.id)}>
              {@render itemFace(item)}
              {#if equipped.tacticalItem?.id === item.id}<Check size={14} />{/if}
            </button>
          {/each}
        </div>
      </ResponsivePopover>
      {#if equipped.tacticalItem}
        <button type="button" class="ef-btn ef-btn--sm ef-btn--icon ce-action" aria-label={labels.clearTactical} title={labels.clearTactical} onclick={() => selectTactical(null)}>
          <X size={14} />
        </button>
      {/if}
    </div>
    {#if equipped.tacticalItem}
      <p class="ce-rule">{formatTacticalItemRule(equipped.tacticalItem)}</p>
    {/if}
    {#if chargeReport && !chargeReport.acceptsSpConvert}
      <p class="ce-warning"><Info size={13} class="ce-warning-icon" />{labels.ineligible}</p>
    {/if}
  </div>

  <div class="ce-field">
    <strong>{labels.potion}</strong>
    <div class="ce-controls">
      <ResponsivePopover bind:open={potionOpen} title={labels.potion} panelStyle="width: 22rem;">
        {#snippet trigger({ props })}
          <button {...props} type="button" class="ce-trigger" aria-label="{labels.potion} / {equipped.prebattlePotion?.name ?? labels.noPotion}">
            {#if equipped.prebattlePotion}{@render itemFace(equipped.prebattlePotion)}{:else}<span>{labels.noPotion}</span>{/if}
            <ChevronDown size={13} class="ce-chevron" />
          </button>
        {/snippet}
        {#snippet toolbar()}
          <div class="ce-filters">
            <SegmentedControl value={category} options={categories} ariaLabel={labels.filterCategories} onchange={(next) => (category = next)} />
          </div>
        {/snippet}
        <div class="ce-options">
          <button type="button" class="ce-option" aria-pressed={!equipped.prebattlePotion} onclick={() => selectPotion(null)}>
            {labels.removePotion}
            {#if !equipped.prebattlePotion}<Check size={14} />{/if}
          </button>
          {#each filteredPotions as item (item.id)}
            <button type="button" class="ce-option" aria-pressed={equipped.prebattlePotion?.id === item.id} onclick={() => selectPotion(item.id)}>
              {@render itemFace(item)}
              {#if equipped.prebattlePotion?.id === item.id}<Check size={14} />{/if}
            </button>
          {/each}
        </div>
      </ResponsivePopover>
      {#if equipped.prebattlePotion}
        <button type="button" class="ef-btn ef-btn--sm ef-btn--icon ce-action" aria-label={labels.clearPotion} title={labels.clearPotion} onclick={() => selectPotion(null)}>
          <X size={14} />
        </button>
        <button type="button" class="ef-btn ef-btn--sm ce-action" onclick={() => combatStore.applyPrebattlePotionToSquad(equipped.prebattlePotion?.id ?? null)}>
          {labels.syncPotion}
        </button>
      {/if}
    </div>
  </div>
</div>

<style>
  .ce-editor { display: grid; gap: 0.55rem; }
  .ce-field { display: grid; min-width: 0; gap: 0.25rem; font-size: 0.75rem; }
  .ce-controls { display: flex; align-items: center; gap: 0.25rem; }
  .ce-trigger, .ce-option {
    display: flex; min-width: 0; align-items: center; gap: 0.4rem;
    min-height: 2rem; border: 1px solid var(--border); border-radius: 4px;
    padding: 0.25rem 0.45rem; font-size: 0.75rem; text-align: left; color: var(--ink);
  }
  .ce-trigger { flex: 1; background: var(--surface-subtle); }
  .ce-trigger:hover, .ce-trigger[aria-expanded="true"] { border-color: var(--border-strong); }
  .ce-action { flex-shrink: 0; min-height: 2rem; white-space: nowrap; }
  .ce-options { display: grid; gap: 2px; }
  .ce-option { width: 100%; justify-content: space-between; border-color: transparent; background: transparent; }
  .ce-option:hover { background: var(--surface-subtle); }
  .ce-option[aria-pressed="true"] { border-color: var(--accent); background: var(--accent-bg); }
  .ce-icon {
    display: grid; width: 1.75rem; height: 1.75rem; flex-shrink: 0; place-items: center;
    overflow: hidden; border-radius: 3px; border-bottom: 2px solid var(--item-rarity);
    background: var(--surface-subtle);
  }
  .ce-icon :global(.ce-img) { display: block; width: 1.5rem; height: 1.5rem; object-fit: contain; }
  .ce-item-text { display: grid; flex: 1; min-width: 0; gap: 2px; }
  .ce-effects { display: flex; flex-wrap: wrap; gap: 2px 0.25rem; }
  .ce-effects small { border-radius: 3px; background: var(--surface); padding: 0 0.25rem; color: var(--ink-secondary); }
  .ce-filters :global(.seg-item) { padding-inline: 0.32rem; }
  :global(.ce-chevron) { margin-left: auto; flex-shrink: 0; color: var(--ink-muted); }
  .ce-rule, .ce-warning { margin: 0; font-size: 0.6875rem; color: var(--ink-secondary); }
  .ce-warning { display: flex; align-items: flex-start; gap: 0.3rem; color: var(--warn); }
  :global(.ce-warning-icon) { flex-shrink: 0; margin-top: 1px; }
</style>
