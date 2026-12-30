<script lang="ts">
  import { AlertCircle, ChevronDown, Loader2, Sliders, UserCheck, X } from "@lucide/svelte";
  import { CONSUMABLE_LABELS } from "#lib/i18n/combat-consumables";
  import { PROGRESSION_SOURCE_LABELS, SCENARIO_LABELS } from "#lib/i18n/combat-core";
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
  let dismissedRosterPrompt = $state(false);

  const rosterPrompt = $derived(
    dismissedRosterPrompt ? null : combatStore.personalRosterPrompt,
  );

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
            <span class="ef-skel cpt-skel"></span>
          {/if}
        </span>
        <span class="ef-divider-slash cpt-slash">/</span>
        <span class="cpt-mob-m">
          <small>停表</small>
          {#if solution}
            <strong class="font-display-num is-ok">{formatWan(solution.combatDps)}/s</strong>
          {:else}
            <span class="ef-skel cpt-skel"></span>
          {/if}
        </span>
      </div>

      <button
        type="button"
        data-testid="mobile-combat-config-toggle"
        aria-label={`${showMobileConfig ? "收起" : "展开"}战斗场景与配装设置${conditionCount ? `，已开启${conditionCount}项条件` : ""}${combatStore.hasAutoConsumables ? `，${CONSUMABLE_LABELS.auto}` : ""}`}
        aria-expanded={showMobileConfig}
        class={["ef-btn ef-btn--sm cpt-mob-toggle", showMobileConfig && "ef-btn--dark is-open"]}
        onclick={() => (showMobileConfig = !showMobileConfig)}
      >
        {#if busy}
          <span class="ef-spin"><Loader2 size={12} /></span>
        {:else}
          <Sliders size={12} />
        {/if}
        <span>
          {SCENARIO_LABELS[combatStore.state.scenario]}{isFixedWindow ? ` ${activeWindowSec}s` : ""}{targetCount > 1 ? ` ${targetCount}目标` : ""}{#if conditionCount}<span class="cpt-conditions">{conditionCount}条件</span>{/if}
        </span>
        {#if combatStore.hasAutoConsumables}<span class="cpt-auto-marker">{CONSUMABLE_LABELS.auto}{combatStore.autoConsumableSlotCount < 8 ? ` ${combatStore.autoConsumableSlotCount}` : ""}</span>{/if}
        <span class={["cpt-chev", showMobileConfig && "is-open"]}><ChevronDown size={12} /></span>
      </button>
    </div>
  </div>

  {#if showMobileConfig}
    <div class="ef-panel cpt-mob-panel">
      <ProgressionScopeControls layout="stacked" />
      <ScenarioEnemyBar layout="stacked" />
    </div>
  {/if}

  <div class="cpt-row2">
    <ProgressionScopeControls layout="inline" />
    <span class="ef-vdiv" aria-hidden="true"></span>
    <ScenarioEnemyBar layout="inline" />
  </div>

  {#if rosterPrompt}
    <div class="ef-banner ef-banner--accent ef-banner--center cpt-roster-hint" role="status">
      <span class="cpt-rh-copy">
        <UserCheck size={13} />
        <span>
          名册中有 <strong>{rosterPrompt.diffCount}</strong> 名当前队伍干员的个人练度/潜能（当前为「{PROGRESSION_SOURCE_LABELS[rosterPrompt.currentSource]}」）
        </span>
      </span>
      <span class="cpt-rh-actions">
        <button
          type="button"
          class="ef-btn ef-btn--sm ef-btn--primary"
          onclick={() => combatStore.setProgressionSource("roster")}
        >
          切至我的名册
        </button>
        <button
          type="button"
          class="ef-btn ef-btn--sm ef-btn--ghost cpt-rh-close"
          aria-label="暂不提示"
          title="暂不提示"
          onclick={() => (dismissedRosterPrompt = true)}
        >
          <X size={13} />
        </button>
      </span>
    </div>
  {/if}

  {#if combatStore.solveError}
    <div role="alert" class="ef-banner ef-banner--danger ef-banner--center">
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
  .cpt-slash { margin: 0; }
  @media (max-width: 359px) {
    .cpt-mob-metrics { gap: 0.125rem 0.25rem; }
    .cpt-slash { display: none; }
  }
  .cpt-skel { width: 2.75rem; height: 0.875rem; }
  .cpt-mob-toggle { height: 1.875rem; flex-shrink: 0; font-size: 0.6875rem; font-weight: 600; }
  .cpt-mob-toggle:not(.ef-btn--dark) { color: var(--ink); }
  .cpt-conditions::before { content: ""; display: inline-block; width: 2px; height: 2px; margin: 0 0.25rem; vertical-align: middle; border-radius: 50%; background: currentColor; }
  .cpt-auto-marker { padding: 0.12rem 0.2rem; border-radius: var(--radius-xs); background: var(--auto-bg); color: var(--auto); font-size: 0.625rem; }
  .cpt-mob-toggle.is-open .cpt-auto-marker { background: color-mix(in srgb, var(--auto) 8%, var(--surface)); }
  .cpt-chev { display: inline-flex; transition: transform var(--motion-fast) ease; }
  .cpt-chev.is-open { transform: rotate(180deg); }
  .cpt-mob-panel { display: flex; flex-direction: column; gap: 0.5rem; padding: 0.625rem; }
  @media (min-width: 768px) { .cpt-mob-panel { display: none; } }
  .cpt-row2 { display: none; flex-wrap: wrap; align-items: center; gap: 0.375rem 0.625rem; }
  .cpt-roster-hint {
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 0.375rem 0.625rem;
    padding: 0.35rem 0.6rem;
    font-size: 0.75rem;
  }
  .cpt-rh-copy {
    display: inline-flex;
    align-items: center;
    gap: 0.375rem;
    min-width: 0;
  }
  .cpt-rh-copy strong { font-weight: 700; color: var(--ink); }
  .cpt-rh-actions {
    display: inline-flex;
    align-items: center;
    gap: 0.25rem;
    flex-shrink: 0;
  }
  .cpt-rh-close { padding-inline: 0.3rem; }
  @media (min-width: 768px) { .cpt-row2 { display: flex; } }
</style>
