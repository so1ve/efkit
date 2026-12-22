<script lang="ts">
  import {
    AlertTriangle,
    CheckCircle2,
    Play,
    SlidersHorizontal,
    Sparkles,
  } from "@lucide/svelte";
  import { dijiangStore } from "#lib/stores/dijiang.svelte";
  import { useDijiangUi } from "./context";

  const ui = useDijiangUi();
  const result = $derived(dijiangStore.result);
  const solving = $derived(dijiangStore.solving);
  const isStale = $derived(dijiangStore.isResultStale);
  const lastError = $derived(dijiangStore.lastError);
  const availableCount = $derived(ui.availableCount);
  const totalCatalogCount = $derived(ui.totalCatalogCount);
  const centerLevel = $derived(dijiangStore.config.levels.center);
  const activeLockCount = $derived(ui.activeLockCount);

  const solveBtnLabel = $derived(
    solving ? "计算中..." : result ? "重新求解" : "生成排班",
  );
  const elapsedLabel = $derived(
    result?.elapsed_ms != null ? `${Math.round(result.elapsed_ms)}ms` : null,
  );
</script>

<section class="ef-panel dj-topbar">
  <div class="dj-topbar-left">
    <h1>帝江号基建排班</h1>
    <span class="ef-badge tabular-nums">可用干员 {availableCount} / {totalCatalogCount}</span>
    <span class="ef-badge tabular-nums hide-sm">总控中枢 Lv.{centerLevel}</span>
    {#if isStale}
      <span class="ef-badge ef-badge--warn">配置已改，待重算</span>
    {:else if elapsedLabel}
      <span class="ef-badge tabular-nums hide-sm">耗时 {elapsedLabel}</span>
    {/if}
  </div>
  <div class="dj-topbar-right">
    <button type="button" class="ef-btn dj-mob-cfg" onclick={ui.openMobileConfig}>
      <SlidersHorizontal size={14} /><span>配置</span>
      {#if activeLockCount > 0}
        <span class="ef-badge ef-badge--solid-accent tabular-nums">{activeLockCount}</span>
      {/if}
    </button>
    <button type="button" class="ef-btn hide-sm" onclick={ui.maxedAll}>
      <Sparkles size={14} color="var(--accent)" /><span>全员精四满级</span>
    </button>
    <button
      type="button"
      data-tour="generate"
      class="ef-btn ef-btn--primary"
      disabled={solving || availableCount === 0}
      onclick={() => void dijiangStore.runSolve()}
    >
      <Play size={14} /><span>{solveBtnLabel}</span>
    </button>
  </div>
</section>

{#if lastError}
  <div role="alert" class="dj-err">
    <AlertTriangle size={14} />
    <span>{lastError}</span>
  </div>
{/if}

{#if result}
  <section class="ef-panel dj-kpi" aria-label="日均产出汇总">
    <div class="dj-kpi-cell">
      <div class="dj-kpi-k"><i style:background="var(--cat-op)"></i>制造日均等效理智</div>
      <div class="dj-kpi-v font-display-num">{result.production.total_exp_sanity.toFixed(2)}</div>
      <div class="dj-kpi-sub tabular-nums">
        干员 {result.production.op_exp_sanity.toFixed(1)}<span class="ef-divider-slash">/</span>武器 {result.production.wp_exp_sanity.toFixed(1)}
      </div>
    </div>
    <div class="dj-kpi-cell">
      <div class="dj-kpi-k"><i style:background="var(--cat-wp)"></i>干员 / 武器经验</div>
      <div class="dj-kpi-v">
        <span class="font-display-num">{(result.production.op_exp_daily / 10000).toFixed(2)}</span><small>万</small>
      </div>
      <div class="dj-kpi-sub tabular-nums">
        武器 {(result.production.wp_exp_daily / 10000).toFixed(2)}万 / 日
      </div>
    </div>
    <div class="dj-kpi-cell">
      <div class="dj-kpi-k"><i style:background="var(--cat-clue)"></i>日均线索产出</div>
      <div class="dj-kpi-v">
        <span class="font-display-num">{result.production.clue_daily.toFixed(3)}</span><small>条</small>
      </div>
      <div class="dj-kpi-sub tabular-nums">
        {#if result.clue_distribution}
          1-6 均衡 {result.clue_distribution.balance_score_1_6.toFixed(1)}% / {result.clue_distribution.clue7_boosted ? "含7加成" : "已避7"}
        {:else}
          会客室未启用
        {/if}
      </div>
    </div>
    <div class="dj-kpi-cell">
      <div class="dj-kpi-k"><i style:background="var(--cat-grow)"></i>培养舱日均产出</div>
      <div class="dj-kpi-grow">
        {#if result.production.grow_items.length > 0}
          {#each result.production.grow_items as g (g.kind)}
            <span><strong class="font-display-num">{g.daily_units.toFixed(1)}</strong><small>{g.kind}</small></span>
          {/each}
        {:else}
          <span class="dj-muted">未启用</span>
        {/if}
      </div>
      <div class={["dj-kpi-status", !result.verified && "is-warn"]}>
        {#if result.verified}
          <CheckCircle2 size={12} /><span>全舱稳态，无重复上岗</span>
        {:else}
          <AlertTriangle size={12} /><span>存在待核查项</span>
        {/if}
      </div>
    </div>
  </section>
{/if}

<style>
  .dj-topbar {
    display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between;
    gap: 0.5rem; padding: 0.625rem 0.9rem;
  }
  .dj-topbar-left, .dj-topbar-right {
    display: flex; flex-wrap: wrap; align-items: center; gap: 0.45rem;
  }
  .dj-topbar-left h1 { margin: 0; font-size: 0.875rem; font-weight: 700; }
  .dj-mob-cfg { display: inline-flex; }
  @media (min-width: 1024px) { .dj-mob-cfg { display: none; } }
  .hide-sm { display: none; }
  @media (min-width: 640px) { .hide-sm { display: inline-flex; } }
  .dj-err {
    display: flex; align-items: center; gap: 0.45rem;
    padding: 0.5rem 0.75rem; border-radius: var(--radius-md);
    border: 1px solid color-mix(in srgb, var(--danger) 35%, transparent);
    background: var(--danger-bg); color: var(--danger); font-size: 0.75rem; font-weight: 500;
  }
  .dj-kpi {
    display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); overflow: hidden;
  }
  @media (min-width: 640px) { .dj-kpi { grid-template-columns: repeat(4, minmax(0, 1fr)); } }
  .dj-kpi-cell {
    padding: 0.75rem 0.9rem;
    border-right: 1px solid var(--border-subtle);
    border-bottom: 1px solid var(--border-subtle);
  }
  @media (min-width: 640px) {
    .dj-kpi-cell { padding: 0.95rem 1.15rem; border-bottom: 0; }
    .dj-kpi-cell:last-child { border-right: 0; }
  }
  .dj-kpi-k {
    display: flex; align-items: center; gap: 0.35rem;
    font-size: 0.6875rem; font-weight: 500; color: var(--ink-muted);
  }
  .dj-kpi-k i { width: 6px; height: 6px; border-radius: 999px; display: inline-block; }
  .dj-kpi-v {
    display: flex; align-items: baseline; gap: 0.25rem;
    margin-top: 0.4rem; font-size: 1.65rem; font-weight: 600; line-height: 1; color: var(--ink);
  }
  .dj-kpi-v small { font-size: 0.75rem; color: var(--ink-secondary); }
  .dj-kpi-sub { margin-top: 0.35rem; font-size: 0.6875rem; color: var(--ink-muted); }
  .dj-kpi-grow { display: flex; flex-wrap: wrap; gap: 0.25rem 0.5rem; margin-top: 0.4rem; }
  .dj-kpi-grow strong { font-size: 1.45rem; font-weight: 600; }
  .dj-kpi-grow small { margin-left: 2px; font-size: 0.72rem; color: var(--ink-secondary); }
  .dj-kpi-status {
    display: flex; align-items: center; gap: 0.25rem;
    margin-top: 0.35rem; font-size: 0.6875rem; color: var(--ok);
  }
  .dj-kpi-status.is-warn { color: var(--warn); }
  .dj-muted { font-size: 0.6875rem; color: var(--ink-muted); }
</style>
