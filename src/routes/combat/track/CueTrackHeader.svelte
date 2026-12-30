<script lang="ts">
  import {
    ChevronDown,
    ClipboardPaste,
    GanttChartSquare,
    Lock,
    Plus,
    Sliders,
    Sparkles,
  } from "@lucide/svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import ResponsivePopover from "#lib/components/ui/ResponsivePopover.svelte";
  import SegmentedControl, { type SegmentedOption } from "#lib/components/ui/SegmentedControl.svelte";
  import type { DerivedMovePolicyMode, TierKey } from "#lib/domains/combat/api.gen";
  import { hasLockableAutoGear } from "#lib/domains/combat/locks";
  import {
    DERIVED_POLICY_MODE_LABELS,
    formatDerivedPolicyMeta,
    TIER_LABELS,
  } from "#lib/i18n/combat-core";
  import { formatCycleBadge } from "#lib/i18n/combat-reports";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { formatWan } from "#lib/utils/format";
  import { useCombatUi } from "../context";
  import OverrideStatusBar from "../toolbar/OverrideStatusBar.svelte";

  const POLICY_OPTIONS: readonly { value: DerivedMovePolicyMode; label: string }[] = [
    { value: "auto", label: DERIVED_POLICY_MODE_LABELS.auto },
    { value: "prefer", label: DERIVED_POLICY_MODE_LABELS.prefer },
    { value: "once_per_round", label: DERIVED_POLICY_MODE_LABELS.once_per_round },
    { value: "forbid", label: DERIVED_POLICY_MODE_LABELS.forbid },
  ];

  const ui = useCombatUi();
  let policyOpen = $state(false);

  const solution = $derived(combatStore.activeSolution);
  const tiers = $derived(combatStore.displaySolveResponse?.tiers ?? []);
  const synergy = $derived(combatStore.synergyReport);
  const isFixedWindow = $derived(
    combatStore.state.scenario === "hot_burst" || combatStore.state.scenario === "timed",
  );
  const isBusy = $derived(
    combatStore.isSolving || combatStore.isReplaying || combatStore.isOptimizingCustomGear,
  );
  const activePolicyCount = $derived(combatStore.overrideSummary.policyCount);

  const hasUnlockedGearDiff = $derived(
    Boolean(solution) && hasLockableAutoGear(combatStore.state, combatStore.resolvedSquad),
  );

  const tierOptions = $derived.by((): SegmentedOption<TierKey>[] =>
    (["easy", "standard", "limit"] as const).map((tierKey) => {
      const tierSol = tiers.find((t) => t.tier === tierKey);
      const avail = combatStore.tierAvailability[tierKey];
      const disabled = !combatStore.isSolving && Boolean(avail?.disabled);
      const badge =
        disabled && avail?.sameAsStandard
          ? "同标准"
          : tierSol
            ? isFixedWindow
              ? formatWan(tierSol.totalDamage)
              : `${formatWan(tierSol.elapsedDps)}/s`
            : null;
      return { value: tierKey, label: TIER_LABELS[tierKey], badge, disabled };
    }),
  );

  function handleSelectTier(next: TierKey) {
    ui.selectedStepIndex = null;
    combatStore.setActiveTier(next);
  }
</script>

