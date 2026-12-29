<script lang="ts">
  import { Users } from "@lucide/svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import SegmentedControl from "#lib/components/ui/SegmentedControl.svelte";
  import UnitNumberInput from "#lib/components/ui/UnitNumberInput.svelte";
  import { getShipCatalog } from "#lib/domains/dijiang/catalog";
  import {
    allocateGrowPlot,
    clampGrowAllocation,
  } from "#lib/domains/dijiang/config";
  import type { MfgKind } from "#lib/domains/dijiang/types";
  import { compareOperatorsFeaturedFirst } from "#lib/domains/operators/sort";
  import {
    DIJIANG_GROW_GRADE_LABELS,
    formatDijiangGoal,
    formatDijiangRoom,
  } from "#lib/i18n/dijiang";
  import { dijiangStore } from "#lib/stores/dijiang.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import { useDijiangUi } from "./context";
  import StrategyConfigSection from "./StrategyConfigSection.svelte";

  const ui = useDijiangUi();
  const availableCount = $derived(ui.availableCount);
  const plannerSummary = $derived(ui.plannerSummary);

  const MFG_OPTIONS = [
    { value: "op_exp" as MfgKind, label: formatDijiangGoal("op_exp") },
    { value: "wp_exp" as MfgKind, label: formatDijiangGoal("wp_exp") },
  ] as const;

  const GROW_KEYS = ["crystal", "fungus", "mineral"] as const;
  const GROW_GRADE_BY_LV = [
    null,
    DIJIANG_GROW_GRADE_LABELS.purple1,
    DIJIANG_GROW_GRADE_LABELS.purple2,
    DIJIANG_GROW_GRADE_LABELS.gold,
  ] as const;
  const CENTER_LV_OPTIONS = [1, 2, 3, 4, 5].map((lv) => ({
    value: lv,
    label: `${lv}级`,
    title: `总控中枢 ${lv} 级`,
  }));

  const shipCatalog = getShipCatalog();
  const config = $derived(dijiangStore.config);

  const ownedOperators = $derived(
    shipCatalog
      .filter((op) => Boolean(rosterStore.roster[op.id]?.owned))
      .sort(compareOperatorsFeaturedFirst),
  );
  const previewOperators = $derived(ownedOperators.slice(0, 6));

  const maxMfgLv = $derived(config.levels.center >= 4 ? 3 : config.levels.center >= 2 ? 2 : 1);
  const maxGrowLv = $derived(
    config.levels.center >= 5 ? 3 : config.levels.center >= 3 ? 2 : config.levels.center >= 2 ? 1 : 0,
  );
  const maxGuestLv = $derived(
    config.levels.center >= 5 ? 3 : config.levels.center >= 4 ? 2 : config.levels.center >= 3 ? 1 : 0,
  );
  const guestLvOptions = $derived(
    [0, 1, 2, 3].map((lv) => ({
      value: lv,
      label: lv === 0 ? "关" : `${lv}级`,
      title: lv === 0 ? "未建造 / 不排班" : `会客室 ${lv} 级（${lv} 工位）`,
      disabled: lv > maxGuestLv,
    })),
  );
  const mfgLvOptions = $derived(
    [1, 2, 3].map((lv) => ({
      value: lv,
      label: `${lv}级`,
      title: `制造舱 ${lv} 级（${lv} 工位）`,
      disabled: lv > maxMfgLv,
    })),
  );
  const growLvOptions = $derived(
    [0, 1, 2, 3].map((lv) => ({
      value: lv,
      label: lv === 0 ? "关" : `${lv}级`,
      title:
        lv === 0
          ? "未建造 / 不排班"
          : `培养舱 ${lv} 级：${lv * 3} 格培养位（${GROW_GRADE_BY_LV[lv]}）`,
      disabled: lv > maxGrowLv,
    })),
  );
  const maxPlots = $derived(config.levels.grow * 3);
  const usedPlots = $derived(config.grow.crystal + config.grow.fungus + config.grow.mineral);
  const growGradeLabel = $derived(GROW_GRADE_BY_LV[config.levels.grow] ?? null);

  function updateCenter(level: number) {
    const mMfg = level >= 4 ? 3 : level >= 2 ? 2 : 1;
    const mGrow = level >= 5 ? 3 : level >= 3 ? 2 : level >= 2 ? 1 : 0;
    const mGuest = level >= 5 ? 3 : level >= 4 ? 2 : level >= 3 ? 1 : 0;
    dijiangStore.updateConfig((prev) => {
      const nextGrowLv = Math.min(prev.levels.grow, mGrow);
      return {
        ...prev,
        levels: {
          center: level,
          mfg1: Math.min(prev.levels.mfg1, mMfg),
          mfg2: Math.min(prev.levels.mfg2, mMfg),
          grow: nextGrowLv,
          guest: Math.min(prev.levels.guest, mGuest),
        },
        grow: clampGrowAllocation(prev.grow, nextGrowLv * 3),
      };
    });
  }

  function updateGrowLevel(level: number) {
    dijiangStore.updateConfig((prev) => {
      const nextMax = level * 3;
      const prevTotal = prev.grow.crystal + prev.grow.fungus + prev.grow.mineral;
      const nextGrow =
        level === 0
          ? { crystal: 0, fungus: 0, mineral: 0 }
          : prev.levels.grow === 0 && prevTotal === 0
            ? { crystal: nextMax, fungus: 0, mineral: 0 }
            : clampGrowAllocation(prev.grow, nextMax);
      return {
        ...prev,
        levels: { ...prev.levels, grow: level },
        grow: nextGrow,
      };
    });
  }
