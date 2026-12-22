<script lang="ts">
  import DragGrip from "#lib/components/ui/DragGrip.svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import type {
    WeaponPotentialTierReport,
    WeaponTableRowReport,
  } from "#lib/domains/combat/api.gen";
  import { getCombatCatalog, isCombatCatalogLoaded } from "#lib/domains/combat/catalog";
  import { formatWeaponPotentialLabel } from "#lib/domains/combat/loadout";
  import { getWeaponPicture } from "#lib/utils/assets/weapons";
  import { efDraggable } from "#lib/utils/dnd.svelte";
  import { formatWeaponDisplayName, formatWeaponSkillSummary } from "#lib/i18n/combat-reports";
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
    minTier,
    maxTier,
    maxBar,
    metricBasis,
    weaponType,
    onChangePot,
    onApply,
  }: {
    row: WeaponTableRowReport;
    pot: number;
    isRowOverridden: boolean;
    isExactEquipped: boolean;
    activeTier: WeaponPotentialTierReport;
    minTier?: WeaponPotentialTierReport;
    maxTier?: WeaponPotentialTierReport;
    maxBar: number;
    metricBasis: MetricBasis;
    weaponType: number;
    onChangePot: (nextPot: number) => void;
    onApply: () => void;
  } = $props();

  const wMeta = $derived(isCombatCatalogLoaded() ? getCombatCatalog().weapons[row.weaponId] : undefined);
  const wPic = $derived(getWeaponPicture(wMeta?.icon));
  const weaponName = $derived(wMeta?.name ?? formatWeaponDisplayName(row.weaponId));
  const skillSummary = $derived(formatWeaponSkillSummary(row.weaponId));
  const pct = $derived(metricBasis === "personal" ? activeTier.relPersonalPct : activeTier.relTeamPct);
  const minPct = $derived(metricBasis === "personal" ? (minTier?.relPersonalPct ?? pct) : (minTier?.relTeamPct ?? pct));
  const maxPct = $derived(metricBasis === "personal" ? (maxTier?.relPersonalPct ?? pct) : (maxTier?.relTeamPct ?? pct));
</script>

<tr
  class={["wsr-tr", row.isCurrentWeapon && "is-cur"]}
  {@attach efDraggable({
    payload: {
      channel: "combat-weapon",
      weaponId: row.weaponId,
      weaponName: weaponName,
      weaponType,
      weaponRanks: [...activeTier.weaponRanks],
    },
    ghost: { kind: "pill", badge: "武器", label: `${weaponName} ${formatWeaponPotentialLabel(pot)}` },
  })}
>
  <td>
    <div class="wsr-cell">
      <DragGrip title="拖动武器到上方干员标签即可换上" />
      {#if wPic}
        <EnhancedImg picture={wPic} alt={weaponName} class="wsr-icon" />
      {/if}
      <div class="wsr-meta">
        <div class="wsr-name-row">
          <strong>{weaponName}</strong>
          <span class="wsr-rarity" style:color={rarityColorVar(row.rarity)}>{row.rarity}★</span>
          {#if row.isSignature}
            <span class="wsr-badge is-sig">首推</span>
          {:else if row.isRecommended}
            <span class="wsr-badge">推荐</span>
          {/if}
          {#if row.isCurrentWeapon}
            <span class="wsr-badge is-ink">当前武器</span>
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
  <td class="r wsr-sec">
    <div>{Math.round(activeTier.panelAtk).toLocaleString()}</div>
    <div class={["wsr-chg", !activeTier.meetsCharge && "is-warn"]}>
      {(activeTier.ultChargeEff * 100).toFixed(1)}%{!activeTier.meetsCharge ? " 缺充能" : ""}
    </div>
  </td>
  <td class="r wsr-semi">{formatWan(activeTier.personalDamage)}</td>
  <td class="r wsr-bold">{formatWan(activeTier.teamElapsedDps)}/s</td>
  <td>
    <DeltaBarCell
      {pct}
      {maxBar}
      ceilingPct={maxPct}
      tone={row.isCurrentWeapon ? "accent" : "default"}
      title="0潜 {minPct.toFixed(1)}% -> 满潜 {maxPct.toFixed(1)}%"
    />
  </td>
  <td class="r nowrap">
    {#if isExactEquipped}
      <span class="wsr-using">使用中</span>
    {:else}
      <button
        type="button"
        class="wsr-apply"
        title="将该武器 ({formatWeaponPotentialLabel(pot)}) 应用到上方干员卡片"
        onclick={onApply}
      >
        应用
      </button>
    {/if}
  </td>
</tr>

<style>
  .wsr-tr { border-bottom: 1px solid var(--border-subtle); }
  .wsr-tr:last-child { border-bottom: 0; }
  .wsr-tr:hover { background: color-mix(in srgb, var(--surface-subtle) 50%, transparent); }
  .wsr-tr.is-cur { background: color-mix(in srgb, var(--accent-bg) 40%, transparent); }
  .wsr-tr td { padding: 0.5rem; }
  .wsr-cell { display: flex; align-items: center; gap: 0.5rem; }
  .wsr-cell :global(.wsr-icon) { height: 1.75rem; width: 1.75rem; flex-shrink: 0; border-radius: 3px; background: var(--surface-subtle); object-fit: contain; pointer-events: none; }
  .wsr-meta { min-width: 0; }
  .wsr-name-row { display: flex; flex-wrap: wrap; align-items: center; gap: 0.25rem; color: var(--ink); }
  .wsr-rarity { font-size: 0.6875rem; font-weight: 600; }
  .wsr-badge { border-radius: 3px; border: 1px solid var(--border); background: var(--surface-subtle); padding: 0.0625rem 0.25rem; font-size: 0.625rem; color: var(--ink-secondary); }
  .wsr-badge.is-sig { border-color: transparent; background: var(--accent-bright); font-weight: 700; color: var(--accent-ink); }
  .wsr-badge.is-ink { border-color: transparent; background: var(--ink); font-weight: 700; color: var(--surface); }
  .wsr-sum { margin-top: 0.125rem; font-size: 0.656rem; color: var(--ink-muted); }
  .wsr-sec { color: var(--ink-secondary); }
  .wsr-chg { font-size: 0.625rem; color: var(--ink-muted); }
  .wsr-chg.is-warn { font-weight: 600; color: var(--warn); }
  .wsr-semi { font-weight: 600; color: var(--ink); }
  .wsr-bold { font-weight: 700; color: var(--ink); }
  .wsr-using { font-size: 0.6875rem; font-weight: 500; color: var(--ink-muted); }
  .wsr-apply { border: 0; background: transparent; padding: 0; font-size: 0.6875rem; font-weight: 500; color: var(--ink-secondary); text-underline-offset: 2px; }
  .wsr-apply:hover { color: var(--ink); text-decoration: underline; }
  .r { text-align: right; }
  .c { text-align: center; }
  .nowrap { white-space: nowrap; }
</style>
