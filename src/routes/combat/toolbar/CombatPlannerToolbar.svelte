<script lang="ts">
  import { AlertCircle, ChevronDown, Loader2, Sliders } from "@lucide/svelte";
  import { SCENARIO_MODE_LABELS } from "#lib/domains/combat/catalog";
  import { CONSUMABLE_LABELS } from "#lib/i18n/combat-consumables";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { formatWan } from "#lib/utils/format";
  import FeaturedPresetBar from "../squad/FeaturedPresetBar.svelte";
  import ProgressionScopeControls from "./ProgressionScopeControls.svelte";
  import ScenarioEnemyBar from "./ScenarioEnemyBar.svelte";

  let {
    presetBrowserOpen = false,
  }: {
    presetBrowserOpen?: boolean;
  } = $props();

  let showMobileConfig = $state(false);

  const solution = $derived(combatStore.activeSolution);
  const conditionCount = $derived(combatStore.activeConditionCount);
  const targetCount = $derived(combatStore.state.target.targetCount ?? 1);
  const isFixedWindow = $derived(
    combatStore.state.scenario === "hot_burst" || combatStore.state.scenario === "timed",
  );
  const activeWindowSec = $derived(
    combatStore.state.scenario === "hot_burst"
      ? combatStore.state.hotBurstSeconds
      : combatStore.state.timedSeconds,
  );
  const busy = $derived(combatStore.isSolving || combatStore.isOptimizingCustomGear);
</script>

