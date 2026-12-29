<script lang="ts">
  import {
    AlertTriangle,
    Loader2,
    Play,
    SlidersHorizontal,
    Sparkles,
  } from "@lucide/svelte";
  import ProgressBar from "#lib/components/ui/ProgressBar.svelte";
  import {
    formatDijiangNote,
    formatDijiangRoom,
    formatGrowOutputName,
  } from "#lib/i18n/dijiang";
  import { dijiangStore } from "#lib/stores/dijiang.svelte";
  import { useDijiangUi } from "./context";

  const ui = useDijiangUi();
  const result = $derived(dijiangStore.result);
  const solving = $derived(dijiangStore.solving);
  const busy = $derived(dijiangStore.busy);
  const pendingAutoSolve = $derived(dijiangStore.pendingAutoSolve);
  const activeBusy = $derived(busy || pendingAutoSolve);
  const isStale = $derived(dijiangStore.isResultStale);
  const lastError = $derived(dijiangStore.lastError);
  const availableCount = $derived(ui.availableCount);
  const totalCatalogCount = $derived(ui.totalCatalogCount);
  const centerLevel = $derived(dijiangStore.config.levels.center);
  const growLevel = $derived(dijiangStore.config.levels.grow);
  const growMaxPlots = $derived(growLevel * 3);
  const growUsedPlots = $derived(
    dijiangStore.config.grow.crystal +
      dijiangStore.config.grow.fungus +
      dijiangStore.config.grow.mineral,
  );
  const activeLockCount = $derived(ui.activeLockCount);

  const solveBtnLabel = $derived(
    activeBusy ? "计算中..." : result ? "重新求解" : "生成排班",
  );
  const emphasizeSolveBtn = $derived(
    !result || Boolean(lastError) || (isStale && !pendingAutoSolve),
  );
  const elapsedLabel = $derived(
    result?.elapsed_ms != null ? `${Math.round(result.elapsed_ms)}ms` : null,
  );
  const verificationNotes = $derived(
    result ? result.verification_notes.map(formatDijiangNote) : [],
  );
  const showKpiStrip = $derived(Boolean(result) || solving);
</script>

