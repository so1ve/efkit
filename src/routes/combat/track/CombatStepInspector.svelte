<script lang="ts">
  import ResponsiveModal from "#lib/components/ui/ResponsiveModal.svelte";
  import { getAtlasCatalog, isAtlasCatalogLoaded } from "#lib/domains/atlas";
  import type { ProgramInstruction } from "#lib/domains/combat/api.gen";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { viewport } from "#lib/stores/viewport.svelte";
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
  {#snippet inspectorContent(inSheet: boolean)}
    {#key cue.programIndex}
      <StepInspectorHeader {cue} {instruction} {totalCues} {isEditLocked} {inSheet} />
      <StepInspectorKpis {cue} squad={combatStore.resolvedSquad} />
      <StepInspectorDetails
        {cue}
        {solution}
        {squadOperatorIds}
        {cueByProgramIdx}
        {atlasCatalog}
      />
    {/key}
  {/snippet}

  {#if viewport.isMobile}
    <ResponsiveModal
      open={true}
      variant="sheet"
      title="操作步骤详情"
      bodyClass="csi-sheet-body"
      onClose={() => (ui.selectedStepIndex = null)}
    >
      <div class="csi-sheet-inner" style:--csi-accent={accentColor}>
        {@render inspectorContent(true)}
      </div>
    </ResponsiveModal>
  {:else}
    <section
      aria-label="操作步骤详情"
      class="ef-panel csi-root"
      style:--csi-accent={accentColor}
    >
      {@render inspectorContent(false)}
    </section>
  {/if}
{/if}

<style>
  .csi-root {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
    border-color: color-mix(in srgb, var(--csi-accent, var(--accent)) 45%, var(--border));
    border-left: 3px solid var(--csi-accent, var(--accent));
    padding: 0.75rem 0.9rem;
  }
  .csi-sheet-inner {
    display: flex;
    flex-direction: column;
    gap: 0.65rem;
  }
</style>
