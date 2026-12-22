<script lang="ts">
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import type {
    WeaponPotentialTierReport,
    WeaponTableRowReport,
  } from "#lib/domains/combat/api.gen";
  import { getCombatCatalog, isCombatCatalogLoaded } from "#lib/domains/combat/catalog";
  import { getWeaponPicture } from "#lib/utils/assets/weapons";
  import { formatWan, rarityColorVar } from "#lib/utils/format";
  import DeltaBarCell from "./DeltaBarCell.svelte";
  import PotentialSelectCell from "./PotentialSelectCell.svelte";
  import type { MetricBasis } from "./TheorycraftToolbar.svelte";

  let {
    row,
    pot,
    isRowOverridden,
    isExactEquipped,
    activeTier,
    maxTier,
    maxBar,
    metricBasis,
    onChangePot,
    onApply,
  }: {
    row: WeaponTableRowReport;
    pot: number;
    isRowOverridden: boolean;
    isExactEquipped: boolean;
    activeTier: WeaponPotentialTierReport;
    maxTier?: WeaponPotentialTierReport;
    maxBar: number;
    metricBasis: MetricBasis;
    onChangePot: (nextPot: number) => void;
    onApply: () => void;
  } = $props();

  const wMeta = $derived(isCombatCatalogLoaded() ? getCombatCatalog().weapons[row.weaponId] : undefined);
  const wPic = $derived(getWeaponPicture(wMeta?.icon));
  const pct = $derived(metricBasis === "personal" ? activeTier.relPersonalPct : activeTier.relTeamPct);
  const maxPct = $derived(metricBasis === "personal" ? (maxTier?.relPersonalPct ?? pct) : (maxTier?.relTeamPct ?? pct));
</script>

<div class={["wsc-card", row.isCurrentWeapon && "is-cur"]}>
  <div class="wsc-top">
    <div class="wsc-id">
      {#if wPic}
        <EnhancedImg picture={wPic} alt={row.weaponName} class="wsc-icon" />
      {/if}
      <div class="wsc-meta">
        <div class="wsc-name-row">
          <strong>{row.weaponName}</strong>
          <span class="wsc-rarity" style:color={rarityColorVar(row.rarity)}>{row.rarity}★</span>
          {#if row.isSignature}
            <span class="wsc-badge is-sig">首推</span>
          {:else if row.isRecommended}
            <span class="wsc-badge">推荐</span>
          {/if}
          {#if row.isCurrentWeapon}
            <span class="wsc-badge is-ink">当前</span>
          {/if}
        </div>
        {#if row.skillSummary}
          <div class="ef-trunc wsc-sum">{row.skillSummary}</div>
        {/if}
      </div>
    </div>

    <div class="wsc-acts">
      <PotentialSelectCell
        weaponName={row.weaponName}
        value={pot}
        isOverridden={isRowOverridden}
        onchange={onChangePot}
      />
      {#if isExactEquipped}
        <span class="wsc-using">使用中</span>
      {:else}
        <button type="button" class="ef-btn ef-btn--xs" onclick={onApply}>换上</button>
      {/if}
    </div>
  </div>

  <div class="wsc-bar">
    <DeltaBarCell
      {pct}
      {maxBar}
      ceilingPct={maxPct}
      size="sm"
      tone={row.isCurrentWeapon ? "accent" : "default"}
    />
  </div>

  <div class="wsc-foot">
    <span>
      攻 {Math.round(activeTier.panelAtk).toLocaleString()} / 充
      <span class={!activeTier.meetsCharge ? "is-warn" : ""}>{(activeTier.ultChargeEff * 100).toFixed(1)}%</span>
    </span>
    <span>
      个人 <strong>{formatWan(activeTier.personalDamage)}</strong> / 全队 <strong>{formatWan(activeTier.teamElapsedDps)}/s</strong>
    </span>
  </div>
</div>

<style>
  .wsc-card { border-radius: 4px; border: 1px solid var(--border-subtle); background: color-mix(in srgb, var(--surface-subtle) 35%, transparent); padding: 0.625rem; }
  .wsc-card.is-cur { border-color: var(--accent); background: color-mix(in srgb, var(--accent-bg) 40%, transparent); }
  .wsc-top { display: flex; align-items: flex-start; justify-content: space-between; gap: 0.5rem; flex-wrap: wrap; }
  .wsc-id { display: flex; min-width: 0; align-items: center; gap: 0.5rem; flex: 1; }
  .wsc-id :global(.wsc-icon) { height: 2rem; width: 2rem; flex-shrink: 0; border-radius: 3px; background: var(--surface-subtle); object-fit: contain; pointer-events: none; }
  .wsc-meta { min-width: 0; }
  .wsc-name-row { display: flex; flex-wrap: wrap; align-items: center; gap: 0.25rem; color: var(--ink); }
  .wsc-rarity { font-size: 0.6875rem; font-weight: 600; }
  .wsc-badge { border-radius: 3px; border: 1px solid var(--border); background: var(--surface-subtle); padding: 0.0625rem 0.25rem; font-size: 0.625rem; color: var(--ink-secondary); }
  .wsc-badge.is-sig { border-color: transparent; background: var(--accent-bright); font-weight: 700; color: var(--accent-ink); }
  .wsc-badge.is-ink { border-color: transparent; background: var(--ink); font-weight: 700; color: var(--surface); }
  .wsc-sum { margin-top: 0.125rem; font-size: 0.656rem; color: var(--ink-muted); }
  .wsc-acts { display: flex; flex-shrink: 0; align-items: center; gap: 0.375rem; }
  .wsc-using { font-size: 0.6875rem; font-weight: 500; color: var(--ink-muted); }
  .wsc-bar { margin-top: 0.5rem; }
  .wsc-foot { margin-top: 0.375rem; display: flex; align-items: center; justify-content: space-between; font-size: 0.6875rem; color: var(--ink-secondary); }
  .wsc-foot strong { color: var(--ink); }
  .is-warn { font-weight: 600; color: var(--warn); }
</style>
