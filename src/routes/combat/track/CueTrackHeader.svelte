<script lang="ts">
  import {
    ChevronDown,
    ClipboardPaste,
    GanttChartSquare,
    Lock,
    Play,
    Plus,
    Sliders,
    Sparkles,
  } from "@lucide/svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import ResponsivePopover from "#lib/components/ui/ResponsivePopover.svelte";
  import SegmentedControl from "#lib/components/ui/SegmentedControl.svelte";
  import TabsBar, { type TabItem } from "#lib/components/ui/TabsBar.svelte";
  import type { DerivedMovePolicyMode, TierKey } from "#lib/domains/combat/api.gen";
  import { DERIVED_POLICY_MODE_LABELS, TIER_LABELS } from "#lib/domains/combat/catalog";
  import { formatDerivedPolicyMeta } from "#lib/i18n/combat-core";
  import { formatCycleBadge } from "#lib/i18n/combat-reports";
  import { formatWan } from "#lib/utils/format";
  import { useCombatUi } from "../context";
  import OverrideStatusBar from "../toolbar/OverrideStatusBar.svelte";

  type TierTabValue = TierKey | "custom";

  const POLICY_OPTIONS: readonly { value: DerivedMovePolicyMode; label: string }[] = [
    { value: "auto", label: DERIVED_POLICY_MODE_LABELS.auto },
    { value: "prefer", label: DERIVED_POLICY_MODE_LABELS.prefer },
    { value: "once_per_round", label: DERIVED_POLICY_MODE_LABELS.once_per_round },
    { value: "forbid", label: DERIVED_POLICY_MODE_LABELS.forbid },
  ];

  const ui = useCombatUi();
  const store = ui.store;
  let policyOpen = $state(false);

  const solution = $derived(store.activeSolution);
  const tiers = $derived(store.solveResponse?.tiers ?? []);
  const synergy = $derived(store.synergyReport);
  const isFixedWindow = $derived(
    store.state.scenario === "hot_burst" || store.state.scenario === "timed",
  );
  const isBusy = $derived(store.isSolving || store.isReplaying || store.isOptimizingCustomGear);
  const activePolicyCount = $derived(store.overrideSummary.policyCount);

  const hasUnlockedGearDiff = $derived.by(() => {
    if (store.isCustom || !solution) return false;
    if (store.resolvedSquad.some((slot) =>
      (slot.userInput.tacticalItemAuto && slot.tacticalItemId) ||
      (slot.userInput.prebattlePotionAuto && slot.prebattlePotionId),
    )) return true;
    if (store.state.gearScope === "locked_only") return false;
    return store.state.squad.some(
      (slot) =>
        slot.equipOverrides.some((eq) => eq === null) ||
        (store.state.gearScope === "weapons_and_equips" && slot.weaponOverride === null),
    );
  });

  const tierTabItems = $derived.by((): TabItem<TierTabValue>[] =>
    (["easy", "standard", "limit"] as const).map((tierKey) => {
      const tierSol = tiers.find((t) => t.tier === tierKey);
      const avail = store.tierAvailability[tierKey];
      const disabled = !store.isSolving && Boolean(avail?.disabled);
      const badge = store.isSolving
        ? null
        : disabled && avail?.sameAsStandard
          ? "同标准"
          : tierSol
            ? isFixedWindow
              ? formatWan(tierSol.totalDamage)
              : `${formatWan(tierSol.elapsedDps)}/s`
            : null;
      return { value: tierKey, label: TIER_LABELS[tierKey], badge, disabled };
    }),
  );

  function handleSelectTier(next: TierTabValue) {
    if (next === "custom") return;
    ui.selectedStepIndex = null;
    store.setActiveTier(next);
  }
</script>

