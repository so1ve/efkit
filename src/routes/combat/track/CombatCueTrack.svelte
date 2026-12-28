<script lang="ts">
  import { fade } from "svelte/transition";
  import { computeCueBuffCoverage } from "#lib/domains/combat/report-metrics";
  import type {
    CombatStepDragPayload,
    CueDropTarget,
  } from "#lib/domains/combat/timeline-editor";
  import { formatInfeasibleReason } from "#lib/i18n/combat-audit";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { useCombatUi } from "../context";
  import CombatPlaybookStrip from "./CombatPlaybookStrip.svelte";
  import CueRoundRow from "./CueRoundRow.svelte";
  import CueTrackHeader from "./CueTrackHeader.svelte";
  import { buildCueDisplayRows } from "./track-rows";

  const ui = useCombatUi();

  let expandedSectionKeys = $state<string[]>([]);

  const solution = $derived(combatStore.activeSolution);
  const showSolvingBar = $derived(
    combatStore.isSolving || combatStore.isReplaying || combatStore.isOptimizingCustomGear,
  );
  const cueByProgramIdx = $derived(combatStore.activeCueByProgramIdx);

  const expandedSet = $derived(new Set(expandedSectionKeys));
  const displayRows = $derived(
    solution
      ? buildCueDisplayRows(solution.sections, solution.cycleKind, {
          expandedSectionKeys: expandedSet,
          forceExpandAll: ui.showPalette || combatStore.isCustom,
          selectedStepIndex: ui.selectedStepIndex,
        })
      : [],
  );
  const squadOperatorIds = $derived(combatStore.resolvedSquad.map((s) => s.operatorId));
  const buffSpans = $derived(solution?.multiLane.buffSpans ?? []);
  const coveredStepIndices = $derived.by((): ReadonlySet<number> => {
    if (!solution || ui.selectedStepIndex == null) return new Set<number>();
    const sel = cueByProgramIdx.get(ui.selectedStepIndex);
    if (!sel) return new Set<number>();
    return computeCueBuffCoverage(sel, solution.cues, buffSpans).coveredProgramIndices;
  });

  function handleSelectStep(programIndex: number) {
    ui.selectedStepIndex = ui.selectedStepIndex === programIndex ? null : programIndex;
  }

  function handleDropCue(payload: CombatStepDragPayload, target: CueDropTarget) {
    const nextIdx = combatStore.editCustomProgram({ type: "drop", payload, target });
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

  <CueTrackHeader />

  {#if solution && !combatStore.isEmptyDraft}
    <CombatPlaybookStrip {solution} scenario={combatStore.state.scenario} />
  {/if}

  <div class="cct-body">
    {#if combatStore.isEmptyDraft}
      <div class="ef-empty">从下方选择技能，添加第一步</div>
    {:else if solution && displayRows.length > 0}
      <div
        class={["cct-rounds", ((combatStore.isSolving && !combatStore.isCustom) || combatStore.isCustomReplayStale) && "is-stale"]}
        aria-busy={(combatStore.isSolving && !combatStore.isCustom) || combatStore.isCustomReplayStale}
      >
        {#each displayRows as row, rowIdx (row.key)}
          <CueRoundRow
            {row}
            {cueByProgramIdx}
            {squadOperatorIds}
            panels={solution.panels}
            {buffSpans}
            {coveredStepIndices}
            tailSpan={rowIdx === displayRows.length - 1 ? solution.tailSpan : undefined}
            selectedStepIndex={ui.selectedStepIndex}
            onSelectStep={handleSelectStep}
            onDropCue={handleDropCue}
            onToggleLoop={handleToggleLoop}
          />
        {/each}
      </div>
    {:else if combatStore.isReplaying}
      <div class="ef-empty">正在回放自定义轴...</div>
    {:else if combatStore.isSolving || !combatStore.catalogReady}
      <div class="ef-empty" data-testid="combat-cue-track-skeleton">正在求解排轴与配装...</div>
    {:else}
      <div class="ef-empty">{(solution?.infeasibleReason ? formatInfeasibleReason(solution.infeasibleReason) : null) ?? combatStore.solveError ?? "暂无可用排轴"}</div>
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
  .cct-rounds.is-stale { opacity: 0.45; pointer-events: none; }
</style>
