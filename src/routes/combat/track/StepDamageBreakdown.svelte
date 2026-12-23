<script lang="ts">
  import type { DamageBreakdownReport } from "#lib/domains/combat/api.gen";
  import { formatHitKey } from "#lib/i18n/combat-keys";
  import { formatBaseAtkFormula, formatModifierSource } from "#lib/i18n/combat-reports";
  import { formatWan } from "#lib/utils/format";

  let { breakdown, operatorId }: { breakdown: DamageBreakdownReport; operatorId?: string } = $props();

  let open = $state(false);
  const hasSources = $derived(
    breakdown.dmgBonusSources.length > 0 ||
      breakdown.ampSources.length > 0 ||
      breakdown.vulnSources.length > 0 ||
      breakdown.resSources.length > 0,
  );
</script>

<div class="sdb-root tabular-nums">
  <div class="sdb-line">
    <div class="sdb-expr">
      <span class="ef-badge">最大单次命中</span>
      <strong>{formatHitKey(breakdown.hitKey, operatorId)}</strong>
      {#if breakdown.isFixedTrueDmg}
        <span>固定真实伤害（无视防御与抗性）</span>
      {:else}
        <span title={formatBaseAtkFormula(breakdown)}>实战攻 <b>{Math.round(breakdown.runtimeAtk).toLocaleString()}</b></span>
        <em>x</em><span>倍率 <b>{(breakdown.skillMultiplier * 100).toFixed(0)}%</b></span>
        {#if breakdown.levelCoeff > 1}
          <em>x</em><span>等级系数 <b>{breakdown.levelCoeff.toFixed(3)}</b></span>
        {/if}
        {#if breakdown.linkMult > 1}
          <em>x</em><span>连击 <b>{breakdown.linkMult.toFixed(2)}</b></span>
        {/if}
        {#if breakdown.artsIntensityMult > 1.001}
          <em>x</em><span>技艺 <b>{breakdown.artsIntensityMult.toFixed(2)}</b></span>
        {/if}
        <em>x</em><span>暴击 <b>{breakdown.critMult.toFixed(2)}</b></span>
        <em>x</em><span>增伤 <b>{breakdown.dmgBonusMult.toFixed(2)}</b></span>
        {#if Math.abs(breakdown.ampMult - 1) > 0.001}
          <em>x</em><span>增幅 <b>{breakdown.ampMult.toFixed(2)}</b></span>
        {/if}
        <em>x</em><span>脆弱 <b>{breakdown.vulnMult.toFixed(2)}</b></span>
        {#if breakdown.staggerMult > 1.001}
          <em>x</em><span class="is-warn">失衡 {breakdown.staggerMult.toFixed(2)}</span>
        {/if}
        <em>x</em><span>防御 {breakdown.defMult.toFixed(2)}</span>
        <em>x</em><span>抗性 <b>{breakdown.resMult.toFixed(2)}</b></span>
      {/if}
    </div>
    <div class="sdb-r">
      <strong class="font-display-num">= {formatWan(breakdown.expectedDamage)}</strong>
      {#if hasSources}
        <button type="button" class="ef-btn ef-btn--xs" onclick={() => (open = !open)}>
          {open ? "收起来源" : "乘区来源"}
        </button>
      {/if}
    </div>
  </div>

  {#if open && hasSources}
    <div class="sdb-src">
      {#if breakdown.dmgBonusSources.length > 0}
        <div>增伤：{breakdown.dmgBonusSources.map(formatModifierSource).join(" + ")}</div>
      {/if}
      {#if breakdown.ampSources.length > 0}
        <div>增幅：{breakdown.ampSources.map(formatModifierSource).join(" + ")}</div>
      {/if}
      {#if breakdown.vulnSources.length > 0}
        <div>脆弱：{breakdown.vulnSources.map(formatModifierSource).join(" + ")}</div>
      {/if}
      {#if breakdown.resSources.length > 0}
        <div>减抗：{breakdown.resSources.map(formatModifierSource).join(" + ")}</div>
      {/if}
    </div>
  {/if}
</div>

<style>
  .sdb-root { border-radius: 4px; border: 1px solid var(--border-subtle); background: var(--surface-subtle); padding: 0.4rem 0.625rem; font-size: 0.6875rem; }
  .sdb-line { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.45rem; }
  .sdb-expr { display: flex; flex-wrap: wrap; align-items: center; gap: 0.25rem 0.4rem; color: var(--ink-secondary); }
  .sdb-expr strong, .sdb-expr b { color: var(--ink); }
  .sdb-expr em { font-style: normal; color: var(--border-strong); }
  .sdb-expr .is-warn { font-weight: 600; color: var(--warn); }
  .sdb-r { display: flex; align-items: center; gap: 0.45rem; color: var(--ink); }
  .sdb-src { margin-top: 0.35rem; padding-top: 0.3rem; border-top: 1px solid var(--border-subtle); font-size: 0.625rem; color: var(--ink-secondary); display: flex; flex-direction: column; gap: 2px; }
</style>
