<script lang="ts">
  import { watch } from "runed";
  import SquadPresetBrowser from "#lib/components/game/SquadPresetBrowser.svelte";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import { viewport } from "#lib/stores/viewport.svelte";
  import ReferenceTabsPanel from "./analysis/ReferenceTabsPanel.svelte";
  import {
    setCombatUiContext,
    type CombatReferenceTab,
    type CombatUiContext,
  } from "./context";
  import CombatFineTuneDrawer from "./modals/CombatFineTuneDrawer.svelte";
  import CombatImportModal from "./modals/CombatImportModal.svelte";
  import CombatStatsInspectorModal, {
    type StatsInspectorTab,
  } from "./modals/CombatStatsInspectorModal.svelte";
  import SquadDesktopGrid from "./squad/SquadDesktopGrid.svelte";
  import SquadMobileStrip from "./squad/SquadMobileStrip.svelte";
  import CombatStageModal from "./stage/CombatStageModal.svelte";
  import CombatPlannerToolbar from "./toolbar/CombatPlannerToolbar.svelte";
  import CombatCueTrack from "./track/CombatCueTrack.svelte";
  import CombatMultiLaneTimeline from "./track/CombatMultiLaneTimeline.svelte";
  import CombatSkillPalette from "./track/CombatSkillPalette.svelte";
  import CombatStepInspector from "./track/CombatStepInspector.svelte";

  let selectedStepIndex = $state<number | null>(null);
  let showMultiLane = $state(false);
  let showPalette = $state(false);
  let showStageModal = $state(false);
  let referenceTab = $state<CombatReferenceTab>("theorycraft");

  let inspectorSlot = $state<number | null>(null);
  let inspectorTab = $state<StatsInspectorTab>("attributes");
  let fineTuneSlot = $state<number | null>(null);
  let showImportModal = $state(false);
  let showPresetBrowser = $state(false);
  let presetAnchorEl = $state<HTMLElement | null>(null);
  let referenceSectionEl = $state<HTMLElement | null>(null);

  function openInspectorWithTab(slotIndex: number, tab: StatsInspectorTab = "attributes") {
    fineTuneSlot = null;
    inspectorTab = tab;
    inspectorSlot = slotIndex;
  }

  function inspectSlotTheorycraft(slotIndex: number) {
    combatStore.tablesFocusSlot = slotIndex;
    referenceTab = "theorycraft";
    referenceSectionEl?.scrollIntoView({ behavior: "smooth", block: "nearest" });
  }

  const uiCtx: CombatUiContext = {
    get store() {
      return combatStore;
    },
    get selectedStepIndex() {
      return selectedStepIndex;
    },
    set selectedStepIndex(value) {
      selectedStepIndex = value;
    },
    get showMultiLane() {
      return showMultiLane;
    },
    set showMultiLane(value) {
      showMultiLane = value;
    },
    get showPalette() {
      return showPalette;
    },
    set showPalette(value) {
      showPalette = value;
    },
    get showStageModal() {
      return showStageModal;
    },
    set showStageModal(value) {
      showStageModal = value;
    },
    get referenceTab() {
      return referenceTab;
    },
    set referenceTab(value) {
      referenceTab = value;
    },
    openInspector(slotIndex: number) {
      openInspectorWithTab(slotIndex, "attributes");
    },
    openFineTune(slotIndex: number) {
      inspectorSlot = null;
      fineTuneSlot = fineTuneSlot === slotIndex ? null : slotIndex;
    },
    openImportModal() {
      showImportModal = true;
    },
    openPresetBrowser(anchorEl: HTMLElement | null) {
      if (showPresetBrowser && presetAnchorEl === anchorEl) {
        showPresetBrowser = false;
      } else {
        presetAnchorEl = anchorEl;
        showPresetBrowser = true;
      }
    },
  };

  setCombatUiContext(uiCtx);

  watch(
    [() => combatStore.catalogReady, () => combatStore.revision, () => combatStore.stateSignature],
    ([ready]) => {
      if (ready) void combatStore.syncCompute();
    },
  );

  $effect(() => {
    if (combatStore.isEmptyDraft && !showPalette) {
      showPalette = true;
    }
  });

  const hasValidSelectedStep = $derived(
    selectedStepIndex !== null &&
      Boolean(combatStore.activeSolution?.cues.some((c) => c.programIndex === selectedStepIndex)),
  );
</script>

<svelte:head>
  <title>连携排轴与伤害计算 | efkit</title>
</svelte:head>

{#if combatStore.catalogReady}
  <div class="cp-page">
    <CombatPlannerToolbar presetBrowserOpen={showPresetBrowser} />

    <section data-tour="combat-squad" class="cp-squad-sec">
      {#if viewport.isMobile}
        <SquadMobileStrip {fineTuneSlot} onInspectTheorycraft={inspectSlotTheorycraft} />
      {:else}
        <SquadDesktopGrid {fineTuneSlot} onInspectTheorycraft={inspectSlotTheorycraft} />
      {/if}
    </section>

    <section data-tour="combat-horizontal-axis" class="cp-track-sec">
      <CombatCueTrack />
      {#if showPalette || combatStore.isEmptyDraft}
        <CombatSkillPalette />
      {/if}
      {#if showMultiLane}
        <CombatMultiLaneTimeline />
      {/if}
      {#if hasValidSelectedStep}
        <CombatStepInspector />
      {/if}
    </section>

    <div bind:this={referenceSectionEl} class="cp-ref-sec">
      <ReferenceTabsPanel />
    </div>

    <SquadPresetBrowser
      bind:open={showPresetBrowser}
      mode="combat"
      anchorEl={presetAnchorEl}
      activePresetId={combatStore.state.presetId}
      roster={rosterStore.roster}
      onSelectPreset={(preset) => {
        selectedStepIndex = null;
        combatStore.selectPreset(preset);
        showPresetBrowser = false;
      }}
    />

    <CombatFineTuneDrawer
      slotIndex={fineTuneSlot}
      onClose={() => (fineTuneSlot = null)}
      onOpenStatsInspector={openInspectorWithTab}
    />

    <CombatStatsInspectorModal
      open={inspectorSlot !== null}
      bind:tab={inspectorTab}
      activeSlotIndex={inspectorSlot ?? 0}
      onSelectSlot={(idx) => (inspectorSlot = idx)}
      onClose={() => (inspectorSlot = null)}
    />

    <CombatImportModal
      bind:open={showImportModal}
      onImported={() => (selectedStepIndex = null)}
    />

    {#if showStageModal}
      <CombatStageModal />
    {/if}
  </div>
{/if}

<style>
  .cp-page {
    display: flex;
    width: 100%;
    flex-direction: column;
    gap: 0.75rem;
  }
  .cp-squad-sec,
  .cp-track-sec,
  .cp-ref-sec {
    display: flex;
    flex-direction: column;
    gap: 0.625rem;
  }
</style>
