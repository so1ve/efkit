<script lang="ts">
  import { ChevronDown } from "@lucide/svelte";
  import type { DamageBreakdownReport } from "#lib/domains/combat/api.gen";
  import { formatHitKey } from "#lib/i18n/combat-hit-keys";
  import { formatBaseAtkFormula, formatModifierSource } from "#lib/i18n/combat-reports";
  import { formatWan } from "#lib/utils/format";

  let {
    breakdown,
    operatorId,
    tag = "主命中",
  }: {
    breakdown: DamageBreakdownReport;
    operatorId?: string;
    tag?: string;
  } = $props();

  let showSources = $state(false);
  const hasSources = $derived(
    breakdown.dmgBonusSources.length > 0 ||
      breakdown.ampSources.length > 0 ||
      breakdown.vulnSources.length > 0 ||
      breakdown.resSources.length > 0,
  );
  const hitLabel = $derived(formatHitKey(breakdown.hitKey, operatorId));
</script>

<div class="sdb-card tabular-nums">
  <div class="sdb-head">
    <div class="sdb-title">
      <span class={["sdb-kind", breakdown.isReaction && "is-react"]}>{tag}</span>
      <strong class="sdb-name">{hitLabel}</strong>
    </div>
    <div class="sdb-head-r">
      <strong class="sdb-total font-display-num">= {formatWan(breakdown.expectedDamage)}</strong>
      {#if hasSources}
        <button
          type="button"
          class="sdb-src-btn"
          aria-expanded={showSources}
          onclick={() => (showSources = !showSources)}
        >
          <span>{showSources ? "收起来源" : "乘区来源"}</span>
          <ChevronDown size={12} class={showSources ? "sdb-chev is-open" : "sdb-chev"} />
        </button>
      {/if}
    </div>
  </div>

  {#if breakdown.isFixedTrueDmg}
    <p class="sdb-true">固定真实伤害（无视防御与抗性）</p>
  {:else}
    <div class="sdb-grid">
      <div class="sdb-tile" title={formatBaseAtkFormula(breakdown)}>
        <span class="sdb-k">实战攻击</span>
        <strong class="sdb-v font-display-num">{Math.round(breakdown.runtimeAtk).toLocaleString()}</strong>
      </div>
      <div class="sdb-tile">
        <span class="sdb-k">技能倍率</span>
        <strong class="sdb-v font-display-num">{(breakdown.skillMultiplier * 100).toFixed(0)}%</strong>
      </div>
      {#if breakdown.levelCoeff > 1}
        <div class="sdb-tile">
          <span class="sdb-k">等级系数</span>
          <strong class="sdb-v font-display-num">×{breakdown.levelCoeff.toFixed(3)}</strong>
        </div>
      {/if}
      {#if breakdown.linkMult > 1}
        <div class="sdb-tile is-accent">
          <span class="sdb-k">连击乘区</span>
          <strong class="sdb-v font-display-num">×{breakdown.linkMult.toFixed(2)}</strong>
        </div>
      {/if}
      {#if breakdown.artsIntensityMult > 1.001}
        <div class="sdb-tile is-accent">
          <span class="sdb-k">技艺加成</span>
          <strong class="sdb-v font-display-num">×{breakdown.artsIntensityMult.toFixed(2)}</strong>
        </div>
      {/if}
      <div class="sdb-tile">
        <span class="sdb-k">暴击期望</span>
        <strong class="sdb-v font-display-num">×{breakdown.critMult.toFixed(2)}</strong>
      </div>
      <div class="sdb-tile">
        <span class="sdb-k">增伤区</span>
        <strong class="sdb-v font-display-num">×{breakdown.dmgBonusMult.toFixed(2)}</strong>
      </div>
      {#if Math.abs(breakdown.ampMult - 1) > 0.001}
        <div class="sdb-tile is-accent">
          <span class="sdb-k">增幅区</span>
          <strong class="sdb-v font-display-num">×{breakdown.ampMult.toFixed(2)}</strong>
        </div>
      {/if}
      <div class={["sdb-tile", breakdown.vulnMult > 1.001 && "is-accent"]}>
        <span class="sdb-k">脆弱区</span>
        <strong class="sdb-v font-display-num">×{breakdown.vulnMult.toFixed(2)}</strong>
      </div>
      {#if breakdown.staggerMult > 1.001}
        <div class="sdb-tile is-warn">
          <span class="sdb-k">失衡易伤</span>
          <strong class="sdb-v font-display-num">×{breakdown.staggerMult.toFixed(2)}</strong>
        </div>
      {/if}
      <div class="sdb-tile is-muted">
        <span class="sdb-k">防御区</span>
        <strong class="sdb-v font-display-num">×{breakdown.defMult.toFixed(2)}</strong>
      </div>
      <div class={["sdb-tile", breakdown.resMult > 1.001 ? "is-ok" : breakdown.resMult < 0.999 ? "is-muted" : ""]}>
        <span class="sdb-k">抗性区</span>
        <strong class="sdb-v font-display-num">×{breakdown.resMult.toFixed(2)}</strong>
      </div>
    </div>
  {/if}

  {#if showSources && hasSources}
    <div class="sdb-sources">
      {#if breakdown.dmgBonusSources.length > 0}
        <div class="sdb-src-row">
          <span class="sdb-src-lbl">增伤</span>
          <span class="sdb-src-val">{breakdown.dmgBonusSources.map(formatModifierSource).join(" + ")}</span>
        </div>
      {/if}
      {#if breakdown.ampSources.length > 0}
        <div class="sdb-src-row">
          <span class="sdb-src-lbl">增幅</span>
          <span class="sdb-src-val">{breakdown.ampSources.map(formatModifierSource).join(" + ")}</span>
        </div>
      {/if}
      {#if breakdown.vulnSources.length > 0}
        <div class="sdb-src-row">
          <span class="sdb-src-lbl">脆弱</span>
          <span class="sdb-src-val">{breakdown.vulnSources.map(formatModifierSource).join(" + ")}</span>
        </div>
      {/if}
      {#if breakdown.resSources.length > 0}
        <div class="sdb-src-row">
          <span class="sdb-src-lbl">减抗</span>
          <span class="sdb-src-val">{breakdown.resSources.map(formatModifierSource).join(" + ")}</span>
        </div>
      {/if}
    </div>
  {/if}
</div>

<style>
  .sdb-card {
    display: flex;
    flex-direction: column;
    gap: 0.45rem;
    border-radius: 6px;
    border: 1px solid var(--border-subtle);
    background: var(--surface-raised);
    padding: 0.5rem 0.65rem;
  }
  .sdb-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.4rem;
  }
  .sdb-title {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    min-width: 0;
  }
  .sdb-kind {
    flex-shrink: 0;
    border-radius: 3px;
    border: 1px solid var(--border);
    background: var(--surface-subtle);
    padding: 1px 6px;
    font-size: 0.656rem;
    font-weight: 700;
    color: var(--ink-secondary);
  }
  .sdb-kind.is-react {
    border-color: color-mix(in srgb, var(--warn) 45%, transparent);
    background: var(--warn-bg);
    color: var(--warn);
  }
  .sdb-name {
    font-size: 0.78rem;
    font-weight: 700;
    color: var(--ink);
  }
  .sdb-head-r {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }
  .sdb-total {
    font-size: 0.95rem;
    font-weight: 800;
    color: var(--accent-text);
  }
  .sdb-src-btn {
    display: inline-flex;
    align-items: center;
    gap: 0.2rem;
    border-radius: 4px;
    border: 1px solid var(--border);
    background: var(--surface-subtle);
    padding: 2px 7px;
    font-size: 0.6875rem;
    font-weight: 600;
    color: var(--ink-secondary);
    cursor: pointer;
    transition: border-color 0.14s ease, color 0.14s ease;
  }
  .sdb-src-btn:hover {
    border-color: var(--border-strong);
    color: var(--ink);
  }
  .sdb-src-btn :global(.sdb-chev) {
    transition: transform 0.15s ease;
  }
  .sdb-src-btn :global(.sdb-chev.is-open) {
    transform: rotate(180deg);
  }
  .sdb-true {
    margin: 0;
    font-size: 0.72rem;
    color: var(--ink-secondary);
  }
  .sdb-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(5.2rem, 1fr));
    gap: 0.35rem;
  }
  .sdb-tile {
    display: flex;
    flex-direction: column;
    gap: 1px;
    border-radius: 4px;
    border: 1px solid var(--border-subtle);
    background: var(--surface-subtle);
    padding: 0.28rem 0.45rem;
  }
  .sdb-tile.is-accent {
    border-color: color-mix(in srgb, var(--accent) 42%, transparent);
    background: color-mix(in srgb, var(--accent-bg) 55%, var(--surface-subtle));
  }
  .sdb-tile.is-warn {
    border-color: color-mix(in srgb, var(--warn) 48%, transparent);
    background: var(--warn-bg);
  }
  .sdb-tile.is-ok {
    border-color: color-mix(in srgb, var(--ok) 45%, transparent);
    background: var(--ok-bg);
  }
  .sdb-tile.is-muted .sdb-v {
    color: var(--ink-secondary);
  }
  .sdb-k {
    font-size: 0.625rem;
    font-weight: 600;
    color: var(--ink-muted);
  }
  .sdb-v {
    font-size: 0.85rem;
    font-weight: 700;
    color: var(--ink);
  }
  .sdb-tile.is-warn .sdb-v {
    color: var(--warn);
  }
  .sdb-tile.is-ok .sdb-v {
    color: var(--ok);
  }
  .sdb-sources {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
    border-top: 1px solid var(--border-subtle);
    padding-top: 0.4rem;
    font-size: 0.6875rem;
    line-height: 1.45;
  }
  .sdb-src-row {
    display: flex;
    align-items: baseline;
    gap: 0.45rem;
  }
  .sdb-src-lbl {
    width: 2.2rem;
    flex-shrink: 0;
    font-weight: 700;
    color: var(--ink-muted);
  }
  .sdb-src-val {
    color: var(--ink-secondary);
    overflow-wrap: anywhere;
  }
</style>
