<script lang="ts">
  import { AlertTriangle, ArrowRight, RefreshCw } from "@lucide/svelte";
  import HelpTip from "#lib/components/ui/HelpTip.svelte";
  import ProgressBar from "#lib/components/ui/ProgressBar.svelte";
  import { dijiangStore } from "#lib/stores/dijiang.svelte";
  import { plannerStore } from "#lib/stores/planner.svelte";
  import { formatWan } from "#lib/utils/format";
  import { usePlannerUi } from "./context";

  const ui = usePlannerUi();
  const summary = $derived(ui.summary);

  const includeBase = $derived(plannerStore.state.includeBaseOutput);
  const verifiedBase = $derived(dijiangStore.verifiedDailyOutput);
  const busy = $derived(dijiangStore.busy);
  const needsDijiang = $derived(
    includeBase || summary.materials.growCabin.some((r) => r.net > 0),
  );
  const showErrorBanner = $derived(
    !busy && needsDijiang && Boolean(dijiangStore.lastError),
  );
  const showWarnBanner = $derived(
    !busy &&
      !showErrorBanner &&
      needsDijiang &&
      !verifiedBase &&
      (dijiangStore.isResultStale ||
        Boolean(dijiangStore.result && !dijiangStore.result.verified)),
  );
  const hasGrowIssue = $derived(
    summary.growInsufficientLevelKinds.length > 0 ||
      summary.growZeroOutputKinds.length > 0 ||
      summary.growMissingPlotKinds.length > 0,
  );
  const netFarmSanity = $derived(Math.max(0, Math.ceil(summary.withBaseSanity)));
  const formatKindDay = (days: number | null) =>
    days === null ? "--" : Number.isFinite(days) ? `${days.toFixed(1)}d` : "--";
</script>

<section
  class="ef-panel ef-panel--clip"
  aria-label="养成消耗汇总"
  aria-busy={busy}
