<script lang="ts">
  import {
    AlertCircle,
    AlertTriangle,
    Info,
    RotateCcw,
    Sparkles,
  } from "@lucide/svelte";
  import type {
    ProgramComparisonReport,
    TierSolutionReport,
  } from "#lib/combat";
  import { formatWan, OperatorAvatar } from "#ui/index";

  let {
    activeSolution,
    benchmarkSolution,
    comparison = null,
    isCustom,
    onSelectProgramIndex,
    onOptimizeGearForCustom,
    onResetToRecommended,
  }: {
    activeSolution: TierSolutionReport;
    benchmarkSolution: TierSolutionReport | null;
    comparison?: ProgramComparisonReport | null;
    isCustom: boolean;
    onSelectProgramIndex: (idx: number) => void;
    onOptimizeGearForCustom: () => void;
    onResetToRecommended: () => void;
  } = $props();

  const actionableIssues = $derived(
    activeSolution.issues.filter((iss) => iss.severity === "error" || iss.severity === "warn")
  );
</script>

{#if isCustom || actionableIssues.length > 0}
  <section aria-label="排轴诊断与推荐轴对比" class="aud-card">
    <div class="aud-head">
      <div class="aud-head-left">
        <span class="aud-title">{isCustom ? "自定义轴检查与对比" : "排轴检查"}</span>
        {#if actionableIssues.length > 0}
          <span class="aud-badge is-warn">发现 {actionableIssues.length} 项问题</span>
        {:else}
          <span class="aud-badge is-ok">全部步骤合法且核心爆发吃满增益</span>
        {/if}
      </div>

      {#if isCustom}
        <div class="aud-actions">
          <button type="button" class="ef-btn ef-btn--sm" onclick={onOptimizeGearForCustom}>
            <Sparkles size={12} class="aud-ico-accent" />
            <span>按当前轴配装</span>
          </button>
          <button type="button" class="ef-btn ef-btn--sm aud-btn-reset" onclick={onResetToRecommended}>
            <RotateCcw size={12} />
            <span>切换回推荐轴</span>
          </button>
        </div>
      {/if}
    </div>

    {#if isCustom && comparison && benchmarkSolution}
      <div class="aud-cmp">
        <div class="aud-kpis tabular-nums">
          <div class="aud-kpi">
            <div class="aud-kpi-lbl">自定义实机秒伤</div>
            <div class="aud-kpi-val font-display-num">{formatWan(comparison.manualElapsedDps)}/s</div>
            <div class="aud-kpi-sub">耗时 {comparison.manualElapsedSec.toFixed(1)}s ({comparison.manualPresses}键)</div>
          </div>

          <div class="aud-kpi">
            <div class="aud-kpi-lbl">推荐轴 ({benchmarkSolution.tierLabel})</div>
            <div class="aud-kpi-val font-display-num">{formatWan(comparison.benchmarkElapsedDps)}/s</div>
            <div class="aud-kpi-sub">耗时 {comparison.benchmarkElapsedSec.toFixed(1)}s ({comparison.benchmarkPresses}键)</div>
          </div>

          <div class="aud-kpi">
            <div class="aud-kpi-lbl">秒伤差距</div>
            <div class={["aud-kpi-val font-display-num", comparison.elapsedDpsDeltaPct >= -0.2 ? "is-ok" : "is-warn"]}>
              {comparison.elapsedDpsDeltaPct >= 0 ? "+" : ""}{comparison.elapsedDpsDeltaPct.toFixed(1)}%
            </div>
            <div class="aud-kpi-sub">
              总伤 {formatWan(comparison.manualTotalDamage)} vs {formatWan(comparison.benchmarkTotalDamage)}
            </div>
          </div>

          <div class="aud-kpi">
            <div class="aud-kpi-lbl">停表秒伤</div>
            <div class="aud-kpi-val is-sec font-display-num">{formatWan(comparison.manualCombatDps)}/s</div>
            <div class="aud-kpi-sub">推荐 {formatWan(comparison.benchmarkCombatDps)}/s</div>
          </div>
        </div>

        {#if comparison.byOperator.length > 0}
          <div class="aud-op-chips tabular-nums">
            {#each comparison.byOperator as row (row.operatorName)}
              <span class="aud-op-chip">
                <OperatorAvatar name={row.operatorName} size="xs" />
                <span class="aud-op-name">{row.operatorName}</span>
                <span class="aud-op-dmg">{formatWan(row.manualDamage)}</span>
                <span class={["aud-op-delta", row.deltaPct >= -0.5 ? "is-ok" : "is-warn"]}>
                  ({row.deltaPct >= 0 ? "+" : ""}{row.deltaPct.toFixed(1)}%)
                </span>
              </span>
            {/each}
          </div>
        {/if}
      </div>
    {/if}

    {#if actionableIssues.length > 0}
      <div class="aud-issues">
        {#each actionableIssues as iss, iIdx (`iss-${iIdx}`)}
          <div class={["aud-issue", `sev-${iss.severity}`]}>
            <div class="aud-issue-main">
              {#if iss.severity === "error"}
                <AlertCircle size={14} class="aud-ico" />
              {:else if iss.severity === "warn"}
                <AlertTriangle size={14} class="aud-ico" />
              {:else}
                <Info size={14} class="aud-ico" />
              {/if}
              <div class="aud-issue-body">
                <div class="aud-issue-title">
                  {#if iss.pressNumber != null}
                    <span class="aud-press font-display-num">#{iss.pressNumber}</span>
                  {/if}
                  {#if iss.operatorName}
                    <OperatorAvatar name={iss.operatorName} size="xs" />
                  {/if}
                  <span>{iss.title}</span>
                </div>
                <p class="aud-issue-detail">{iss.detail}</p>
                {#if iss.suggestion}
                  <p class="aud-issue-tip">建议：{iss.suggestion}</p>
                {/if}
              </div>
            </div>

            {#if iss.programIndex != null}
              <button
                type="button"
                class="aud-loc-btn"
                onclick={() => onSelectProgramIndex(iss.programIndex!)}
              >
                定位步骤
              </button>
            {/if}
          </div>
        {/each}
      </div>
    {/if}
  </section>
{/if}

<style>
  .aud-card {
    display: flex;
    flex-direction: column;
    gap: 0.625rem;
    border-radius: 6px;
    border: 1px solid var(--border);
    background: var(--surface);
    padding: 0.75rem;
  }
  .aud-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    border-bottom: 1px solid var(--border-subtle);
    padding-bottom: 0.5rem;
  }
  .aud-head-left {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
    font-size: 0.75rem;
  }
  .aud-title { font-weight: 700; color: var(--ink); }
  .aud-badge {
    border-radius: 4px;
    padding: 0.125rem 0.375rem;
    font-size: 0.6875rem;
    font-weight: 700;
  }
  .aud-badge.is-warn { background: var(--warn-bg); color: var(--warn); }
  .aud-badge.is-ok { background: var(--ok-bg); color: var(--ok); }
  .aud-actions { display: flex; align-items: center; gap: 0.375rem; }
  .aud-btn-reset {
    border-color: var(--accent);
    background: var(--accent-bg);
    font-weight: 700;
    color: var(--ink);
  }
  .aud-cmp { display: flex; flex-direction: column; gap: 0.5rem; }
  .aud-kpis {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 0.5rem;
    font-size: 0.75rem;
  }
  @media (min-width: 640px) {
    .aud-kpis { grid-template-columns: repeat(4, minmax(0, 1fr)); }
  }
  .aud-kpi {
    border-radius: 4px;
    border: 1px solid var(--border-subtle);
    background: color-mix(in srgb, var(--surface-subtle) 65%, transparent);
    padding: 0.5rem;
  }
  .aud-kpi-lbl { font-size: 0.6875rem; color: var(--ink-muted); }
  .aud-kpi-val {
    margin-top: 0.125rem;
    font-size: 0.875rem;
    font-weight: 700;
    color: var(--ink);
  }
  .aud-kpi-val.is-sec { color: var(--ink-secondary); }
  .aud-kpi-val.is-ok { color: var(--ok); }
  .aud-kpi-val.is-warn { color: var(--warn); }
  .aud-kpi-sub { font-size: 0.625rem; color: var(--ink-muted); }
  .aud-op-chips {
    display: flex;
    flex-wrap: wrap;
    gap: 0.375rem;
    font-size: 0.6875rem;
  }
  .aud-op-chip {
    display: inline-flex;
    align-items: center;
    gap: 0.375rem;
    border-radius: 4px;
    border: 1px solid var(--border-subtle);
    background: color-mix(in srgb, var(--surface-subtle) 50%, transparent);
    padding: 0.25rem 0.5rem;
  }
  .aud-op-name { font-weight: 600; color: var(--ink); }
  .aud-op-dmg { color: var(--ink-secondary); }
  .aud-op-delta { font-weight: 600; }
  .aud-op-delta.is-ok { color: var(--ok); }
  .aud-op-delta.is-warn { color: var(--warn); }
  .aud-issues { display: flex; flex-direction: column; gap: 0.375rem; }
  .aud-issue {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    justify-content: space-between;
    gap: 0.5rem;
    border-radius: 4px;
    border: 1px solid var(--border);
    background: color-mix(in srgb, var(--surface-subtle) 75%, transparent);
    padding: 0.5rem;
    font-size: 0.75rem;
  }
  .aud-issue.sev-error {
    border-color: color-mix(in srgb, var(--danger) 45%, transparent);
    background: color-mix(in srgb, var(--danger-bg) 55%, transparent);
  }
  .aud-issue.sev-warn {
    border-color: color-mix(in srgb, var(--warn) 45%, transparent);
    background: color-mix(in srgb, var(--warn-bg) 55%, transparent);
  }
  .aud-issue-main {
    display: flex;
    min-width: 0;
    flex: 1;
    align-items: flex-start;
    gap: 0.5rem;
  }
  .aud-issue-body {
    display: flex;
    min-width: 0;
    flex-direction: column;
    gap: 0.125rem;
  }
  .aud-issue-title {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.375rem;
    font-weight: 700;
    color: var(--ink);
  }
  .aud-press {
    border-radius: 4px;
    background: var(--ink);
    padding: 0.0625rem 0.25rem;
    font-size: 0.625rem;
    color: var(--surface);
  }
  .aud-issue-detail {
    margin: 0;
    font-size: 0.6875rem;
    color: var(--ink-secondary);
  }
  .aud-issue-tip {
    margin: 0;
    font-size: 0.6875rem;
    font-weight: 500;
    color: var(--ink);
  }
  .aud-loc-btn {
    flex-shrink: 0;
    border-radius: 4px;
    border: 1px solid var(--border);
    background: var(--surface);
    padding: 0.25rem 0.5rem;
    font-size: 0.6875rem;
    font-weight: 600;
    color: var(--ink);
  }
  .aud-loc-btn:hover { border-color: var(--accent); }
  :global(.aud-ico) { flex-shrink: 0; margin-top: 0.125rem; color: var(--ink); }
  :global(.aud-ico-accent) { color: var(--accent); }
</style>
