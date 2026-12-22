<script lang="ts">
  import {
    AlertTriangle,
    CheckCircle2,
    Play,
    SlidersHorizontal,
    Sparkles,
  } from "@lucide/svelte";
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
  const verificationNotes = $derived(
    result ? result.verification_notes.map(formatDijiangNote) : [],
  );
</script>

<section class="ef-panel dj-topbar">
  <div class="dj-topbar-left">
    <h1>帝江号基建排班</h1>
    <span class="ef-badge tabular-nums">可用干员 {availableCount} / {totalCatalogCount}</span>
    <span class="ef-badge tabular-nums ef-hide-sm">{formatDijiangRoom("control_center")} Lv.{centerLevel}</span>
    {#if isStale}
      <span class="ef-badge ef-badge--warn">配置已改，待重算</span>
    {:else if elapsedLabel}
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
  <div role="alert" class="ef-banner ef-banner--danger dj-err">
    <AlertTriangle size={14} />
    <span>{lastError}</span>
  </div>
{/if}

{#if result && !result.verified && verificationNotes.length > 0}
  <div role="status" class="ef-banner ef-banner--warn dj-err">
    <AlertTriangle size={14} />
    <span>{verificationNotes.join("；")}</span>
  </div>
{/if}

{#if result}
  <section class="ef-panel ef-kpi-strip" aria-label="日均产出汇总">
    <div class="ef-kpi-cell">
      <div class="ef-kpi-label"><i class="ef-kpi-dot" style:background="var(--cat-op)"></i>制造日均等效理智</div>
      <div class="ef-kpi-value font-display-num">{result.production.total_exp_sanity.toFixed(2)}</div>
      <div class="ef-kpi-sub tabular-nums">
        干员 {result.production.op_exp_sanity.toFixed(1)}<span class="ef-divider-slash">/</span>武器 {result.production.wp_exp_sanity.toFixed(1)}
      </div>
    </div>
    <div class="ef-kpi-cell">
      <div class="ef-kpi-label"><i class="ef-kpi-dot" style:background="var(--cat-wp)"></i>干员 / 武器经验</div>
      <div class="ef-kpi-value">
        <span class="font-display-num">{(result.production.op_exp_daily / 10000).toFixed(2)}</span><small>万</small>
      </div>
      <div class="ef-kpi-sub tabular-nums">
        武器 {(result.production.wp_exp_daily / 10000).toFixed(2)}万 / 日
      </div>
    </div>
    <div class="ef-kpi-cell">
      <div class="ef-kpi-label"><i class="ef-kpi-dot" style:background="var(--cat-clue)"></i>日均线索产出</div>
      <div class="ef-kpi-value">
        <span class="font-display-num">{result.production.clue_daily.toFixed(3)}</span><small>条</small>
      </div>
      <div class="ef-kpi-sub tabular-nums">
        {#if result.clue_distribution}
          1-6 均衡 {result.clue_distribution.balance_score_1_6.toFixed(1)}% / {result.clue_distribution.clue7_boosted ? "含7加成" : "已避7"}
        {:else}
          {formatDijiangRoom("reception")}未启用
        {/if}
      </div>
    </div>
    <div class="ef-kpi-cell">
      <div class="ef-kpi-label"><i class="ef-kpi-dot" style:background="var(--cat-grow)"></i>{formatDijiangRoom("growth_chamber")}日均产出</div>
      <div class="dj-kpi-grow">
        {#if result.production.grow_items.length > 0}
          {#each result.production.grow_items as g (g.kind)}
            <span>
              <strong class="font-display-num">{g.daily_units.toFixed(1)}</strong>
              <small>{formatGrowOutputName(g.kind, g.grade)}</small>
            </span>
          {/each}
        {:else}
          <span class="ef-sec-meta">未启用</span>
        {/if}
      </div>
      <div class={["dj-kpi-status", !result.verified && "is-warn"]} title={verificationNotes.join("；")}>
        {#if result.verified}
          <CheckCircle2 size={12} /><span>{verificationNotes[0] ?? "全舱无重复上岗，逐日心情模拟已精确收敛"}</span>
        {:else}
          <AlertTriangle size={12} /><span>{verificationNotes[0] ?? "存在待核查项"}</span>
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
  .dj-err { align-items: center; font-weight: 500; }
  .dj-kpi-grow { display: flex; flex-wrap: wrap; gap: 0.25rem 0.5rem; margin-top: 0.4rem; }
  .dj-kpi-grow strong { font-size: 1.45rem; font-weight: 600; }
  .dj-kpi-grow small { margin-left: 2px; font-size: 0.72rem; color: var(--ink-secondary); }
  .dj-kpi-status {
    display: flex; align-items: center; gap: 0.25rem;
    margin-top: 0.35rem; font-size: 0.6875rem; color: var(--ok);
  }
  .dj-kpi-status.is-warn { color: var(--warn); }
</style>