>
  <ProgressBar active={busy} label="正在同步帝江号排班产出" />

  <div class={["ef-kpi-strip", busy && verifiedBase && "ef-stale"]}>
    <div class="ef-kpi-cell">
      <div class="ef-kpi-label">
        <span class="ef-kpi-dot" style:background="var(--accent-bright)"></span>
        <span>协议空间毕业耗时</span>
        <HelpTip title="毕业耗时与整数把数口径">
          <p>按设定的每日理智与各副本实际整数把数求解，并可选叠加已校验的制造舱每日经验产出。61-90 级认知载体已按 2.5× 折算。</p>
        </HelpTip>
      </div>
      <div class="ef-kpi-value">
        <span class="font-display-num">{summary.withBaseDays.toFixed(1)}</span><small>天</small>
      </div>
      <div class="ef-kpi-sub ps-sub tabular-nums">
        <span>纯刷本 {summary.pureFarmDays.toFixed(1)} 天</span>
        {#if summary.daysSaved >= 0.05}
          <span class="ef-divider-slash">/</span>
          <span class="is-ok">基建省 {summary.daysSaved.toFixed(1)} 天</span>
        {/if}
      </div>
    </div>

    <div class="ef-kpi-cell">
      <div class="ef-kpi-label">
        <span class="ef-kpi-dot" style:background="var(--cat-grow)"></span>
        <span>培养舱质料周期</span>
        <HelpTip title="培养舱质料培育周期">
          <p>干员精阶需菌类、技能升级需晶植、武器突破需矿物；按帝江号各品类实际等效小时与培养舱等级核算。</p>
        </HelpTip>
      </div>
      <div class="ef-kpi-value">
        {#if summary.growTotalDays !== null && !hasGrowIssue}
          <span class="font-display-num">{summary.growTotalDays.toFixed(1)}</span><small>天</small>
        {:else if hasGrowIssue}
          <span class="font-display-num is-warn-val">--</span><small class="is-warn-sm">需调整</small>
        {:else if busy}
          <span class="ef-skel ps-skel-val"></span>
        {:else}
          <span class="font-display-num is-muted-val">--</span><small>天</small>
        {/if}
      </div>
      <div class="ef-kpi-sub ps-sub tabular-nums">
        {#if summary.growInsufficientLevelKinds.length > 0}
          <span class="is-warn-sm">
            等级不足：{summary.growInsufficientLevelKinds.map((x) => `${x.label}需 Lv.${x.requiredLevel}`).join(" / ")}
          </span>
        {:else if summary.growZeroOutputKinds.length > 0}
          <span class="is-warn-sm">0 产出：{summary.growZeroOutputKinds.join(" / ")}</span>
        {:else if summary.growMissingPlotKinds.length > 0}
          <span class="is-warn-sm">未排地块：{summary.growMissingPlotKinds.join(" / ")}</span>
        {:else if summary.growHasUnsolved}
          <span>{busy ? "正在同步帝江号排班" : "待计算排班"}</span>
        {:else}
          <span>晶 {formatKindDay(summary.growDaysByKind.crystal)}<span class="ef-divider-slash">/</span>菌 {formatKindDay(summary.growDaysByKind.fungus)}<span class="ef-divider-slash">/</span>矿 {formatKindDay(summary.growDaysByKind.mineral)}</span>
        {/if}
        {#if summary.recommendedGrow}
          <button
            type="button"
            class="ef-btn ef-btn--xs ef-btn--accent"
            onclick={() => dijiangStore.applyRecommendedGrow(summary.recommendedGrow!)}
          >
            按缺口调地块
          </button>
        {/if}
        {#if hasGrowIssue}
          <a href="/dijiang" class="ef-btn ef-btn--xs">
            <span>去帝江号</span><ArrowRight size={11} />
          </a>
        {/if}
      </div>
    </div>

    <div class="ef-kpi-cell">
      <div class="ef-kpi-label"><span class="ef-kpi-dot" style:background="var(--cat-op)"></span><span>协议空间净理智</span></div>
      <div class="ef-kpi-value"><span class="font-display-num">{netFarmSanity}</span><small>理智</small></div>
      <div class="ef-kpi-sub ps-sub tabular-nums">
        <span>路线 {Math.ceil(summary.pureFarmSanity)}</span>
        {#if Math.ceil(summary.pureFarmEquivSanity) !== Math.ceil(summary.pureFarmSanity)}
          <span class="ef-divider-slash">/</span><span>等效 {Math.ceil(summary.pureFarmEquivSanity)}</span>
        {/if}
        {#if summary.baseSavedSanity > 1}
          <span class="ef-divider-slash">/</span><span class="is-ok">省 {Math.round(summary.baseSavedSanity)}</span>
        {/if}
      </div>
    </div>

    <div class="ef-kpi-cell">
      <div class="ef-kpi-label"><span class="ef-kpi-dot" style:background="var(--cat-clue)"></span><span>折金票净缺口</span></div>
      <div class="ef-kpi-value"><span class="font-display-num">{(summary.netTcreds / 10_000).toFixed(1)}</span><small>万</small></div>
      <div class="ef-kpi-sub ef-trunc tabular-nums">
        作战 {formatWan(summary.netCombatExp)}<span class="ef-divider-slash">/</span>认知 {formatWan(summary.netCognitiveExp)}<span class="ef-divider-slash">/</span>武 {formatWan(summary.netWeaponExp)}
      </div>
    </div>
  </div>
</section>

{#if showErrorBanner}
  <div class="ef-banner ef-banner--danger ef-banner--center ps-notice" role="alert">
    <AlertTriangle size={14} />
    <span class="ps-notice-text">{dijiangStore.lastError}</span>
    <div class="ps-notice-acts">
      <a href="/dijiang" class="ef-btn ef-btn--xs">
        <span>去帝江号</span><ArrowRight size={11} />
      </a>
      <button
        type="button"
        class="ef-btn ef-btn--xs ef-btn--primary"
        onclick={() => void dijiangStore.runSolve()}
      >
        <RefreshCw size={12} /><span>重试</span>
      </button>
    </div>
  </div>
{:else if showWarnBanner}
  <div class="ef-banner ef-banner--warn ef-banner--center ps-notice" role="status">
    <AlertTriangle size={14} />
    <span class="ps-notice-text">
      {#if dijiangStore.isResultStale}
        帝江号配置或名册已改，基建日产暂按 0 估算
      {:else}
        帝江号排班未通过校验，基建日产暂按 0 估算
      {/if}
    </span>
    <div class="ps-notice-acts">
      <a href="/dijiang" class="ef-btn ef-btn--xs">
        <span>去帝江号</span><ArrowRight size={11} />
      </a>
      <button
        type="button"
        class="ef-btn ef-btn--xs ef-btn--primary"
        onclick={() => void dijiangStore.runSolve()}
      >
        <RefreshCw size={12} /><span>重新计算</span>
      </button>
    </div>
  </div>
{/if}

<style>
  .ps-notice { flex-wrap: wrap; }
  .ps-notice-text { flex: 1 1 12rem; min-width: 0; }
  .ps-notice-acts { display: inline-flex; align-items: center; gap: 0.35rem; flex-shrink: 0; margin-left: auto; }
  .ps-sub { display: flex; flex-wrap: wrap; align-items: center; gap: 0.2rem 0.25rem; }
  .is-ok { color: var(--ok); }
  .is-warn-val { color: var(--warn); }
  .is-muted-val { color: var(--ink-muted); }
  .is-warn-sm { color: var(--warn); font-weight: 600; }
  .ps-skel-val { width: 4rem; height: 1.5rem; }
</style>
