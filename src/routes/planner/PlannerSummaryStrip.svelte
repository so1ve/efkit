<script lang="ts">
  import { ArrowRight, RefreshCw } from "@lucide/svelte";
  import HelpTip from "#lib/components/ui/HelpTip.svelte";
  import { dijiangStore } from "#lib/stores/dijiang.svelte";
  import { plannerStore } from "#lib/stores/planner.svelte";
  import { formatWan } from "#lib/utils/format";
  import { usePlannerUi } from "./context";

  const ui = usePlannerUi();
  const summary = $derived(ui.summary);

  const includeBase = $derived(plannerStore.state.includeBaseOutput);
  const verifiedBase = $derived(dijiangStore.verifiedDailyOutput);
  const netFarmSanity = $derived(Math.max(0, Math.ceil(summary.withBaseSanity)));
  const formatKindDay = (days: number | null) =>
    days === null ? "--" : Number.isFinite(days) ? `${days.toFixed(1)}d` : "--";
</script>

{#if includeBase && !verifiedBase}
  <div class="ef-banner ef-banner--accent ps-notice" role="status">
    <span>
      {#if dijiangStore.solving}
        正在计算帝江号排班日均产出，当前暂按 0 日产估算...
      {:else if dijiangStore.isResultStale}
        基建配置或名册已变更，已停用过期排班产出（当前按 0 日产估算）
      {:else if dijiangStore.result && !dijiangStore.result.verified}
        当前帝江号排班未通过校验，已停用基建产出（当前按 0 日产估算）
      {:else}
        尚未计算基建排班，当前按 0 日产估算
      {/if}
    </span>
    <div class="ps-notice-acts">
      <a href="/dijiang" class="ef-btn ef-btn--xs">
        <span>帝江号</span><ArrowRight size={11} />
      </a>
      {#if !dijiangStore.solving}
        <button
          type="button"
          class="ef-btn ef-btn--xs ef-btn--primary"
          onclick={() => void dijiangStore.runSolve()}
        >
          <RefreshCw size={12} /><span>立即更新基建产出</span>
        </button>
      {/if}
    </div>
  </div>
{/if}

<section class="ef-panel ef-kpi-strip">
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
      纯刷本 {summary.pureFarmDays.toFixed(1)} 天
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
      {#if summary.growInsufficientLevelKinds.length > 0}
        <span class="is-warn">培养舱等级不足</span>
      {:else if summary.growZeroOutputKinds.length > 0}
        <span class="is-warn">排班 0 产出</span>
      {:else if summary.growMissingPlotKinds.length > 0}
        <span class="is-warn">缺培养地块</span>
      {:else if summary.growTotalDays === null}
        <span class="is-muted-val">{dijiangStore.solving ? "计算中..." : "待计算排班"}</span>
      {:else}
        <span class="font-display-num">{summary.growTotalDays.toFixed(1)}</span><small>天</small>
      {/if}
    </div>
    <div class="ef-kpi-sub ps-sub tabular-nums">
      {#if summary.growInsufficientLevelKinds.length > 0}
        <span class="is-warn-sm">
          {summary.growInsufficientLevelKinds.map((x) => `${x.label}需 Lv.${x.requiredLevel}`).join(" / ")}
        </span>
      {:else if summary.growZeroOutputKinds.length > 0}
        <span class="is-warn-sm">0 产出：{summary.growZeroOutputKinds.join(" / ")}</span>
      {:else if summary.growMissingPlotKinds.length > 0}
        <span class="is-warn-sm">未分配：{summary.growMissingPlotKinds.join(" / ")}</span>
      {:else if summary.growHasUnsolved}
        <span>等待帝江号排班求解结果</span>
      {:else}
        晶 {formatKindDay(summary.growDaysByKind.crystal)} / 菌 {formatKindDay(summary.growDaysByKind.fungus)} / 矿 {formatKindDay(summary.growDaysByKind.mineral)}
      {/if}
      {#if summary.recommendedGrow}
        <button
          type="button"
          class="ef-btn ef-btn--xs ps-adj-btn"
          onclick={() => dijiangStore.applyRecommendedGrow(summary.recommendedGrow!)}
        >
          一键调地块
        </button>
      {/if}
      {#if summary.growInsufficientLevelKinds.length > 0 || summary.growZeroOutputKinds.length > 0 || summary.growMissingPlotKinds.length > 0}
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
      路线 {Math.ceil(summary.pureFarmSanity)}
      {#if Math.ceil(summary.pureFarmEquivSanity) !== Math.ceil(summary.pureFarmSanity)}
        <span class="ef-divider-slash">/</span>等效 {Math.ceil(summary.pureFarmEquivSanity)}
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
      作战{formatWan(summary.netCombatExp)} / 认知{formatWan(summary.netCognitiveExp)} / 武{formatWan(summary.netWeaponExp)}
    </div>
  </div>
</section>

<style>
  .ps-notice { flex-wrap: wrap; align-items: center; justify-content: space-between; }
  .ps-notice-acts { display: inline-flex; align-items: center; gap: 0.35rem; }
  .ps-sub { display: flex; flex-wrap: wrap; align-items: center; gap: 0.25rem; }
  .is-ok { color: var(--ok); }
  .is-warn { color: var(--warn); font-weight: 600; font-size: 1rem; }
  .is-muted-val { color: var(--ink-muted); font-weight: 600; font-size: 1rem; }
  .is-warn-sm { color: var(--warn); font-weight: 600; }
  .ps-adj-btn { border-color: var(--accent); background: var(--accent-bg); color: var(--ink); }
</style>