{#if !store.isEmptyDraft}
  <div class="cth-hero">
    <div class="cth-tel">
      <div class="cth-tel-main">
        <div class="cth-tel-top">
          <span>{isFixedWindow ? "窗口总伤" : "实机秒伤"}</span>
          <span class={["cth-solving", isBusy && "is-vis"]}><i></i>重算中</span>
        </div>
        <div class="cth-tel-val tabular-nums">
          {#if solution}
            {#if isFixedWindow}
              <strong class="font-display-num">{formatWan(solution.totalDamage)}</strong>
              <span class="cth-total">实机 {formatWan(solution.elapsedDps)}/s ({(solution.elapsedMs / 1000).toFixed(1)}s)</span>
            {:else}
              <strong class="font-display-num">{formatWan(solution.elapsedDps)}<small>/s</small></strong>
              <span class="cth-total">总伤 {formatWan(solution.totalDamage)} ({(solution.elapsedMs / 1000).toFixed(1)}s)</span>
            {/if}
          {:else}
            <span class="cth-skel-lg"></span>
          {/if}
        </div>
      </div>

      <span class="cth-vdiv" aria-hidden="true"></span>

      <div class="cth-tel-sub tabular-nums">
        <div>
          <small>停表秒伤</small>
          {#if solution}
            <strong class="font-display-num is-ok">{formatWan(solution.combatDps)}/s <em>({(solution.combatMs / 1000).toFixed(1)}s)</em></strong>
          {:else}
            <span class="cth-skel-sm"></span>
          {/if}
        </div>
        <div>
          <small>Lv.{store.state.target.level}削血</small>
          {#if solution}
            <strong class="font-display-num">{solution.hpCutPct.toFixed(1)}%</strong>
          {:else}
            <span class="cth-skel-sm"></span>
          {/if}
        </div>
        {#if synergy}
          <button type="button" class="cth-syn-btn" onclick={() => (ui.referenceTab = "synergy")}>
            <small>配队契合</small>
            <strong class={["font-display-num", `is-${synergy.verdictTone}`]}>{synergy.compatibilityScore}% <em>{synergy.verdictLabel}</em></strong>
          </button>
        {/if}
      </div>
    </div>

    <div class="cth-hero-r">
      <TabsBar
        value={store.isCustom ? "custom" : store.state.activeTier}
        items={tierTabItems}
        variant="segment"
        size="sm"
        class="cth-tier-tabs"
        ariaLabel="排轴难度档位"
        onchange={handleSelectTier}
      />
      <button
        type="button"
        disabled={!solution}
        class={["cth-play-btn", ui.showStageModal && "is-open"]}
        onclick={() => (ui.showStageModal = true)}
      >
        <Play size={14} /><span>实机播放</span>
      </button>
    </div>
  </div>
{/if}

<OverrideStatusBar />

<div class="cth-util">
  <div class="cth-util-l">
    {#if store.isCustom}
      {#if !store.isEmptyDraft}
        <button type="button" disabled={store.isOptimizingCustomGear} class="ef-btn ef-btn--xs" onclick={() => store.optimizeGearForCustomProgram()}>
          <Sparkles size={11} /><span>{store.isOptimizingCustomGear ? "配装中..." : "按当前轴自动配装"}</span>
        </button>
      {/if}
    {:else if solution}
      <span class="ef-badge">{formatCycleBadge(solution.cycleKind, solution.elapsedMs, solution.combatMs)}</span>
      <span class="cth-meta-txt">
        主控 <strong>{store.mainControlName}</strong> / {solution.buttonPressCount} 键
        {#if solution.tightestSlackMs != null && solution.tightestSlackMs > 0} / 余量 {solution.tightestSlackMs}ms{/if}
      </span>
    {/if}
  </div>

  <div class="cth-util-r">
    {#if !store.isEmptyDraft}
      <button type="button" aria-pressed={ui.showMultiLane} class={["cth-tool-btn", ui.showMultiLane && "is-on"]} onclick={() => (ui.showMultiLane = !ui.showMultiLane)}>
        <GanttChartSquare size={14} /><span>多轨时间轴</span>
      </button>
      <button type="button" aria-pressed={ui.showPalette} class={["cth-tool-btn", ui.showPalette && "is-on"]} onclick={() => (ui.showPalette = !ui.showPalette)}>
        <Plus size={14} /><span>手动编轴</span>
      </button>
    {/if}
    {#if store.derivedPolicyMetas.length > 0}
      {#snippet policyFooter()}
        <span class="cth-pol-count">已调整 {activePolicyCount} 项</span>
        <button
          type="button"
          class="ef-btn ef-btn--xs"
          onclick={() => store.clearDerivedPolicies()}
        >
          全部重置
        </button>
      {/snippet}
      <ResponsivePopover
        bind:open={policyOpen}
        title="当前编队派生动作策略"
        showDesktopHeader
        align="end"
        panelClass="cth-policy-panel"
        footer={activePolicyCount > 0 ? policyFooter : undefined}
      >
        {#snippet trigger({ props })}
          <button
            {...props}
            type="button"
            class={["cth-tool-btn", (policyOpen || activePolicyCount > 0) && "is-accent"]}
          >
            <Sliders size={12} /><span>高级约束{activePolicyCount > 0 ? ` (${activePolicyCount})` : ""}</span><ChevronDown size={12} class={policyOpen ? "cth-chev is-open" : "cth-chev"} />
          </button>
        {/snippet}
        <div class="cth-pol-list">
          {#each store.derivedPolicyMetas as meta (meta.key)}
            {const copy = $derived(formatDerivedPolicyMeta(meta))}
            <div class="cth-pol-item">
              <div class="cth-pol-title">
                <OperatorAvatar name={meta.operatorId} size="xs" />
                <strong>{copy.title}</strong>
              </div>
              <p>{copy.detail}</p>
              <SegmentedControl
                value={store.state.derivedPolicies[meta.key] ?? "auto"}
                options={POLICY_OPTIONS}
                fullWidth
                ariaLabel={copy.title}
                onchange={(m) => store.setDerivedPolicy(meta.key, m)}
              />
            </div>
          {/each}
        </div>
      </ResponsivePopover>
    {/if}
    <button type="button" class="cth-tool-btn" onclick={() => ui.openImportModal()}>
      <ClipboardPaste size={14} /><span>轴文本导入</span>
    </button>
    {#if !store.isCustom && hasUnlockedGearDiff}
      <button type="button" class="ef-btn ef-btn--sm" onclick={() => store.lockCurrentLoadoutIntoOverrides()}>
        <Lock size={12} /><span>锁定当前配装</span>
      </button>
    {/if}
  </div>
</div>

<style>
  .cth-hero { display: flex; flex-direction: column; gap: 0.75rem; border-bottom: 1px solid var(--border); background: color-mix(in srgb, var(--surface-raised) 65%, transparent); padding: 0.75rem 1rem; }
  @media (min-width: 1024px) { .cth-hero { flex-direction: row; align-items: center; justify-content: space-between; } }
  .cth-tel { display: flex; min-width: 0; flex-wrap: wrap; align-items: flex-end; gap: 0.5rem 1rem; }
  .cth-tel-main { display: flex; flex-direction: column; }
  .cth-tel-top { display: flex; align-items: center; gap: 0.5rem; font-size: 0.6875rem; font-weight: 600; color: var(--ink-muted); }
  .cth-solving { display: inline-flex; align-items: center; gap: 4px; border-radius: 3px; background: var(--auto-bg); padding: 1px 6px; font-size: 0.625rem; color: var(--auto); opacity: 0; }
  .cth-solving.is-vis { opacity: 1; }
  .cth-solving i { width: 6px; height: 6px; border-radius: 999px; background: var(--auto); }
  .cth-tel-val { display: flex; align-items: baseline; gap: 0.5rem; margin-top: 2px; }
  .cth-tel-val strong { font-size: 1.9rem; line-height: 1; font-weight: 700; color: var(--ink); }
  .cth-tel-val small { margin-left: 2px; font-size: 1rem; font-weight: 600; color: var(--ink-secondary); }
  .cth-total { font-size: 0.75rem; color: var(--ink-secondary); }
  .cth-vdiv { display: none; width: 1px; height: 2rem; background: var(--border); }
  @media (min-width: 640px) { .cth-vdiv { display: block; } }
  .cth-tel-sub { display: flex; flex-wrap: wrap; align-items: center; gap: 0.25rem 0.875rem; padding-bottom: 2px; font-size: 0.75rem; }
  .cth-tel-sub > div { display: flex; flex-direction: column; }
  .cth-tel-sub small { font-size: 0.656rem; color: var(--ink-muted); }
  .cth-tel-sub strong { font-size: 0.875rem; font-weight: 700; color: var(--ink); }
  .cth-tel-sub em { font-style: normal; font-family: var(--font-sans); font-size: 0.6875rem; font-weight: 400; color: var(--ink-muted); }
  .cth-syn-btn { display: flex; flex-direction: column; border: 0; background: transparent; padding: 0; text-align: left; }
  .cth-syn-btn:hover strong { text-decoration: underline; }
  .cth-tel-sub .is-ok { color: var(--ok); }
  .cth-tel-sub .is-warn { color: var(--warn); }
  .cth-tel-sub .is-danger { color: var(--danger); }
  .cth-skel-lg { display: inline-block; width: 7rem; height: 1.9rem; border-radius: 4px; background: color-mix(in srgb, var(--border) 70%, transparent); }
  .cth-skel-sm { display: inline-block; width: 4.5rem; height: 1rem; border-radius: 3px; background: color-mix(in srgb, var(--border) 60%, transparent); margin-top: 2px; }
  .cth-hero-r { display: flex; flex-direction: column; gap: 0.5rem; }
  @media (min-width: 640px) { .cth-hero-r { flex-direction: row; align-items: center; } }
  @media (max-width: 639px) {
    .cth-hero-r :global(.cth-tier-tabs .ef-tabs-list) { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); width: 100%; overflow: visible; }
    .cth-hero-r :global(.cth-tier-tabs .ef-tabs-trigger) { flex-direction: column; justify-content: center; height: auto; padding: 0.3rem 0.25rem; gap: 1px; line-height: 1.15; }
    .cth-hero-r :global(.cth-tier-tabs .ef-tabs-badge) { font-size: 0.625rem; }
  }
  .cth-play-btn {
    display: inline-flex; height: 2.125rem; flex-shrink: 0; align-items: center; justify-content: center; gap: 0.375rem;
    border: 0; border-radius: 6px; background: var(--accent-bright); color: var(--accent-ink); padding: 0 0.875rem; font-size: 0.75rem; font-weight: 800; white-space: nowrap;
  }
  .cth-play-btn:disabled { opacity: 0.45; cursor: not-allowed; }
  .cth-play-btn.is-open { background: var(--ink); color: var(--surface); }
  .cth-util { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem; border-bottom: 1px solid var(--border-subtle); padding: 0.5rem 1rem; font-size: 0.75rem; }
  .cth-util-l, .cth-util-r { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem; }
  .cth-meta-txt { font-size: 0.72rem; color: var(--ink-secondary); }
  .cth-tool-btn { display: inline-flex; height: 1.75rem; align-items: center; gap: 0.25rem; border: 0; border-radius: 4px; background: transparent; padding: 0 0.5rem; font-size: 0.72rem; font-weight: 500; color: var(--ink-secondary); white-space: nowrap; }
  .cth-tool-btn:hover { background: var(--surface-subtle); color: var(--ink); }
  .cth-tool-btn.is-on { background: var(--ink); color: var(--surface); font-weight: 600; }
  .cth-tool-btn.is-accent { background: var(--accent-bg); color: var(--ink); font-weight: 600; }
  .cth-tool-btn :global(.cth-chev) { transition: transform 0.15s ease; }
  .cth-tool-btn :global(.cth-chev.is-open) { transform: rotate(180deg); }
  :global(.cth-policy-panel) { width: min(26rem, calc(100vw - 1rem)); max-height: min(28rem, calc(100dvh - 6rem)); }
  .cth-pol-list { display: flex; flex-direction: column; }
  .cth-pol-item { display: flex; flex-direction: column; gap: 0.35rem; padding: 0.45rem 0.25rem; font-size: 0.72rem; }
  .cth-pol-item + .cth-pol-item { border-top: 1px solid var(--border-subtle); }
  .cth-pol-title { display: flex; align-items: center; gap: 0.375rem; color: var(--ink); }
  .cth-pol-item p { margin: 0; font-size: 0.6875rem; line-height: 1.45; color: var(--ink-muted); }
  .cth-pol-count { font-size: 0.6875rem; color: var(--ink-muted); }
</style>
