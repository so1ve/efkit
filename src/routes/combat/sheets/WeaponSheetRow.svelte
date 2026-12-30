<script lang="ts">
  import WeaponSourceBadge from "#lib/components/game/WeaponSourceBadge.svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import type {
    WeaponPotentialTierReport,
    WeaponTableRowReport,
  } from "#lib/domains/combat/api.gen";
  import { getCombatCatalog, isCombatCatalogLoaded } from "#lib/domains/combat/catalog";
  import { formatWeaponPotentialLabel } from "#lib/domains/operators/progression";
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
    minTier,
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
    minTier?: WeaponPotentialTierReport;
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
  const minPct = $derived(metricBasis === "personal" ? (minTier?.relPersonalPct ?? pct) : (minTier?.relTeamPct ?? pct));
  const maxPct = $derived(metricBasis === "personal" ? (maxTier?.relPersonalPct ?? pct) : (maxTier?.relTeamPct ?? pct));
</script>

<tr class={[row.isCurrentWeapon && "is-cur", showOwnership && !isOwned && "wsr-unowned"]}>
  <td>
    <div class="wsr-cell">
      {#if wPic}
        <EnhancedImg picture={wPic} alt={weaponName} class="wsr-icon" />
      {/if}
      <div class="wsr-meta">
        <div class="wsr-name-row">
          <strong>{weaponName}</strong>
          <span class="wsr-rarity" style:color={rarityColorVar(row.rarity)}>{row.rarity}★</span>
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
            <span class="wsr-unowned-tag">未持有</span>
          {/if}
        </div>
        {#if skillSummary}
          <div class="wsr-sum">{skillSummary}</div>
        {/if}
      </div>
    </div>
  </td>
  <td class="c nowrap">
    <PotentialSelectCell
      weaponName={weaponName}
      value={pot}
      isOverridden={isRowOverridden}
      onchange={onChangePot}
    />
  </td>
  <td class="is-num wsr-sec">
    <div>{Math.round(activeTier.panelAtk).toLocaleString()}</div>
    <div class={["wsr-chg", !activeTier.meetsCharge && "is-warn"]}>
      {(activeTier.ultChargeEff * 100).toFixed(1)}%{!activeTier.meetsCharge ? " 缺充能" : ""}
    </div>
  </td>
  <td class="is-num wsr-semi">{formatWan(activeTier.personalDamage)}</td>
  <td class="is-num wsr-bold">{formatWan(activeTier.teamElapsedDps)}/s</td>
  <td>
    <DeltaBarCell
      {pct}
      {maxBar}
      ceilingPct={maxPct}
      tone={row.isCurrentWeapon ? "accent" : "default"}
      title="0潜 {minPct.toFixed(1)}% → 满潜 {maxPct.toFixed(1)}%"
    />
  </td>
  <td class="is-num nowrap">
    {#if isExactEquipped}
      <span class="wsr-using">使用中</span>
    {:else}
      <button
        type="button"
        class="ef-btn ef-btn--xs"
        title="将该武器 ({formatWeaponPotentialLabel(pot)}) 换上到上方干员卡片"
        onclick={onApply}
      >
        换上
      </button>
    {/if}
  </td>
</tr>

<style>
  .wsr-cell { display: flex; align-items: center; gap: 0.5rem; }
  .wsr-cell :global(.wsr-icon) { height: 1.75rem; width: 1.75rem; flex-shrink: 0; border-radius: var(--radius-xs); background: var(--surface-subtle); object-fit: contain; pointer-events: none; }
  .wsr-meta { min-width: 0; }
  .wsr-name-row { display: flex; flex-wrap: wrap; align-items: center; gap: 0.25rem; color: var(--ink); }
  .wsr-rarity { font-size: 0.6875rem; font-weight: 600; }
  .wsr-sum { margin-top: 0.125rem; font-size: 0.656rem; color: var(--ink-muted); }
  .wsr-sec { color: var(--ink-secondary); }
  .wsr-chg { font-size: 0.625rem; color: var(--ink-muted); }
  .wsr-chg.is-warn { font-weight: 600; color: var(--warn); }
  .wsr-semi { font-weight: 600; color: var(--ink); }
  .wsr-bold { font-weight: 700; color: var(--ink); }
  .wsr-using { font-size: 0.6875rem; font-weight: 500; color: var(--ink-muted); }
  .wsr-unowned { opacity: 0.68; }
  .wsr-unowned-tag { font-size: 0.625rem; color: var(--ink-muted); font-weight: 500; }
  .c { text-align: center; }
  .nowrap { white-space: nowrap; }
</style>
