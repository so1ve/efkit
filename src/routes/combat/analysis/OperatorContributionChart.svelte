<script lang="ts">
  import { clamp } from "#lib/utils/math";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import type { TierSolutionReport } from "#lib/domains/combat/api.gen";
  import { ELEMENT_COLORS, formatSpBars } from "#lib/domains/combat/catalog";
  import { formatWan } from "#lib/utils/format";

  let { solution }: { solution: TierSolutionReport } = $props();
</script>

<section class="occ-card">
  <div class="occ-head">
    <h2 class="occ-title">干员输出占比与资源循环统计</h2>
    <div class="occ-meta tabular-nums">
      <span>总耗技 {formatSpBars(solution.spConsumedTotal)}</span>
      <span>总回技 {formatSpBars(solution.spRecoveredTotal)}</span>
      {#if solution.spOverflowTotal > 5}
        <span>溢出 {formatSpBars(solution.spOverflowTotal)}</span>
      {/if}
    </div>
  </div>

  <div class="occ-ops tabular-nums">
    {#each solution.byOperator as opRow (`contrib-${opRow.slot}-${opRow.operatorName}`)}
      <div class="occ-op">
        <div class="occ-op-top">
          <div class="occ-op-id">
            <OperatorAvatar name={opRow.operatorName} size="xs" />
            <span class="occ-op-name">{opRow.operatorName}</span>
            <span class="occ-op-counts">
              重击 {opRow.attackChains} / 战技 {opRow.battleCasts} / 连携 {opRow.comboCasts} / 终结 {opRow.ultCasts}
            </span>
          </div>
          <div class="occ-op-dmg-box">
            <span class="occ-op-dmg font-display-num">{formatWan(opRow.totalDamage)}</span>
            <span class="occ-op-share font-display-num">({opRow.sharePct.toFixed(1)}%)</span>
          </div>
        </div>

        <div class="occ-bar-track">
          <div
            class="occ-bar-fill"
            style:width="{clamp(opRow.sharePct, 2, 100)}%"
            style:background={ELEMENT_COLORS[opRow.element]}
          ></div>
        </div>

        <div class="occ-op-sub">
          <span>直伤 {formatWan(opRow.directDamage)}</span>
          {#if opRow.reactionDamage > 0}
            <span>反应/异常 {formatWan(opRow.reactionDamage)}</span>
          {/if}
          {#if opRow.trueDamage > 0}
            <span>记录真伤 {formatWan(opRow.trueDamage)}</span>
          {/if}
        </div>
      </div>
    {/each}
  </div>
</section>

<style>
  .occ-card { border-radius: 6px; border: 1px solid var(--border); background: var(--surface); padding: 0.875rem; min-width: 0; }
  @media (min-width: 640px) { .occ-card { padding: 1rem; } }
  .occ-head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem; border-bottom: 1px solid var(--border-subtle); padding-bottom: 0.625rem; }
  .occ-title { margin: 0; font-size: 0.875rem; font-weight: 700; color: var(--ink); }
  .occ-meta { display: flex; flex-wrap: wrap; column-gap: 0.625rem; row-gap: 0.125rem; font-size: 0.75rem; color: var(--ink-muted); }
  .occ-meta span { white-space: nowrap; }
  .occ-ops { margin-top: 0.75rem; display: flex; flex-direction: column; gap: 0.625rem; font-size: 0.75rem; }
  .occ-op { display: flex; flex-direction: column; gap: 0.25rem; border-radius: 4px; border: 1px solid var(--border-subtle); background: color-mix(in srgb, var(--surface-subtle) 45%, transparent); padding: 0.5rem; }
  .occ-op-top { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; column-gap: 0.5rem; row-gap: 0.125rem; }
  .occ-op-id { display: flex; min-width: 0; flex-wrap: wrap; align-items: center; gap: 0.375rem; }
  .occ-op-name { font-weight: 700; color: var(--ink); }
  .occ-op-counts { font-size: 0.625rem; color: var(--ink-muted); }
  .occ-op-dmg-box { display: flex; flex-shrink: 0; align-items: baseline; gap: 0.375rem; }
  .occ-op-dmg { font-size: 0.875rem; font-weight: 700; color: var(--ink); }
  .occ-op-share { font-size: 0.75rem; font-weight: 600; color: var(--ink-secondary); }
  .occ-bar-track { height: 0.5rem; width: 100%; overflow: hidden; border-radius: 999px; background: var(--surface); }
  .occ-bar-fill { height: 100%; border-radius: 999px; }
  .occ-op-sub { display: flex; flex-wrap: wrap; gap: 0.75rem; font-size: 0.625rem; color: var(--ink-muted); }
</style>