<section data-tour="combat-presets" class="cpt-root">
  <div class="cpt-row1">
    <FeaturedPresetBar browserOpen={presetBrowserOpen} />

    <div class="cpt-mobile-strip">
      <div class="cpt-mob-metrics tabular-nums">
        <span class="cpt-mob-m">
          <small>{isFixedWindow ? "总伤" : "实机"}</small>
          {#if solution}
            <strong class="font-display-num">
              {isFixedWindow ? formatWan(solution.totalDamage) : `${formatWan(solution.elapsedDps)}/s`}
            </strong>
          {:else}
            <span class="cpt-skel"></span>
          {/if}
        </span>
        <span class="cpt-slash">/</span>
        <span class="cpt-mob-m">
          <small>停表</small>
          {#if solution}
            <strong class="font-display-num is-ok">{formatWan(solution.combatDps)}/s</strong>
          {:else}
            <span class="cpt-skel"></span>
          {/if}
        </span>
      </div>

      <button
        type="button"
        data-testid="mobile-combat-config-toggle"
        aria-label={`${showMobileConfig ? "收起" : "展开"}战斗场景与配装设置${conditionCount ? `，已开启${conditionCount}项条件` : ""}${combatStore.hasAutoConsumables ? `，${CONSUMABLE_LABELS.auto}` : ""}`}
        aria-expanded={showMobileConfig}
        class={["cpt-mob-toggle", showMobileConfig && "is-open"]}
        onclick={() => (showMobileConfig = !showMobileConfig)}
      >
        {#if busy}
          <span class="ef-spin"><Loader2 size={12} /></span>
        {:else}
          <Sliders size={12} />
        {/if}
        <span>
          {SCENARIO_MODE_LABELS[combatStore.state.scenario]}{isFixedWindow ? ` ${activeWindowSec}s` : ""}{targetCount > 1 ? ` ${targetCount}目标` : ""}{#if conditionCount}<span class="cpt-conditions">{conditionCount}条件</span>{/if}
        </span>
        {#if combatStore.hasAutoConsumables}<span class="cpt-auto-marker">{CONSUMABLE_LABELS.auto}{combatStore.autoConsumableSlotCount < 8 ? ` ${combatStore.autoConsumableSlotCount}` : ""}</span>{/if}
        <span class={["cpt-chev", showMobileConfig && "is-open"]}><ChevronDown size={12} /></span>
      </button>
    </div>
  </div>

  {#if showMobileConfig}
    <div class="cpt-mob-panel">
      <ProgressionScopeControls layout="stacked" />
      <ScenarioEnemyBar layout="stacked" />
    </div>
  {/if}

  <div class="cpt-row2">
    <ProgressionScopeControls layout="inline" />
    <span class="cpt-div" aria-hidden="true"></span>
    <ScenarioEnemyBar layout="inline" />
  </div>

  {#if combatStore.solveError}
    <div role="alert" class="cpt-err">
      <AlertCircle size={14} />
      <span>{combatStore.solveError}</span>
    </div>
  {/if}
</section>

<style>
  .cpt-root {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    border-bottom: 1px solid var(--border);
    padding-bottom: 0.625rem;
  }
  .cpt-row1 { position: relative; display: flex; flex-direction: column; gap: 0.5rem; }
  @media (min-width: 768px) {
    .cpt-row1 { flex-direction: row; align-items: center; justify-content: space-between; }
  }
  .cpt-mobile-strip {
    display: flex; align-items: center; justify-content: space-between; gap: 0.375rem;
    border-top: 1px solid var(--border-subtle); padding-top: 0.375rem;
  }
  @media (min-width: 768px) { .cpt-mobile-strip { display: none; } }
  .cpt-mob-metrics { display: flex; min-width: 0; flex-wrap: wrap; align-items: center; gap: 0.375rem; font-size: 0.6875rem; }
  .cpt-mob-m { display: inline-flex; align-items: baseline; gap: 0.25rem; }
  .cpt-mob-m small { font-size: 0.625rem; color: var(--ink-muted); }
  .cpt-mob-m strong { font-size: 0.875rem; font-weight: 700; color: var(--ink); }
  .cpt-mob-m strong.is-ok { font-size: 0.75rem; color: var(--ok); }
  .cpt-slash { color: var(--border-strong); }
  @media (max-width: 359px) {
    .cpt-mob-metrics { gap: 0.125rem 0.25rem; }
    .cpt-slash { display: none; }
  }
  .cpt-skel { display: inline-block; width: 2.75rem; height: 0.875rem; border-radius: 3px; background: color-mix(in srgb, var(--border) 70%, transparent); }
  .cpt-mob-toggle {
    display: inline-flex; height: 1.875rem; flex-shrink: 0; align-items: center; gap: 0.25rem;
    border-radius: 4px; border: 1px solid var(--border); background: var(--surface);
    padding: 0 0.5rem; font-size: 0.6875rem; font-weight: 600; color: var(--ink); white-space: nowrap;
  }
  .cpt-conditions::before { content: ""; display: inline-block; width: 2px; height: 2px; margin: 0 0.25rem; vertical-align: middle; border-radius: 50%; background: currentColor; }
  .cpt-mob-toggle.is-open { border-color: var(--ink); background: var(--ink); color: var(--surface); }
  .cpt-auto-marker { padding: 0.12rem 0.2rem; border-radius: 3px; background: var(--auto-bg); color: var(--auto); font-size: 0.625rem; }
  .cpt-mob-toggle.is-open .cpt-auto-marker { background: color-mix(in srgb, var(--auto) 8%, var(--surface)); }
  .cpt-chev { display: inline-flex; transition: transform 0.14s ease; }
  .cpt-chev.is-open { transform: rotate(180deg); }
  .cpt-mob-panel {
    display: flex; flex-direction: column; gap: 0.5rem;
    border-radius: 6px; border: 1px solid var(--border); background: var(--surface); padding: 0.625rem;
  }
  @media (min-width: 768px) { .cpt-mob-panel { display: none; } }
  .cpt-row2 { display: none; flex-wrap: wrap; align-items: center; gap: 0.375rem 0.625rem; }
  @media (min-width: 768px) { .cpt-row2 { display: flex; } }
  .cpt-div { height: 0.875rem; width: 1px; background: var(--border); }
  .cpt-err {
    display: flex; align-items: center; gap: 0.375rem; border-radius: 4px;
    border: 1px solid color-mix(in srgb, var(--danger) 40%, transparent);
    background: var(--danger-bg); padding: 0.375rem 0.625rem; font-size: 0.75rem; color: var(--danger);
  }
</style>