</script>

<div class="dj-cfg">
  <section data-tour="roster" class="dj-cfg-sec">
    <div class="dj-cfg-row">
      <strong>可用干员 ({availableCount})</strong>
      <button type="button" class="ef-btn ef-btn--xs" onclick={ui.openRoster}>
        <Users size={12} />快速勾选
      </button>
    </div>
    <div class="dj-av-strip">
      {#each previewOperators as op (op.id)}
        <OperatorAvatar name={op.id} size="sm" />
      {/each}
      {#if ownedOperators.length > 6}
        <span class="dj-muted tabular-nums">+{ownedOperators.length - 6}</span>
      {/if}
    </div>
    <a href="/operators" class="dj-roster-link">去干员页详细维护</a>
  </section>

  <section data-tour="facilities" class="dj-cfg-sec">
    <strong>舱室等级与配方</strong>
    <div class="dj-lv-row">
      <span>{formatDijiangRoom("control_center")}</span>
      <SegmentedControl
        size="xs"
        value={config.levels.center}
        options={CENTER_LV_OPTIONS}
        ariaLabel="{formatDijiangRoom('control_center')}等级"
        onchange={updateCenter}
      />
    </div>
    <div class="dj-lv-row">
      <span>{formatDijiangRoom("reception")}</span>
      <SegmentedControl
        size="xs"
        value={config.levels.guest}
        options={guestLvOptions}
        ariaLabel="{formatDijiangRoom('reception')}等级"
        onchange={(lv) => dijiangStore.updateConfig((p) => ({ ...p, levels: { ...p.levels, guest: lv } }))}
      />
    </div>

    <div class="dj-room-block">
      <div class="dj-lv-row">
        <span>{formatDijiangRoom("manufacture1")}</span>
        <SegmentedControl
          size="xs"
          value={config.levels.mfg1}
          options={mfgLvOptions}
          ariaLabel="{formatDijiangRoom('manufacture1')}等级"
          onchange={(lv) => dijiangStore.updateConfig((p) => ({ ...p, levels: { ...p.levels, mfg1: lv } }))}
        />
      </div>
      <SegmentedControl
        size="xs"
        fullWidth
        value={config.mfg[0]}
        options={MFG_OPTIONS}
        ariaLabel="{formatDijiangRoom('manufacture1')}配方"
        onchange={(v) => dijiangStore.updateConfig((p) => ({ ...p, mfg: [v, p.mfg[1]] }))}
      />
    </div>

    <div class="dj-room-block">
      <div class="dj-lv-row">
        <span>{formatDijiangRoom("manufacture2")}</span>
        <SegmentedControl
          size="xs"
          value={config.levels.mfg2}
          options={mfgLvOptions}
          ariaLabel="{formatDijiangRoom('manufacture2')}等级"
          onchange={(lv) => dijiangStore.updateConfig((p) => ({ ...p, levels: { ...p.levels, mfg2: lv } }))}
        />
      </div>
      <SegmentedControl
        size="xs"
        fullWidth
        value={config.mfg[1]}
        options={MFG_OPTIONS}
        ariaLabel="{formatDijiangRoom('manufacture2')}配方"
        onchange={(v) => dijiangStore.updateConfig((p) => ({ ...p, mfg: [p.mfg[0], v] }))}
      />
    </div>

    {#if plannerSummary?.recommendedMfg}
      <button type="button" class="ef-btn ef-btn--xs" onclick={() => dijiangStore.applyRecommendedMfg(plannerSummary.recommendedMfg!)}>
        按缺口调制造：{plannerSummary.recommendedMfgLabel}
      </button>
    {/if}

    <div class="dj-room-block">
      <div class="dj-lv-row">
        <span>{formatDijiangRoom("growth_chamber")}</span>
        <SegmentedControl
          size="xs"
          value={config.levels.grow}
          options={growLvOptions}
          ariaLabel="{formatDijiangRoom('growth_chamber')}等级"
          onchange={updateGrowLevel}
        />
      </div>
      {#if maxPlots > 0}
        <div class="dj-grow-head">
          <span>培养位{#if growGradeLabel}（{growGradeLabel}）{/if}</span>
          <span class={["dj-plot-stat tabular-nums", usedPlots === 0 && "is-warn"]}>
            {usedPlots} / {maxPlots} 格{usedPlots === 0 ? "（未种植）" : ""}
          </span>
        </div>
        <div class="dj-grow-grid">
          {#each GROW_KEYS as k (k)}
            <div class="dj-grow-box">
              <span>{formatDijiangGoal(k)}</span>
              <UnitNumberInput
                integer
                commitMode="immediate"
                min={0}
                max={maxPlots}
                surface="raised"
                value={config.grow[k]}
                ariaLabel="{formatDijiangGoal(k)}培养位"
                class="dj-grow-in"
                onchange={(v) =>
                  dijiangStore.updateConfig((p) => ({
                    ...p,
                    grow: allocateGrowPlot(p.grow, k, v, maxPlots),
                  }))}
              />
            </div>
          {/each}
        </div>
      {/if}
    </div>
    {#if plannerSummary?.recommendedGrow}
      <button type="button" class="ef-btn ef-btn--xs ef-btn--accent" onclick={() => dijiangStore.applyRecommendedGrow(plannerSummary.recommendedGrow!)}>
        按缺口调培养舱：{plannerSummary.recommendedGrowLabel}
      </button>
    {/if}
  </section>

  <StrategyConfigSection />
</div>

<style>
  .dj-cfg { display: flex; flex-direction: column; }
  .dj-cfg-sec {
    display: flex; flex-direction: column; gap: 0.55rem;
    padding: 0.875rem; border-bottom: 1px solid var(--border-subtle); font-size: 0.75rem;
  }
  .dj-cfg-row { display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .dj-av-strip { display: flex; align-items: center; gap: 0.25rem; }
  .dj-roster-link { font-size: 0.6875rem; color: var(--auto); font-weight: 500; }
  .dj-roster-link:hover { text-decoration: underline; }
  .dj-lv-row { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.35rem 0.4rem; }
  .dj-lv-row > span { white-space: nowrap; flex-shrink: 0; }
  .dj-room-block {
    display: flex; flex-direction: column; gap: 0.35rem;
    padding-top: 0.45rem; border-top: 1px solid var(--border-subtle);
  }
  .dj-grow-head {
    display: flex; align-items: center; justify-content: space-between; gap: 0.4rem;
    font-size: 0.6875rem; color: var(--ink-muted);
  }
  .dj-plot-stat { font-weight: 600; color: var(--ink-secondary); }
  .dj-plot-stat.is-warn { color: var(--warn); }
  .dj-grow-grid { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 0.35rem; }
  .dj-grow-box { display: flex; flex-direction: column; gap: 2px; font-size: 0.65rem; color: var(--ink-muted); }
  :global(.dj-grow-in) { width: 100%; }
  :global(.dj-grow-in .uni-input) { flex: 1; width: 100%; }
  .dj-muted { font-size: 0.6875rem; color: var(--ink-muted); }
</style>
