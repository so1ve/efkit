<script lang="ts">
  import WeaponSourceBadge from "#lib/components/game/WeaponSourceBadge.svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import type {
    WeaponPotentialTierReport,
    WeaponTableRowReport,
  } from "#lib/domains/combat/api.gen";
  import { getCombatCatalog, isCombatCatalogLoaded } from "#lib/domains/combat/catalog";
  import { getWeaponMeta } from "#lib/domains/weapons/catalog";
  import { getWeaponPicture } from "#lib/utils/assets/weapons";
  import { formatWeaponDisplayName, formatWeaponSkillSummary } from "#lib/i18n/combat-reports";
  import { formatWan, rarityColorVar } from "#lib/utils/format";
  import DeltaBarCell from "./DeltaBarCell.svelte";
  import PotentialSelectCell from "./PotentialSelectCell.svelte";
  import type { MetricBasis } from "./TheorycraftToolbar.svelte";

  let {
    row,
    pot,
    isOwned = true,
    showOwnership = false,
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
    isOwned?: boolean;
    showOwnership?: boolean;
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
  const obtainSource = $derived(getWeaponMeta(row.weaponId)?.obtainSource);
  const wPic = $derived(getWeaponPicture(wMeta?.icon));
  const weaponName = $derived(wMeta?.name ?? formatWeaponDisplayName(row.weaponId));
  const skillSummary = $derived(formatWeaponSkillSummary(row.weaponId));
  const pct = $derived(metricBasis === "personal" ? activeTier.relPersonalPct : activeTier.relTeamPct);
  const maxPct = $derived(metricBasis === "personal" ? (maxTier?.relPersonalPct ?? pct) : (maxTier?.relTeamPct ?? pct));
</script>

<div class={["ef-subcard", row.isCurrentWeapon && "is-cur", showOwnership && !isOwned && "wsc-unowned"]}>
  <div class="wsc-top">
    <div class="wsc-id">
      {#if wPic}
        <EnhancedImg picture={wPic} alt={weaponName} class="wsc-icon" />
      {/if}
      <div class="wsc-meta">
        <div class="wsc-name-row">
          <strong>{weaponName}</strong>
          <span class="wsc-rarity" style:color={rarityColorVar(row.rarity)}>{row.rarity}★</span>
          <WeaponSourceBadge source={obtainSource} compact />
          {#if row.isSignature}
            <span class="ef-badge ef-badge--accent">首推</span>
          {:else if row.isRecommended}
            <span class="ef-badge">推荐</span>
          {/if}
          {#if row.isCurrentWeapon}
            <span class="ef-badge ef-badge--solid-accent">当前</span>
          {/if}
          {#if showOwnership && !isOwned}
            <span class="wsc-unowned-tag">未持有</span>
          {/if}
        </div>
        {#if skillSummary}
          <div class="ef-trunc wsc-sum">{skillSummary}</div>
        {/if}
      </div>
    </div>

    <div class="wsc-acts">
      <PotentialSelectCell
        weaponName={weaponName}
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
  .wsc-top { display: flex; align-items: flex-start; justify-content: space-between; gap: 0.5rem; flex-wrap: wrap; }
  .wsc-id { display: flex; min-width: 0; align-items: center; gap: 0.5rem; flex: 1; }
  .wsc-id :global(.wsc-icon) { height: 2rem; width: 2rem; flex-shrink: 0; border-radius: var(--radius-xs); background: var(--surface-subtle); object-fit: contain; pointer-events: none; }
  .wsc-meta { min-width: 0; }
  .wsc-name-row { display: flex; flex-wrap: wrap; align-items: center; gap: 0.25rem; color: var(--ink); }
  .wsc-rarity { font-size: 0.6875rem; font-weight: 600; }
  .wsc-sum { margin-top: 0.125rem; font-size: 0.656rem; color: var(--ink-muted); }
  .wsc-acts { display: flex; flex-shrink: 0; align-items: center; gap: 0.375rem; }
  .wsc-using { font-size: 0.6875rem; font-weight: 500; color: var(--ink-muted); }
  .wsc-bar { margin-top: 0.5rem; }
  .wsc-foot { margin-top: 0.375rem; display: flex; align-items: center; justify-content: space-between; font-size: 0.6875rem; color: var(--ink-secondary); }
  .wsc-foot strong { color: var(--ink); }
  .is-warn { font-weight: 600; color: var(--warn); }
  .wsc-unowned { opacity: 0.7; }
  .wsc-unowned-tag { font-size: 0.625rem; color: var(--ink-muted); font-weight: 500; }
</style>