{#if !combatStore.isEmptyDraft}
  <div class="cth-hero">
    <div class="cth-tel">
      <div class="cth-tel-main">
        <div class="cth-tel-top">
          <span>{isFixedWindow ? "窗口总伤" : "实机秒伤"}</span>
          <span
            class={["ef-busy-pill cth-solving", isBusy && "is-busy"]}
            aria-hidden={!isBusy}
          ><i class="ef-busy-dot"></i>重算中</span>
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
            <span class="ef-skel cth-skel-lg"></span>
          {/if}
        </div>
      </div>

      <span class="ef-vdiv cth-vdiv" aria-hidden="true"></span>

      <div class="cth-tel-sub tabular-nums">
        <div>
          <small>停表秒伤</small>
          {#if solution}
            <strong class="font-display-num is-ok">{formatWan(solution.combatDps)}/s <em>({(solution.combatMs / 1000).toFixed(1)}s)</em></strong>
          {:else}
            <span class="ef-skel cth-skel-sm"></span>
          {/if}
        </div>
        <div>
          <small>Lv.{combatStore.state.target.level}削血</small>
          {#if solution}
            <strong class="font-display-num">{solution.hpCutPct.toFixed(1)}%</strong>
          {:else}
            <span class="ef-skel cth-skel-sm"></span>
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
      <SegmentedControl
        value={combatStore.isCustom ? null : combatStore.state.activeTier}
        options={tierOptions}
        size="sm"
        class="cth-tier-tabs"
        ariaLabel="排轴难度档位"
        onchange={handleSelectTier}
      />
    </div>
  </div>
{/if}

<OverrideStatusBar />

<div class="cth-util">
  <div class="cth-util-l">
    {#if combatStore.isCustom}
      {#if !combatStore.isEmptyDraft}
        <button type="button" disabled={combatStore.isOptimizingCustomGear} class="ef-btn ef-btn--xs" onclick={() => combatStore.optimizeGearForCustomProgram()}>
          <Sparkles size={11} /><span>{combatStore.isOptimizingCustomGear ? "配装中..." : "按当前轴自动配装"}</span>
        </button>
      {/if}
    {:else if solution}
      <span class="ef-badge">{formatCycleBadge(solution.cycleKind, solution.elapsedMs, solution.combatMs)}</span>
      <span class="cth-meta-txt">
        主控 <strong>{combatStore.mainControlName}</strong> / {solution.buttonPressCount} 键
        {#if solution.tightestSlackMs != null && solution.tightestSlackMs > 0} / 余量 {solution.tightestSlackMs}ms{/if}
      </span>
    {/if}
  </div>

  <div class="cth-util-r">
    {#if !combatStore.isEmptyDraft}
      <button type="button" aria-pressed={ui.showMultiLane} class={["ef-btn ef-btn--sm", ui.showMultiLane ? "ef-btn--dark" : "ef-btn--ghost cth-tool-btn"]} onclick={() => (ui.showMultiLane = !ui.showMultiLane)}>
        <GanttChartSquare size={14} /><span>多轨时间轴</span>
      </button>
      <button type="button" aria-pressed={ui.showPalette} class={["ef-btn ef-btn--sm", ui.showPalette ? "ef-btn--dark" : "ef-btn--ghost cth-tool-btn"]} onclick={() => (ui.showPalette = !ui.showPalette)}>
        <Plus size={14} /><span>手动编轴</span>
      </button>
    {/if}
    {#if combatStore.derivedPolicyMetas.length > 0}
      {#snippet policyFooter()}
        <span class="cth-pol-count">已调整 {activePolicyCount} 项</span>
        <button
          type="button"
          class="ef-btn ef-btn--xs"
          onclick={() => combatStore.clearDerivedPolicies()}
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
            class={["ef-btn ef-btn--sm", policyOpen || activePolicyCount > 0 ? "ef-btn--accent" : "ef-btn--ghost cth-tool-btn"]}
          >
            <Sliders size={12} /><span>高级约束{activePolicyCount > 0 ? ` (${activePolicyCount})` : ""}</span><ChevronDown size={12} class={policyOpen ? "cth-chev is-open" : "cth-chev"} />
          </button>
        {/snippet}
        <div class="cth-pol-list">
          {#each combatStore.derivedPolicyMetas as meta (meta.key)}
            {const copy = $derived(formatDerivedPolicyMeta(meta))}
            <div class="cth-pol-item">
              <div class="cth-pol-title">
                <OperatorAvatar name={meta.operatorId} size="xs" />
                <strong>{copy.title}</strong>
              </div>
              <p>{copy.detail}</p>
              <SegmentedControl
                value={combatStore.state.derivedPolicies[meta.key] ?? "auto"}
                options={POLICY_OPTIONS}
                fullWidth
                ariaLabel={copy.title}
                onchange={(m) => combatStore.setDerivedPolicy(meta.key, m)}
              />
            </div>
          {/each}
        </div>
      </ResponsivePopover>
    {/if}
    <button type="button" class="ef-btn ef-btn--sm ef-btn--ghost cth-tool-btn" onclick={() => ui.openImportModal()}>
      <ClipboardPaste size={14} /><span>轴文本导入</span>
    </button>
    {#if !combatStore.isCustom && hasUnlockedGearDiff}
      <button type="button" class="ef-btn ef-btn--sm" onclick={() => combatStore.lockCurrentLoadoutIntoOverrides()}>
        <Lock size={12} /><span>锁定当前配装</span>
      </button>
    {/if}
  </div>
</div>

<style>
  .cth-hero {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
    border-bottom: 1px solid var(--border);
    background: var(--surface-raised);
    padding: 0.875rem 1rem;
  }
  @media (min-width: 1024px) { .cth-hero { flex-direction: row; align-items: center; justify-content: space-between; } }
  .cth-tel { display: flex; min-width: 0; flex-wrap: wrap; align-items: flex-end; gap: 0.625rem 1.25rem; }
  .cth-tel-main { display: flex; flex-direction: column; }
  .cth-tel-top { display: flex; align-items: center; gap: 0.5rem; font-size: 0.6875rem; font-weight: 600; color: var(--ink-muted); }
  .cth-solving { font-size: 0.625rem; }
  .cth-tel-val { display: flex; align-items: baseline; gap: 0.55rem; margin-top: 0.15rem; }
  .cth-tel-val strong { font-size: 2.1rem; line-height: 0.96; font-weight: 700; color: var(--ink); letter-spacing: -0.01em; }
  .cth-tel-val small { margin-left: 2px; font-size: 1rem; font-weight: 600; color: var(--ink-secondary); }
  .cth-total { font-size: 0.75rem; color: var(--ink-muted); }
  .cth-vdiv { display: none; height: 2.25rem; }
  @media (min-width: 640px) { .cth-vdiv { display: block; } }
  .cth-tel-sub { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem 1.125rem; padding-bottom: 2px; font-size: 0.75rem; }
  .cth-tel-sub > div { display: flex; flex-direction: column; gap: 2px; }
  .cth-tel-sub small { font-size: 0.656rem; font-weight: 500; color: var(--ink-muted); }
  .cth-tel-sub strong { font-size: 0.9375rem; font-weight: 700; color: var(--ink); }
  .cth-tel-sub em { font-style: normal; font-family: var(--font-sans); font-size: 0.6875rem; font-weight: 400; color: var(--ink-muted); }
  .cth-syn-btn { display: flex; flex-direction: column; gap: 2px; border: 0; background: transparent; padding: 0; text-align: left; }
  .cth-syn-btn:hover strong { text-decoration: underline; }
  .cth-tel-sub .is-ok { color: var(--ok); }
  .cth-tel-sub .is-warn { color: var(--warn); }
  .cth-tel-sub .is-danger { color: var(--danger); }
  .cth-skel-lg { width: 7.5rem; height: 2.1rem; border-radius: var(--radius-sm); }
  .cth-skel-sm { width: 4.5rem; height: 1rem; margin-top: 2px; }
  .cth-hero-r { display: flex; flex-direction: column; gap: 0.5rem; }
  @media (min-width: 640px) { .cth-hero-r { flex-direction: row; align-items: center; } }
  @media (max-width: 639px) {
    .cth-hero-r :global(.cth-tier-tabs.seg-root) { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); width: 100%; height: auto; overflow: visible; }
    .cth-hero-r :global(.cth-tier-tabs .seg-item) { flex-direction: column; justify-content: center; height: auto; padding: 0.3rem 0.25rem; gap: 1px; line-height: 1.15; }
    .cth-hero-r :global(.cth-tier-tabs .seg-badge) { font-size: 0.625rem; }
  }
  .cth-util {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    border-bottom: 1px solid var(--border-subtle);
    background: var(--surface);
    padding: 0.45rem 1rem;
    font-size: 0.75rem;
  }
  .cth-util-l, .cth-util-r { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem; }
  .cth-meta-txt { font-size: 0.72rem; color: var(--ink-muted); }
  .cth-meta-txt strong { color: var(--ink); font-weight: 600; }
  .cth-tool-btn { color: var(--ink-secondary); }
  .cth-util-r :global(.cth-chev) { transition: transform var(--motion-fast) ease; }
  .cth-util-r :global(.cth-chev.is-open) { transform: rotate(180deg); }
  :global(.cth-policy-panel) { width: min(26rem, calc(100vw - 1rem)); max-height: min(28rem, calc(100dvh - 6rem)); }
  .cth-pol-list { display: flex; flex-direction: column; }
  .cth-pol-item { display: flex; flex-direction: column; gap: 0.35rem; padding: 0.45rem 0.25rem; font-size: 0.72rem; }
  .cth-pol-item + .cth-pol-item { border-top: 1px solid var(--border-subtle); }
  .cth-pol-title { display: flex; align-items: center; gap: 0.375rem; color: var(--ink); }
  .cth-pol-item p { margin: 0; font-size: 0.6875rem; line-height: 1.45; color: var(--ink-muted); }
  .cth-pol-count { font-size: 0.6875rem; color: var(--ink-muted); }
</style>
