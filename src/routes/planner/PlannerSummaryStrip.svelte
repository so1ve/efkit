<script lang="ts">
  import { RefreshCw } from "@lucide/svelte";
  import HelpTip from "#lib/components/ui/HelpTip.svelte";
  import { dijiangStore } from "#lib/stores/dijiang.svelte";
  import { plannerStore } from "#lib/stores/planner.svelte";
  import { formatWan } from "#lib/utils/format";
  import { usePlannerUi } from "./context";

  const ui = usePlannerUi();
  const summary = $derived(ui.summary);

  const includeBase = $derived(plannerStore.state.includeBaseOutput);
  const netFarmSanity = $derived(
    Math.max(0, Math.ceil(summary.pureFarmSanity - summary.baseSavedSanity)),
  );
</script>

{#if includeBase && dijiangStore.isResultStale}
  <div class="ef-banner ef-banner--accent ps-notice" role="status">
    <span>基建配置已变更，当前日均产出仍基于上次排班结果</span>
    <button
      type="button"
      class="ef-btn ef-btn--xs ef-btn--primary"
      disabled={dijiangStore.solving}
      onclick={() => void dijiangStore.runSolve()}
    >
      <RefreshCw size={12} class={dijiangStore.solving ? "ef-spin" : ""} />
      <span>{dijiangStore.solving ? "更新中..." : "立即更新基建产出"}</span>
    </button>
  </div>
{:else if includeBase && !dijiangStore.result}
  <div class="ef-banner ef-banner--accent ps-notice" role="status">
    <span>{dijiangStore.solving ? "正在计算帝江号排班日均产出..." : "尚未计算基建排班，当前按 0 日产估算"}</span>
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
{/if}

<section class="ef-panel ef-kpi-strip">
  <div class="ef-kpi-cell">
    <div class="ef-kpi-label">
      <span class="ef-kpi-dot" style:background="var(--accent-bright)"></span>
      <span>协议空间毕业耗时</span>
      <HelpTip title="毕业耗时与认知载体折算">
        <p>按设定的每日理智刷取协议空间五级关卡并可选叠加制造舱每日经验产出精确求解。61-90 级认知载体已按 2.5× 折算。</p>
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
        <p>干员精阶突破需菌类、技能升级/专精需晶植、武器进阶突破需矿物。</p>
      </HelpTip>
    </div>
    <div class="ef-kpi-value">
      {#if !Number.isFinite(summary.growTotalDays)}
        <span class="is-warn">缺培养地块</span>
      {:else}
        <span class="font-display-num">{summary.growTotalDays.toFixed(1)}</span><small>天</small>
      {/if}
    </div>
    <div class="ef-kpi-sub ps-sub tabular-nums">
      {#if summary.growMissingPlotKinds.length > 0}
        <span class="is-warn-sm">未分配：{summary.growMissingPlotKinds.join(" / ")}</span>
      {:else}
        晶 {summary.growDaysByKind.crystal.toFixed(1)}d / 菌 {summary.growDaysByKind.fungus.toFixed(1)}d / 矿 {summary.growDaysByKind.mineral.toFixed(1)}d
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
    </div>
  </div>

  <div class="ef-kpi-cell">
    <div class="ef-kpi-label"><span class="ef-kpi-dot" style:background="var(--cat-op)"></span><span>协议空间净理智</span></div>
    <div class="ef-kpi-value"><span class="font-display-num">{netFarmSanity}</span><small>理智</small></div>
    <div class="ef-kpi-sub ps-sub tabular-nums">
      无基建 {Math.ceil(summary.pureFarmSanity)}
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
  .ps-sub { display: flex; flex-wrap: wrap; align-items: center; gap: 0.25rem; }
  .is-ok { color: var(--ok); }
  .is-warn { color: var(--warn); font-weight: 600; font-size: 1rem; }
  .is-warn-sm { color: var(--warn); font-weight: 600; }
  .ps-adj-btn { border-color: var(--accent); background: var(--accent-bg); color: var(--ink); }
</style>
