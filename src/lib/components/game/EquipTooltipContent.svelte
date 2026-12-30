<script lang="ts">
  import { Lock, Sparkles } from "@lucide/svelte";
  import {
    getCombatCatalog,
    isCombatCatalogLoaded,
    type CombatT4Equip,
  } from "#lib/domains/combat/catalog";
  import { equipStatChipClass, getEquipStatChips } from "./equip-helpers";
  import EquipThumb from "./EquipThumb.svelte";

  const SLOT_LABELS = ["护甲", "护手", "配件 1", "配件 2"] as const;
  const PART_MAP = [0, 1, 2, 2] as const;

  let {
    eq,
    slotIndex,
    activeSuitId = null,
    forge = 3,
    mainLabel = "主能力",
    subLabel = "副能力",
    isAutoScope = false,
    isLocked = false,
  }: {
    eq: CombatT4Equip | undefined;
    slotIndex: number;
    activeSuitId?: string | null;
    forge?: number;
    mainLabel?: string;
    subLabel?: string;
    isAutoScope?: boolean;
    isLocked?: boolean;
  } = $props();

  const part = $derived(PART_MAP[slotIndex] ?? 2);
  const slotLabel = $derived(SLOT_LABELS[slotIndex] ?? "配件");
  const chips = $derived(getEquipStatChips(eq, forge, mainLabel, subLabel));
  const inSuit = $derived(Boolean(activeSuitId && eq?.suitId && eq.suitId === activeSuitId));
  const ownSuitName = $derived(
    eq?.suitId && isCombatCatalogLoaded()
      ? (getCombatCatalog().suits[eq.suitId]?.name ?? null)
      : null,
  );
</script>

<div class="etc-root">
  <div class="etc-head">
    <EquipThumb equipOrId={eq} {part} size="sm" inActiveSuit={inSuit} locked={isAutoScope && isLocked} />
    <div class="etc-title-col">
      <div class="etc-name-row">
        <strong>{eq ? eq.name : "未装备"}</strong>
        <span class="etc-part">{slotLabel}</span>
        {#if eq}
          <span class="etc-forge font-display-num">+{forge}</span>
        {/if}
      </div>
      {#if eq}
        <div class="etc-sub">
          {#if inSuit && ownSuitName}
            <span class="ef-badge ef-badge--accent">{ownSuitName} 3件套成员</span>
          {:else if activeSuitId}
            <span class="ef-badge">{ownSuitName ? `散件（${ownSuitName}）` : "散件"}</span>
          {:else if ownSuitName}
            <span class="ef-badge">{ownSuitName}</span>
          {/if}
          {#if isAutoScope}
            {#if isLocked}
              <span class="ef-badge ef-badge--solid-accent"><Lock size={9} />手动锁定</span>
            {:else}
              <span class="ef-badge ef-badge--auto"><Sparkles size={9} />自动推荐</span>
            {/if}
          {/if}
        </div>
      {/if}
    </div>
  </div>

  {#if chips.length > 0}
    <div class="etc-chips">
      {#each chips as chip (`${chip.fullLabel}-${chip.value}`)}
        <span class={equipStatChipClass(chip.tone)}>{chip.fullLabel} {chip.value}</span>
      {/each}
    </div>
  {/if}
</div>

<style>
  .etc-root {
    display: flex;
    flex-direction: column;
    gap: 0.375rem;
    min-width: 12.5rem;
    max-width: 18rem;
  }
  .etc-head {
    display: flex;
    align-items: flex-start;
    gap: 0.45rem;
  }
  .etc-title-col {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
    min-width: 0;
    flex: 1;
  }
  .etc-name-row {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 0.3rem;
    line-height: 1.25;
  }
  .etc-name-row strong {
    font-size: 0.78rem;
    font-weight: 700;
    color: var(--ink);
  }
  .etc-part {
    font-size: 0.656rem;
    color: var(--ink-muted);
  }
  .etc-forge {
    font-size: 0.656rem;
    font-weight: 700;
    color: var(--accent-text);
  }
  .etc-sub {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.25rem;
  }
  .etc-chips {
    display: flex;
    flex-wrap: wrap;
    gap: 0.25rem;
    border-top: 1px solid var(--border-subtle);
    padding-top: 0.3rem;
  }
</style>