<section class="ef-panel ef-panel--clip">
  <ProgressBar active={activeBusy} label="正在计算帝江号排班" />
  <div class="dj-topbar">
    <div class="dj-topbar-left">
      <h1 class="ef-page-title">帝江号基建排班</h1>
      <span class="ef-badge tabular-nums">可用干员 {availableCount} / {totalCatalogCount}</span>
      <span class="ef-badge tabular-nums ef-hide-sm">{formatDijiangRoom("control_center")} Lv.{centerLevel}</span>
      {#if isStale && !activeBusy}
        <span class="ef-badge ef-badge--warn">待重算</span>
      {:else if elapsedLabel && !activeBusy}
        <span class="ef-badge tabular-nums ef-hide-sm">耗时 {elapsedLabel}</span>
      {/if}
    </div>
    <div class="dj-topbar-right">
      <button type="button" class="ef-btn dj-mob-cfg" onclick={ui.openMobileConfig}>
        <SlidersHorizontal size={14} /><span>配置</span>
        {#if activeLockCount > 0}
          <span class="ef-badge ef-badge--solid-accent tabular-nums">{activeLockCount}</span>
        {/if}
      </button>
      <button type="button" class="ef-btn ef-hide-sm" onclick={ui.maxedAll}>
        <Sparkles size={14} color="var(--accent)" /><span>全员精四满技能</span>
      </button>
      <button
        type="button"
        data-tour="generate"
        class={["ef-btn dj-solve-btn", emphasizeSolveBtn && "ef-btn--primary"]}
        disabled={busy || availableCount === 0}
        onclick={() => void dijiangStore.runSolve()}
      >
        {#if activeBusy}
          <Loader2 size={14} class="ef-spin" />
        {:else}
          <Play size={14} />
        {/if}
        <span>{solveBtnLabel}</span>
      </button>
    </div>
  </div>
</section>

{#if lastError}
  <div role="alert" class="ef-banner ef-banner--danger ef-banner--center">
    <AlertTriangle size={14} />
    <span>{lastError}</span>
  </div>
{/if}

{#if result && !result.verified && verificationNotes.length > 0}
  <div role="status" class="ef-banner ef-banner--warn ef-banner--center">
    <AlertTriangle size={14} />
    <span>{verificationNotes.join("；")}</span>
  </div>
{/if}

{#if showKpiStrip}
  <section
    class={["ef-panel ef-kpi-strip", busy && result && "ef-stale"]}
    aria-label="日均产出汇总"
    aria-busy={busy}
  >
    <div class="ef-kpi-cell">
      <div class="ef-kpi-label"><span class="ef-kpi-dot" style:background="var(--cat-op)"></span>制造日均等效理智</div>
      {#if result}
        <div class="ef-kpi-value font-display-num">{result.production.total_exp_sanity.toFixed(2)}</div>
        <div class="ef-kpi-sub tabular-nums">
          干员 {result.production.op_exp_sanity.toFixed(1)}<span class="ef-divider-slash">/</span>武器 {result.production.wp_exp_sanity.toFixed(1)}
        </div>
      {:else}
        <div class="ef-kpi-value"><span class="ef-skel dj-skel-val"></span></div>
        <div class="ef-kpi-sub"><span class="ef-skel dj-skel-sub"></span></div>
      {/if}
    </div>
    <div class="ef-kpi-cell">
      <div class="ef-kpi-label"><span class="ef-kpi-dot" style:background="var(--cat-wp)"></span>干员 / 武器经验</div>
      {#if result}
        <div class="ef-kpi-value">
          <span class="font-display-num">{(result.production.op_exp_daily / 10000).toFixed(2)}</span><small>万</small>
        </div>
        <div class="ef-kpi-sub tabular-nums">
          武器 {(result.production.wp_exp_daily / 10000).toFixed(2)}万 / 日
        </div>
      {:else}
        <div class="ef-kpi-value"><span class="ef-skel dj-skel-val"></span></div>
        <div class="ef-kpi-sub"><span class="ef-skel dj-skel-sub"></span></div>
      {/if}
    </div>
    <div class="ef-kpi-cell">
      <div class="ef-kpi-label"><span class="ef-kpi-dot" style:background="var(--cat-clue)"></span>日均线索产出</div>
      {#if result}
        <div class="ef-kpi-value">
          <span class="font-display-num">{result.production.clue_daily.toFixed(3)}</span><small>条</small>
        </div>
        <div class="ef-kpi-sub tabular-nums">
          {#if result.clue_distribution}
            1-6 均衡 {result.clue_distribution.balance_score_1_6.toFixed(1)}%<span class="ef-divider-slash">/</span>{result.clue_distribution.clue7_boosted ? "含7加成" : "已避7"}
          {:else}
            {formatDijiangRoom("reception")}未启用
          {/if}
        </div>
      {:else}
        <div class="ef-kpi-value"><span class="ef-skel dj-skel-val"></span></div>
        <div class="ef-kpi-sub"><span class="ef-skel dj-skel-sub"></span></div>
      {/if}
    </div>
    <div class="ef-kpi-cell">
      <div class="ef-kpi-label"><span class="ef-kpi-dot" style:background="var(--cat-grow)"></span>{formatDijiangRoom("growth_chamber")}日均产出</div>
      {#if result}
        <div class="ef-kpi-value dj-kpi-grow">
          {#if result.production.grow_items.length > 0}
            {#each result.production.grow_items as g (g.kind)}
              <span class="dj-grow-item">
                <span class="font-display-num">{g.daily_units.toFixed(1)}</span>
                <small>{formatGrowOutputName(g.kind, g.grade)}</small>
              </span>
            {/each}
          {:else}
            <span class="dj-kpi-off">未启用</span>
          {/if}
        </div>
        <div class="ef-kpi-sub tabular-nums">
          {#if growLevel > 0}
            Lv.{growLevel}<span class="ef-divider-slash">/</span>{growUsedPlots} / {growMaxPlots} 地块
          {:else}
            {formatDijiangRoom("growth_chamber")}未启用
          {/if}
        </div>
      {:else}
        <div class="ef-kpi-value"><span class="ef-skel dj-skel-val"></span></div>
        <div class="ef-kpi-sub"><span class="ef-skel dj-skel-sub"></span></div>
      {/if}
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
  .dj-mob-cfg { display: inline-flex; }
  @media (min-width: 1024px) { .dj-mob-cfg { display: none; } }
  .dj-solve-btn { min-width: 5.75rem; }
  .dj-kpi-grow { flex-wrap: wrap; gap: 0.2rem 0.55rem; }
  .dj-grow-item { display: inline-flex; align-items: baseline; gap: 0.15rem; }
  .dj-kpi-off { font-size: 0.875rem; font-weight: 600; color: var(--ink-muted); }
  .dj-skel-val { width: 4.5rem; height: 1.5rem; }
  .dj-skel-sub { width: 7.5rem; height: 0.75rem; }
</style>
