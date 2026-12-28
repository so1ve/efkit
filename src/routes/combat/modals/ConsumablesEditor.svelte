<script lang="ts">
  import { Check, ChevronDown, Info, Sparkles, X } from "@lucide/svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import ResponsivePopover from "#lib/components/ui/ResponsivePopover.svelte";
  import SegmentedControl from "#lib/components/ui/SegmentedControl.svelte";
  import {
    getCombatCatalog,
    type CombatPrebattlePotion,
    type CombatTacticalItem,
    type PrebattlePotionCategory,
  } from "#lib/domains/combat/catalog";
  import {
    CONSUMABLE_EDITOR_LABELS,
    CONSUMABLE_LABELS as labels,
    formatPrebattlePotionEffects,
    formatTacticalItemRule,
    formatTacticalItemSummary,
    PREBATTLE_POTION_CATEGORY_LABELS,
  } from "#lib/i18n/combat-consumables";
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
  type ConsumableKind = "tactical" | "potion";
  let open = $state({ tactical: false, potion: false });
  let category = $state<Category>("all");

  const { tacticalItems, prebattlePotions } = getCombatCatalog();
  const equipped = $derived(combatStore.activeConsumablesBySlot[slotIndex]);
  const chargeReport = $derived(combatStore.activeSolution?.chargeBySlot.find((ch) => ch.slot === slotIndex));
  const tacticalEligible = $derived(chargeReport ? chargeReport.acceptsSpConvert : true);
  const slotAllAuto = $derived(
    equipped.prebattlePotionAuto && (!tacticalEligible || equipped.tacticalItemAuto),
  );
  const filteredPotions = $derived(category === "all"
    ? prebattlePotions
    : prebattlePotions.filter((item) => item.category === category));

  function select(kind: ConsumableKind, id: string | null, auto: boolean) {
    open[kind] = false;
    if (kind === "tactical") combatStore.setSlotTacticalItem(slotIndex, id, auto);
    else combatStore.setSlotPrebattlePotion(slotIndex, id, auto);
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

{#snippet potionFilters()}
  <div class="ce-filters">
    <SegmentedControl value={category} options={categories} ariaLabel={labels.filterCategories} onchange={(next) => (category = next)} />
  </div>
{/snippet}

{#snippet consumableRow(kind: ConsumableKind)}
  {const tactical = $derived(kind === "tactical")}
  {const copy = $derived(CONSUMABLE_EDITOR_LABELS[kind])}
  {const item = $derived(tactical ? equipped.tacticalItem : equipped.prebattlePotion)}
  {const isAuto = $derived(tactical ? equipped.tacticalItemAuto : equipped.prebattlePotionAuto)}
  {const isManual = $derived(!isAuto && Boolean(item))}
  {const emptyText = $derived(isAuto ? copy.autoEmpty : copy.empty)}
  {const emptySelected = $derived(!isAuto && !item)}
  {const quickDisabled = $derived(tactical && !tacticalEligible && !isAuto && !isManual)}
  <div class="ce-field">
    <strong>{copy.label}</strong>
    <div class="ce-controls">
      <div class={["ce-box", isManual && "is-locked", isAuto && "is-auto"]}>
        <ResponsivePopover
          bind:open={open[kind]}
          title={copy.label}
          showDesktopHeader={tactical}
          toolbar={tactical ? undefined : potionFilters}
          panelStyle={tactical ? "width: 19rem;" : "width: 22rem;"}
        >
          {#snippet trigger({ props })}
            <button {...props} type="button" class="ce-trigger" aria-label={`${copy.label} / ${item?.name ?? emptyText}`}>
              {#if item}{@render itemFace(item)}{:else}<span>{emptyText}</span>{/if}
              <ChevronDown size={13} class="ce-chevron" />
            </button>
          {/snippet}
          <div class="ce-options">
            <button
              type="button"
              class="ce-option is-auto"
              aria-pressed={isAuto}
              disabled={tactical && !tacticalEligible && !isAuto}
              onclick={() => select(kind, null, true)}
            >
              <span class="ce-option-label"><Sparkles size={13} />{labels.autoOption}</span>
              {#if isAuto}<Check size={14} />{/if}
            </button>
            <button type="button" class="ce-option" aria-pressed={emptySelected} onclick={() => select(kind, null, false)}>
              {copy.remove}
              {#if emptySelected}<Check size={14} />{/if}
            </button>
            {#each tactical ? tacticalItems : filteredPotions as option (option.id)}
              {const selected = $derived(isManual && item?.id === option.id)}
              {const recommended = $derived(isAuto && item?.id === option.id)}
              <button type="button" class="ce-option" aria-pressed={selected} onclick={() => select(kind, option.id, false)}>
                {@render itemFace(option)}
                {#if selected}
                  <Check size={14} />
                {:else if recommended}
                  <span class="ce-rec-tag">{labels.currentRecommended}</span>
                {/if}
              </button>
            {/each}
          </div>
        </ResponsivePopover>
        {#if isManual}
          <button
            type="button"
            class="ce-side-btn is-clear"
            aria-label={copy.clearManual}
            title={copy.clearManual}
            onclick={() => select(kind, null, false)}
          >
            <X size={12} />
          </button>
        {:else}
          <button
            type="button"
            class={["ce-side-btn", isAuto ? "is-auto" : "is-idle"]}
            aria-pressed={isAuto}
            aria-label={isAuto ? copy.disableAuto : copy.enableAuto}
            title={isAuto ? copy.disableAuto : copy.enableAuto}
            disabled={quickDisabled}
            onclick={() => select(kind, null, !isAuto)}
          >
            <Sparkles size={11} />
          </button>
        {/if}
      </div>
      {#if !tactical && item}
        <button type="button" class="ef-btn ef-btn--sm ce-action" onclick={() => combatStore.applyPrebattlePotionToSquad(item.id)}>
          {labels.syncPotion}
        </button>
      {/if}
    </div>
    {#if tactical}
      {#if equipped.tacticalItem}
        <p class="ce-rule">{formatTacticalItemRule(equipped.tacticalItem)}</p>
      {/if}
      {#if !tacticalEligible}
        <p class="ce-warning"><Info size={13} class="ce-warning-icon" />{labels.ineligible}</p>
      {/if}
    {/if}
  </div>
{/snippet}

<div class="ce-editor">
  <div class="ce-head">
    <strong>{labels.sectionTitle}</strong>
    <button
      type="button"
      class={["ef-btn ef-btn--xs ce-auto-toggle", slotAllAuto && "is-active"]}
      aria-pressed={slotAllAuto}
      onclick={() => combatStore.setSlotConsumablesAuto(slotIndex, !slotAllAuto, tacticalEligible)}
    >
      <Sparkles size={10} />{labels.autoOperator}
    </button>
  </div>
  {@render consumableRow("tactical")}
  {@render consumableRow("potion")}
</div>

<style>
  .ce-editor { display: grid; gap: 0.55rem; }
  .ce-head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.375rem; font-size: 0.75rem; }
  .ce-auto-toggle.is-active { border-color: var(--auto-border); background: var(--auto-bg); color: var(--auto); }
  .ce-field { display: grid; min-width: 0; gap: 0.25rem; font-size: 0.75rem; }
  .ce-controls { display: flex; align-items: center; gap: 0.25rem; }
  .ce-trigger, .ce-option {
    display: flex; min-width: 0; align-items: center; gap: 0.4rem;
    min-height: 2rem; border: 1px solid var(--border); border-radius: 4px;
    padding: 0.25rem 0.45rem; font-size: 0.75rem; text-align: left; color: var(--ink);
  }
  .ce-box {
    display: flex; flex: 1; align-items: stretch; min-width: 0;
    border: 1px solid var(--border); border-radius: 4px; background: var(--surface-subtle);
  }
  .ce-box.is-auto { border-style: dashed; border-color: var(--auto-border); background: var(--auto-bg); }
  .ce-box.is-locked { border-color: var(--accent); background: var(--accent-bg); }
  .ce-trigger { flex: 1; border: 0; background: transparent; }
  .ce-side-btn {
    display: grid; flex: 0 0 2rem; place-items: center; padding: 0;
    border: 0; border-left: 1px solid var(--border);
    border-radius: 0 3px 3px 0; background: transparent; color: var(--ink-muted);
  }
  .ce-side-btn.is-auto {
    border-left-color: color-mix(in srgb, var(--auto-border) 70%, transparent);
    color: var(--auto);
  }
  .ce-side-btn.is-idle:hover:not(:disabled) { color: var(--auto); }
  .ce-side-btn.is-clear {
    border-left-color: color-mix(in srgb, var(--accent) 55%, transparent);
    color: var(--ink-secondary);
  }
  .ce-side-btn.is-clear:hover { color: var(--ink); }
  .ce-side-btn:disabled { opacity: 0.4; cursor: not-allowed; }
  .ce-trigger:hover, .ce-trigger[aria-expanded="true"], .ce-side-btn:hover:not(:disabled) { background: color-mix(in srgb, var(--ink) 6%, transparent); }
  .ce-trigger:focus-visible, .ce-side-btn:focus-visible { outline: 2px solid var(--ink); outline-offset: -2px; }
  .ce-rec-tag {
    flex-shrink: 0; border-radius: 3px; border: 1px dashed var(--auto-border);
    background: var(--auto-bg); padding: 1px 4px; font-size: 0.625rem; font-weight: 600; color: var(--auto);
  }
  .ce-action { flex-shrink: 0; min-height: 2rem; white-space: nowrap; }
  .ce-options { display: grid; gap: 2px; }
  .ce-option { width: 100%; justify-content: space-between; border-color: transparent; background: transparent; }
  .ce-option:hover:not(:disabled) { background: var(--surface-subtle); }
  .ce-option:disabled { opacity: 0.45; cursor: not-allowed; }
  .ce-option[aria-pressed="true"] { border-color: var(--accent); background: var(--accent-bg); }
  .ce-option.is-auto { color: var(--auto); }
  .ce-option.is-auto[aria-pressed="true"] { border-color: var(--auto-border); background: var(--auto-bg); }
  .ce-option-label { display: flex; align-items: center; gap: 0.4rem; }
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
