<script lang="ts">
  import ResponsiveModal from "#lib/components/ui/ResponsiveModal.svelte";
  import { getCombatCatalog, isCombatCatalogLoaded } from "#lib/domains/combat/catalog";
  import { resolveOperatorId } from "#lib/domains/operators/operators.gen";
  import { formatEquippedConsumables } from "#lib/i18n/combat-consumables";
  import { formatCycleBadge } from "#lib/i18n/combat-reports";
  import { useCombatUi } from "../context";
  import CombatPlaybackBar from "./CombatPlaybackBar.svelte";
  import CombatStageCanvas from "./CombatStageCanvas.svelte";
  import { createCombatPlayback } from "./playback.svelte";

  const ui = useCombatUi();
  const store = ui.store;

  const solution = $derived(store.activeSolution);
  const enemyId = $derived(store.state.target.enemyId);
  const enemyLevel = $derived(store.state.target.level);
  const enemyName = $derived.by(() => {
    if (!store.catalogReady || !isCombatCatalogLoaded()) return enemyId;
    return getCombatCatalog().enemies.find((e) => e.id === enemyId)?.name ?? enemyId;
  });
  const mainControlOperatorId = $derived(
    resolveOperatorId(solution?.mainControlOperatorId) ?? store.mainControlOperatorId,
  );

  const playback = createCombatPlayback({
    getSolution: () => solution,
    getSquad: () => store.resolvedSquad,
    getMainControlOperatorId: () => mainControlOperatorId,
    getSelectedStepIndex: () => ui.selectedStepIndex,
    onSelectStepIndex: (idx) => (ui.selectedStepIndex = idx),
  });

  let wasOpen = false;
  $effect(() => {
    const open = ui.showStageModal;
    if (open && !wasOpen) {
      playback.openFromStep(ui.selectedStepIndex);
    } else if (!open && wasOpen) {
      playback.stop();
    }
    wasOpen = open;
  });

  function isInteractiveTarget(target: EventTarget | null): boolean {
    if (!(target instanceof HTMLElement)) return false;
    if (target.isContentEditable) return true;
    return Boolean(
      target.closest(
        'input, textarea, select, button, a[href], summary, [role="button"], [role="slider"], [role="switch"], [role="menuitem"], [role="option"], [role="tab"], [contenteditable="true"]',
      ),
    );
  }

  function handleWindowKeydown(e: KeyboardEvent) {
    if (!ui.showStageModal) return;
    if (e.key === " ") {
      if (isInteractiveTarget(e.target)) return;
      e.preventDefault();
      playback.togglePlay();
    } else if (e.key === "ArrowLeft" || e.key === "ArrowRight") {
      if (
        e.target instanceof HTMLElement &&
        (e.target.isContentEditable ||
          Boolean(e.target.closest('input, textarea, select, [role="slider"]')))
      ) {
        return;
      }
      e.preventDefault();
      const delta = e.key === "ArrowLeft" ? -1 : 1;
      if (e.shiftKey) playback.seekTime(playback.playTimeSec + delta);
      else playback.stepJump(delta);
    }
  }
</script>

<svelte:window onkeydown={handleWindowKeydown} />

<ResponsiveModal
  bind:open={ui.showStageModal}
  title="实机轴演示{solution ? ` (${formatCycleBadge(solution.cycleKind, solution.elapsedMs, solution.combatMs)})` : ''}"
  maxWidth="54rem"
  onClose={() => playback.stop()}
>
  {#if solution}
    <div class="csm-body">
      {#if store.activeConsumableCount > 0}
        <span class="ef-badge ef-badge--accent csm-consumables">{formatEquippedConsumables(store.activeConsumableCount)}</span>
      {/if}
      <CombatStageCanvas
        squad={store.resolvedSquad}
        {enemyId}
        {enemyName}
        {enemyLevel}
        frame={playback.playbackFrame}
        onClickComboPrompt={(prompt) => {
          if (prompt.stepIndex == null) return;
          const target = playback.playbackWindow.steps.find((s) => s.index === prompt.stepIndex);
          if (target) playback.seekToStep(target.programIndex);
        }}
      />

      <CombatPlaybackBar
        playbackWindow={playback.playbackWindow}
        frame={playback.playbackFrame}
        isPlaying={playback.isPlaying}
        isAtEnd={playback.isAtEnd}
        speed={playback.playSpeed}
        loop={playback.playLoop}
        followInspect={playback.followInspect}
        selectedStepIndex={ui.selectedStepIndex}
        onTogglePlay={playback.togglePlay}
        onRestart={playback.restart}
        onStepPrev={() => playback.stepJump(-1)}
        onStepNext={() => playback.stepJump(1)}
        onSeekTime={playback.seekTime}
        onChangeSpeed={playback.setPlaySpeed}
        onToggleLoop={() => playback.setPlayLoop(!playback.playLoop)}
        onToggleFollowInspect={() => playback.setFollowInspect(!playback.followInspect)}
        onInspectActiveStep={() => {
          if (playback.playbackFrame.activeStep) {
            ui.selectedStepIndex = playback.playbackFrame.activeStep.programIndex;
          }
        }}
      />
    </div>
  {:else}
    <div class="ef-empty">暂无可演示的排轴结果</div>
  {/if}
</ResponsiveModal>

<style>
  .csm-body { display: flex; flex-direction: column; gap: 0.625rem; }
  .csm-consumables { align-self: flex-start; }
</style>
