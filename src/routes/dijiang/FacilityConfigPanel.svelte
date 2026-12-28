<script lang="ts">
  import { Users } from "@lucide/svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import SegmentedControl from "#lib/components/ui/SegmentedControl.svelte";
  import { getShipCatalog } from "#lib/domains/dijiang/catalog";
  import type { DijiangConfig, MfgKind } from "#lib/domains/dijiang/types";
  import { compareOperatorsFeaturedFirst } from "#lib/domains/operators/sort";
  import { formatDijiangGoal, formatDijiangRoom } from "#lib/i18n/dijiang";
  import { dijiangStore } from "#lib/stores/dijiang.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import { clamp } from "#lib/utils/math";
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
  const CENTER_LV_OPTIONS = [1, 2, 3, 4, 5].map((lv) => ({ value: lv, label: String(lv) }));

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
      label: lv === 0 ? "关" : String(lv),
      disabled: lv > maxGuestLv,
    })),
  );
  const mfgLvOptions = $derived(
    [1, 2, 3].map((lv) => ({
      value: lv,
      label: String(lv),
      disabled: lv > maxMfgLv,
    })),
  );
  const growLvOptions = $derived(
    [0, 1, 2, 3].map((lv) => ({
      value: lv,
      label: lv === 0 ? "关" : String(lv),
      disabled: lv > maxGrowLv,
    })),
  );
  const maxPlots = $derived(config.levels.grow * 3);
  const usedPlots = $derived(config.grow.crystal + config.grow.fungus + config.grow.mineral);

  function clampGrow(g: DijiangConfig["grow"], max: number): DijiangConfig["grow"] {
    const crystal = Math.min(g.crystal, max);
    const fungus = Math.min(g.fungus, max - crystal);
    const mineral = Math.min(g.mineral, max - crystal - fungus);
    return { crystal, fungus, mineral };
  }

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
        grow: clampGrow(prev.grow, nextGrowLv * 3),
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
      <div class="dj-lv-seg">
        <SegmentedControl
          value={config.levels.center}
          options={CENTER_LV_OPTIONS}
          ariaLabel="{formatDijiangRoom('control_center')}等级"
          onchange={updateCenter}
        />
      </div>
    </div>
    <div class="dj-lv-row">
      <span>{formatDijiangRoom("reception")}</span>
      <div class="dj-lv-seg">
        <SegmentedControl
          value={config.levels.guest}
          options={guestLvOptions}
          ariaLabel="{formatDijiangRoom('reception')}等级"
          onchange={(lv) => dijiangStore.updateConfig((p) => ({ ...p, levels: { ...p.levels, guest: lv } }))}
        />
      </div>
    </div>
    <div class="dj-lv-row">
      <span>制造舱 1/2</span>
      <div class="dj-lv-pair dj-lv-seg">
        <SegmentedControl
          value={config.levels.mfg1}
          options={mfgLvOptions}
          ariaLabel="{formatDijiangRoom('manufacture1')}等级"
          onchange={(lv) => dijiangStore.updateConfig((p) => ({ ...p, levels: { ...p.levels, mfg1: lv } }))}
        />
        <SegmentedControl
          value={config.levels.mfg2}
          options={mfgLvOptions}
          ariaLabel="{formatDijiangRoom('manufacture2')}等级"
          onchange={(lv) => dijiangStore.updateConfig((p) => ({ ...p, levels: { ...p.levels, mfg2: lv } }))}
        />
      </div>
    </div>
    <div class="dj-mfg-row">
      <SegmentedControl size="sm" fullWidth value={config.mfg[0]} options={MFG_OPTIONS} ariaLabel="{formatDijiangRoom('manufacture1')}配方" onchange={(v) => dijiangStore.updateConfig((p) => ({ ...p, mfg: [v, p.mfg[1]] }))} />
      <SegmentedControl size="sm" fullWidth value={config.mfg[1]} options={MFG_OPTIONS} ariaLabel="{formatDijiangRoom('manufacture2')}配方" onchange={(v) => dijiangStore.updateConfig((p) => ({ ...p, mfg: [p.mfg[0], v] }))} />
    </div>
    {#if plannerSummary?.recommendedMfg}
      <button type="button" class="ef-btn ef-btn--xs" onclick={() => dijiangStore.applyRecommendedMfg(plannerSummary.recommendedMfg!)}>
        按养成缺口调制造：{plannerSummary.recommendedMfgLabel}
      </button>
    {/if}

    <div class="dj-lv-row">
      <span class="tabular-nums">{formatDijiangRoom("growth_chamber")}（{usedPlots}/{maxPlots}）</span>
      <div class="dj-lv-seg">
        <SegmentedControl
          value={config.levels.grow}
          options={growLvOptions}
          ariaLabel="{formatDijiangRoom('growth_chamber')}等级"
          onchange={(lv) =>
            dijiangStore.updateConfig((p) => ({
              ...p,
              levels: { ...p.levels, grow: lv },
              grow: clampGrow(p.grow, lv * 3),
            }))}
        />
      </div>
    </div>
    {#if maxPlots > 0}
      <div class="dj-grow-grid">
        {#each GROW_KEYS as k (k)}
          <label class="dj-grow-box">
            <span>{formatDijiangGoal(k)}</span>
            <input
              type="number"
              min={0}
              max={maxPlots}
              value={config.grow[k]}
              class="ef-input dj-grow-in tabular-nums"
              oninput={(e) => {
                const v = clamp(Number(e.currentTarget.value) || 0, 0, maxPlots);
                dijiangStore.updateConfig((p) => ({ ...p, grow: clampGrow({ ...p.grow, [k]: v }, maxPlots) }));
              }}
            />
          </label>
        {/each}
      </div>
    {/if}
    {#if plannerSummary?.recommendedGrow}
      <button type="button" class="ef-btn ef-btn--xs" onclick={() => dijiangStore.applyRecommendedGrow(plannerSummary.recommendedGrow!)}>
        按养成缺口填配比：{plannerSummary.recommendedGrowLabel}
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
  .dj-lv-pair { display: flex; gap: 0.25rem; }
  .dj-lv-seg :global(.seg-root) { height: 1.55rem; }
  .dj-lv-seg :global(.seg-item) { min-width: 1.5rem; padding: 0 0.25rem; font-size: 0.6875rem; }
  .dj-mfg-row { display: grid; grid-template-columns: 1fr 1fr; gap: 0.35rem; }
  .dj-mfg-row :global(.seg-root) { min-width: 0; overflow: hidden; }
  .dj-mfg-row :global(.seg-root .seg-item) { min-width: 0; padding: 0 0.25rem; font-size: 0.6875rem; }
  .dj-grow-grid { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 0.35rem; }
  .dj-grow-box { display: flex; flex-direction: column; gap: 2px; font-size: 0.65rem; color: var(--ink-muted); }
  .dj-grow-in { width: 100%; text-align: right; font-weight: 600; }
  .dj-muted { font-size: 0.6875rem; color: var(--ink-muted); }
</style>
