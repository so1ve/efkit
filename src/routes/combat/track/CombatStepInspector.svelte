<script lang="ts">
  import { getAtlasCatalog, isAtlasCatalogLoaded } from "#lib/domains/atlas";
  import type { ProgramInstruction } from "#lib/domains/combat/api.gen";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { useCombatUi } from "../context";
  import StepInspectorDetails from "./StepInspectorDetails.svelte";
  import StepInspectorHeader from "./StepInspectorHeader.svelte";
  import StepInspectorKpis from "./StepInspectorKpis.svelte";
  import { actionAccentColor } from "./step-inspector-helpers";

  const ui = useCombatUi();

  const solution = $derived(combatStore.activeSolution);
  const isEditLocked = $derived(combatStore.isCustomReplayStale);
  const totalCues = $derived(solution?.cues.length ?? 0);
  const cueByProgramIdx = $derived(combatStore.activeCueByProgramIdx);
  const cue = $derived(
    ui.selectedStepIndex != null
      ? (cueByProgramIdx.get(ui.selectedStepIndex) ?? null)
      : null,
  );
  const editableProgram = $derived<readonly ProgramInstruction[]>(
    combatStore.state.customProgram ?? combatStore.activeAutoSolution?.program ?? [],
  );
  const instruction = $derived(
    cue
      ? (isEditLocked ? solution?.program[cue.programIndex] : editableProgram[cue.programIndex])
      : undefined,
  );
  const squadOperatorIds = $derived(combatStore.resolvedSquad.map((s) => s.operatorId));
  const atlasCatalog = $derived(isAtlasCatalogLoaded() ? getAtlasCatalog() : null);
  const accentColor = $derived(cue ? actionAccentColor(cue.action) : "var(--accent)");
</script>

{#if cue && solution}
  <section
    aria-label="操作步骤详情"
    class="csi-root"
    style:--csi-accent={accentColor}
  >
    {#key cue.programIndex}
      <StepInspectorHeader {cue} {instruction} {totalCues} {isEditLocked} />
      <StepInspectorKpis {cue} squad={combatStore.resolvedSquad} />
      <StepInspectorDetails
        {cue}
        {solution}
        {squadOperatorIds}
        {cueByProgramIdx}
        {atlasCatalog}
      />
    {/key}
  </section>
{/if}

<style>
  .csi-root {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
    border-radius: 8px;
    border: 1px solid color-mix(in srgb, var(--csi-accent, var(--accent)) 45%, var(--border));
    border-left: 3px solid var(--csi-accent, var(--accent));
    background: var(--surface);
    padding: 0.75rem 0.9rem;
  }
  @media (max-width: 767px) {
    .csi-root {
      position: fixed;
      inset-inline: 0.5rem;
      bottom: calc(3.6rem + env(safe-area-inset-bottom) + 0.35rem);
      z-index: calc(var(--z-header) - 2);
      max-height: 52dvh;
      overflow-y: auto;
      border-radius: 10px;
      border-color: var(--accent);
      box-shadow: var(--shadow-popover);
      padding: 0.65rem 0.75rem;
      gap: 0.6rem;
    }
  }
</style>
