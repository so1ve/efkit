<script lang="ts">
  import { fade } from "svelte/transition";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import SegmentedControl from "#lib/components/ui/SegmentedControl.svelte";
  import type { CueInstructionReport, DerivedMovePolicyMode } from "#lib/domains/combat/api.gen";
  import { DERIVED_POLICY_MODE_LABELS } from "#lib/domains/combat/catalog";
  import { formatDerivedPolicyMeta } from "#lib/i18n/combat-core";
  import { formatInfeasibleReason } from "#lib/i18n/combat-reports";
  import type { CueDropTarget } from "#lib/domains/combat/timeline-editor";
  import type { CombatStepDragPayload } from "#lib/utils/dnd.svelte";
  import { useCombatUi } from "../context";
  import CombatPlaybookStrip from "./CombatPlaybookStrip.svelte";
  import CueRoundRow from "./CueRoundRow.svelte";
  import CueTrackHeader from "./CueTrackHeader.svelte";
  import { buildCueDisplayRows } from "./track-rows";

  const POLICY_OPTIONS: readonly { value: DerivedMovePolicyMode; label: string }[] = [
    { value: "auto", label: DERIVED_POLICY_MODE_LABELS.auto },
    { value: "prefer", label: DERIVED_POLICY_MODE_LABELS.prefer },
    { value: "once_per_round", label: DERIVED_POLICY_MODE_LABELS.once_per_round },
    { value: "forbid", label: DERIVED_POLICY_MODE_LABELS.forbid },
  ];

  const ui = useCombatUi();
  const store = ui.store;

  let showPolicyPopover = $state(false);
  let expandedSectionKeys = $state<string[]>([]);

  const solution = $derived(store.activeSolution);
  const showSolvingBar = $derived(
    store.isSolving || store.isReplaying || store.isOptimizingCustomGear,
  );

  const cueByProgramIdx = $derived.by(() => {
    const map = new Map<number, CueInstructionReport>();
    if (solution) for (const c of solution.cues) map.set(c.programIndex, c);
    return map;
  });

  const expandedSet = $derived(new Set(expandedSectionKeys));
  const displayRows = $derived(
    solution
      ? buildCueDisplayRows(solution.sections, solution.cycleKind, {
          expandedSectionKeys: expandedSet,
          forceExpandAll: ui.showPalette || store.isCustom,
          selectedStepIndex: ui.selectedStepIndex,
        })
      : [],
  );
  const squadOperatorIds = $derived(store.resolvedSquad.map((s) => s.operatorId));

  function handleSelectStep(programIndex: number) {
    ui.selectedStepIndex = ui.selectedStepIndex === programIndex ? null : programIndex;
  }

  function handleDropCue(payload: CombatStepDragPayload, target: CueDropTarget) {
    const nextIdx = store.dropInstruction(payload, target);
    if (nextIdx != null) ui.selectedStepIndex = nextIdx;
  }

  function handleToggleLoop(sectionKey: string) {
    if (expandedSectionKeys.includes(sectionKey)) {
      expandedSectionKeys = expandedSectionKeys.filter((k) => k !== sectionKey);
    } else {
      expandedSectionKeys = [...expandedSectionKeys, sectionKey];
    }
  }
</script>

<div class="cct-root">
  <div class={["cct-progress", showSolvingBar && "is-active"]} aria-hidden="true">
    {#if showSolvingBar}
      <div class="ef-progress-bar cct-prog-fill" transition:fade={{ duration: 160 }}></div>
    {/if}
  </div>

  <CueTrackHeader bind:showPolicyPopover />

  {#if solution && !store.isEmptyDraft}
    <CombatPlaybookStrip {solution} scenario={store.state.scenario} />
  {/if}

  <div class="cct-body">
    {#if showPolicyPopover && store.derivedPolicyMetas.length > 0}
      <div id="combat-derived-policy-drawer" class="cct-drawer">
        <div class="cct-drawer-head">
          <strong>当前编队派生动作策略</strong>
          <button type="button" class="ef-btn ef-btn--xs" onclick={() => (showPolicyPopover = false)}>收起</button>
        </div>
        <div class="cct-pol-grid">
          {#each store.derivedPolicyMetas as meta (meta.key)}
            {const copy = $derived(formatDerivedPolicyMeta(meta))}
            <div class="cct-pol-card">
              <div class="cct-pol-title">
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
      </div>
    {/if}

    {#if store.isEmptyDraft}
      <div class="ef-empty">从下方选择技能，添加第一步</div>
    {:else if solution && displayRows.length > 0}
      <div
        class={["cct-rounds", ((store.isSolving && !store.isCustom) || store.isCustomReplayStale) && "is-stale"]}
        aria-busy={(store.isSolving && !store.isCustom) || store.isCustomReplayStale}
      >
        {#each displayRows as row, rowIdx (row.key)}
          <CueRoundRow
            {row}
            {cueByProgramIdx}
            {squadOperatorIds}
            resolvedRoles={solution.resolvedRoles}
            panels={solution.panels}
            tailSpan={rowIdx === displayRows.length - 1 ? solution.tailSpan : undefined}
            selectedStepIndex={ui.selectedStepIndex}
            onSelectStep={handleSelectStep}
            onDropCue={handleDropCue}
            onToggleLoop={handleToggleLoop}
          />
        {/each}
      </div>
    {:else if store.isReplaying}
      <div class="ef-empty">正在回放自定义轴...</div>
    {:else if store.isSolving || !store.catalogReady}
      <div class="ef-empty" data-testid="combat-cue-track-skeleton">正在求解排轴与配装...</div>
    {:else}
      <div class="ef-empty">{(solution?.infeasibleReason ? formatInfeasibleReason(solution.infeasibleReason) : null) ?? store.solveError ?? "暂无可用排轴"}</div>
    {/if}
  </div>
</div>

<style>
  .cct-root { position: relative; overflow: hidden; border-radius: 8px; border: 1px solid var(--border-strong); background: var(--surface); box-shadow: var(--shadow-xs); }
  .cct-progress { height: 2px; width: 100%; overflow: hidden; background: transparent; transition: background-color 0.16s ease; }
  .cct-progress.is-active { background: color-mix(in srgb, var(--border) 55%, transparent); }
  .cct-prog-fill { background: linear-gradient(90deg, transparent 0%, var(--accent-bright) 30%, var(--accent-bright) 85%, transparent 100%); }
  .cct-body { padding: 0 0.75rem 0.75rem; }
  @media (min-width: 640px) { .cct-body { padding: 0 1rem 0.875rem; } }
  .cct-drawer { margin-top: 0.625rem; border-radius: 6px; border: 1px solid var(--border); background: color-mix(in srgb, var(--surface-subtle) 65%, transparent); padding: 0.625rem; }
  .cct-drawer-head { display: flex; align-items: center; justify-content: space-between; margin-bottom: 0.5rem; font-size: 0.75rem; }
  .cct-pol-grid { display: grid; grid-template-columns: 1fr; gap: 0.5rem; }
  @media (min-width: 768px) { .cct-pol-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  .cct-pol-card { display: flex; flex-direction: column; gap: 0.35rem; border-radius: 4px; border: 1px solid var(--border-subtle); background: var(--surface); padding: 0.5rem; font-size: 0.72rem; }
  .cct-pol-title { display: flex; align-items: center; gap: 0.375rem; }
  .cct-pol-card p { margin: 0; font-size: 0.6875rem; color: var(--ink-muted); }
  .cct-rounds.is-stale { opacity: 0.45; pointer-events: none; }
</style>
